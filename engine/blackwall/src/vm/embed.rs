//! Safe, owner-thread-affine embedding sessions and typed native capabilities.
use std::{
    collections::{BTreeMap, HashMap},
    io::{self, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
};

use super::{ALLOCATION_LIMIT, Atom, Execution, Failure, Heap, Object, Value};
use crate::{
    Category, Error, Limits, Program, Span, State, hir::Signature, numeric::Number, syntax::Type,
    types::Shape,
};

pub use crate::types::Identity;

pub const MAX_ARGUMENTS: usize = 256;
pub const MAX_COPY_BYTES: usize = 1024 * 1024;
pub const MAX_DIAGNOSTIC_BYTES: usize = 4096;
pub const MAX_CALLBACK_VALUES: usize = 1024;

fn input(message: &'static str) -> Error {
    Error::new(Category::Input, Span::default(), message)
}

fn limit(message: &'static str) -> Error {
    Error::new(Category::Trap, Span::default(), message)
}

pub(crate) fn next_id() -> Result<u64, Error> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |id| {
        (id < (1 << 60) - 1).then(|| id + 1)
    })
    .map_err(|_| limit("embedding token space exhausted"))
}

pub(crate) fn next_image() -> Result<u32, Error> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |id| {
        (id < (1 << 31) - 1).then(|| id + 1)
    })
    .map_err(|_| limit("embedding image space exhausted"))
}

macro_rules! token {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(u64);

        impl $name {
            pub const fn from_raw(id: u64) -> Self {
                Self(id)
            }

            pub const fn raw(self) -> u64 {
                self.0
            }
        }
    };
}

token!(TypeId);
token!(FunctionId);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionKind {
    Extern,
    Export,
}

token!(ValueToken);
token!(ResourceToken);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeKind {
    Unit,
    Bool,
    Int8,
    Int16,
    Int32,
    Int64,
    UInt8,
    UInt16,
    UInt32,
    UInt64,
    Float32,
    Float64,
    String,
    Optional(TypeId),
    Array(TypeId),
    Record,
    Enum,
    Foreign,
}

const SCALARS: [(Type, TypeKind); 13] = [
    (Type::Unit, TypeKind::Unit),
    (Type::Bool, TypeKind::Bool),
    (Type::Int8, TypeKind::Int8),
    (Type::Int16, TypeKind::Int16),
    (Type::Int32, TypeKind::Int32),
    (Type::Int, TypeKind::Int64),
    (Type::UInt8, TypeKind::UInt8),
    (Type::UInt16, TypeKind::UInt16),
    (Type::UInt32, TypeKind::UInt32),
    (Type::UInt64, TypeKind::UInt64),
    (Type::Float32, TypeKind::Float32),
    (Type::Float, TypeKind::Float64),
    (Type::String, TypeKind::String),
];

