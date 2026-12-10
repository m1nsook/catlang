use std::{mem::size_of, rc::Rc};

use super::{ALLOCATION_LIMIT, Atom, Failure, Value};

#[derive(Clone, Debug)]
pub(super) struct Handle {
    owner: Rc<()>,
    slot: usize,
    generation: u64,
}

pub(super) enum Object {
    Array(Vec<Value>),
    Record(usize, Vec<Value>),
    Text(String),
}

impl Object {
    fn children(&self) -> &[Value] {
        match self {
            Self::Array(values) | Self::Record(_, values) => values,
            Self::Text(_) => &[],
        }
    }
}

struct Slot {
    generation: u64,
    object: Option<Object>,
    bytes: usize,
    marked: bool,
    // A live slot uses this link only while on the collector's worklist.
    // An empty reusable slot uses it to chain the free list.
    link: Option<usize>,
}

#[derive(Default)]
pub(super) struct Heap {
    owner: Rc<()>,
    slots: Vec<Slot>,
    free: Option<usize>,
    pub live_bytes: usize,
}

impl Heap {
    pub fn needs_slot(&self) -> bool {
        self.free.is_none()
    }

    pub fn can_allocate_slot(&self, limit: usize) -> bool {
        !self.needs_slot() || self.slots.len() < limit
    }

    pub fn minimum_slot_charge(&self) -> Option<usize> {
        if self.needs_slot() && self.slots.len() == self.slots.capacity() {
            self.slots
                .len()
                .checked_add(1)?
                .checked_mul(size_of::<Slot>())
        } else {
            Some(0)
        }
    }

    pub fn reserve_slot(&mut self, limit: usize, cumulative: &mut usize) -> Result<(), Failure> {
        if self.needs_slot() && self.slots.len() == self.slots.capacity() {
            let required = self.slots.len().checked_add(1).ok_or(ALLOCATION_LIMIT)?;
            let preferred = required.max(self.slots.len().saturating_mul(2)).min(limit);
            let bytes = |slots: usize| slots.checked_mul(size_of::<Slot>());
            let capacity = if bytes(preferred).is_some_and(|size| size <= *cumulative) {
                preferred
            } else {
                required
            };
            let cost = bytes(capacity).ok_or(ALLOCATION_LIMIT)?;
            *cumulative = cumulative.checked_sub(cost).ok_or(ALLOCATION_LIMIT)?;
            self.slots
                .try_reserve_exact(capacity - self.slots.len())
                .map_err(|_| ALLOCATION_LIMIT)?;
        }
        Ok(())
    }

    pub fn insert(&mut self, object: Object, bytes: usize) -> Result<Handle, Failure> {
        let live = self.live_bytes.checked_add(bytes).ok_or(ALLOCATION_LIMIT)?;
        let index = if let Some(index) = self.free {
            self.free = self.slots[index].link.take();
            index
        } else {
            if self.slots.len() == self.slots.capacity() {
                return Err(Failure::Internal);
            }
            let index = self.slots.len();
            self.slots.push(Slot {
                generation: 0,
                object: None,
                bytes: 0,
                marked: false,
                link: None,
            });
            index
        };
        let slot = &mut self.slots[index];
        slot.object = Some(object);
        slot.bytes = bytes;
        self.live_bytes = live;
        Ok(Handle {
            owner: self.owner.clone(),
            slot: index,
            generation: slot.generation,
        })
    }

    fn index(&self, handle: &Handle) -> Result<usize, Failure> {
        if Rc::ptr_eq(&self.owner, &handle.owner)
            && self
                .slots
                .get(handle.slot)
                .is_some_and(|slot| slot.generation == handle.generation && slot.object.is_some())
        {
            Ok(handle.slot)
        } else {
            Err(Failure::Internal)
        }
    }

    pub fn get(&self, handle: &Handle) -> Result<&Object, Failure> {
        self.slots[self.index(handle)?]
            .object
            .as_ref()
            .ok_or(Failure::Internal)
    }

    pub fn get_mut(&mut self, handle: &Handle) -> Result<&mut Object, Failure> {
        let index = self.index(handle)?;
        self.slots[index].object.as_mut().ok_or(Failure::Internal)
    }

    pub fn grow(&mut self, handle: &Handle, bytes: usize) -> Result<(), Failure> {
        let index = self.index(handle)?;
        self.slots[index].bytes = self.slots[index]
            .bytes
            .checked_add(bytes)
            .ok_or(ALLOCATION_LIMIT)?;
        self.live_bytes = self.live_bytes.checked_add(bytes).ok_or(ALLOCATION_LIMIT)?;
        Ok(())
    }

