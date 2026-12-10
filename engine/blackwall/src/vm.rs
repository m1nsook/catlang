use std::{borrow::Cow, io::Write, mem::size_of};

pub mod embed;
mod heap;
use heap::{Handle, Heap, Object};

use crate::{
    Category, Error, Program, SourceId, Span,
    bytecode::{Code, Instruction, Module},
    hir::{Constant, Operator},
    numeric::{Number, Outcome},
    syntax::{Op, Type},
    types::Aggregate,
};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub instructions: usize,
    pub call_frames: usize,
    pub operands: usize,
    /// Cumulative bytes charged for local slots and generated string storage per invocation.
    pub allocation_bytes: usize,
    /// Live managed object payload and headers, in logical bytes.
    pub heap_bytes: usize,
    /// Maximum allocated arena slots, including reusable and retired slots.
    pub heap_slots: usize,
    /// Cumulative collector units for scanned slots, roots and edges.
    pub gc_work: usize,
    /// Collect before this many allocation or growth attempts (1 stresses every safe point).
    pub gc_interval: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            instructions: 1_000_000,
            call_frames: 128,
            operands: 65_536,
            allocation_bytes: 64 * 1024 * 1024,
            heap_bytes: 16 * 1024 * 1024,
            heap_slots: 65_536,
            gc_work: 16 * 1024 * 1024,
            gc_interval: 256,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ready,
    Running,
    Faulted,
    Closed,
}

#[derive(Debug)]
pub struct Frame {
    pub function: String,
    pub source: Option<SourceId>,
    pub span: Span,
}

pub struct Runtime<'p> {
    program: &'p Program,
    limits: Limits,
    state: State,
}

impl<'p> Runtime<'p> {
    pub fn new(program: &'p Program, limits: Limits) -> Self {
        Self {
            program,
            limits,
            state: State::Ready,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn close(&mut self) {
        self.state = State::Closed;
    }

    /// Invokes main on a fresh stack. Exclusive borrowing prevents safe reentrant calls.
    pub fn invoke(&mut self, output: &mut impl Write) -> Result<(), Error> {
        if self.state != State::Ready {
            return Err(Error::new(
                Category::Internal,
                Span::default(),
                "runtime is not ready",
            ));
        }
        let module = &self.program.0;
        let entry = module.entry.ok_or_else(|| {
            Error::new(
                Category::Input,
                Span::default(),
                "cannot run a library project",
            )
        })?;
        if !module.natives.is_empty() {
            return Err(Error::new(
                Category::Input,
                Span::default(),
                "unlinked extern declarations; use an embedding host with explicit registrations",
            ));
        }
        // Leave a faulted runtime if a host writer unwinds and its caller catches the panic.
        self.state = State::Running;
        let state = ResetState(&mut self.state);
        let result = Execution::new(
            module,
            self.limits,
            output,
            &mut Heap::default(),
            &embed::Roots::new(),
        )
        .run(entry, &mut embed::Host::default())
        .map(|_| ());
        drop(state);
        if !matches!(&result, Err(error) if error.category == Category::Internal) {
            self.state = State::Ready;
        }
        result
    }
}

struct ResetState<'a>(&'a mut State);

impl Drop for ResetState<'_> {
    fn drop(&mut self) {
        *self.0 = State::Faulted;
    }
}

#[derive(Clone, Debug)]
enum Atom {
    Numeric(Number),
    Bool(bool),
    Literal(std::sync::Arc<str>),
    Reference(Handle),
    Variant(usize, usize),
    Foreign(embed::ResourceToken),
    Unit,
    Null,
}

#[derive(Clone, Debug)]
struct Value {
    atom: Atom,
    optional: bool,
}

impl Value {
    fn plain(&self) -> Result<&Atom, Failure> {
        if self.optional {
            Err(Failure::Internal)
        } else {
            Ok(&self.atom)
        }
    }
}

impl From<Atom> for Value {
    fn from(atom: Atom) -> Self {
        Self {
            atom,
            optional: false,
        }
    }
}

impl From<&Constant> for Value {
    fn from(constant: &Constant) -> Self {
        match constant {
            Constant::Numeric(value) => Atom::Numeric(*value),
            Constant::Bool(value) => Atom::Bool(*value),
            Constant::String(value) => Atom::Literal(value.clone()),
            Constant::Unit => Atom::Unit,
        }
        .into()
    }
}