#[derive(Clone, Copy, Debug)]
pub struct TypeInfo<'a> {
    pub kind: TypeKind,
    pub identity: Option<&'a Identity>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scalar<'a> {
    Unit,
    Bool(bool),
    Int8(i8),
    Int16(i16),
    Int32(i32),
    Int64(i64),
    UInt8(u8),
    UInt16(u16),
    UInt32(u32),
    UInt64(u64),
    Float32(f32),
    Float64(f64),
    String(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionInfo {
    pub identity: Identity,
    pub parameters: Vec<TypeId>,
    pub result: TypeId,
}

impl Program {
    fn type_counts(&self) -> [usize; 4] {
        let layout = &self.0.layouts;
        [
            layout.shapes.len(),
            layout.records.len(),
            layout.enums.len(),
            layout.foreign_count,
        ]
    }

    pub fn type_count(&self) -> usize {
        SCALARS.len() + self.type_counts().iter().sum::<usize>()
    }

    pub fn type_at(&self, index: usize) -> Option<TypeId> {
        (index < self.type_count())
            .then(|| TypeId(((u64::from(self.1) | (1 << 31)) << 32) | (index as u64 + 1)))
    }

    fn type_id(&self, ty: Type) -> TypeId {
        let [shapes, records, enums, _] = self.type_counts();
        let offset = match ty {
            Type::Structural(index) => Some(index),
            Type::Record(index) => Some(shapes + index),
            Type::Enum(index) => Some(shapes + records + index),
            Type::Foreign(index) => Some(shapes + records + enums + index),
            _ => None,
        };
        let index = offset.map_or_else(
            || {
                SCALARS
                    .iter()
                    .position(|&(scalar, _)| scalar == ty)
                    .expect("scalar type")
            },
            |index| SCALARS.len() + index,
        );
        self.type_at(index).expect("verified type")
    }

    fn resolve_type(&self, id: TypeId) -> Result<(Type, TypeKind), Error> {
        if id.0 >> 32 != (u64::from(self.1) | (1 << 31)) {
            return Err(input("type token belongs to another image"));
        }
        let mut index = (id.0 as u32)
            .checked_sub(1)
            .ok_or_else(|| input("invalid type token"))? as usize;
        if let Some(&(ty, kind)) = SCALARS.get(index) {
            return Ok((ty, kind));
        }
        index -= SCALARS.len();
        let [shapes, records, enums, foreign] = self.type_counts();
        if index < shapes {
            let kind = match self.0.layouts.shapes[index] {
                Shape::Optional(inner) => TypeKind::Optional(self.type_id(inner)),
                Shape::Array(inner) => TypeKind::Array(self.type_id(inner)),
            };
            return Ok((Type::Structural(index), kind));
        }
        index -= shapes;
        if index < records {
            return Ok((Type::Record(index), TypeKind::Record));
        }
        index -= records;
        if index < enums {
            return Ok((Type::Enum(index), TypeKind::Enum));
        }
        index -= enums;
        if index < foreign {
            Ok((Type::Foreign(index), TypeKind::Foreign))
        } else {
            Err(input("invalid type token"))
        }
    }

    pub fn inspect_type(&self, id: TypeId) -> Result<TypeInfo<'_>, Error> {
        let (ty, kind) = self.resolve_type(id)?;
        Ok(TypeInfo {
            kind,
            identity: self.0.layouts.nominal_identities.get(&ty),
        })
    }

    fn function_info(&self, signature: &Signature) -> FunctionInfo {
        FunctionInfo {
            identity: signature.identity.clone(),
            parameters: signature
                .params
                .iter()
                .map(|&ty| self.type_id(ty))
                .collect(),
            result: self.type_id(signature.result),
        }
    }

    fn function_id(&self, kind: FunctionKind, index: usize) -> FunctionId {
        let tag = match kind {
            FunctionKind::Extern => 1u64 << 31,
            FunctionKind::Export => 1u64 << 30,
        };
        FunctionId(((u64::from(self.1) | (1 << 31)) << 32) | tag | (index as u64 + 1))
    }

    fn resolve_function(&self, id: FunctionId) -> Result<(FunctionKind, usize, &Signature), Error> {
        let invalid = || input("invalid or foreign function token");
        if id.0 >> 32 != (u64::from(self.1) | (1 << 31)) {
            return Err(invalid());
        }
        let low = id.0 as u32;
        let index = (low & 0x3fff_ffff).checked_sub(1).ok_or_else(invalid)? as usize;
        if low >> 30 == 2 {
            let signature = self.0.natives.get(index).ok_or_else(invalid)?;
            Ok((FunctionKind::Extern, index, signature))
        } else if low >> 30 == 1 {
            let function = self
                .0
                .functions
                .get(index)
                .filter(|f| f.signature.public && Some(index) != self.0.entry)
                .ok_or_else(invalid)?;
            Ok((FunctionKind::Export, index, &function.signature))
        } else {
            Err(invalid())
        }
    }

    pub fn function_at(&self, kind: FunctionKind, index: usize) -> Option<FunctionId> {
        match kind {
            FunctionKind::Extern => self
                .0
                .natives
                .get(index)
                .map(|_| self.function_id(kind, index)),
            FunctionKind::Export => self
                .0
                .functions
                .iter()
                .enumerate()
                .filter(|(id, f)| f.signature.public && Some(*id) != self.0.entry)
                .nth(index)
                .map(|(id, _)| self.function_id(kind, id)),
        }
    }

    pub fn inspect_function(&self, id: FunctionId) -> Result<(FunctionKind, FunctionInfo), Error> {
        let (kind, _, signature) = self.resolve_function(id)?;
        Ok((kind, self.function_info(signature)))
    }

    pub fn externs(&self) -> impl ExactSizeIterator<Item = FunctionInfo> + '_ {
        self.0
            .natives
            .iter()
            .map(|signature| self.function_info(signature))
    }

    pub fn exports(&self) -> impl Iterator<Item = FunctionInfo> + '_ {
        self.0
            .functions
            .iter()
            .enumerate()
            .filter(|(id, f)| Some(*id) != self.0.entry && f.signature.public)
            .map(|(_, f)| self.function_info(&f.signature))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SessionLimits {
    pub vm: Limits,
    pub values: usize,
    pub resources: usize,
    pub callbacks: usize,
}

impl Default for SessionLimits {
    fn default() -> Self {
        Self {
            vm: Limits::default(),
            values: 4096,
            resources: 1024,
            callbacks: 4096,
        }
    }
}

pub type Callback =
    dyn FnMut(&mut CallbackContext<'_, '_>, &[ValueToken]) -> Result<ValueToken, String>;

pub struct Binding {
    pub signature: FunctionInfo,
    pub callback: Box<Callback>,
}

pub(super) type Roots = BTreeMap<ValueToken, (Type, Value)>;
type Resources = BTreeMap<ResourceToken, (Type, u64)>;

#[derive(Default)]
pub(super) struct Host {
    callbacks: Vec<Box<Callback>>,
    callbacks_left: usize,
    resources: Resources,
    resource_limit: usize,
    program: Option<Program>,
}

/// One owned heap, capability table and root table. Handle release and
/// resource revocation are explicit. Drop and close do not invoke callbacks.
pub struct Session {
    program: Program,
    state: State,
    limits: SessionLimits,
    roots: Roots,
    heap: Heap,
    allocation_attempts: usize,
    last_gc_work: usize,
    host: Host,
}

impl Session {
    pub fn new(
        program: Program,
        bindings: Vec<Binding>,
        limits: SessionLimits,
    ) -> Result<Self, Error> {
        let declarations = &program.0.natives;
        if bindings.len() > declarations.len() {
            return Err(input("too many extern registrations"));
        }
        let indices: HashMap<_, _> = declarations
            .iter()
            .enumerate()
            .map(|(index, signature)| (&signature.identity, index))
            .collect();
        let mut linked: Vec<Option<Box<Callback>>> =
            (0..declarations.len()).map(|_| None).collect();
        for binding in bindings {
            let &index = indices
                .get(&binding.signature.identity)
                .ok_or_else(|| input("surplus extern registration"))?;
            if linked[index].is_some() {
                return Err(input("duplicate extern registration"));
            }
            let signature = &declarations[index];
            if signature.params.len() > MAX_ARGUMENTS {
                return Err(input("extern signature exceeds host argument limit"));
            }
            if binding.signature != program.function_info(signature) {
                return Err(input("extern registration has the wrong typed signature"));
            }
            linked[index] = Some(binding.callback);
        }
        let callbacks = linked
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| input("missing extern registration"))?;
        Ok(Self {
            host: Host {
                callbacks,
                resource_limit: limits.resources,
                program: Some(program.clone()),
                ..Host::default()
            },
            program,
            state: State::Ready,
            limits,
            heap: Heap::default(),
            allocation_attempts: 0,
            last_gc_work: 0,
            roots: Roots::new(),
        })
    }

    pub fn program(&self) -> &Program {
        &self.program
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn live_heap_bytes(&self) -> usize {
        self.heap.live_bytes
    }

    /// Collector work charged by the last invocation or string creation.
    pub fn last_collection_work(&self) -> usize {
        self.last_gc_work
    }

    fn ready(&self) -> Result<(), Error> {
        if self.state == State::Ready {
            Ok(())
        } else {
            Err(input("runtime is not ready"))
        }
    }

    fn clear(&mut self, state: State) {
        self.state = state;
        if state == State::Faulted {
            // Keep only outstanding token identities so owners can release
            // them exactly once. No guest references remain in the table.
            for entry in self.roots.values_mut() {
                *entry = (Type::Unit, Atom::Unit.into());
            }
        } else {
            self.roots.clear();
        }
        self.host.resources.clear();
        self.heap = Heap::default();
    }

    pub fn close(&mut self) -> Result<(), Error> {
        if matches!(self.state, State::Closed | State::Running) {
            return Err(input("runtime cannot close in its current state"));
        }
        self.clear(State::Closed);
        self.host = Host::default();
        Ok(())
    }

    fn reserve_value(&self) -> Result<ValueToken, Error> {
        self.ready()?;
        reserve_value(&self.roots, self.limits.values)
    }

    pub fn create_scalar(&mut self, scalar: Scalar<'_>) -> Result<ValueToken, Error> {
        let token = self.reserve_value()?;
        let mut output = io::sink();
        let mut execution = Execution::new(
            &self.program.0,
            self.limits.vm,
            &mut output,
            &mut self.heap,
            &self.roots,
        );
        execution.allocation_attempts = self.allocation_attempts;
        let result = execution.scalar(scalar);
        self.allocation_attempts = execution.allocation_attempts;
        self.last_gc_work = self.limits.vm.gc_work - execution.limits.gc_work;
        if matches!(&result, Err(error) if error.category == Category::Internal) {
            self.clear(State::Faulted);
        }
        self.roots.insert(token, result?);
        Ok(token)
    }

    pub fn create_optional(
        &mut self,
        ty: TypeId,
        inner: Option<ValueToken>,
    ) -> Result<ValueToken, Error> {
        let token = self.reserve_value()?;
        let value = optional(&self.program, &self.roots, ty, inner)?;
        self.roots.insert(token, value);
        Ok(token)
    }

    pub fn optional_payload(&mut self, value: ValueToken) -> Result<Option<ValueToken>, Error> {
        self.ready()?;
        let payload = payload(&self.program, &self.roots, value)?;
        payload
            .map(|entry| {
                let token = self.reserve_value()?;
                self.roots.insert(token, entry);
                Ok(token)
            })
            .transpose()
    }

    pub fn value_type(&self, value: ValueToken) -> Result<TypeId, Error> {
        self.ready()?;
        Ok(self.program.type_id(lookup(&self.roots, value)?.0))
    }

    pub fn read_scalar(&self, value: ValueToken) -> Result<Scalar<'_>, Error> {
        self.ready()?;
        read_scalar(&self.heap, lookup(&self.roots, value)?)
    }

    pub fn retain(&mut self, value: ValueToken) -> Result<ValueToken, Error> {
        let token = self.reserve_value()?;
        self.roots
            .insert(token, lookup(&self.roots, value)?.clone());
        Ok(token)
    }

    pub fn release(&mut self, value: ValueToken) -> Result<(), Error> {
        if !matches!(self.state, State::Ready | State::Faulted) {
            return Err(input("runtime cannot release in its current state"));
        }
        self.roots
            .remove(&value)
            .map(|_| ())
            .ok_or_else(invalid_value)
    }

    pub fn issue_resource(
        &mut self,
        ty: TypeId,
        cookie: u64,
    ) -> Result<(ResourceToken, ValueToken), Error> {
        let token = self.reserve_value()?;
        let (resource, entry) = issue(
            &self.program,
            &mut self.host.resources,
            self.limits.resources,
            ty,
            cookie,
        )?;
        self.roots.insert(token, entry);
        Ok((resource, token))
    }

    pub fn revoke(&mut self, resource: ResourceToken) -> Result<(), Error> {
        self.ready()?;
        self.host
            .resources
            .remove(&resource)
            .map(|_| ())
            .ok_or_else(invalid_resource)
    }

    pub fn resource_cookie(&self, value: ValueToken) -> Result<u64, Error> {
        self.ready()?;
        cookie(&self.host.resources, lookup(&self.roots, value)?)
    }

    pub fn invoke_main(&mut self, output: Option<&mut dyn Write>) -> Result<(), Error> {
        self.ready()?;
        let id = self
            .program
            .0
            .entry
            .ok_or_else(|| input("image has no main entry point"))?;
        self.invoke(id, &[], output).map(|_| ())
    }

    pub fn invoke_export(
        &mut self,
        identity: &Identity,
        arguments: &[ValueToken],
        output: Option<&mut dyn Write>,
    ) -> Result<ValueToken, Error> {
        self.ready()?;
        let id = self
            .program
            .0
            .functions
            .iter()
            .enumerate()
            .position(|(id, f)| {
                Some(id) != self.program.0.entry
                    && f.signature.public
                    && &f.signature.identity == identity
            })
            .ok_or_else(|| input("unknown guest export"))?;
        self.invoke_retained(id, arguments, output)
    }

    pub fn invoke_function(
        &mut self,
        function: FunctionId,
        arguments: &[ValueToken],
        output: Option<&mut dyn Write>,
    ) -> Result<ValueToken, Error> {
        self.ready()?;
        let (kind, id, _) = self.program.resolve_function(function)?;
        if kind != FunctionKind::Export {
            return Err(input("function is not a guest export"));
        }
        self.invoke_retained(id, arguments, output)
    }

    fn invoke_retained(
        &mut self,
        id: usize,
        arguments: &[ValueToken],
        output: Option<&mut dyn Write>,
    ) -> Result<ValueToken, Error> {
        let token = self.reserve_value()?;
        // Allocate the table entry before guest code has observable effects.
        self.roots.insert(token, (Type::Unit, Atom::Unit.into()));
        match self.invoke(id, arguments, output) {
            Ok(value) => {
                let ty = self.program.0.functions[id].signature.result;
                *self.roots.get_mut(&token).expect("reserved result slot") = (ty, value);
                Ok(token)
            }
            Err(error) => {
                self.roots.remove(&token);
                Err(error)
            }
        }
    }

    fn invoke(
        &mut self,
        id: usize,
        arguments: &[ValueToken],
        output: Option<&mut dyn Write>,
    ) -> Result<Value, Error> {
        let params = &self.program.0.functions[id].signature.params;
        if params.len() != arguments.len() || arguments.len() > MAX_ARGUMENTS {
            return Err(input(
                "wrong argument count or host argument limit exceeded",
            ));
        }
        if arguments.len() > self.limits.vm.operands {
            return Err(limit("operand stack limit exceeded"));
        }
        let mut stack = Vec::new();
        stack
            .try_reserve_exact(arguments.len())
            .map_err(|_| limit("host argument allocation failed"))?;
        for (&arg, &expected) in arguments.iter().zip(params) {
            let (ty, value) = lookup(&self.roots, arg)?;
            if *ty != expected {
                return Err(input("guest export argument type mismatch"));
            }
            stack.push(value.clone());
        }
        self.state = State::Running;
        self.host.callbacks_left = self.limits.callbacks;
        let mut absent = NoOutput;
        let mut execution = Execution::new(
            &self.program.0,
            self.limits.vm,
            output.unwrap_or(&mut absent),
            &mut self.heap,
            &self.roots,
        );
        execution.allocation_attempts = self.allocation_attempts;
        execution.stack = stack;
        let result = catch_unwind(AssertUnwindSafe(|| execution.run(id, &mut self.host)));
        self.allocation_attempts = execution.allocation_attempts;
        self.last_gc_work = self.limits.vm.gc_work - execution.limits.gc_work;
        let result = result.unwrap_or_else(|panic| {
            // Dropping a custom Rust panic payload is itself allowed to panic.
            // Contain it before returning from the host boundary.
            if let Err(payload) = catch_unwind(AssertUnwindSafe(|| drop(panic))) {
                std::mem::forget(payload);
            }
            let span = execution
                .frames
                .last()
                .map_or(Span::default(), |frame| frame.span);
            Err(execution.error(span, Failure::Panic))
        });
        if matches!(&result, Err(error) if error.category == Category::Internal) {
            self.clear(State::Faulted);
        } else {
            self.state = State::Ready;
        }
        result
    }
}

