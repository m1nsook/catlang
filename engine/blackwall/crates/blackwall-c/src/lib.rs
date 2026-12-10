//! Experimental C ABI for the safe Blackwall embedding API.
#![deny(unsafe_op_in_unsafe_fn)]

mod boundary;

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::c_void,
    io::{self, Write},
    path::Path,
    rc::Rc,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
};

use blackwall::{
    MAX_SOURCE_BYTES, Program, State, compile_diagnostics, compile_library,
    embed::{
        Binding, CallbackContext, FunctionId, FunctionKind, Identity, MAX_ARGUMENTS,
        MAX_DIAGNOSTIC_BYTES, Session, SessionLimits, TypeId, ValueToken,
    },
    project,
};
use boundary::{
    BUSY, Buffer, Failure, INTERNAL, Input, OK, Out, Result, Status, TRAP, guard, pair,
};

const MAX_PROGRAMS: usize = 128;
const MAX_RUNTIMES: usize = 128;
const MAX_PROJECT_PATH_BYTES: usize = 4096;
const CONTEXT_TAG: u64 = 1 << 61;

struct Permit(&'static AtomicUsize);

impl Permit {
    fn new(count: &'static AtomicUsize, maximum: usize) -> Result<Self> {
        count
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                (value < maximum).then(|| value + 1)
            })
            .map_err(|_| Failure::new(TRAP, "native registry capacity exceeded"))?;
        Ok(Self(count))
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

static PROGRAM_COUNT: AtomicUsize = AtomicUsize::new(0);
static RUNTIME_COUNT: AtomicUsize = AtomicUsize::new(0);

fn token() -> Result<u64> {
    static NEXT: AtomicU64 = AtomicU64::new(1 << 62);
    NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |id| {
        (id < (1 << 62) + CONTEXT_TAG - 1).then(|| id + 1)
    })
    .map_err(|_| Failure::new(TRAP, "native token space exhausted"))
}

struct Image {
    program: Program,
    paths: Vec<String>,
}

type Native = unsafe extern "C" fn(u64, *mut c_void, *const u64, usize, *mut u64) -> Status;
type Output = unsafe extern "C" fn(*mut c_void, *const u8, usize) -> Status;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativeBinding {
    declaration: u64,
    parameters: *const u64,
    arity: usize,
    result: u64,
    callback: Option<Native>,
    user_data: *mut c_void,
}

struct OutputWriter(Output, *mut c_void);