struct Activation {
    function: usize,
    pc: usize,
    base: usize,
    locals: Vec<Option<Value>>,
    span: Span,
}

#[derive(Debug)]
enum Failure {
    Trap(&'static str),
    Host(std::io::Error),
    Native(String),
    Panic,
    Internal,
}

const INDEX_LIMIT: Failure = Failure::Trap("array index out of bounds");
const ALLOCATION_LIMIT: Failure = Failure::Trap("guest allocation budget exhausted");

struct Execution<'a> {
    module: &'a Module,
    limits: Limits,
    stack: Vec<Value>,
    frames: Vec<Activation>,
    output: &'a mut dyn Write,
    heap: &'a mut Heap,
    roots: &'a embed::Roots,
    native_roots: embed::Roots,
    allocation_attempts: usize,
    collection_failure: Option<Failure>,
}

impl<'vm> Execution<'vm> {
    fn new(
        module: &'vm Module,
        limits: Limits,
        output: &'vm mut dyn Write,
        heap: &'vm mut Heap,
        roots: &'vm embed::Roots,
    ) -> Self {
        Self {
            module,
            limits,
            stack: Vec::new(),
            frames: Vec::new(),
            output,
            heap,
            roots,
            native_roots: embed::Roots::new(),
            allocation_attempts: 0,
            collection_failure: None,
        }
    }

    fn run(&mut self, entry: usize, host: &mut embed::Host) -> Result<Value, Error> {
        let signature = &self
            .module
            .functions
            .get(entry)
            .ok_or_else(|| self.error(Span::default(), Failure::Internal))?
            .signature;
        let entry_span = signature.span;
        self.call(entry)
            .map_err(|failure| self.error(entry_span, failure).in_source(signature.source))?;
        loop {
            let frame = self.frames.last_mut().expect("an invocation has a frame");
            let span = frame.span;
            let &Instruction(op, span) = self
                .module
                .functions
                .get(frame.function)
                .and_then(|function| function.code.get(frame.pc))
                .ok_or_else(|| self.error(span, Failure::Internal))?;
            let frame = self.frames.last_mut().expect("an invocation has a frame");
            frame.span = span;
            frame.pc += 1;
            self.limits.instructions =
                self.limits.instructions.checked_sub(1).ok_or_else(|| {
                    self.error(span, Failure::Trap("instruction budget exhausted"))
                })?;
            if self
                .step(op, host)
                .map_err(|failure| self.error(span, failure))?
            {
                return self
                    .stack
                    .pop()
                    .ok_or_else(|| self.error(span, Failure::Internal));
            }
        }
    }

    fn error(&self, span: Span, failure: Failure) -> Error {
        let mut error = match failure {
            Failure::Trap(message) => Error::new(Category::Trap, span, message),
            Failure::Host(error) => {
                Error::new(Category::Host, span, format!("output failed: {error}"))
            }
            Failure::Panic => {
                Error::new(Category::Internal, span, "host callback or output panicked")
            }
            Failure::Native(message) => Error::new(Category::Host, span, message),
            Failure::Internal => Error::new(Category::Internal, span, "invalid VM state"),
        };
        error.frames = self
            .frames
            .iter()
            .rev()
            .filter_map(|frame| {
                let signature = &self.module.functions.get(frame.function)?.signature;
                Some(Frame {
                    function: signature.name.clone(),
                    source: signature.source,
                    span: frame.span,
                })
            })
            .collect();
        error.source = error.frames.first().and_then(|frame| frame.source);
        error
    }

    fn frame(&mut self) -> Result<&mut Activation, Failure> {
        self.frames.last_mut().ok_or(Failure::Internal)
    }

    fn charge(&mut self, bytes: usize) -> Result<(), Failure> {
        self.limits.allocation_bytes = self
            .limits
            .allocation_bytes
            .checked_sub(bytes)
            .ok_or(ALLOCATION_LIMIT)?;
        Ok(())
    }

    fn pop(&mut self) -> Result<Value, Failure> {
        let base = self.frame()?.base;
        if self.stack.len() <= base {
            return Err(Failure::Internal);
        }
        self.stack.pop().ok_or(Failure::Internal)
    }