struct NoOutput;

impl Write for NoOutput {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("no output capability was provided"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn reserve_value(roots: &Roots, capacity: usize) -> Result<ValueToken, Error> {
    if roots.len() >= capacity {
        return Err(limit("value handle limit exceeded"));
    }
    next_id().map(ValueToken)
}

fn invalid_value() -> Error {
    input("invalid, expired or foreign value token")
}

fn invalid_resource() -> Error {
    input("invalid, revoked or foreign resource token")
}

fn lookup(roots: &Roots, token: ValueToken) -> Result<&(Type, Value), Error> {
    roots.get(&token).ok_or_else(invalid_value)
}

fn optional(
    program: &Program,
    roots: &Roots,
    ty: TypeId,
    inner: Option<ValueToken>,
) -> Result<(Type, Value), Error> {
    let (ty, kind) = program.resolve_type(ty)?;
    let TypeKind::Optional(expected) = kind else {
        return Err(input("expected an optional type"));
    };
    let atom = match inner {
        Some(handle) => {
            let (actual, inner) = lookup(roots, handle)?;
            if program.type_id(*actual) != expected {
                return Err(input("optional payload type mismatch"));
            }
            inner.atom.clone()
        }
        None => Atom::Null,
    };
    Ok((
        ty,
        Value {
            atom,
            optional: true,
        },
    ))
}

fn payload(
    program: &Program,
    roots: &Roots,
    value: ValueToken,
) -> Result<Option<(Type, Value)>, Error> {
    let (ty, value) = lookup(roots, value)?;
    let Some(Shape::Optional(inner)) = program.0.layouts.shape(*ty) else {
        return Err(input("expected an optional value"));
    };
    Ok((!matches!(value.atom, Atom::Null)).then(|| (inner, value.atom.clone().into())))
}

fn read_scalar<'a>(heap: &'a Heap, entry: &'a (Type, Value)) -> Result<Scalar<'a>, Error> {
    let (ty, value) = entry;
    if value.optional {
        return Err(input("expected a scalar value"));
    }
    Ok(match (&value.atom, ty) {
        (Atom::Unit, Type::Unit) => Scalar::Unit,
        (Atom::Bool(value), Type::Bool) => Scalar::Bool(*value),
        (Atom::Numeric(Number::Integer(Type::Int8, value)), _) => Scalar::Int8(*value as i8),
        (Atom::Numeric(Number::Integer(Type::Int16, value)), _) => Scalar::Int16(*value as i16),
        (Atom::Numeric(Number::Integer(Type::Int32, value)), _) => Scalar::Int32(*value as i32),
        (Atom::Numeric(Number::Integer(Type::Int, value)), _) => Scalar::Int64(*value as i64),
        (Atom::Numeric(Number::Integer(Type::UInt8, value)), _) => Scalar::UInt8(*value as u8),
        (Atom::Numeric(Number::Integer(Type::UInt16, value)), _) => Scalar::UInt16(*value as u16),
        (Atom::Numeric(Number::Integer(Type::UInt32, value)), _) => Scalar::UInt32(*value as u32),
        (Atom::Numeric(Number::Integer(Type::UInt64, value)), _) => Scalar::UInt64(*value as u64),
        (Atom::Numeric(Number::Single(value)), _) => Scalar::Float32(*value),
        (Atom::Numeric(Number::Double(value)), _) => Scalar::Float64(*value),
        (atom, Type::String) => {
            let text = Execution::text(heap, atom).map_err(|_| {
                Error::new(Category::Internal, Span::default(), "invalid string handle")
            })?;
            if text.len() > MAX_COPY_BYTES {
                return Err(limit("host string copy limit exceeded"));
            }
            Scalar::String(text)
        }
        _ => return Err(input("expected a scalar value")),
    })
}

fn issue(
    program: &Program,
    resources: &mut Resources,
    capacity: usize,
    ty: TypeId,
    cookie: u64,
) -> Result<(ResourceToken, (Type, Value)), Error> {
    let (ty, kind) = program.resolve_type(ty)?;
    if kind != TypeKind::Foreign || cookie == 0 {
        return Err(input("resource requires a foreign type and nonzero cookie"));
    }
    if resources.len() >= capacity {
        return Err(limit("resource table limit exceeded"));
    }
    let id = ResourceToken(next_id()?);
    resources.insert(id, (ty, cookie));
    Ok((id, (ty, Atom::Foreign(id).into())))
}

fn cookie(resources: &Resources, entry: &(Type, Value)) -> Result<u64, Error> {
    let (ty, value) = entry;
    match value.atom {
        Atom::Foreign(id) if !value.optional => {
            let &(registered, cookie) = resources.get(&id).ok_or_else(invalid_resource)?;
            if registered == *ty {
                return Ok(cookie);
            }
            Err(invalid_resource())
        }
        _ => Err(input("expected a foreign value")),
    }
}

fn validate_resource(
    resources: &Resources,
    ty: Type,
    value: &Value,
    program: &Program,
) -> Result<(), Failure> {
    if let Atom::Foreign(id) = value.atom {
        let inner = match program.0.layouts.shape(ty) {
            Some(Shape::Optional(inner)) => inner,
            _ => ty,
        };
        if !resources
            .get(&id)
            .is_some_and(|&(registered, _)| registered == inner)
        {
            return Err(Failure::Native(
                "revoked or invalid foreign resource".into(),
            ));
        }
    }
    Ok(())
}

/// Values in this context are borrowed tokens that expire when the callback
/// ends. Resource tokens from issuance remain valid independently.
pub struct CallbackContext<'a, 'vm> {
    execution: &'a mut Execution<'vm>,
    program: &'a Program,
    resources: &'a mut Resources,
    resource_limit: usize,
}

impl CallbackContext<'_, '_> {
    pub fn program(&self) -> &Program {
        self.program
    }

    pub fn value_type(&self, value: ValueToken) -> Result<TypeId, Error> {
        Ok(self
            .program
            .type_id(lookup(&self.execution.native_roots, value)?.0))
    }

    pub fn read_scalar(&self, value: ValueToken) -> Result<Scalar<'_>, Error> {
        read_scalar(
            self.execution.heap,
            lookup(&self.execution.native_roots, value)?,
        )
    }

    pub fn resource_cookie(&self, value: ValueToken) -> Result<u64, Error> {
        cookie(self.resources, lookup(&self.execution.native_roots, value)?)
    }

    pub fn create_scalar(&mut self, scalar: Scalar<'_>) -> Result<ValueToken, Error> {
        let token = reserve_value(&self.execution.native_roots, MAX_CALLBACK_VALUES)?;
        let entry = self.execution.scalar(scalar)?;
        self.execution.native_roots.insert(token, entry);
        Ok(token)
    }

    pub fn create_optional(
        &mut self,
        ty: TypeId,
        inner: Option<ValueToken>,
    ) -> Result<ValueToken, Error> {
        let (ty_repr, _) = self.program.resolve_type(ty)?;
        if !self.program.0.layouts.native_type(ty_repr) {
            return Err(input("callback optional payload is not a native type"));
        }
        let token = reserve_value(&self.execution.native_roots, MAX_CALLBACK_VALUES)?;
        let entry = optional(self.program, &self.execution.native_roots, ty, inner)?;
        self.execution.native_roots.insert(token, entry);
        Ok(token)
    }

    pub fn optional_payload(&mut self, value: ValueToken) -> Result<Option<ValueToken>, Error> {
        let entry = payload(self.program, &self.execution.native_roots, value)?;
        entry
            .map(|entry| {
                let token = reserve_value(&self.execution.native_roots, MAX_CALLBACK_VALUES)?;
                self.execution.native_roots.insert(token, entry);
                Ok(token)
            })
            .transpose()
    }

    pub fn issue_resource(
        &mut self,
        ty: TypeId,
        cookie: u64,
    ) -> Result<(ResourceToken, ValueToken), Error> {
        if self.execution.collection_failure.is_some() {
            return Err(limit("runtime collection failed"));
        }
        let token = reserve_value(&self.execution.native_roots, MAX_CALLBACK_VALUES)?;
        let (resource, entry) = issue(
            self.program,
            self.resources,
            self.resource_limit,
            ty,
            cookie,
        )?;
        self.execution.native_roots.insert(token, entry);
        Ok((resource, token))
    }
}

impl Execution<'_> {
    fn scalar(&mut self, scalar: Scalar<'_>) -> Result<(Type, Value), Error> {
        let numeric = |ty, value| (ty, Atom::Numeric(Number::Integer(ty, value)).into());
        Ok(match scalar {
            Scalar::Unit => (Type::Unit, Atom::Unit.into()),
            Scalar::Bool(v) => (Type::Bool, Atom::Bool(v).into()),
            Scalar::Int8(v) => numeric(Type::Int8, v.into()),
            Scalar::Int16(v) => numeric(Type::Int16, v.into()),
            Scalar::Int32(v) => numeric(Type::Int32, v.into()),
            Scalar::Int64(v) => numeric(Type::Int, v.into()),
            Scalar::UInt8(v) => numeric(Type::UInt8, v.into()),
            Scalar::UInt16(v) => numeric(Type::UInt16, v.into()),
            Scalar::UInt32(v) => numeric(Type::UInt32, v.into()),
            Scalar::UInt64(v) => numeric(Type::UInt64, v.into()),
            Scalar::Float32(v) if v.is_finite() => {
                (Type::Float32, Atom::Numeric(Number::Single(v)).into())
            }
            Scalar::Float64(v) if v.is_finite() => {
                (Type::Float, Atom::Numeric(Number::Double(v)).into())
            }
            Scalar::Float32(_) | Scalar::Float64(_) => {
                return Err(input("nonfinite floating-point value"));
            }
            Scalar::String(text) => {
                if self.collection_failure.is_some() {
                    return Err(limit("runtime collection failed"));
                }
                if text.len() > MAX_COPY_BYTES {
                    return Err(limit("host string copy limit exceeded"));
                }
                let bytes = text.len() + size_of::<String>();
                let value = (|| {
                    self.prepare_heap(bytes, bytes, true)?;
                    let mut copy = String::new();
                    copy.try_reserve_exact(text.len())
                        .map_err(|_| ALLOCATION_LIMIT)?;
                    copy.push_str(text);
                    self.heap.insert(Object::Text(copy), bytes)
                })()
                .map_err(|failure| self.error(Span::default(), failure))?;
                (Type::String, Atom::Reference(value).into())
            }
        })
    }