impl Write for OutputWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let _active =
            CallbackFlag::enter().map_err(|_| io::Error::other("nested output callback"))?;
        // SAFETY: host supplied the function and user data for the lifetime
        // of this runtime. Bytes are readable until the function returns.
        let status = unsafe { (self.0)(self.1, bytes.as_ptr(), bytes.len()) };
        if status == OK {
            Ok(bytes.len())
        } else {
            Err(io::Error::other(format!(
                "native output callback returned status {status}"
            )))
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Runtime {
    session: Session,
    image: Rc<Image>,
    output: Option<OutputWriter>,
}

enum RuntimeSlot {
    Live(Box<Runtime>),
    Running,
    Faulted,
}

type Programs = BTreeMap<u64, (Permit, Rc<Image>)>;
type Runtimes = BTreeMap<u64, (Permit, RuntimeSlot)>;

thread_local! {
    static PROGRAMS: RefCell<Programs> = const { RefCell::new(BTreeMap::new()) };
    static RUNTIMES: RefCell<Runtimes> = const { RefCell::new(BTreeMap::new()) };
    static IN_CALLBACK: Cell<bool> = const { Cell::new(false) };
    static CONTEXT: RefCell<Option<ActiveContext>> = const { RefCell::new(None) };
}

fn image(id: u64) -> Result<Rc<Image>> {
    PROGRAMS
        .with(|programs| programs.borrow().get(&id).map(|(_, image)| image.clone()))
        .ok_or_else(Failure::handle)
}

fn register(image: Image, permit: Permit) -> Result<u64> {
    let id = token()?;
    PROGRAMS.with(|programs| programs.borrow_mut().insert(id, (permit, Rc::new(image))));
    Ok(id)
}

fn no_callback() -> Result {
    if IN_CALLBACK.with(Cell::get) {
        return Err(Failure::busy());
    }
    Ok(())
}

struct RuntimeLease {
    id: u64,
    runtime: Option<Box<Runtime>>,
}

impl RuntimeLease {
    fn take(id: u64) -> Result<Self> {
        no_callback()?;
        RUNTIMES.with(|runtimes| {
            let mut runtimes = runtimes.borrow_mut();
            let (_, slot) = runtimes.get_mut(&id).ok_or_else(Failure::handle)?;
            match slot {
                RuntimeSlot::Running => return Err(Failure::busy()),
                RuntimeSlot::Faulted => return Err(Failure::new(INTERNAL, "runtime is faulted")),
                RuntimeSlot::Live(_) => {}
            }
            let RuntimeSlot::Live(runtime) = std::mem::replace(slot, RuntimeSlot::Running) else {
                unreachable!("live slot checked")
            };
            Ok(Self {
                id,
                runtime: Some(runtime),
            })
        })
    }
}

impl Drop for RuntimeLease {
    fn drop(&mut self) {
        let slot = if std::thread::panicking() {
            RuntimeSlot::Faulted
        } else {
            RuntimeSlot::Live(self.runtime.take().expect("leased runtime"))
        };
        let _ = RUNTIMES.try_with(|runtimes| {
            if let Some((_, entry)) = runtimes.borrow_mut().get_mut(&self.id) {
                *entry = slot;
            }
        });
    }
}

fn with_runtime<T>(id: u64, action: impl FnOnce(&mut Runtime) -> Result<T>) -> Result<T> {
    let mut lease = RuntimeLease::take(id)?;
    action(lease.runtime.as_deref_mut().expect("leased runtime"))
}

struct CallbackFlag;

impl CallbackFlag {
    fn enter() -> Result<Self> {
        no_callback()?;
        IN_CALLBACK.with(|flag| flag.set(true));
        Ok(Self)
    }
}

impl Drop for CallbackFlag {
    fn drop(&mut self) {
        let _ = IN_CALLBACK.try_with(|flag| flag.set(false));
    }
}

struct ActiveContext {
    id: u64,
    pointer: *mut c_void,
    error: Option<String>,
}

struct ContextGuard;

impl Drop for ContextGuard {
    fn drop(&mut self) {
        let _ = CONTEXT.try_with(|context| context.borrow_mut().take());
    }
}

fn with_context<T>(
    id: u64,
    action: impl FnOnce(&mut CallbackContext<'_, '_>) -> Result<T>,
) -> Result<T> {
    CONTEXT.with(|slot| {
        // This guard prevents a second mutable borrow while the action runs.
        // Context operations do not invoke guest or host code.
        let mut slot = slot.try_borrow_mut().map_err(|_| Failure::busy())?;
        let active = slot
            .as_mut()
            .filter(|active| active.id == id)
            .ok_or_else(Failure::handle)?;
        // SAFETY: call_native installed this pointer on the current thread
        // from its exclusive borrow. Its guard clears it before that borrow
        // expires. The RefCell serializes use and action cannot return a
        // reference to the scoped context.
        let context = unsafe { &mut *active.pointer.cast::<CallbackContext<'_, '_>>() };
        action(context)
    })
}

fn call_native(
    callback: Native,
    user_data: *mut c_void,
    context: &mut CallbackContext<'_, '_>,
    arguments: &[ValueToken],
) -> std::result::Result<ValueToken, String> {
    let id = token().map_err(|_| "callback context token space exhausted")? | CONTEXT_TAG;
    let _flag = CallbackFlag::enter().map_err(|_| "nested native callback")?;
    let _guard = ContextGuard;
    CONTEXT.with(|slot| {
        *slot.borrow_mut() = Some(ActiveContext {
            id,
            pointer: std::ptr::from_mut(context).cast(),
            error: None,
        });
    });
    let arguments: Vec<_> = arguments.iter().map(|argument| argument.raw()).collect();
    let mut result = 0;
    // SAFETY: caller supplied a valid synchronous C callback and userdata.
    // arguments and result are separate live arrays/storage until return.
    // Reentrant context operations use only the scoped exclusive borrow.
    let status = unsafe {
        callback(
            id,
            user_data,
            arguments.as_ptr(),
            arguments.len(),
            &mut result,
        )
    };
    let error = CONTEXT.with(|slot| {
        slot.borrow_mut()
            .as_mut()
            .and_then(|active| active.error.take())
    });
    if status == OK {
        Ok(ValueToken::from_raw(result))
    } else {
        Err(error.unwrap_or_else(|| format!("native callback returned status {status}")))
    }
}

fn function_kind(kind: u32) -> Result<FunctionKind> {
    match kind {
        1 => Ok(FunctionKind::Extern),
        2 => Ok(FunctionKind::Export),
        _ => Err(Failure::input("unknown function kind")),
    }
}

fn component(identity: &Identity, which: u32) -> Result<&[u8]> {
    match which {
        1 => Ok(identity.package.as_bytes()),
        2 => Ok(identity.module.as_bytes()),
        3 => Ok(identity.name.as_bytes()),
        _ => Err(Failure::input("unknown identity component")),
    }
}

// SAFETY: the declaration is reserved by the checked-in header and unique.
#[unsafe(no_mangle)]
pub extern "C" fn bw_abi_version() -> u32 {
    1 << 16
}

// SAFETY: exported names are unique and reserved by include/blackwall.h.
// The bodies use guard to contain Rust unwinding at every fallible entry.
macro_rules! abi {
    ($name:ident($($argument:ident: $ty:ty),* $(,)?) $body:block) => {
        /// # Safety
        /// Follow the pointer, callback, and ownership contract in the C header.
        // SAFETY: this named export matches the checked-in C declaration.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($argument: $ty),*) -> Status {
            guard(|| $body)
        }
    };
}