    fn push(&mut self, value: Value) -> Result<(), Failure> {
        if self.stack.len() >= self.limits.operands {
            return Err(Failure::Trap("operand stack limit exceeded"));
        }
        self.stack.try_reserve(1).map_err(|_| ALLOCATION_LIMIT)?;
        self.stack.push(value);
        Ok(())
    }

    fn call(&mut self, id: usize) -> Result<(), Failure> {
        if self.frames.len() >= self.limits.call_frames {
            return Err(Failure::Trap("call frame limit exceeded"));
        }
        let target = self.module.functions.get(id).ok_or(Failure::Internal)?;
        let argc = target.signature.params.len();
        let local_count = target.locals.len();
        let base = self
            .stack
            .len()
            .checked_sub(argc)
            .ok_or(Failure::Internal)?;
        if self.frames.last().is_some_and(|caller| caller.base > base) || local_count < argc {
            return Err(Failure::Internal);
        }
        self.charge(
            local_count
                .checked_mul(size_of::<Option<Value>>())
                .ok_or(ALLOCATION_LIMIT)?,
        )?;
        let mut locals = Vec::new();
        locals
            .try_reserve_exact(local_count)
            .map_err(|_| ALLOCATION_LIMIT)?;
        locals.extend(self.stack.drain(base..).map(Some));
        locals.resize(local_count, None);
        self.frames.try_reserve(1).map_err(|_| ALLOCATION_LIMIT)?;
        self.frames.push(Activation {
            function: id,
            pc: 0,
            base,
            locals,
            span: target.signature.span,
        });
        Ok(())
    }

    fn step(&mut self, op: Code, host: &mut embed::Host) -> Result<bool, Failure> {
        match op {
            Code::Constant(id) => self.push(
                self.module
                    .constants
                    .get(id)
                    .ok_or(Failure::Internal)?
                    .into(),
            )?,
            Code::Load(slot) => {
                let value = self
                    .frame()?
                    .locals
                    .get(slot)
                    .and_then(Option::as_ref)
                    .ok_or(Failure::Internal)?
                    .clone();
                self.push(value)?;
            }
            Code::Store(slot) => {
                let value = self.pop()?;
                *self
                    .frame()?
                    .locals
                    .get_mut(slot)
                    .ok_or(Failure::Internal)? = Some(value);
            }
            Code::Drop => {
                self.pop()?;
            }
            Code::Clear(slot) => {
                *self
                    .frame()?
                    .locals
                    .get_mut(slot)
                    .ok_or(Failure::Internal)? = None;
            }
            Code::Dup => {
                let start = self.operand_start(1)?;
                self.push(self.stack[start].clone())?;
            }
            Code::Aggregate(op) => self.aggregate(op)?,
            Code::Apply(Operator(Op::Add, Type::String)) => self.build_string(2)?,
            Code::Apply(operator) => {
                let right = self.pop()?;
                let value = match (operator.0, right.plain()?) {
                    (Op::Neg, Atom::Numeric(value)) => Atom::Numeric(
                        value
                            .negate()
                            .ok_or(Failure::Trap(value.ty().overflow_message()))?,
                    ),
                    (Op::Not, Atom::Bool(value)) => Atom::Bool(!value),
                    _ => {
                        let left = self.pop()?;
                        self.binary(operator, left.plain()?, right.plain()?)?
                    }
                };
                self.push(value.into())?;
            }
            Code::Jump(target) => self.frame()?.pc = target,
            Code::Branch { when, target } => match self.pop()?.plain()? {
                Atom::Bool(value) => {
                    if *value == when {
                        self.frame()?.pc = target;
                    }
                }
                _ => return Err(Failure::Internal),
            },
            Code::Call(id) => self.call(id)?,
            Code::Native(id) => self.native_call(id, host)?,
            Code::Convert(_, ty) => {
                let value = self.pop()?;
                let Atom::Numeric(value) = value.plain()? else {
                    return Err(Failure::Internal);
                };
                self.push(
                    Atom::Numeric(
                        value
                            .convert(ty)
                            .ok_or(Failure::Trap("numeric conversion outside target range"))?,
                    )
                    .into(),
                )?;
            }
            Code::Interpolate(count) => self.build_string(count)?,
            Code::Print => {
                let value = self.pop()?;
                let result = match value.plain()? {
                    Atom::Numeric(value) => writeln!(self.output, "{value}"),
                    Atom::Bool(value) => writeln!(self.output, "{value}"),
                    atom => {
                        let text = Self::text(self.heap, atom)?;
                        self.output
                            .write_all(text.as_bytes())
                            .and_then(|()| self.output.write_all(b"\n"))
                    }
                };
                result.map_err(Failure::Host)?;
                self.push(Atom::Unit.into())?;
            }
            Code::Return => {
                let result = self.pop()?;
                if self.stack.len() != self.frame()?.base {
                    return Err(Failure::Internal);
                }
                self.frames.pop();
                if self.frames.is_empty() {
                    self.stack.push(result);
                    return Ok(true);
                }
                self.push(result)?;
            }
        }
        Ok(false)
    }

