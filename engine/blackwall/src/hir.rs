use std::collections::HashMap;

use crate::{
    Category, Error, SourceId, Span,
    modules::Unit,
    numeric::Number,
    syntax::{self, Expression, Name, Op, Reference, Statement, Type, TypeSyntax},
    types::{Aggregate, Field, Identity, Layouts, Shape, Types},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Operator(pub Op, pub Type);

impl Operator {
    pub fn signature(self) -> Option<(usize, Type)> {
        use Op::*;
        use Type::*;
        Some(match self {
            Self(Neg, ty) if ty.signed_numeric() => (1, ty),
            Self(Not, Bool) => (1, Bool),
            Self(Add | Sub | Mul | Div, ty) if ty.numeric() => (2, ty),
            Self(Eq | Ne | Lt | Le | Gt | Ge, ty) if ty.numeric() => (2, Bool),
            Self(Add, String) => (2, String),
            Self(Eq | Ne, Bool | String | Enum(_)) | Self(And | Or, Bool) => (2, Bool),
            _ => return None,
        })
    }
}

pub(crate) struct Hir {
    pub functions: Vec<Function>,
    pub entry: Option<usize>,
    pub layouts: Layouts,
}

#[derive(Debug)]
pub(crate) struct Signature {
    pub name: String,
    pub identity: Identity,
    pub public: bool,
    pub source: Option<SourceId>,
    pub span: Span,
    pub params: Vec<Type>,
    pub result: Type,
}

pub(crate) struct Function {
    pub signature: Signature,
    pub locals: Vec<Type>,
    pub body: Option<Block>,
    pub end: Span,
}

pub(crate) struct Block {
    pub statements: Vec<(Stmt, Span)>,
    pub returns: bool,
    pub clear: Vec<(usize, Span)>,
}

pub(crate) enum Stmt {
    Store(usize, Expr),
    Return(Option<Expr>),
    Drop(Expr),
    If(Expr, Block, Block),
    While(Expr, Block),
    Block(Block),
}

#[derive(Clone, Debug)]
pub(crate) enum Constant {
    Numeric(Number),
    Bool(bool),
    String(std::sync::Arc<str>),
    Unit,
}

impl Constant {
    pub fn ty(&self) -> Type {
        match self {
            Self::Numeric(value) => value.ty(),
            Self::Bool(_) => Type::Bool,
            Self::String(_) => Type::String,
            Self::Unit => Type::Unit,
        }
    }
}

pub(crate) struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
    pub span: Span,
}

pub(crate) enum ExprKind {
    Constant(Constant),
    Load(usize),
    Call(usize, Vec<Expr>),
    Print(Box<Expr>),
    Convert(Type, Type, Box<Expr>),
    Interpolate(Vec<Expr>),
    Aggregate(Aggregate, Vec<Expr>),
    Coalesce(Box<Expr>, Box<Expr>),
    Unary(Operator, Box<Expr>),
    Binary(Operator, Box<Expr>, Box<Expr>),
}

fn semantic(span: Span, message: impl Into<String>) -> Error {
    Error::new(Category::Semantic, span, message)
}

fn duplicate(name: Name<'_>, previous: Span) -> Error {
    let mut error = semantic(name.1, format!("duplicate declaration of '{}'", name.0));
    error.related = Some(previous);
    error
}

pub(crate) fn unreserved(name: Name<'_>) -> Result<(), Error> {
    if Type::named(name.0).is_some()
        || matches!(
            name.0,
            "Array" | "print" | "some" | "unwrap" | "is_null" | "len" | "push" | "pop"
        )
    {
        return Err(semantic(name.1, format!("'{}' is reserved", name.0)));
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Declaration<T> {
    value: T,
    span: Span,
    public: bool,
}

#[derive(Default)]
struct Symbols<'src> {
    functions: HashMap<&'src str, Declaration<usize>>,
    nominals: HashMap<&'src str, Declaration<Type>>,
}

#[derive(Clone, Copy)]
struct Scope<'a, 'src> {
    id: usize,
    units: &'a [Unit<'src>],
    symbols: &'a [Symbols<'src>],
    project: bool,
}