abi!(bw_compile(mode: u32, source: *const u8, length: usize, program: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let (program, source) = unsafe { (Out::new(program)?, Input::new(source, length, MAX_SOURCE_BYTES)?) };
    program.region.disjoint(source.region)?;
    let permit = Permit::new(&PROGRAM_COUNT, MAX_PROGRAMS)?;
    let image = match mode {
        1 => compile_diagnostics(source.read()),
        2 => compile_library(source.read()),
        _ => return Err(Failure::input("unknown compile mode")),
    }.map_err(|errors| Failure::from(errors.into_iter().next().expect("compiler diagnostic")))?;
    program.set(register(Image { program: image, paths: Vec::new() }, permit)?);
    Ok(())
});

abi!(bw_load_project(path: *const u8, length: usize, program: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let (program, path) = unsafe { (Out::new(program)?, Input::new(path, length, MAX_PROJECT_PATH_BYTES)?) };
    program.region.disjoint(path.region)?;
    let path = path.text()?;
    if path.is_empty() || path.contains('\0') {
        return Err(Failure::input("expected a nonempty project directory path"));
    }
    let permit = Permit::new(&PROGRAM_COUNT, MAX_PROGRAMS)?;
    let checked = project::load(Path::new(path), project::Action::Check).map_err(|errors| {
        let paths: Vec<_> = errors.sources().iter().map(|file| file.path.clone()).collect();
        Failure::core(errors.errors.into_iter().next().expect("project diagnostic"), &paths)
    })?;
    let paths = checked.sources().iter().map(|file| file.path.clone()).collect();
    program.set(register(Image { program: checked.program, paths }, permit)?);
    Ok(())
});

abi!(bw_program_release(program: u64) {
    PROGRAMS.with(|programs| programs.borrow_mut().remove(&program))
        .map(|_| ()).ok_or_else(Failure::handle)
});

abi!(bw_type_count(program: u64, count: *mut usize) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let count = unsafe { Out::new(count)? };
    count.set(image(program)?.program.type_count());
    Ok(())
});

abi!(bw_type_at(program: u64, index: usize, ty: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let ty = unsafe { Out::new(ty)? };
    ty.set(image(program)?.program.type_at(index).ok_or_else(Failure::handle)?.raw());
    Ok(())
});

