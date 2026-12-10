use super::{Input, Out, Result, Status, with_context, with_runtime};
use crate::boundary::{Buffer, Failure, guard, pair};
use blackwall::embed::{
    CallbackContext, MAX_COPY_BYTES, ResourceToken, Scalar, Session, TypeId, TypeKind, ValueToken,
};

fn with_values<T>(
    scope: u64,
    runtime: impl FnOnce(&mut Session) -> Result<T>,
    context: impl FnOnce(&mut CallbackContext<'_, '_>) -> Result<T>,
) -> Result<T> {
    if scope & super::CONTEXT_TAG != 0 {
        with_context(scope, context)
    } else {
        with_runtime(scope, |entry| runtime(&mut entry.session))
    }
}

pub(crate) fn type_parts(kind: TypeKind) -> (u32, u64) {
    use TypeKind::*;
    let tag = match kind {
        Unit => 1,
        Bool => 2,
        Int8 => 3,
        Int16 => 4,
        Int32 => 5,
        Int64 => 6,
        UInt8 => 7,
        UInt16 => 8,
        UInt32 => 9,
        UInt64 => 10,
        Float32 => 11,
        Float64 => 12,
        String => 13,
        Optional(inner) => return (14, inner.raw()),
        Array(inner) => return (15, inner.raw()),
        Record => 16,
        Enum => 17,
        Foreign => 18,
    };
    (tag, 0)
}

fn scalar(kind: u32, bits: u64) -> Result<Scalar<'static>> {
    let signed = bits as i64;
    let wrong = || Failure::input("invalid scalar kind or bits");
    Ok(match kind {
        1 if bits == 0 => Scalar::Unit,
        2 if bits <= 1 => Scalar::Bool(bits != 0),
        3 => Scalar::Int8(i8::try_from(signed).map_err(|_| wrong())?),
        4 => Scalar::Int16(i16::try_from(signed).map_err(|_| wrong())?),
        5 => Scalar::Int32(i32::try_from(signed).map_err(|_| wrong())?),
        6 => Scalar::Int64(signed),
        7 => Scalar::UInt8(u8::try_from(bits).map_err(|_| wrong())?),
        8 => Scalar::UInt16(u16::try_from(bits).map_err(|_| wrong())?),
        9 => Scalar::UInt32(u32::try_from(bits).map_err(|_| wrong())?),
        10 => Scalar::UInt64(bits),
        11 => Scalar::Float32(f32::from_bits(u32::try_from(bits).map_err(|_| wrong())?)),
        12 => Scalar::Float64(f64::from_bits(bits)),
        _ => return Err(wrong()),
    })
}

fn encode(value: Scalar<'_>) -> Result<(u32, u64)> {
    Ok(match value {
        Scalar::Unit => (1, 0),
        Scalar::Bool(v) => (2, u64::from(v)),
        Scalar::Int8(v) => (3, i64::from(v) as u64),
        Scalar::Int16(v) => (4, i64::from(v) as u64),
        Scalar::Int32(v) => (5, i64::from(v) as u64),
        Scalar::Int64(v) => (6, v as u64),
        Scalar::UInt8(v) => (7, v.into()),
        Scalar::UInt16(v) => (8, v.into()),
        Scalar::UInt32(v) => (9, v.into()),
        Scalar::UInt64(v) => (10, v),
        Scalar::Float32(v) => (11, v.to_bits().into()),
        Scalar::Float64(v) => (12, v.to_bits()),
        Scalar::String(_) => return Err(Failure::input("use the string copy operation")),
    })
}

abi!(bw_value_scalar(scope: u64, kind: u32, bits: u64, value: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let value = unsafe { Out::new(value)? };
    let scalar = scalar(kind, bits)?;
    let token = with_values(scope,
        |runtime| Ok(runtime.create_scalar(scalar)?),
        |context| Ok(context.create_scalar(scalar)?))?;
    value.set(token.raw());
    Ok(())
});

abi!(bw_value_read_scalar(scope: u64, value: u64, kind: *mut u32, bits: *mut u64) {
    // SAFETY: pointer storage and lifetimes are guaranteed by the C contract.
    let (kind, bits) = unsafe { pair(Out::new(kind), Out::new(bits))? };
    let value = ValueToken::from_raw(value);
    let (tag, representation) = with_values(scope,
        |runtime| encode(runtime.read_scalar(value)?),
        |context| encode(context.read_scalar(value)?))?;
    kind.set(tag);
    bits.set(representation);
    Ok(())
});