    fn aggregate(&mut self, op: Aggregate) -> Result<(), Failure> {
        use Aggregate::*;
        let value = match op {
            Null(_) => Value {
                atom: Atom::Null,
                optional: true,
            },
            Wrap(_) => {
                let mut value = self.pop()?;
                value.plain()?;
                value.optional = true;
                value
            }
            Unwrap(_) => {
                let mut value = self.pop()?;
                if !value.optional {
                    return Err(Failure::Internal);
                }
                if matches!(value.atom, Atom::Null) {
                    return Err(Failure::Trap("cannot unwrap null"));
                }
                value.optional = false;
                value
            }
            IsNull(_) => {
                let value = self.pop()?;
                if !value.optional {
                    return Err(Failure::Internal);
                }
                Atom::Bool(matches!(value.atom, Atom::Null)).into()
            }
            Array(_, count) => return self.construct_object(count, None),
            Record(id) => {
                let (_, order) = self
                    .module
                    .layouts
                    .constructors
                    .get(id)
                    .ok_or(Failure::Internal)?;
                return self.construct_object(order.len(), Some(id));
            }
            Index(_) => {
                let index = Self::index(&self.pop()?)?;
                let receiver = self.pop()?;
                self.array(Self::handle(&receiver)?)?
                    .get(index)
                    .cloned()
                    .ok_or(INDEX_LIMIT)?
            }
            IndexStore(_) => {
                let value = self.pop()?;
                let index = Self::index(&self.pop()?)?;
                let receiver = self.pop()?;
                *self
                    .array_mut(Self::handle(&receiver)?)?
                    .get_mut(index)
                    .ok_or(INDEX_LIMIT)? = value;
                Atom::Unit.into()
            }
            Len(_) => {
                let receiver = self.pop()?;
                let len = self.array(Self::handle(&receiver)?)?.len();
                Atom::Numeric(Number::Integer(
                    Type::Int,
                    i128::from(i64::try_from(len).map_err(|_| Failure::Internal)?),
                ))
                .into()
            }
            Push(_) => {
                let start = self.operand_start(2)?;
                let handle = Self::handle(&self.stack[start])?.clone();
                self.reserve_array_element(&handle)?;
                let value = self.pop()?;
                self.pop()?;
                self.array_mut(&handle)?.push(value);
                Atom::Unit.into()
            }
            Pop(..) => {
                let receiver = self.pop()?;
                let atom = self.array_mut(Self::handle(&receiver)?)?.pop().map_or(
                    Ok(Atom::Null),
                    |value| {
                        value.plain()?;
                        Ok(value.atom)
                    },
                )?;
                Value {
                    atom,
                    optional: true,
                }
            }
            Field(record, field) => {
                let receiver = self.pop()?;
                match self.heap.get(Self::handle(&receiver)?)? {
                    Object::Record(id, fields) if *id == record => {
                        fields.get(field).cloned().ok_or(Failure::Internal)?
                    }
                    _ => return Err(Failure::Internal),
                }
            }
            FieldStore(record, field) => {
                let value = self.pop()?;
                let receiver = self.pop()?;
                match self.heap.get_mut(Self::handle(&receiver)?)? {
                    Object::Record(id, fields) if *id == record => {
                        *fields.get_mut(field).ok_or(Failure::Internal)? = value;
                    }
                    _ => return Err(Failure::Internal),
                }
                Atom::Unit.into()
            }
            Variant(id, variant) => Atom::Variant(id, variant).into(),
        };
        self.push(value)
    }