abi!(bw_type_describe(program: u64, ty: u64, kind: *mut u32, inner: *mut u64) {
    // SAFETY: pointer storage and lifetimes are guaranteed by the C contract.
    let (kind, inner) = unsafe { pair(Out::new(kind), Out::new(inner))? };
    let image = image(program)?;
    let (tag, child) = values::type_parts(image.program.inspect_type(TypeId::from_raw(ty))?.kind);
    kind.set(tag);
    inner.set(child);
    Ok(())
});

abi!(bw_type_name(program: u64, ty: u64, which: u32, buffer: *mut u8, capacity: usize, required: *mut usize) {
    // SAFETY: pointer storage and lifetimes are guaranteed by the C contract.
    let buffer = unsafe { Buffer::new(buffer, capacity, required)? };
    let image = image(program)?;
    let info = image.program.inspect_type(TypeId::from_raw(ty))?;
    let identity = info.identity.ok_or_else(|| Failure::input("type is not nominal"))?;
    buffer.copy(component(identity, which)?)
});

abi!(bw_function_count(program: u64, kind: u32, count: *mut usize) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let count = unsafe { Out::new(count)? };
    let image = image(program)?;
    let n = match function_kind(kind)? {
        FunctionKind::Extern => image.program.externs().len(),
        FunctionKind::Export => image.program.exports().count(),
    };
    count.set(n);
    Ok(())
});

abi!(bw_function_at(program: u64, kind: u32, index: usize, function: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let function = unsafe { Out::new(function)? };
    function.set(image(program)?.program.function_at(function_kind(kind)?, index)
        .ok_or_else(Failure::handle)?.raw());
    Ok(())
});

abi!(bw_function_signature(program: u64, function: u64, arity: *mut usize, result: *mut u64) {
    // SAFETY: pointer storage and lifetimes are guaranteed by the C contract.
    let (arity, result) = unsafe { pair(Out::new(arity), Out::new(result))? };
    let (_, signature) = image(program)?.program.inspect_function(FunctionId::from_raw(function))?;
    arity.set(signature.parameters.len());
    result.set(signature.result.raw());
    Ok(())
});

abi!(bw_function_parameter(program: u64, function: u64, index: usize, parameter: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let parameter = unsafe { Out::new(parameter)? };
    let (_, signature) = image(program)?.program.inspect_function(FunctionId::from_raw(function))?;
    parameter.set(signature.parameters.get(index)
        .ok_or_else(|| Failure::input("parameter index out of range"))?.raw());
    Ok(())
});

abi!(bw_function_name(program: u64, function: u64, which: u32, buffer: *mut u8, capacity: usize, required: *mut usize) {
    // SAFETY: pointer storage and lifetimes are guaranteed by the C contract.
    let buffer = unsafe { Buffer::new(buffer, capacity, required)? };
    let (_, signature) = image(program)?.program.inspect_function(FunctionId::from_raw(function))?;
    buffer.copy(component(&signature.identity, which)?)
});

abi!(bw_runtime_create(program: u64, bindings: *const NativeBinding, count: usize,
    output: Option<Output>, output_data: *mut c_void, runtime: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let runtime = unsafe { Out::new(runtime)? };
    no_callback()?;
    let image = image(program)?;
    let permit = Permit::new(&RUNTIME_COUNT, MAX_RUNTIMES)?;
    // SAFETY: caller supplies initialized binding structs with valid callback representations.
    let bindings = unsafe { Input::new(bindings, count, image.program.externs().len())? };
    runtime.region.disjoint(bindings.region)?;
    let mut registry = Vec::new();
    registry.try_reserve_exact(count).map_err(|_| Failure::new(TRAP, "cannot reserve binding table"))?;
    for &binding in bindings.read() {
        let (kind, mut signature) = image.program.inspect_function(FunctionId::from_raw(binding.declaration))?;
        if kind != FunctionKind::Extern || binding.arity != signature.parameters.len() {
            return Err(Failure::input("invalid extern declaration or arity"));
        }
        let callback = binding.callback.ok_or_else(|| Failure::input("missing native callback"))?;
        // SAFETY: caller supplies initialized argument type tokens for the declared arity.
        let parameters = unsafe { Input::new(binding.parameters, binding.arity, MAX_ARGUMENTS)? };
        runtime.region.disjoint(parameters.region)?;
        signature.parameters = parameters.read().iter().map(|&ty| TypeId::from_raw(ty)).collect();
        signature.result = TypeId::from_raw(binding.result);
        let user_data = binding.user_data;
        registry.push(Binding {
            signature,
            callback: Box::new(move |context, arguments| call_native(callback, user_data, context, arguments)),
        });
    }
    let session = Session::new(image.program.clone(), registry, SessionLimits::default())?;
    let id = token()?;
    let output = output.map(|callback| OutputWriter(callback, output_data));
    let entry = RuntimeSlot::Live(Box::new(Runtime { session, image, output }));
    RUNTIMES.with(|runtimes| runtimes.borrow_mut().insert(id, (permit, entry)));
    runtime.set(id);
    Ok(())
});