    fn enqueue(&mut self, handle: &Handle, pending: &mut Option<usize>) -> Result<(), Failure> {
        let index = self.index(handle)?;
        let slot = &mut self.slots[index];
        if !slot.marked {
            slot.marked = true;
            slot.link = *pending;
            *pending = Some(index);
        }
        Ok(())
    }

    pub fn collect<'root>(
        &mut self,
        roots: impl IntoIterator<Item = Option<&'root Value>>,
        work: &mut usize,
    ) -> Result<(), Failure> {
        // Reserve one full arena pass before writing any marks. Use it
        // either to sweep or to clear marks if bounded tracing stops early.
        charge(work, self.slots.len())?;
        if let Err(error) = self.mark(roots, work) {
            for slot in &mut self.slots {
                if slot.marked {
                    slot.marked = false;
                    slot.link = None;
                }
            }
            return Err(error);
        }
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if slot.marked {
                slot.marked = false;
            } else if slot.object.take().is_some() {
                self.live_bytes -= slot.bytes;
                slot.bytes = 0;
                if let Some(next) = slot.generation.checked_add(1) {
                    slot.generation = next;
                    slot.link = self.free;
                    self.free = Some(index);
                }
            }
        }
        Ok(())
    }

    fn mark<'root>(
        &mut self,
        roots: impl IntoIterator<Item = Option<&'root Value>>,
        work: &mut usize,
    ) -> Result<(), Failure> {
        let mut pending = None;
        for root in roots {
            charge(work, 1)?;
            if let Some(Value {
                atom: Atom::Reference(handle),
                ..
            }) = root
            {
                self.enqueue(handle, &mut pending)?;
            }
        }
        while let Some(index) = pending {
            let slot = &mut self.slots[index];
            pending = slot.link.take();
            let count = slot
                .object
                .as_ref()
                .ok_or(Failure::Internal)?
                .children()
                .len();
            charge(work, count)?;
            for child in 0..count {
                let slot = &self.slots[index];
                let object = slot.object.as_ref().ok_or(Failure::Internal)?;
                if let Atom::Reference(handle) = &object.children()[child].atom {
                    let handle = handle.clone();
                    self.enqueue(&handle, &mut pending)?;
                }
            }
        }
        Ok(())
    }
}

fn charge(work: &mut usize, amount: usize) -> Result<(), Failure> {
    *work = work
        .checked_sub(amount)
        .ok_or(Failure::Trap("garbage collection work budget exhausted"))?;
    Ok(())
}