impl<'src> Scope<'_, 'src> {
    fn source(self, id: usize) -> Option<SourceId> {
        self.project.then_some(SourceId::from_index(id))
    }

    fn lookup<T: Copy>(
        self,
        reference: Reference<'_>,
        kind: &str,
        table: impl for<'a> Fn(&'a Symbols<'src>) -> &'a HashMap<&'src str, Declaration<T>>,
    ) -> Result<Option<Declaration<T>>, Error> {
        let target = match reference.alias {
            Some((alias, span)) => {
                self.units[self.id]
                    .aliases
                    .get(alias)
                    .ok_or_else(|| semantic(span, format!("unknown import alias '{alias}'")))?
                    .0
            }
            None => self.id,
        };
        let (name, span) = reference.name;
        let declaration = table(&self.symbols[target]).get(name).copied();
        if reference.alias.is_some()
            && let Some(declaration) = declaration
            && !declaration.public
        {
            let mut error = semantic(span, format!("{kind} '{name}' is private"));
            error.related = Some(declaration.span);
            error.related_source = self.source(target);
            return Err(error);
        }
        Ok(declaration)
    }

    fn nominal(self, reference: Reference<'_>) -> Result<Option<Declaration<Type>>, Error> {
        self.lookup(reference, "type", |symbols| &symbols.nominals)
    }

    fn check_alias(self, name: Name<'_>) -> Result<(), Error> {
        if let Some(&(_, span)) = self.units[self.id].aliases.get(name.0) {
            return Err(duplicate(name, span));
        }
        Ok(())
    }
}

fn intern(types: &mut Types, shape: Shape, span: Span) -> Result<Type, Error> {
    types
        .intern(shape)
        .ok_or_else(|| semantic(span, "invalid or excessively nested structural type"))
}

fn resolve(
    ty: &TypeSyntax<'_>,
    types: &mut Types,
    scope: Scope<'_, '_>,
    public: bool,
) -> Result<Type, Error> {
    let (name, span) = ty.name.name;
    let inner = if let Some(element) = &ty.element {
        let element = resolve(element, types, scope, public)?;
        intern(types, Shape::Array(element), span)?
    } else if let Some(builtin) = Type::named(name).filter(|_| ty.name.alias.is_none()) {
        builtin
    } else {
        let declaration = scope
            .nominal(ty.name)?
            .ok_or_else(|| semantic(span, format!("unknown type '{name}'")))?;
        if public && !declaration.public {
            let mut error = semantic(
                span,
                format!("public declaration exposes private type '{name}'"),
            );
            error.related = Some(declaration.span);
            return Err(error);
        }
        declaration.value
    };
    if ty.optional {
        intern(types, Shape::Optional(inner), span)
    } else {
        Ok(inner)
    }
}

type MemberIndices<'src> = HashMap<Type, HashMap<&'src str, usize>>;

fn collect_layout<'src>(
    name: Name<'_>,
    nominal: &syntax::Nominal<'src>,
    types: &mut Types,
    scope: Scope<'_, 'src>,
    public: bool,
) -> Result<HashMap<&'src str, usize>, Error> {
    let mut seen = HashMap::new();
    let mut indices = HashMap::new();
    let mut check_member = |member: Name<'src>| {
        unreserved(member)?;
        if let Some(previous) = seen.insert(member.0, member.1) {
            return Err(duplicate(member, previous));
        }
        indices.insert(member.0, indices.len());
        Ok(())
    };
    match (scope.symbols[scope.id].nominals[name.0].value, nominal) {
        (Type::Record(id), syntax::Nominal::Record(fields)) => {
            if fields.is_empty() {
                return Err(semantic(name.1, "struct requires at least one field"));
            }
            let mut layout = Vec::new();
            for (field, mutable, ty) in fields {
                check_member(*field)?;
                layout.push(Field {
                    name: field.0.into(),
                    span: field.1,
                    source: scope.source(scope.id),
                    ty: resolve(ty, types, scope, public)?,
                    mutable: *mutable,
                });
            }
            types.layouts.records[id] = layout;
        }
        (Type::Enum(id), syntax::Nominal::Enum(variants)) => {
            if variants.is_empty() {
                return Err(semantic(name.1, "enum requires at least one variant"));
            }
            let mut layout = Vec::new();
            for &variant in variants {
                check_member(variant)?;
                layout.push(variant.0.into());
            }
            types.layouts.enums[id] = layout;
        }
        (Type::Foreign(_), syntax::Nominal::Foreign) => {}
        _ => unreachable!("nominal kind is fixed at declaration"),
    }
    Ok(indices)
}