abi!(bw_runtime_state(runtime: u64, state: *mut u32) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let state = unsafe { Out::new(state)? };
    let current = RUNTIMES.with(|runtimes| {
        let runtimes = runtimes.borrow();
        let (_, slot) = runtimes.get(&runtime).ok_or_else(Failure::handle)?;
        Ok::<_, Failure>(match slot {
            RuntimeSlot::Live(runtime) => runtime.session.state(),
            RuntimeSlot::Running => State::Running,
            RuntimeSlot::Faulted => State::Faulted,
        })
    })?;
    state.set(match current {
        State::Ready => 1,
        State::Running => 2,
        State::Faulted => 3,
        State::Closed => return Err(Failure::handle()),
    });
    Ok(())
});

abi!(bw_runtime_close(runtime: u64) {
    no_callback()?;
    let (_, slot) = RUNTIMES.with(|runtimes| {
        let mut runtimes = runtimes.borrow_mut();
        if matches!(runtimes.get(&runtime), Some((_, RuntimeSlot::Running))) {
            return Err(Failure::busy());
        }
        runtimes.remove(&runtime).ok_or_else(Failure::handle)
    })?;
    match slot {
        RuntimeSlot::Live(mut runtime) => runtime.session.close().map_err(Failure::from),
        RuntimeSlot::Faulted => Ok(()),
        RuntimeSlot::Running => Err(Failure::new(BUSY, "runtime is running")),
    }
});

abi!(bw_invoke_main(runtime: u64) {
    with_runtime(runtime, |runtime| {
        let output = runtime.output.as_mut().map(|writer| writer as &mut dyn Write);
        runtime.session.invoke_main(output).map_err(|error| Failure::core(error, &runtime.image.paths))
    })
});

abi!(bw_invoke(runtime: u64, function: u64, arguments: *const u64, count: usize, result: *mut u64) {
    // SAFETY: pointer storage and lifetimes are guaranteed by the C contract.
    let (result, arguments) = unsafe { (Out::new(result)?, Input::new(arguments, count, MAX_ARGUMENTS)?) };
    result.region.disjoint(arguments.region)?;
    // Copy the argument vector before any user callback can run.
    let arguments: Vec<_> = arguments.read().iter().map(|&arg| ValueToken::from_raw(arg)).collect();
    with_runtime(runtime, |runtime| {
        let output = runtime.output.as_mut().map(|writer| writer as &mut dyn Write);
        let value = runtime.session.invoke_function(FunctionId::from_raw(function), &arguments, output)
            .map_err(|error| Failure::core(error, &runtime.image.paths))?;
        result.set(value.raw());
        Ok(())
    })
});

abi!(bw_context_error(context: u64, bytes: *const u8, length: usize) {
    // SAFETY: caller supplies an initialized byte buffer for the duration of this call.
    let bytes = unsafe { Input::new(bytes, length, MAX_DIAGNOSTIC_BYTES)? };
    CONTEXT.with(|slot| {
        let mut slot = slot.try_borrow_mut().map_err(|_| Failure::busy())?;
        let active = slot.as_mut().filter(|active| active.id == context).ok_or_else(Failure::handle)?;
        active.error = Some(bytes.text()?.to_owned());
        Ok(())
    })
});