    fn construct_object(
        &mut self,
        count: usize,
        constructor: Option<usize>,
    ) -> Result<(), Failure> {
        let start = self.operand_start(count)?;
        let bytes = Self::value_bytes(count)?
            .checked_add(size_of::<Object>())
            .ok_or(ALLOCATION_LIMIT)?;
        self.prepare_heap(bytes, bytes, true)?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| ALLOCATION_LIMIT)?;
        let object = if let Some(constructor) = constructor {
            let (record, order) = &self.module.layouts.constructors[constructor];
            values.resize(count, Atom::Unit.into());
            for (&index, value) in order.iter().zip(self.stack.drain(start..)) {
                values[index] = value;
            }
            Object::Record(*record, values)
        } else {
            values.extend(self.stack.drain(start..));
            Object::Array(values)
        };
        // No collection between draining the operands and installing the handle.
        let handle = self.heap.insert(object, bytes)?;
        self.push(Atom::Reference(handle).into())
    }

    fn value_bytes(count: usize) -> Result<usize, Failure> {
        count
            .checked_mul(size_of::<Value>())
            .ok_or(ALLOCATION_LIMIT)
    }

    fn reserve_array_element(&mut self, handle: &Handle) -> Result<(), Failure> {
        let array = self.array(handle)?;
        let len = array.len();
        let capacity = array.capacity();
        if i64::try_from(len).ok().is_none_or(|len| len == i64::MAX) {
            return Err(ALLOCATION_LIMIT);
        }
        if len < capacity {
            return Ok(());
        }
        // Prefer geometric growth. If it exceeds the remaining live or
        // cumulative budget, try admitting exactly the required element.
        let required = len.checked_add(1).ok_or(ALLOCATION_LIMIT)?;
        let preferred = required.max(capacity.saturating_mul(2));
        let preferred_growth = Self::value_bytes(preferred - capacity).ok();
        let chosen = if preferred_growth.is_some_and(|growth| {
            self.heap
                .live_bytes
                .checked_add(growth)
                .is_some_and(|live| live <= self.limits.heap_bytes)
        }) && Self::value_bytes(preferred)
            .is_ok_and(|bytes| bytes <= self.limits.allocation_bytes)
        {
            preferred
        } else {
            required
        };
        let growth = Self::value_bytes(chosen - capacity)?;
        self.prepare_heap(growth, Self::value_bytes(chosen)?, false)?;
        self.array_mut(handle)?
            .try_reserve_exact(chosen - len)
            .map_err(|_| ALLOCATION_LIMIT)?;
        self.heap.grow(handle, growth)
    }

    fn handle(value: &Value) -> Result<&Handle, Failure> {
        match value.plain()? {
            Atom::Reference(handle) => Ok(handle),
            _ => Err(Failure::Internal),
        }
    }

    fn index(value: &Value) -> Result<usize, Failure> {
        match value.plain()? {
            Atom::Numeric(Number::Integer(Type::Int, index)) => {
                usize::try_from(*index).map_err(|_| INDEX_LIMIT)
            }
            _ => Err(Failure::Internal),
        }
    }

    fn array(&self, handle: &Handle) -> Result<&Vec<Value>, Failure> {
        match self.heap.get(handle)? {
            Object::Array(values) => Ok(values),
            _ => Err(Failure::Internal),
        }
    }

    fn array_mut(&mut self, handle: &Handle) -> Result<&mut Vec<Value>, Failure> {
        match self.heap.get_mut(handle)? {
            Object::Array(values) => Ok(values),
            _ => Err(Failure::Internal),
        }
    }

    fn operand_start(&self, count: usize) -> Result<usize, Failure> {
        self.stack
            .len()
            .checked_sub(count)
            .filter(|&start| self.frames.last().is_some_and(|frame| start >= frame.base))
            .ok_or(Failure::Internal)
    }

    fn prepare_heap(
        &mut self,
        live_growth: usize,
        cumulative: usize,
        new_slot: bool,
    ) -> Result<(), Failure> {
        let fits = |heap: &Heap| {
            heap.live_bytes
                .checked_add(live_growth)
                .is_some_and(|bytes| bytes <= self.limits.heap_bytes)
                && (!new_slot || heap.can_allocate_slot(self.limits.heap_slots))
        };
        // Collection can also make a reusable slot available when the
        // object fits but the minimum table expansion would exceed budget.
        let slot_pressure = new_slot
            && self
                .limits
                .allocation_bytes
                .checked_sub(cumulative)
                .is_some_and(|remaining| {
                    self.heap
                        .minimum_slot_charge()
                        .is_none_or(|cost| cost > remaining)
                });
        self.allocation_attempts += 1;
        if self.allocation_attempts >= self.limits.gc_interval || !fits(self.heap) || slot_pressure
        {
            self.allocation_attempts = 0;
            let roots = self
                .roots
                .values()
                .chain(self.native_roots.values())
                .map(|(_, value)| Some(value))
                .chain(self.stack.iter().map(Some))
                .chain(
                    self.frames
                        .iter()
                        .flat_map(|frame| frame.locals.iter().map(Option::as_ref)),
                );
            if let Err(failure) = self.heap.collect(roots, &mut self.limits.gc_work) {
                self.collection_failure = Some(match failure {
                    Failure::Trap(message) => Failure::Trap(message),
                    _ => Failure::Internal,
                });
                return Err(failure);
            }
        }
        if !fits(self.heap) {
            return Err(Failure::Trap("live heap allocation or slot limit exceeded"));
        }
        self.charge(cumulative)?;
        if new_slot {
            self.heap
                .reserve_slot(self.limits.heap_slots, &mut self.limits.allocation_bytes)?;
        }
        Ok(())
    }

    fn text<'a>(heap: &'a Heap, atom: &'a Atom) -> Result<&'a str, Failure> {
        match atom {
            Atom::Literal(text) => Ok(text),
            Atom::Reference(handle) => match heap.get(handle)? {
                Object::Text(text) => Ok(text),
                _ => Err(Failure::Internal),
            },
            _ => Err(Failure::Internal),
        }
    }

    fn scalar_text<'a>(&'a self, value: &'a Value) -> Result<Cow<'a, str>, Failure> {
        Ok(match value.plain()? {
            Atom::Numeric(value) => Cow::Owned(value.to_string()),
            Atom::Bool(true) => Cow::Borrowed("true"),
            Atom::Bool(false) => Cow::Borrowed("false"),
            atom => Cow::Borrowed(Self::text(self.heap, atom)?),
        })
    }

    fn build_string(&mut self, count: usize) -> Result<(), Failure> {
        let start = self.operand_start(count)?;
        // Size the output and pay for it while all operands are still roots.
        // Numeric formatting uses bounded scalar scratch, independent of output size.
        let mut len = 0usize;
        for value in &self.stack[start..] {
            len = len
                .checked_add(self.scalar_text(value)?.len())
                .ok_or(ALLOCATION_LIMIT)?;
        }
        let bytes = len
            .checked_add(size_of::<String>())
            .ok_or(ALLOCATION_LIMIT)?;
        self.prepare_heap(bytes, bytes, true)?;
        let mut result = String::new();
        result
            .try_reserve_exact(len)
            .map_err(|_| ALLOCATION_LIMIT)?;
        for value in &self.stack[start..] {
            result.push_str(&self.scalar_text(value)?);
        }
        let handle = self.heap.insert(Object::Text(result), bytes)?;
        self.stack.truncate(start);
        self.push(Atom::Reference(handle).into())
    }

    fn binary(&self, operator: Operator, left: &Atom, right: &Atom) -> Result<Atom, Failure> {
        use Op::*;
        match (operator, left, right) {
            (Operator(op, _), Atom::Numeric(left), Atom::Numeric(right)) => {
                match left.binary(op, *right).map_err(Failure::Trap)? {
                    Outcome::Value(value) => Ok(Atom::Numeric(value)),
                    Outcome::Comparison(value) => Ok(Atom::Bool(value)),
                }
            }
            (Operator(op @ (Eq | Ne), Type::Bool), Atom::Bool(left), Atom::Bool(right)) => {
                Ok(Atom::Bool((left == right) == (op == Eq)))
            }
            (
                Operator(op @ (Eq | Ne), Type::Enum(expected)),
                Atom::Variant(left_id, left),
                Atom::Variant(right_id, right),
            ) if *left_id == expected && *right_id == expected => {
                Ok(Atom::Bool((left == right) == (op == Eq)))
            }
            (Operator(op @ (Eq | Ne), Type::String), left, right) => Ok(Atom::Bool(
                (Self::text(self.heap, left)? == Self::text(self.heap, right)?) == (op == Eq),
            )),
            _ => Err(Failure::Internal),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_and_concatenation_check_exact_payload_before_reservation() {
        let payload = "λ".repeat(4096);
        let fragments = 40;
        let source = format!(
            "fn main() {{ let part = \"{payload}\"; print(f\"{}\") }}",
            "{part}".repeat(fragments)
        );
        let program = crate::compile(source.as_bytes()).unwrap();
        for source in [
            None,
            Some(format!(
                "fn main() {{ print(\"{payload}\" + \"{payload}\") }}"
            )),
        ] {
            let other;
            let (program, repeats, locals) = if let Some(source) = source {
                other = crate::compile(source.as_bytes()).unwrap();
                (&other, 2, 0)
            } else {
                (&program, fragments, 1)
            };
            let live = payload.len() * repeats + size_of::<String>();
            let cumulative = live + heap::test_slot_bytes() + locals * size_of::<Option<Value>>();
            let limits = Limits {
                heap_bytes: live,
                heap_slots: 1,
                allocation_bytes: cumulative,
                gc_interval: 1,
                ..Limits::default()
            };
            let mut output = Vec::new();
            Runtime::new(program, limits).invoke(&mut output).unwrap();
            assert_eq!(output, format!("{}\n", payload.repeat(repeats)).as_bytes());
            for limits in [
                Limits {
                    allocation_bytes: cumulative - 1,
                    ..limits
                },
                Limits {
                    heap_bytes: live - 1,
                    ..limits
                },
                Limits {
                    heap_slots: 0,
                    ..limits
                },
            ] {
                let mut out = Vec::new();
                let error = Runtime::new(program, limits).invoke(&mut out).unwrap_err();
                assert_eq!(error.category, Category::Trap);
                assert!(out.is_empty());
            }
        }
    }

    #[test]
    fn metadata_pressure_collects_before_rejecting_a_reusable_slot() {
        let program =
            crate::compile(b"fn main() { { let a: Array<Int> = [] } { let b: Array<Int> = [] } }")
                .unwrap();
        let cumulative =
            2 * size_of::<Option<Value>>() + 2 * size_of::<Object>() + heap::test_slot_bytes();
        let limits = Limits {
            allocation_bytes: cumulative,
            heap_slots: 8,
            ..Limits::default()
        };
        Runtime::new(&program, limits)
            .invoke(&mut Vec::new())
            .unwrap();
        let below = Limits {
            allocation_bytes: cumulative - 1,
            ..limits
        };
        assert_eq!(
            Runtime::new(&program, below)
                .invoke(&mut Vec::new())
                .unwrap_err()
                .category,
            Category::Trap,
        );
    }

    #[test]
    fn failed_growth_keeps_array_length_contents_and_live_charge() {
        let program = crate::compile(b"fn main() {}").unwrap();
        let original = size_of::<Object>() + size_of::<Value>();
        let limits = Limits {
            heap_bytes: original + size_of::<Value>() - 1,
            ..Limits::default()
        };
        let mut heap = Heap::default();
        let roots = embed::Roots::new();
        let mut output = Vec::new();
        let mut exec = Execution::new(&program.0, limits, &mut output, &mut heap, &roots);
        exec.prepare_heap(original, original, true).unwrap();
        let item = Atom::Bool(true).into();
        let handle = exec
            .heap
            .insert(Object::Array(vec![item]), original)
            .unwrap();
        exec.stack.push(Atom::Reference(handle.clone()).into());
        assert!(matches!(
            exec.reserve_array_element(&handle),
            Err(Failure::Trap(_))
        ));
        let array = exec.array(&handle).unwrap();
        assert_eq!(array.len(), 1);
        assert!(matches!(array[0].atom, Atom::Bool(true)));
        assert_eq!(exec.heap.live_bytes, original);
        exec.limits.heap_bytes += 1;
        exec.reserve_array_element(&handle).unwrap();
        assert_eq!(exec.heap.live_bytes, original + size_of::<Value>());
    }
}