abi!(bw_value_string(scope: u64, bytes: *const u8, length: usize, value: *mut u64) {
    // SAFETY: pointer storage and lifetimes are guaranteed by the C contract.
    let (value, bytes) = unsafe { (Out::new(value)?, Input::new(bytes, length, MAX_COPY_BYTES)?) };
    value.region.disjoint(bytes.region)?;
    let scalar = Scalar::String(bytes.text()?);
    let token = with_values(scope,
        |runtime| Ok(runtime.create_scalar(scalar)?),
        |context| Ok(context.create_scalar(scalar)?))?;
    value.set(token.raw());
    Ok(())
});

abi!(bw_value_copy_string(scope: u64, value: u64, buffer: *mut u8, capacity: usize, required: *mut usize) {
    // SAFETY: pointer storage and lifetimes are guaranteed by the C contract.
    let buffer = unsafe { Buffer::new(buffer, capacity, required)? };
    let value = ValueToken::from_raw(value);
    let copy = |scalar: Scalar<'_>| match scalar {
        Scalar::String(text) => buffer.copy(text.as_bytes()),
        _ => Err(Failure::input("value is not a string")),
    };
    with_values(scope,
        |runtime| copy(runtime.read_scalar(value)?),
        |context| copy(context.read_scalar(value)?))
});

abi!(bw_value_optional(scope: u64, ty: u64, payload: u64, value: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let value = unsafe { Out::new(value)? };
    let ty = TypeId::from_raw(ty);
    let payload = (payload != 0).then(|| ValueToken::from_raw(payload));
    let token = with_values(scope,
        |runtime| Ok(runtime.create_optional(ty, payload)?),
        |context| Ok(context.create_optional(ty, payload)?))?;
    value.set(token.raw());
    Ok(())
});

abi!(bw_value_payload(scope: u64, optional: u64, payload: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let payload = unsafe { Out::new(payload)? };
    let optional = ValueToken::from_raw(optional);
    let token = with_values(scope,
        |runtime| Ok(runtime.optional_payload(optional)?),
        |context| Ok(context.optional_payload(optional)?))?;
    payload.set(token.map_or(0, ValueToken::raw));
    Ok(())
});

abi!(bw_value_type(scope: u64, value: u64, ty: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let ty = unsafe { Out::new(ty)? };
    let value = ValueToken::from_raw(value);
    let token = with_values(scope,
        |runtime| Ok(runtime.value_type(value)?),
        |context| Ok(context.value_type(value)?))?;
    ty.set(token.raw());
    Ok(())
});

abi!(bw_value_retain(runtime: u64, value: u64, retained: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let retained = unsafe { Out::new(retained)? };
    with_runtime(runtime, |runtime| {
        retained.set(runtime.session.retain(ValueToken::from_raw(value))?.raw());
        Ok(())
    })
});

abi!(bw_value_release(runtime: u64, value: u64) {
    with_runtime(runtime, |runtime| Ok(runtime.session.release(ValueToken::from_raw(value))?))
});

abi!(bw_resource_issue(scope: u64, ty: u64, cookie: u64, resource: *mut u64, value: *mut u64) {
    // SAFETY: pointer storage and lifetimes are guaranteed by the C contract.
    let (resource, value) = unsafe { pair(Out::new(resource), Out::new(value))? };
    let ty = TypeId::from_raw(ty);
    let (id, token) = with_values(scope,
        |runtime| Ok(runtime.issue_resource(ty, cookie)?),
        |context| Ok(context.issue_resource(ty, cookie)?))?;
    resource.set(id.raw());
    value.set(token.raw());
    Ok(())
});

abi!(bw_resource_revoke(runtime: u64, resource: u64) {
    with_runtime(runtime, |runtime| Ok(runtime.session.revoke(ResourceToken::from_raw(resource))?))
});

abi!(bw_resource_cookie(scope: u64, value: u64, cookie: *mut u64) {
    // SAFETY: pointer storage and lifetime are guaranteed by the C contract.
    let cookie = unsafe { Out::new(cookie)? };
    let value = ValueToken::from_raw(value);
    let id = with_values(scope,
        |runtime| Ok(runtime.resource_cookie(value)?),
        |context| Ok(context.resource_cookie(value)?))?;
    cookie.set(id);
    Ok(())
});
