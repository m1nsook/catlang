use std::{
    cell::RefCell,
    fmt::Write as _,
    mem::{align_of, size_of},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice, str,
};

use blackwall::{Category, Error, SourceId, embed::MAX_DIAGNOSTIC_BYTES};

pub(crate) type Status = u32;
pub(crate) const OK: Status = 0;
pub(crate) const INPUT: Status = 1;
pub(crate) const COMPILE: Status = 2;
pub(crate) const TRAP: Status = 3;
pub(crate) const HOST: Status = 4;
pub(crate) const INTERNAL: Status = 5;
pub(crate) const INVALID_HANDLE: Status = 6;
pub(crate) const BUSY: Status = 7;
pub(crate) const SHORT_BUFFER: Status = 8;

pub(crate) struct Failure {
    pub status: Status,
    message: String,
}

impl Failure {
    pub fn new(status: Status, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    pub fn input(message: &'static str) -> Self {
        Self::new(INPUT, message)
    }

    pub fn handle() -> Self {
        Self::new(INVALID_HANDLE, "invalid, expired, or wrong-thread token")
    }

    pub fn busy() -> Self {
        Self::new(BUSY, "runtime operations are unavailable during callbacks")
    }

    pub fn core(error: Error, paths: &[String]) -> Self {
        let path = |source: Option<SourceId>| {
            source
                .and_then(|id| paths.get(id.index()))
                .map_or("<source>", String::as_str)
        };
        let mut message = format!(
            "{} {}:{}..{} {}",
            error.category.code(),
            path(error.source),
            error.span.start,
            error.span.end,
            error.message,
        );
        for frame in error.frames {
            if message.len() >= MAX_DIAGNOSTIC_BYTES {
                break;
            }
            let _ = write!(
                message,
                "\n  at {} ({}:{}..{})",
                frame.function,
                path(frame.source),
                frame.span.start,
                frame.span.end
            );
        }
        let status = match error.category {
            Category::Input => INPUT,
            Category::Syntax | Category::Semantic => COMPILE,
            Category::Trap => TRAP,
            Category::Host => HOST,
            Category::Internal => INTERNAL,
        };
        Self::new(status, message)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::core(error, &[])
    }
}

pub(crate) type Result<T = ()> = std::result::Result<T, Failure>;

thread_local! {
    static DIAGNOSTIC: RefCell<String> = const { RefCell::new(String::new()) };
}

pub(crate) fn guard(action: impl FnOnce() -> Result) -> Status {
    let (status, mut diagnostic) = match catch_unwind(AssertUnwindSafe(action)) {
        Ok(Ok(())) => (OK, String::new()),
        Ok(Err(failure)) => (failure.status, failure.message),
        Err(payload) => {
            if let Err(second) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
                std::mem::forget(second);
            }
            (
                INTERNAL,
                String::from("internal failure at the Blackwall ABI boundary"),
            )
        }
    };
    diagnostic.truncate(diagnostic.floor_char_boundary(MAX_DIAGNOSTIC_BYTES));
    if diagnostic.capacity() > MAX_DIAGNOSTIC_BYTES {
        // Copy the bounded prefix so the thread-local slot never retains the
        // allocation capacity of an arbitrarily long diagnostic.
        diagnostic = String::from(diagnostic.as_str());
    }
    let _ = DIAGNOSTIC.try_with(|slot| *slot.borrow_mut() = diagnostic);
    status
}

#[derive(Clone, Copy)]
pub(crate) struct Region {
    start: usize,
    end: usize,
}

impl Region {
    pub fn checked<T>(pointer: *const T, count: usize, limit: usize) -> Result<Self> {
        let start = pointer.addr();
        let size = count
            .checked_mul(size_of::<T>())
            .filter(|&size| size <= isize::MAX as usize && count <= limit)
            .ok_or_else(|| Failure::input("buffer length exceeds its limit"))?;
        if count != 0 && (pointer.is_null() || !start.is_multiple_of(align_of::<T>())) {
            return Err(Failure::input("null or misaligned pointer"));
        }
        let end = start
            .checked_add(size)
            .ok_or_else(|| Failure::input("buffer address overflow"))?;
        Ok(Self { start, end })
    }