mod values;

#[cfg(test)]
mod tests {
    use std::{ffi::c_void, ptr};

    use super::*;
    use crate::{boundary::INVALID_HANDLE, values::*};

    struct Host {
        runtime: u64,
        expired: u64,
        result_token: u64,
        calls: usize,
    }

    unsafe extern "C" fn reentrant_callback(
        context: u64,
        data: *mut c_void,
        arguments: *const u64,
        count: usize,
        result: *mut u64,
    ) -> Status {
        if count != 1 {
            return INTERNAL;
        }
        // SAFETY: The test registered a live exclusive Host through userdata.
        // The callback receives one initialized argument and a writable result.
        let (host, arg) = unsafe { (&mut *data.cast::<Host>(), arguments.read()) };
        let mut state = 0;
        let mut kind = 0;
        let mut bits = 0;
        let mut ty = 0;
        // SAFETY: All outputs are writable local storage. The callback result
        // storage and each local output are separate.
        unsafe {
            if bw_runtime_state(host.runtime, &mut state) != OK
                || state != 2
                || bw_runtime_close(host.runtime) != BUSY
                || bw_value_type(host.expired, host.result_token, &mut ty) != INVALID_HANDLE
                || bw_value_read_scalar(context, arg, &mut kind, &mut bits) != OK
                || kind != 6
                || bw_value_scalar(context, 6, bits + 1, result) != OK
            {
                return INTERNAL;
            }
            host.expired = context;
            host.result_token = result.read();
        }
        host.calls += 1;
        OK
    }

    #[test]
    fn scoped_pointer_survives_reentry_and_expires_under_strict_provenance() {
        let source = b"extern fn native(input: Int) -> Int; pub fn invoke(input: Int) -> Int { return native(input) }";
        let mut program = 0;
        let mut native = 0;
        let mut export = 0;
        let mut arity = 0;
        let mut ty = 0;
        let mut host = Host {
            runtime: 0,
            expired: 1 << 61,
            result_token: 0,
            calls: 0,
        };
        let mut runtime = 0;
        let mut argument = 0;
        let mut result = 0;
        let mut tag = 0;
        let mut bits = 0;
        // SAFETY: Inputs and outputs are live, initialized for reads, aligned
        // and disjoint. The callback uses only its supplied context and the
        // stack-owned Host, which remains live for both invocation and close.
        unsafe {
            assert_eq!(
                bw_compile(2, source.as_ptr(), source.len(), &mut program),
                OK
            );
            assert_eq!(bw_function_at(program, 1, 0, &mut native), OK);
            assert_eq!(bw_function_at(program, 2, 0, &mut export), OK);
            assert_eq!(
                bw_function_signature(program, native, &mut arity, &mut ty),
                OK
            );
            let binding = NativeBinding {
                declaration: native,
                parameters: &ty,
                arity,
                result: ty,
                callback: Some(reentrant_callback),
                user_data: ptr::from_mut(&mut host).cast(),
            };
            assert_eq!(
                bw_runtime_create(program, &binding, 1, None, ptr::null_mut(), &mut runtime),
                OK
            );
            // Use the registered userdata pointer for mutating the host while
            // it is registered. This retains its provenance under Stacked Borrows.
            (*binding.user_data.cast::<Host>()).runtime = runtime;
            assert_eq!(bw_program_release(program), OK);
            assert_eq!(bw_value_scalar(runtime, 6, 41, &mut argument), OK);
            for _ in 0..2 {
                assert_eq!(bw_invoke(runtime, export, &argument, 1, &mut result), OK);
                assert_eq!(
                    bw_value_read_scalar(runtime, result, &mut tag, &mut bits),
                    OK
                );
                assert_eq!((tag, bits), (6, 42));
                assert_eq!(bw_value_release(runtime, result), OK);
            }
            assert_eq!(bw_runtime_close(runtime), OK);
        }
        assert_eq!(host.calls, 2);
    }
}