pub(crate) fn check<'src>(
    units: &[Unit<'src>],
    entry: Option<usize>,
    project: bool,
) -> Result<Hir, Vec<Error>> {
    let mut symbols: Vec<_> = units.iter().map(|_| Symbols::default()).collect();
    let mut types = Types::default();
    let mut signatures = Vec::new();
    let mut members = MemberIndices::new();
    let mut errors = Vec::new();
    let mut nominal_labels = HashMap::new();
    let mut record = |result: Result<(), Error>, id| {
        if let Err(mut error) = result {
            error.source = project.then_some(SourceId::from_index(id));
            errors.push(error);
        }
        errors.len() == 100
    };

    let mut next_function = 0;
    for (id, unit) in units.iter().enumerate() {
        let table = &mut symbols[id];
        let declare = |name: Name<'src>| {
            unreserved(name)?;
            if let Some(&(_, previous)) = unit.aliases.get(name.0) {
                return Err(duplicate(name, previous));
            }
            Ok(())
        };
        for &(name, ref declaration, public) in &unit.ast.nominals {
            let result = declare(name).and_then(|()| {
                if let Some(previous) = table.nominals.get(name.0) {
                    return Err(duplicate(name, previous.span));
                }
                let value = match declaration {
                    syntax::Nominal::Foreign => {
                        let id = types.layouts.foreign_count;
                        types.layouts.foreign_count += 1;
                        Type::Foreign(id)
                    }
                    syntax::Nominal::Enum(_) => {
                        let id = types.layouts.enums.len();
                        types.layouts.enums.push(Vec::new());
                        Type::Enum(id)
                    }
                    syntax::Nominal::Record(_) => {
                        let id = types.layouts.records.len();
                        types.layouts.records.push(Vec::new());
                        Type::Record(id)
                    }
                };
                nominal_labels.insert(value, unit.qualify(name.0));
                types.layouts.nominal_identities.insert(
                    value,
                    Identity {
                        package: unit.package.into(),
                        module: unit.module.into(),
                        name: name.0.into(),
                    },
                );
                table.nominals.insert(
                    name.0,
                    Declaration {
                        value,
                        span: name.1,
                        public,
                    },
                );
                Ok(())
            });
            if record(result, id) {
                return Err(errors);
            }
        }
        for function in &unit.ast.functions {
            let name = function.name;
            let result = (|| -> Result<_, Error> {
                declare(name)?;
                if let Some(previous) = table.functions.get(name.0) {
                    return Err(duplicate(name, previous.span));
                }
                if let Some(previous) = table.nominals.get(name.0) {
                    let (later, earlier) = if name.1.start < previous.span.start {
                        ((name.0, previous.span), name.1)
                    } else {
                        (name, previous.span)
                    };
                    return Err(duplicate(later, earlier));
                }
                table.functions.insert(
                    name.0,
                    Declaration {
                        value: next_function,
                        span: name.1,
                        public: function.public,
                    },
                );
                next_function += 1;
                Ok(())
            })();
            if record(result, id) {
                return Err(errors);
            }
        }
    }
    finish_pass(errors)?;

    let scopes = (0..units.len()).map(|id| Scope {
        id,
        units,
        symbols: &symbols,
        project,
    });
    let mut errors = Vec::new();
    for scope in scopes.clone() {
        let unit = &units[scope.id];
        for &(name, ref declaration, public) in &unit.ast.nominals {
            match collect_layout(name, declaration, &mut types, scope, public) {
                Ok(indices) => {
                    let ty = symbols[scope.id].nominals[name.0].value;
                    members.insert(ty, indices);
                }
                Err(error) => errors.push(error.in_source(scope.source(scope.id))),
            }
            if errors.len() == 100 {
                return Err(errors);
            }
        }
        for function in &unit.ast.functions {
            let result = (|| -> Result<_, Error> {
                let params = function
                    .params
                    .iter()
                    .map(|(_, ty)| resolve(ty, &mut types, scope, function.public))
                    .collect::<Result<Vec<_>, _>>()?;
                let result = match &function.result {
                    Some(ty) => resolve(ty, &mut types, scope, function.public)?,
                    None => Type::Unit,
                };
                if function.body.is_none() && params.len() > crate::embed::MAX_ARGUMENTS {
                    return Err(semantic(
                        function.name.1,
                        "extern signature exceeds host argument limit",
                    ));
                }
                if function.body.is_none()
                    && (!types.layouts.native_type(result)
                        || params.iter().any(|&ty| !types.layouts.native_type(ty)))
                {
                    return Err(semantic(
                        function.name.1,
                        "extern signature requires scalar, foreign or optional scalar/foreign types",
                    ));
                }
                Ok(Signature {
                    identity: Identity {
                        package: unit.package.into(),
                        module: unit.module.into(),
                        name: function.name.0.into(),
                    },
                    public: function.public,
                    name: unit.qualify(function.name.0),
                    source: scope.source(scope.id),
                    span: function.name.1,
                    params,
                    result,
                })
            })();
            match result {
                Ok(signature) => signatures.push(signature),
                Err(error) => errors.push(error.in_source(scope.source(scope.id))),
            }
            if errors.len() == 100 {
                return Err(errors);
            }
        }
    }
    finish_pass(errors)?;

    let entry = if let Some(id) = entry {
        let source = project.then_some(SourceId::from_index(id));
        let declaration = symbols[id]
            .functions
            .get("main")
            .ok_or_else(|| vec![semantic(Span::default(), "missing main()").in_source(source)])?;
        let main = &signatures[declaration.value];
        if units[id]
            .ast
            .functions
            .iter()
            .any(|f| f.name.0 == "main" && f.body.is_none())
        {
            return Err(vec![
                semantic(main.span, "application main must be a guest function").in_source(source),
            ]);
        }
        if !main.params.is_empty() || main.result != Type::Unit || (project && declaration.public) {
            let message = if project && declaration.public {
                "application main must be private"
            } else {
                "main must take no parameters and return Unit"
            };
            return Err(vec![semantic(main.span, message).in_source(source)]);
        }
        Some(declaration.value)
    } else {
        None
    };
    let mut bodies = Vec::new();
    let mut errors = Vec::new();
    for scope in scopes {
        for function in &units[scope.id].ast.functions {
            let id = symbols[scope.id].functions[function.name.0].value;
            let signature = &signatures[id];
            let mut checker = Checker {
                signatures: &signatures,
                result: signature.result,
                types: &mut types,
                scope,
                nominal_labels: &nominal_labels,
                members: &members,
                locals: Vec::new(),
                scopes: vec![HashMap::new()],
            };
            let result = (|| -> Result<_, Error> {
                for ((name, _), &ty) in function.params.iter().zip(&signature.params) {
                    checker.bind(*name, ty, false)?;
                }
                let body = function
                    .body
                    .as_ref()
                    .map(|body| checker.block(body))
                    .transpose()?;
                if signature.result != Type::Unit && body.as_ref().is_some_and(|body| !body.returns)
                {
                    return Err(semantic(
                        function.end,
                        "function can finish without returning a value",
                    ));
                }
                Ok((checker.locals, body, function.end))
            })();
            match result {
                Ok(body) => bodies.push(body),
                Err(error) => errors.push(error.in_source(scope.source(scope.id))),
            }
            if errors.len() == 100 {
                return Err(errors);
            }
        }
    }
    finish_pass(errors)?;
    let functions = signatures
        .into_iter()
        .zip(bodies)
        .map(|(signature, (locals, body, end))| Function {
            signature,
            locals,
            body,
            end,
        })
        .collect();
    Ok(Hir {
        functions,
        entry,
        layouts: types.layouts,
    })
}