    pub fn disjoint(self, other: Self) -> Result {
        if self.start < self.end
            && other.start < other.end
            && self.start < other.end
            && other.start < self.end
        {
            return Err(Failure::input("overlapping input or output regions"));
        }
        Ok(())
    }
}

pub(crate) struct Input<T> {
    pointer: *const T,
    count: usize,
    pub region: Region,
}

impl<T> Input<T> {
    // SAFETY: Caller guarantees a valid initialized region for at least the
    // duration of use and no mutation while a Rust slice borrows it.
    pub unsafe fn new(pointer: *const T, count: usize, limit: usize) -> Result<Self> {
        Ok(Self {
            pointer,
            count,
            region: Region::checked(pointer, count, limit)?,
        })
    }

    pub fn read(&self) -> &[T] {
        if self.count == 0 {
            return &[];
        }
        // SAFETY: new validated numerical bounds and alignment. The foreign
        // caller guarantees a live initialized, immutable input region.
        unsafe { slice::from_raw_parts(self.pointer, self.count) }
    }
}

impl Input<u8> {
    pub fn text(&self) -> Result<&str> {
        str::from_utf8(self.read()).map_err(|_| Failure::input("input is not valid UTF-8"))
    }
}

pub(crate) struct Out<T> {
    pointer: *mut T,
    pub region: Region,
}

impl<T: Copy + Default> Out<T> {
    // SAFETY: Caller guarantees writable aligned storage for T, including
    // when it is uninitialized, and no conflicting access while we write.
    pub unsafe fn new(pointer: *mut T) -> Result<Self> {
        let out = Self {
            pointer,
            region: Region::checked(pointer, 1, 1)?,
        };
        out.set(T::default());
        Ok(out)
    }

    pub fn set(&self, value: T) {
        // SAFETY: new checked non-null and alignment. The caller owns valid
        // storage and grants permission to write without reading it first.
        unsafe { self.pointer.write(value) }
    }
}

pub(crate) fn pair<A, B>(a: Result<Out<A>>, b: Result<Out<B>>) -> Result<(Out<A>, Out<B>)> {
    let (a, b) = (a?, b?);
    a.region.disjoint(b.region)?;
    Ok((a, b))
}

pub(crate) struct Buffer {
    pointer: *mut u8,
    capacity: usize,
    required: Out<usize>,
}

impl Buffer {
    // SAFETY: Caller supplies valid exclusive storage for both outputs.
    pub unsafe fn new(pointer: *mut u8, capacity: usize, required: *mut usize) -> Result<Self> {
        // SAFETY: forwarded from this function's caller.
        let required = unsafe { Out::new(required)? };
        let region = Region::checked(pointer, capacity, blackwall::embed::MAX_COPY_BYTES)?;
        region.disjoint(required.region)?;
        Ok(Self {
            pointer,
            capacity,
            required,
        })
    }

    pub fn copy(&self, bytes: &[u8]) -> Result {
        if self.capacity == 0 && self.pointer.is_null() {
            self.required.set(bytes.len());
            return Ok(());
        }
        if bytes.len() > self.capacity {
            self.required.set(bytes.len());
            return Err(Failure::new(SHORT_BUFFER, "output buffer is too short"));
        }
        if !bytes.is_empty() {
            // SAFETY: new checked capacity/address arithmetic. The caller
            // supplies writable storage. Bytes come from private Rust memory
            // or immutable image storage which the caller cannot alias.
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), self.pointer, bytes.len()) };
        }
        self.required.set(bytes.len());
        Ok(())
    }
}

/// # Safety
/// The caller supplies the output storage described in the C header.
// SAFETY: the declaration is reserved by the checked-in header and unique.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bw_diagnostic_copy(
    buffer: *mut u8,
    capacity: usize,
    required: *mut usize,
) -> Status {
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: C callers supply the output regions described by the header.
        let buffer = unsafe { Buffer::new(buffer, capacity, required)? };
        DIAGNOSTIC.with(|text| buffer.copy(text.borrow().as_bytes()))
    }));
    match result {
        Ok(Ok(())) => OK,
        Ok(Err(error)) => error.status,
        Err(payload) => {
            // Dropping an arbitrary panic payload could unwind again.
            std::mem::forget(payload);
            INTERNAL
        }
    }
}
