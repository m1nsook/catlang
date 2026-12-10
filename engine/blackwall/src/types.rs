use std::collections::{HashMap, HashSet};

use crate::{SourceId, Span, syntax::Type};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Identity {
    pub package: String,
    pub module: String,
    pub name: String,
}

pub(crate) const MAX_TYPE_DEPTH: usize = 128;
pub(crate) const MAX_TYPES: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Shape {
    Array(Type),
    Optional(Type),
}

#[derive(Debug)]
pub(crate) struct Field {
    pub name: String,
    pub span: Span,
    pub source: Option<SourceId>,
    pub ty: Type,
    pub mutable: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Layouts {
    pub shapes: Vec<Shape>,
    pub records: Vec<Vec<Field>>,
    pub enums: Vec<Vec<String>>,
    pub nominal_identities: HashMap<Type, Identity>,
    pub foreign_count: usize,
    pub constructors: Vec<(usize, Vec<usize>)>,
}

impl Layouts {
    pub fn shape(&self, ty: Type) -> Option<Shape> {
        match ty {
            Type::Structural(id) => self.shapes.get(id).copied(),
            _ => None,
        }
    }

    pub fn valid_type(&self, ty: Type) -> bool {
        match ty {
            Type::Structural(id) => id < self.shapes.len(),
            Type::Record(id) => id < self.records.len(),
            Type::Enum(id) => id < self.enums.len(),
            Type::Foreign(id) => id < self.foreign_count,
            _ => true,
        }
    }

    pub fn native_type(&self, ty: Type) -> bool {
        let ty = match self.shape(ty) {
            Some(Shape::Optional(inner)) => inner,
            _ => ty,
        };
        self.valid_type(ty) && (ty.printable() || matches!(ty, Type::Unit | Type::Foreign(_)))
    }

    pub fn valid(&self) -> bool {
        if self.shapes.len() > MAX_TYPES {
            return false;
        }
        let mut depths = Vec::with_capacity(self.shapes.len());
        let mut seen = HashSet::new();
        for &shape in &self.shapes {
            let inner = match shape {
                Shape::Array(ty) => ty,
                Shape::Optional(ty) if !matches!(self.shape(ty), Some(Shape::Optional(_))) => ty,
                _ => return false,
            };
            let depth = match inner {
                Type::Structural(id) => match depths.get(id) {
                    Some(depth) => depth + 1,
                    None => return false,
                },
                ty if self.valid_type(ty) => 1,
                _ => return false,
            };
            if depth > MAX_TYPE_DEPTH || !seen.insert(shape) {
                return false;
            }
            depths.push(depth);
        }
        self.records.iter().all(|fields| {
            !fields.is_empty() && fields.iter().all(|field| self.valid_type(field.ty))
        }) && self.enums.iter().all(|variants| !variants.is_empty())
            && self.constructors.iter().all(|(record, order)| {
                self.records.get(*record).is_some_and(|fields| {
                    fields.len() == order.len()
                        && order.iter().all(|&field| field < fields.len())
                        && order.iter().copied().collect::<HashSet<_>>().len() == fields.len()
                })
            })
    }
}

#[derive(Default)]
pub(crate) struct Types {
    pub layouts: Layouts,
    ids: HashMap<Shape, usize>,
    depths: Vec<usize>,
}

impl Types {
    pub fn intern(&mut self, shape: Shape) -> Option<Type> {
        if let Some(&id) = self.ids.get(&shape) {
            return Some(Type::Structural(id));
        }
        let inner = match shape {
            Shape::Array(ty) => ty,
            Shape::Optional(ty) if !matches!(self.layouts.shape(ty), Some(Shape::Optional(_))) => {
                ty
            }
            _ => return None,
        };
        let depth = match inner {
            Type::Structural(id) => self.depths.get(id)? + 1,
            _ => 1,
        };
        let id = self.layouts.shapes.len();
        if depth > MAX_TYPE_DEPTH || id >= MAX_TYPES {
            return None;
        }
        self.layouts.shapes.push(shape);
        self.depths.push(depth);
        self.ids.insert(shape, id);
        Some(Type::Structural(id))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Aggregate {
    Null(Type),
    Wrap(Type),
    Unwrap(Type),
    IsNull(Type),
    Array(Type, usize),
    Index(Type),
    IndexStore(Type),
    Len(Type),
    Push(Type),
    Pop(Type, Type),
    Record(usize),
    Field(usize, usize),
    FieldStore(usize, usize),
    Variant(usize, usize),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interning_respects_exact_count_and_depth_limits() {
        let mut types = Types::default();
        let mut ty = Type::Int;
        for _ in 0..MAX_TYPE_DEPTH {
            ty = types.intern(Shape::Array(ty)).unwrap();
        }
        assert!(types.intern(Shape::Array(ty)).is_none());
        for id in MAX_TYPE_DEPTH..MAX_TYPES {
            types.intern(Shape::Array(Type::Enum(id))).unwrap();
        }
        assert!(types.intern(Shape::Array(Type::Enum(MAX_TYPES))).is_none());
        assert!(types.intern(Shape::Array(Type::Int)).is_some());
    }
}