fn finish_pass(mut errors: Vec<Error>) -> Result<(), Vec<Error>> {
    if errors.is_empty() {
        return Ok(());
    }
    errors.sort_by_key(|error| (error.source, error.span.start));
    Err(errors)
}

#[derive(Clone, Copy)]
struct Binding {
    slot: usize,
    mutable: bool,
    span: Span,
}

struct Checker<'a, 'src> {
    signatures: &'a [Signature],
    types: &'a mut Types,
    scope: Scope<'a, 'src>,
    nominal_labels: &'a HashMap<Type, String>,
    members: &'a MemberIndices<'src>,
    result: Type,
    locals: Vec<Type>,
    scopes: Vec<HashMap<&'src str, Binding>>,
}

impl<'src> Checker<'_, 'src> {
    fn bind(&mut self, name: Name<'src>, ty: Type, mutable: bool) -> Result<usize, Error> {
        unreserved(name)?;
        self.scope.check_alias(name)?;
        let scope = self.scopes.last_mut().expect("function scope exists");
        if let Some(previous) = scope.get(name.0) {
            return Err(duplicate(name, previous.span));
        }
        let slot = self.locals.len();
        self.locals.push(ty);
        scope.insert(
            name.0,
            Binding {
                slot,
                mutable,
                span: name.1,
            },
        );
        Ok(slot)
    }

    fn lookup(&self, name: &str) -> Option<Binding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn local(&self, name: Name<'_>) -> Result<Binding, Error> {
        self.lookup(name.0)
            .ok_or_else(|| semantic(name.1, format!("unknown binding '{}'", name.0)))
    }

    fn nested(&mut self, ast: &syntax::Block<'src>) -> Result<Block, Error> {
        self.scopes.push(HashMap::new());
        let result = self.block(ast);
        let scope = self.scopes.pop().expect("nested scope exists");
        result.map(|mut block| {
            if !block.returns {
                block.clear = scope
                    .values()
                    .filter_map(|binding| {
                        matches!(
                            self.locals[binding.slot],
                            Type::Structural(_) | Type::Record(_) | Type::String
                        )
                        .then_some((binding.slot, binding.span))
                    })
                    .collect();
                block.clear.sort_unstable_by_key(|&(slot, _)| slot);
            }
            block
        })
    }

    fn block(&mut self, ast: &syntax::Block<'src>) -> Result<Block, Error> {
        let mut statements = Vec::new();
        let mut returns = false;
        for statement in ast {
            let span = statement.span;
            let (kind, exits) = match &statement.kind {
                Statement::Bind(name, mutable, annotation, init) => {
                    let ty = annotation
                        .as_ref()
                        .map(|ty| resolve(ty, self.types, self.scope, false))
                        .transpose()?;
                    let init = self.expected(init, ty)?;
                    if let Some(ty) = ty {
                        self.require(init.ty, ty, init.span)?;
                    }
                    (
                        Stmt::Store(self.bind(*name, init.ty, *mutable)?, init),
                        false,
                    )
                }
                Statement::Assign(target, value) => (self.assignment(target, value)?, false),
                Statement::Return(value) => {
                    let value = value
                        .as_ref()
                        .map(|value| self.expected(value, Some(self.result)))
                        .transpose()?;
                    let (ty, check_span) = value
                        .as_ref()
                        .map_or((Type::Unit, span), |expr| (expr.ty, expr.span));
                    self.require(ty, self.result, check_span)?;
                    (Stmt::Return(value), true)
                }
                Statement::Call(call) => (Stmt::Drop(self.expr(call)?), false),
                Statement::If(condition, yes, no) => {
                    let condition = self.expr(condition)?;
                    self.require(condition.ty, Type::Bool, condition.span)?;
                    let yes = self.nested(yes)?;
                    let no = self.nested(no)?;
                    let exits = yes.returns && no.returns;
                    (Stmt::If(condition, yes, no), exits)
                }
                Statement::While(condition, body) => {
                    let condition = self.expr(condition)?;
                    self.require(condition.ty, Type::Bool, condition.span)?;
                    (Stmt::While(condition, self.nested(body)?), false)
                }
                Statement::Block(body) => {
                    let body = self.nested(body)?;
                    let exits = body.returns;
                    (Stmt::Block(body), exits)
                }
            };
            if !returns {
                statements.push((kind, span));
            }
            returns |= exits;
        }
        Ok(Block {
            statements,
            returns,
            clear: Vec::new(),
        })
    }

    fn require(&self, actual: Type, expected: Type, span: Span) -> Result<(), Error> {
        if actual == expected {
            return Ok(());
        }
        let mut expected_name = String::new();
        self.write_type(expected, &mut expected_name);
        let mut actual_name = String::new();
        self.write_type(actual, &mut actual_name);
        Err(semantic(
            span,
            format!("expected {expected_name}, found {actual_name}"),
        ))
    }

    fn write_type(&self, ty: Type, out: &mut String) {
        use std::fmt::Write as _;
        match self.types.layouts.shape(ty) {
            Some(Shape::Array(inner)) => {
                out.push_str("Array<");
                self.write_type(inner, out);
                out.push('>');
            }
            Some(Shape::Optional(inner)) => {
                self.write_type(inner, out);
                out.push('?');
            }
            None => {
                if let Some(name) = self.nominal_labels.get(&ty) {
                    out.push_str(name);
                } else {
                    write!(out, "{ty:?}").expect("writing to a String cannot fail");
                }
            }
        }
    }

    fn checked(&mut self, ast: &syntax::Expr<'src>, ty: Type) -> Result<Expr, Error> {
        let value = self.expected(ast, Some(ty))?;
        self.require(value.ty, ty, value.span)?;
        Ok(value)
    }

    fn array_type(&self, value: &Expr) -> Result<(Type, Type), Error> {
        match self.types.layouts.shape(value.ty) {
            Some(Shape::Array(element)) => Ok((value.ty, element)),
            _ => Err(semantic(value.span, "expected an array")),
        }
    }

    fn optional_type(&self, value: &Expr) -> Result<Type, Error> {
        match self.types.layouts.shape(value.ty) {
            Some(Shape::Optional(inner)) => Ok(inner),
            _ => Err(semantic(value.span, "expected an optional value")),
        }
    }

    fn field(&self, receiver: &Expr, name: Name<'_>) -> Result<(usize, usize, &Field), Error> {
        let Type::Record(id) = receiver.ty else {
            return Err(semantic(
                receiver.span,
                "field receiver must be a struct or an unshadowed enum name",
            ));
        };
        let index = *self.members[&receiver.ty]
            .get(name.0)
            .ok_or_else(|| semantic(name.1, format!("unknown field '{}'", name.0)))?;
        Ok((id, index, &self.types.layouts.records[id][index]))
    }

    fn assignment(
        &mut self,
        target: &syntax::Expr<'src>,
        rhs: &syntax::Expr<'src>,
    ) -> Result<Stmt, Error> {
        let span = target.span;
        let (op, args) = match &target.kind {
            Expression::Local(name) => {
                let binding = self.local(*name)?;
                if !binding.mutable {
                    let mut error = semantic(name.1, "cannot assign to an immutable binding");
                    error.related = Some(binding.span);
                    return Err(error);
                }
                return Ok(Stmt::Store(
                    binding.slot,
                    self.checked(rhs, self.locals[binding.slot])?,
                ));
            }
            Expression::Index(receiver, index) => {
                let receiver = self.expr(receiver)?;
                let (array, element) = self.array_type(&receiver)?;
                let index = self.checked(index, Type::Int)?;
                let value = self.checked(rhs, element)?;
                (Aggregate::IndexStore(array), vec![receiver, index, value])
            }
            Expression::Member(receiver, name) => {
                let receiver = self.expr(receiver)?;
                let (id, index, field) = self.field(&receiver, *name)?;
                if !field.mutable {
                    let mut error = semantic(name.1, "cannot assign to an immutable field");
                    error.related = Some(field.span);
                    error.related_source = field.source;
                    return Err(error);
                }
                let value = self.checked(rhs, field.ty)?;
                (Aggregate::FieldStore(id, index), vec![receiver, value])
            }
            _ => unreachable!("parser checks assignment targets"),
        };
        Ok(Stmt::Drop(Expr {
            kind: ExprKind::Aggregate(op, args),
            ty: Type::Unit,
            span,
        }))
    }

    fn construct(
        &mut self,
        reference: Reference<'src>,
        fields: &[(Name<'src>, syntax::Expr<'src>)],
        span: Span,
    ) -> Result<Expr, Error> {
        let name = reference.name;
        if reference.alias.is_none() && self.lookup(name.0).is_some() {
            return Err(semantic(
                name.1,
                "constructor type name is shadowed by a local binding",
            ));
        }
        let Some(Declaration {
            value: Type::Record(id),
            ..
        }) = self.scope.nominal(reference)?
        else {
            return Err(semantic(name.1, "constructor requires a struct name"));
        };
        let lookup = &self.members[&Type::Record(id)];
        let mut seen = HashMap::new();
        let mut order = Vec::new();
        let mut args = Vec::new();
        for (field, value) in fields {
            let &index = lookup
                .get(field.0)
                .ok_or_else(|| semantic(field.1, format!("unknown field '{}'", field.0)))?;
            let ty = self.types.layouts.records[id][index].ty;
            if let Some(previous) = seen.insert(index, field.1) {
                return Err(duplicate(*field, previous));
            }
            order.push(index);
            args.push(self.checked(value, ty)?);
        }
        if seen.len() != lookup.len() {
            let missing = self.types.layouts.records[id]
                .iter()
                .enumerate()
                .find(|(index, _)| !seen.contains_key(index))
                .expect("missing field")
                .1;
            return Err(semantic(span, format!("missing field '{}'", missing.name)));
        }
        let constructor = self.types.layouts.constructors.len();
        self.types.layouts.constructors.push((id, order));
        Ok(Expr {
            kind: ExprKind::Aggregate(Aggregate::Record(constructor), args),
            ty: Type::Record(id),
            span,
        })
    }

    fn intrinsic(
        &mut self,
        name: &str,
        args: &[syntax::Expr<'src>],
        expected: Option<Type>,
        span: Span,
    ) -> Result<Option<Expr>, Error> {
        let arity = match name {
            "some" | "unwrap" | "is_null" | "len" | "pop" => 1,
            "push" => 2,
            _ => return Ok(None),
        };
        if args.len() != arity {
            return Err(semantic(
                span,
                format!("{name} expects {arity} argument(s)"),
            ));
        }
        let (op, ty, values) = match name {
            "some" => {
                let context = expected.and_then(|ty| match self.types.layouts.shape(ty) {
                    Some(Shape::Optional(inner)) => Some(inner),
                    _ => None,
                });
                let arg = match context {
                    Some(inner) => self.checked(&args[0], inner)?,
                    None => self.expr(&args[0])?,
                };
                let optional = intern(self.types, Shape::Optional(arg.ty), span)?;
                (Aggregate::Wrap(optional), optional, vec![arg])
            }
            "unwrap" | "is_null" => {
                let arg = self.expr(&args[0])?;
                let inner = self.optional_type(&arg)?;
                if name == "unwrap" {
                    (Aggregate::Unwrap(arg.ty), inner, vec![arg])
                } else {
                    (Aggregate::IsNull(arg.ty), Type::Bool, vec![arg])
                }
            }
            _ => {
                let arg = self.expr(&args[0])?;
                let (array, element) = self.array_type(&arg)?;
                match name {
                    "len" => (Aggregate::Len(array), Type::Int, vec![arg]),
                    "pop" => {
                        let optional = intern(self.types, Shape::Optional(element), span)?;
                        (Aggregate::Pop(array, optional), optional, vec![arg])
                    }
                    "push" => {
                        let value = self.checked(&args[1], element)?;
                        (Aggregate::Push(array), Type::Unit, vec![arg, value])
                    }
                    _ => unreachable!("arity table filters intrinsics"),
                }
            }
        };
        Ok(Some(Expr {
            kind: ExprKind::Aggregate(op, values),
            ty,
            span,
        }))
    }

    fn expr(&mut self, ast: &syntax::Expr<'src>) -> Result<Expr, Error> {
        self.expected(ast, None)
    }

    fn aggregate_expr(
        &mut self,
        ast: &syntax::Expr<'src>,
        expected: Option<Type>,
    ) -> Result<Expr, Error> {
        let span = ast.span;
        let (kind, ty) = match &ast.kind {
            Expression::Null => {
                let ty = expected
                    .filter(|&ty| matches!(self.types.layouts.shape(ty), Some(Shape::Optional(_))))
                    .ok_or_else(|| semantic(span, "null requires an expected optional type"))?;
                (ExprKind::Aggregate(Aggregate::Null(ty), vec![]), ty)
            }
            Expression::Array(items) => {
                let mut element = match expected.and_then(|ty| self.types.layouts.shape(ty)) {
                    Some(Shape::Array(ty)) => Some(ty),
                    _ => None,
                };
                let mut values = Vec::new();
                for item in items {
                    let value = self.expected(item, element)?;
                    if let Some(ty) = element {
                        self.require(value.ty, ty, value.span)?;
                    }
                    element = Some(value.ty);
                    values.push(value);
                }
                let element = element
                    .ok_or_else(|| semantic(span, "empty array requires an expected array type"))?;
                let ty = intern(self.types, Shape::Array(element), span)?;
                (
                    ExprKind::Aggregate(Aggregate::Array(ty, values.len()), values),
                    ty,
                )
            }
            Expression::Index(receiver, index) => {
                let receiver = self.expr(receiver)?;
                let (array, element) = self.array_type(&receiver)?;
                let index = self.checked(index, Type::Int)?;
                (
                    ExprKind::Aggregate(Aggregate::Index(array), vec![receiver, index]),
                    element,
                )
            }
            Expression::Member(receiver, name) => {
                let enumeration = match receiver.kind {
                    Expression::Local(base) if self.lookup(base.0).is_none() => {
                        self.scope.nominal(Reference {
                            alias: None,
                            name: base,
                        })?
                    }
                    Expression::Qualified(base) => self.scope.nominal(base)?,
                    _ => None,
                };
                if let Some(Declaration {
                    value: Type::Enum(id),
                    ..
                }) = enumeration
                {
                    let variant = *self.members[&Type::Enum(id)].get(name.0).ok_or_else(|| {
                        semantic(name.1, format!("unknown enum variant '{}'", name.0))
                    })?;
                    (
                        ExprKind::Aggregate(Aggregate::Variant(id, variant), vec![]),
                        Type::Enum(id),
                    )
                } else {
                    let receiver = self.expr(receiver)?;
                    let (id, index, field) = self.field(&receiver, *name)?;
                    (
                        ExprKind::Aggregate(Aggregate::Field(id, index), vec![receiver]),
                        field.ty,
                    )
                }
            }
            Expression::New(name, fields) => return self.construct(*name, fields, span),
            _ => unreachable!("only aggregate syntax is routed here"),
        };
        Ok(Expr { kind, ty, span })
    }

    fn expected(
        &mut self,
        ast: &syntax::Expr<'src>,
        expected: Option<Type>,
    ) -> Result<Expr, Error> {
        let span = ast.span;
        let constant = |value: Constant| Expr {
            ty: value.ty(),
            kind: ExprKind::Constant(value),
            span,
        };
        let (kind, ty) = match &ast.kind {
            Expression::Null
            | Expression::Array(_)
            | Expression::Index(..)
            | Expression::Member(..)
            | Expression::New(..) => return self.aggregate_expr(ast, expected),
            Expression::Int(text) => {
                return literal_integer(text, false, expected, span).map(constant);
            }
            Expression::Float(text) => {
                let ty = expected.filter(|ty| ty.numeric()).unwrap_or(Type::Float);
                let number = Number::decimal(text, ty).ok_or_else(|| {
                    semantic(span, format!("invalid floating literal for {ty:?}"))
                })?;
                return Ok(constant(Constant::Numeric(number)));
            }
            Expression::Bool(value) => return Ok(constant(Constant::Bool(*value))),
            Expression::String(value) => {
                return Ok(constant(Constant::String(value.as_str().into())));
            }
            Expression::Interpolation(fragments) => {
                let mut parts = Vec::with_capacity(fragments.len());
                for fragment in fragments {
                    match fragment {
                        syntax::Fragment::Text(text) => {
                            parts.push(constant(Constant::String(text.as_str().into())));
                        }
                        syntax::Fragment::Binding(name) => {
                            let slot = self.local(*name)?.slot;
                            let ty = self.locals[slot];
                            if !ty.printable() {
                                return Err(semantic(
                                    name.1,
                                    "interpolation requires a printable scalar",
                                ));
                            }
                            parts.push(Expr {
                                kind: ExprKind::Load(slot),
                                ty,
                                span: name.1,
                            });
                        }
                    }
                }
                (ExprKind::Interpolate(parts), Type::String)
            }
            Expression::Local(name) => {
                let slot = self.local(*name)?.slot;
                (ExprKind::Load(slot), self.locals[slot])
            }
            Expression::Group(inner) => {
                let mut inner = self.expected(inner, expected)?;
                inner.span = span;
                return Ok(inner);
            }
            Expression::Qualified(_) => {
                return Err(semantic(
                    span,
                    "qualified reference requires a call or enum variant",
                ));
            }
            Expression::Call(reference, args) => {
                let name = reference.name;
                let local = reference.alias.is_none();
                if local && self.lookup(name.0).is_some() {
                    return Err(semantic(name.1, "local binding is not callable"));
                }
                if local && let Some(result) = self.intrinsic(name.0, args, expected, span)? {
                    return Ok(result);
                }
                if let Some(ty) = Type::named(name.0).filter(|ty| local && ty.numeric()) {
                    let [arg] = args.as_slice() else {
                        return Err(semantic(span, "numeric conversion expects one argument"));
                    };
                    let arg = self.expr(arg)?;
                    if !arg.ty.numeric() {
                        return Err(semantic(
                            arg.span,
                            "numeric conversion requires a numeric operand",
                        ));
                    }
                    (ExprKind::Convert(arg.ty, ty, Box::new(arg)), ty)
                } else if local && name.0 == "print" {
                    let [arg] = args.as_slice() else {
                        return Err(semantic(span, "print expects one argument"));
                    };
                    let arg = self.expr(arg)?;
                    if !arg.ty.printable() {
                        return Err(semantic(
                            arg.span,
                            "print expects Int, another numeric type, Bool or String",
                        ));
                    }
                    (ExprKind::Print(Box::new(arg)), Type::Unit)
                } else {
                    let id = self
                        .scope
                        .lookup(*reference, "function", |symbols| &symbols.functions)?
                        .ok_or_else(|| semantic(name.1, format!("unknown function '{}'", name.0)))?
                        .value;
                    let signature = &self.signatures[id];
                    if args.len() != signature.params.len() {
                        return Err(semantic(
                            span,
                            format!(
                                "expected {} arguments, found {}",
                                signature.params.len(),
                                args.len()
                            ),
                        ));
                    }
                    let mut checked = Vec::new();
                    for (arg, &ty) in args.iter().zip(&signature.params) {
                        let arg = self.expected(arg, Some(ty))?;
                        self.require(arg.ty, ty, arg.span)?;
                        checked.push(arg);
                    }
                    (ExprKind::Call(id, checked), signature.result)
                }
            }
            Expression::Unary(op, operand) => {
                if *op == Op::Neg
                    && let Expression::Int(text) = operand.kind
                    && (expected.is_some_and(|ty| ty.numeric() && ty != Type::Int)
                        || text.trim_start_matches('0') == "9223372036854775808")
                {
                    return literal_integer(text, true, expected, span).map(constant);
                }
                let context = expected.filter(|ty| *op == Op::Neg && ty.numeric());
                let operand = self.expected(operand, context)?;
                let operator = Operator(*op, operand.ty);
                let (_, ty) = operator.signature().ok_or_else(|| {
                    semantic(
                        span,
                        format!("operator {op:?} does not accept {:?}", operand.ty),
                    )
                })?;
                (ExprKind::Unary(operator, Box::new(operand)), ty)
            }
            Expression::Binary(Op::Coalesce, left, right) => {
                let left = self.expr(left)?;
                let result = self.optional_type(&left)?;
                let right = self.checked(right, result)?;
                (ExprKind::Coalesce(Box::new(left), Box::new(right)), result)
            }
            Expression::Binary(op, left, right) => {
                let context = expected.filter(|ty| {
                    ty.numeric() && matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div)
                });
                let left = self.expected(left, context)?;
                let right = self.expected(right, context)?;
                self.require(right.ty, left.ty, right.span)?;
                let operator = Operator(*op, left.ty);
                let (_, ty) = operator.signature().ok_or_else(|| {
                    semantic(
                        span,
                        format!("operator {op:?} does not accept {:?}", left.ty),
                    )
                })?;
                (
                    ExprKind::Binary(operator, Box::new(left), Box::new(right)),
                    ty,
                )
            }
        };
        Ok(Expr { kind, ty, span })
    }
}

fn literal_integer(
    text: &str,
    negative: bool,
    expected: Option<Type>,
    span: Span,
) -> Result<Constant, Error> {
    let ty = expected.filter(|ty| ty.numeric()).unwrap_or(Type::Int);
    let value = Number::integer(text, negative, ty)
        .ok_or_else(|| semantic(span, format!("integer literal outside {ty:?} range")))?;
    Ok(Constant::Numeric(value))
}