    pub(super) fn native_call(&mut self, id: usize, host: &mut Host) -> Result<(), Failure> {
        let declaration = self.module.natives.get(id).ok_or(Failure::Internal)?;
        let start = self.operand_start(declaration.params.len())?;
        host.callbacks_left = host
            .callbacks_left
            .checked_sub(1)
            .ok_or(Failure::Trap("callback budget exhausted"))?;
        let program = host.program.as_ref().ok_or(Failure::Internal)?;
        let mut arguments = Vec::with_capacity(declaration.params.len());
        for (&ty, value) in declaration.params.iter().zip(&self.stack[start..]) {
            validate_resource(&host.resources, ty, value, program)?;
            let token = next_id()
                .map(ValueToken)
                .map_err(|_| Failure::Trap("embedding token space exhausted"))?;
            self.native_roots.insert(token, (ty, value.clone()));
            arguments.push(token);
        }
        let callback = host.callbacks.get_mut(id).ok_or(Failure::Internal)?;
        let mut context = CallbackContext {
            execution: self,
            program,
            resources: &mut host.resources,
            resource_limit: host.resource_limit,
        };
        let result = callback(&mut context, &arguments);
        if let Some(failure) = self.collection_failure.take() {
            return Err(failure);
        }
        let result = result.map_err(|mut message| {
            message.truncate(message.floor_char_boundary(MAX_DIAGNOSTIC_BYTES));
            Failure::Native(message)
        })?;
        let (ty, value) = self
            .native_roots
            .get(&result)
            .ok_or_else(|| Failure::Native("invalid callback result token".into()))?;
        if *ty != declaration.result {
            return Err(Failure::Native("callback result type mismatch".into()));
        }
        validate_resource(&host.resources, *ty, value, program)?;
        let value = value.clone();
        self.stack.truncate(start);
        self.push(value)?;
        self.native_roots.clear();
        Ok(())
    }
}
