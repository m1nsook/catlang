use std::fmt;

use crate::syntax::{Op, Type};

impl Type {
    pub fn named(name: &str) -> Option<Self> {
        use Type::*;
        Some(match name {
            "Int" | "Int64" => Int,
            "Int8" => Int8,
            "Int16" => Int16,
            "Int32" => Int32,
            "UInt8" => UInt8,
            "UInt16" => UInt16,
            "UInt32" => UInt32,
            "UInt64" => UInt64,
            "Float" | "Float64" => Float,
            "Float32" => Float32,
            "Bool" => Bool,
            "String" => String,
            "Unit" => Unit,
            _ => return None,
        })
    }

    // Integer bounds are half-open so float conversion can compare against
    // exact powers of two, including the exclusive 64-bit upper limits.
    fn bounds(self) -> Option<(i128, i128)> {
        use Type::*;
        let (bits, signed) = match self {
            Int8 => (8, true),
            Int16 => (16, true),
            Int32 => (32, true),
            Int => (64, true),
            UInt8 => (8, false),
            UInt16 => (16, false),
            UInt32 => (32, false),
            UInt64 => (64, false),
            _ => return None,
        };
        let upper = 1i128 << (bits - u32::from(signed));
        Some((if signed { -upper } else { 0 }, upper))
    }

    pub fn numeric(self) -> bool {
        self.bounds().is_some() || matches!(self, Self::Float | Self::Float32)
    }

    pub fn overflow_message(self) -> &'static str {
        if self == Self::Int {
            "Int overflow"
        } else {
            "numeric overflow"
        }
    }

    pub fn printable(self) -> bool {
        self.numeric() || matches!(self, Self::Bool | Self::String)
    }

    pub fn signed_numeric(self) -> bool {
        self.bounds().is_some_and(|(lower, _)| lower < 0)
            || matches!(self, Self::Float | Self::Float32)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Number {
    Integer(Type, i128),
    Single(f32),
    Double(f64),
}

#[derive(Clone, Copy)]
pub(crate) enum Outcome {
    Value(Number),
    Comparison(bool),
}

impl Number {
    pub fn ty(self) -> Type {
        match self {
            Self::Integer(ty, _) => ty,
            Self::Single(_) => Type::Float32,
            Self::Double(_) => Type::Float,
        }
    }

    fn bounded(value: i128, ty: Type) -> Option<Self> {
        let (lower, upper) = ty.bounds()?;
        (lower..upper)
            .contains(&value)
            .then_some(Self::Integer(ty, value))
    }

    pub fn integer(text: &str, negative: bool, ty: Type) -> Option<Self> {
        if negative && !ty.signed_numeric() {
            return None;
        }
        let value = text.parse::<i128>().ok()?;
        Self::bounded(if negative { -value } else { value }, ty)
    }

    pub fn decimal(text: &str, ty: Type) -> Option<Self> {
        match ty {
            Type::Float32 => {
                let value = text.parse::<f32>().ok()?;
                value.is_finite().then_some(Self::Single(value))
            }
            Type::Float => {
                let value = text.parse::<f64>().ok()?;
                value.is_finite().then_some(Self::Double(value))
            }
            _ => None,
        }
    }

    pub fn valid(self) -> bool {
        match self {
            Self::Integer(ty, value) => Self::bounded(value, ty).is_some(),
            Self::Single(value) => value.is_finite(),
            Self::Double(value) => value.is_finite(),
        }
    }

    pub fn convert(self, ty: Type) -> Option<Self> {
        if let Some((lower, upper)) = ty.bounds() {
            if let Self::Integer(_, value) = self {
                return Self::bounded(value, ty);
            }
            let value = match self {
                Self::Single(x) => f64::from(x),
                Self::Double(x) => x,
                Self::Integer(..) => unreachable!(),
            }
            .trunc();
            if !(value >= lower as f64 && value < upper as f64) {
                return None;
            }
            return Self::bounded(value as i128, ty);
        }
        let result = match (ty, self) {
            (Type::Float32, Self::Integer(_, x)) => Self::Single(x as f32),
            (Type::Float32, Self::Double(x)) => Self::Single(x as f32),
            (Type::Float, Self::Integer(_, x)) => Self::Double(x as f64),
            (Type::Float, Self::Single(x)) => Self::Double(f64::from(x)),
            (_, x) if ty == x.ty() => x,
            _ => return None,
        };
        result.valid().then_some(result)
    }

    pub fn negate(self) -> Option<Self> {
        match self {
            Self::Integer(ty, value) if ty.signed_numeric() => Self::bounded(-value, ty),
            Self::Single(value) => Some(Self::Single(-value)),
            Self::Double(value) => Some(Self::Double(-value)),
            _ => None,
        }
    }

    pub fn binary(self, op: Op, right: Self) -> Result<Outcome, &'static str> {
        use Op::*;
        let overflow = self.ty().overflow_message();
        fn compare<T: PartialOrd>(op: Op, left: T, right: T) -> Option<Outcome> {
            Some(Outcome::Comparison(match op {
                Eq => left == right,
                Ne => left != right,
                Lt => left < right,
                Le => left <= right,
                Gt => left > right,
                Ge => left >= right,
                _ => return None,
            }))
        }
        macro_rules! float {
            ($left:ident, $right:ident, $variant:ident) => {{
                if let Some(result) = compare(op, $left, $right) {
                    return Ok(result);
                }
                let result = match op {
                    Add => $left + $right,
                    Sub => $left - $right,
                    Mul => $left * $right,
                    Div if $right == 0.0 => return Err("division by zero"),
                    Div => $left / $right,
                    _ => return Err("invalid numeric operation"),
                };
                result.is_finite().then_some(Self::$variant(result))
            }};
        }
        let result = match (self, right) {
            (Self::Integer(ty, left), Self::Integer(_, right)) => {
                if let Some(result) = compare(op, left, right) {
                    return Ok(result);
                }
                let result = match op {
                    Add => left.checked_add(right),
                    Sub => left.checked_sub(right),
                    Mul => left.checked_mul(right),
                    Div if right == 0 => return Err("division by zero"),
                    Div => left.checked_div(right),
                    _ => return Err("invalid numeric operation"),
                };
                result.and_then(|value| Self::bounded(value, ty))
            }
            (Self::Single(left), Self::Single(right)) => float!(left, right, Single),
            (Self::Double(left), Self::Double(right)) => float!(left, right, Double),
            _ => return Err("incompatible numeric operands"),
        };
        result.map(Outcome::Value).ok_or(overflow)
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Debug uses shortest round-trip formatting and selects exponent
        // notation for extreme magnitudes. Remove a redundant integral suffix.
        let text = match self {
            Self::Integer(_, value) => return write!(f, "{value}"),
            Self::Single(value) => format!("{value:?}"),
            Self::Double(value) => format!("{value:?}"),
        };
        f.write_str(text.strip_suffix(".0").unwrap_or(&text))
    }
}