#[cfg(test)]
pub(super) fn test_slot_bytes() -> usize {
    size_of::<Slot>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allocate(heap: &mut Heap, children: Vec<Value>) -> Handle {
        let bytes = size_of::<Object>() + children.capacity() * size_of::<Value>();
        heap.reserve_slot(65_536, &mut { usize::MAX }).unwrap();
        heap.insert(Object::Array(children), bytes).unwrap()
    }

    fn reference(handle: &Handle, optional: bool) -> Value {
        Value {
            atom: Atom::Reference(handle.clone()),
            optional,
        }
    }

    #[test]
    fn generated_reachability_matches_independent_transitive_closure() {
        let mut seed = 0x5f4a_be21u32;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) as usize
        };
        for size in 1..=24 {
            for _ in 0..16 {
                let mut heap = Heap::default();
                let handles = (0..size)
                    .map(|_| allocate(&mut heap, vec![]))
                    .collect::<Vec<_>>();
                let mut paths = vec![vec![false; size]; size];
                for i in 0..size {
                    paths[i][i] = true;
                    let Object::Array(values) = heap.get_mut(&handles[i]).unwrap() else {
                        unreachable!()
                    };
                    for _ in 0..next() % 5 {
                        let j = next() % size;
                        paths[i][j] = true;
                        values.push(reference(&handles[j], next() % 2 == 0));
                    }
                    let growth = values.capacity() * size_of::<Value>();
                    heap.grow(&handles[i], growth).unwrap();
                }
                for through in 0..size {
                    for from in 0..size {
                        for to in 0..size {
                            paths[from][to] |= paths[from][through] && paths[through][to];
                        }
                    }
                }
                let roots = (0..size).filter(|_| next() % 7 == 0).collect::<Vec<_>>();
                let values = roots
                    .iter()
                    .map(|&id| reference(&handles[id], true))
                    .collect::<Vec<_>>();
                let expected_bytes: usize = (0..size)
                    .filter(|&i| roots.iter().any(|&root| paths[root][i]))
                    .map(|i| heap.slots[i].bytes)
                    .sum();
                heap.collect(values.iter().map(Some), &mut 10_000).unwrap();
                for (index, handle) in handles.iter().enumerate() {
                    assert_eq!(
                        heap.get(handle).is_ok(),
                        roots.iter().any(|&root| paths[root][index])
                    );
                }
                assert_eq!(heap.live_bytes, expected_bytes);
                heap.collect(std::iter::empty(), &mut 10_000).unwrap();
                assert_eq!(heap.live_bytes, 0);
            }
        }
    }

    #[test]
    fn handles_reject_reuse_exhaustion_and_foreign_arenas() {
        let mut heap = Heap::default();
        let first = allocate(&mut heap, vec![]);
        let other = allocate(&mut Heap::default(), vec![]);
        assert!(heap.get(&other).is_err());
        heap.collect(std::iter::empty(), &mut 1).unwrap();
        let mut reused = allocate(&mut heap, vec![]);
        assert_eq!(first.slot, reused.slot);
        assert_ne!(first.generation, reused.generation);
        assert!(heap.get(&first).is_err());
        assert!(heap.get(&reused).is_ok());
        heap.slots[reused.slot].generation = u64::MAX;
        reused.generation = u64::MAX;
        heap.collect(std::iter::empty(), &mut 1).unwrap();
        assert!(heap.get(&reused).is_err());
        assert!(!heap.can_allocate_slot(1));
        assert_ne!(allocate(&mut heap, vec![]).slot, reused.slot);
    }

    #[test]
    fn interrupted_mark_never_sweeps() {
        let mut heap = Heap::default();
        let child = allocate(&mut heap, vec![]);
        let parent = allocate(&mut heap, vec![reference(&child, true)]);
        let unrelated = allocate(&mut heap, vec![]);
        let root = reference(&parent, false);
        let live = heap.live_bytes;
        // Three slot units and one root unit fit. The edge would exceed budget.
        assert!(matches!(
            heap.collect([Some(&root)], &mut 4),
            Err(Failure::Trap(_))
        ));
        assert_eq!(heap.live_bytes, live);
        assert!(heap.get(&child).is_ok());
        assert!(heap.get(&unrelated).is_ok());
        assert!(heap.slots.iter().all(|slot| !slot.marked));
        heap.collect([Some(&root)], &mut 5).unwrap();
        assert!(heap.get(&child).is_ok());
        assert!(heap.get(&parent).is_ok());
        assert!(heap.get(&unrelated).is_err());
    }

    #[test]
    #[ignore = "exploratory timing; run explicitly on a release build"]
    fn collector_probe() {
        use std::time::{Duration, Instant};
        let mut heap = Heap::default();
        let start = Instant::now();
        let mut total = Duration::ZERO;
        let mut max = Duration::ZERO;
        let mut peak = 0;
        let batches = 100;
        let batch_size = 2048;
        for _ in 0..batches {
            let cycle = allocate(&mut heap, vec![]);
            let peer = allocate(&mut heap, vec![reference(&cycle, true)]);
            let Object::Array(children) = heap.get_mut(&cycle).unwrap() else {
                unreachable!()
            };
            children.push(reference(&peer, false));
            let growth = children.capacity() * size_of::<Value>();
            heap.grow(&cycle, growth).unwrap();
            for _ in 2..batch_size {
                allocate(&mut heap, vec![reference(&cycle, false)]);
            }
            peak = peak.max(heap.live_bytes);
            let root = reference(&cycle, false);
            for roots in [&[Some(&root)][..], &[][..]] {
                let time = Instant::now();
                heap.collect(roots.iter().copied(), &mut { usize::MAX })
                    .unwrap();
                let pause = time.elapsed();
                total += pause;
                max = max.max(pause);
            }
        }
        let elapsed = start.elapsed();
        eprintln!(
            "objects={} elapsed={elapsed:?} mean_pause={:?} max_pause={max:?} peak_live_bytes={peak} peak_slot_bytes={}",
            batches * batch_size,
            total / (2 * batches as u32),
            heap.slots.capacity() * size_of::<Slot>()
        );
        assert_eq!(heap.live_bytes, 0);
    }
}
