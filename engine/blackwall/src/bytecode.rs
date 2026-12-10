use std::collections::VecDeque;

use crate::{
    Category, Error, Span,
    hir::{self, Constant, Expr, ExprKind, Operator, Signature, Stmt},
    syntax::{Op, Type},
    types::{Aggregate, Layouts, Shape},
};

#[derive(Debug)]
pub(crate) struct Module {
    pub functions: Vec<Function>,
    pub natives: Vec<Signature>,
    pub constants: Vec<Constant>,
    pub entry: Option<usize>,
    pub source_count: usize,
    pub layouts: Layouts,
}

#[derive(Debug)]
pub(crate) struct Function {
    pub signature: Signature,
    pub locals: Vec<Type>,
    pub code: Vec<Instruction>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Instruction(pub Code, pub Span);

#[derive(Clone, Copy, Debug)]
pub(crate) enum Code {
    Constant(usize),
    Load(usize),
    Store(usize),
    Drop,
    Dup,
    Clear(usize),
    Aggregate(Aggregate),
    Apply(Operator),
    Jump(usize),
    Branch { when: bool, target: usize },
    Call(usize),
    Native(usize),
    Print,
    Convert(Type, Type),
    Interpolate(usize),
    Return,
}

pub(crate) fn lower(hir: hir::Hir, source_count: usize) -> Module {
    let mut constants = Vec::new();
    let mut next_guest = 0;
    let mut next_native = 0;
    let targets: Vec<_> = hir
        .functions
        .iter()
        .map(|function| {
            if function.body.is_some() {
                let id = next_guest;
                next_guest += 1;
                Code::Call(id)
            } else {
                let id = next_native;
                next_native += 1;
                Code::Native(id)
            }
        })
        .collect();
    let entry = hir.entry.map(|id| match targets[id] {
        Code::Call(id) => id,
        _ => unreachable!("entry is checked by the frontend"),
    });
    let mut functions = Vec::with_capacity(next_guest);
    let mut natives = Vec::with_capacity(next_native);
    for function in hir.functions {
        let Some(body) = function.body else {
            natives.push(function.signature);
            continue;
        };
        let mut emitter = Emitter {
            code: Vec::new(),
            constants: &mut constants,
            targets: &targets,
        };
        let returns = body.returns;
        emitter.block(body);
        if !returns {
            emitter.unit(function.end);
            emitter.emit(Code::Return, function.end);
        }
        functions.push(Function {
            signature: function.signature,
            locals: function.locals,
            code: emitter.code,
        });
    }
    Module {
        functions,
        natives,
        constants,
        entry,
        source_count,
        layouts: hir.layouts,
    }
}

struct Emitter<'a> {
    code: Vec<Instruction>,
    constants: &'a mut Vec<Constant>,
    targets: &'a [Code],
}

impl Emitter<'_> {
    fn emit(&mut self, op: Code, span: Span) -> usize {
        let index = self.code.len();
        self.code.push(Instruction(op, span));
        index
    }

    fn patch(&mut self, index: usize) {
        let target = self.code.len();
        match &mut self.code[index].0 {
            Code::Jump(destination)
            | Code::Branch {
                target: destination,
                ..
            } => *destination = target,
            _ => unreachable!("only branches are patched"),
        }
    }

    fn constant(&mut self, value: Constant, span: Span) {
        let index = self.constants.len();
        self.constants.push(value);
        self.emit(Code::Constant(index), span);
    }

    fn unit(&mut self, span: Span) {
        self.constant(Constant::Unit, span);
    }

    fn block(&mut self, block: hir::Block) {
        for (statement, span) in block.statements {
            match statement {
                Stmt::Store(slot, expr) => {
                    self.expr(expr);
                    self.emit(Code::Store(slot), span);
                }
                Stmt::Return(expr) => {
                    if let Some(expr) = expr {
                        self.expr(expr);
                    } else {
                        self.unit(span);
                    }
                    self.emit(Code::Return, span);
                }
                Stmt::Drop(expr) => {
                    self.expr(expr);
                    self.emit(Code::Drop, span);
                }
                Stmt::If(condition, yes, no) => {
                    self.expr(condition);
                    let otherwise = self.emit(
                        Code::Branch {
                            when: false,
                            target: 0,
                        },
                        span,
                    );
                    let falls_through = !yes.returns;
                    self.block(yes);
                    if no.statements.is_empty() {
                        self.patch(otherwise);
                    } else {
                        let end = falls_through.then(|| self.emit(Code::Jump(0), span));
                        self.patch(otherwise);
                        self.block(no);
                        if let Some(end) = end {
                            self.patch(end);
                        }
                    }
                }
                Stmt::While(condition, body) => {
                    let start = self.code.len();
                    self.expr(condition);
                    let end = self.emit(
                        Code::Branch {
                            when: false,
                            target: 0,
                        },
                        span,
                    );
                    let repeats = !body.returns;
                    self.block(body);
                    if repeats {
                        self.emit(Code::Jump(start), span);
                    }
                    self.patch(end);
                }
                Stmt::Block(body) => self.block(body),
            }
        }
        for (slot, span) in block.clear {
            self.emit(Code::Clear(slot), span);
        }
    }

    fn expr(&mut self, expr: Expr) {
        let span = expr.span;
        match expr.kind {
            ExprKind::Constant(value) => self.constant(value, span),
            ExprKind::Load(slot) => {
                self.emit(Code::Load(slot), span);
            }
            ExprKind::Call(id, args) => {
                for arg in args {
                    self.expr(arg);
                }
                self.emit(self.targets[id], span);
            }
            ExprKind::Print(arg) => {
                self.expr(*arg);
                self.emit(Code::Print, span);
            }
            ExprKind::Interpolate(parts) => {
                let count = parts.len();
                for part in parts {
                    self.expr(part);
                }
                self.emit(Code::Interpolate(count), span);
            }
            ExprKind::Aggregate(op, args) => {
                for arg in args {
                    self.expr(arg);
                }
                self.emit(Code::Aggregate(op), span);
            }
            ExprKind::Coalesce(left, right) => {
                let optional = left.ty;
                self.expr(*left);
                self.emit(Code::Dup, span);
                self.emit(Code::Aggregate(Aggregate::IsNull(optional)), span);
                let absent = self.emit(
                    Code::Branch {
                        when: true,
                        target: 0,
                    },
                    span,
                );
                self.emit(Code::Aggregate(Aggregate::Unwrap(optional)), span);
                let end = self.emit(Code::Jump(0), span);
                self.patch(absent);
                self.emit(Code::Drop, span);
                self.expr(*right);
                self.patch(end);
            }
            ExprKind::Convert(from, to, operand) => {
                self.expr(*operand);
                self.emit(Code::Convert(from, to), span);
            }
            ExprKind::Unary(op, arg) => {
                self.expr(*arg);
                self.emit(Code::Apply(op), span);
            }
            ExprKind::Binary(Operator(op @ (Op::And | Op::Or), _), left, right) => {
                self.expr(*left);
                let short = op == Op::Or;
                let shortcut = self.emit(
                    Code::Branch {
                        when: short,
                        target: 0,
                    },
                    span,
                );
                self.expr(*right);
                let end = self.emit(Code::Jump(0), span);
                self.patch(shortcut);
                self.constant(Constant::Bool(short), span);
                self.patch(end);
            }
            ExprKind::Binary(op, left, right) => {
                self.expr(*left);
                self.expr(*right);
                self.emit(Code::Apply(op), span);
            }
        }
    }
}

// Bound instruction visits and abstract values processed at control-flow edges.
const MAX_VERIFIER_WORK: usize = 16 * 1024 * 1024;

#[derive(Clone)]
struct AbstractState {
    stack: Vec<Type>,
    initialized: Vec<bool>,
}

fn invalid(span: Span, message: &'static str) -> Error {
    Error::new(Category::Internal, span, message)
}

pub(crate) fn verify(module: &Module) -> Result<(), Error> {
    if !module.layouts.valid() {
        return Err(invalid(
            Span::default(),
            "invalid bytecode type or layout table",
        ));
    }
    if let Some(id) = module.entry
        && !module.functions.get(id).is_some_and(|entry| {
            entry.signature.params.is_empty() && entry.signature.result == Type::Unit
        })
    {
        return Err(invalid(Span::default(), "invalid bytecode entry"));
    }
    let valid_source = |source: Option<crate::SourceId>| match source {
        Some(id) => id.index() < module.source_count,
        None => module.source_count == 0,
    };
    if module
        .layouts
        .records
        .iter()
        .flatten()
        .any(|field| !valid_source(field.source))
    {
        return Err(invalid(Span::default(), "invalid bytecode field source"));
    }
    if module
        .constants
        .iter()
        .any(|constant| matches!(constant, Constant::Numeric(value) if !value.valid()))
    {
        return Err(invalid(
            Span::default(),
            "invalid numeric bytecode constant",
        ));
    }
    for signature in &module.natives {
        if signature.public
            || !valid_source(signature.source)
            || !module.layouts.native_type(signature.result)
            || signature
                .params
                .iter()
                .any(|&ty| !module.layouts.native_type(ty))
        {
            return Err(invalid(signature.span, "invalid bytecode native signature")
                .in_source(signature.source));
        }
    }
    let mut work = MAX_VERIFIER_WORK;
    for function in &module.functions {
        if !valid_source(function.signature.source) {
            return Err(invalid(
                function.signature.span,
                "invalid bytecode function source",
            ));
        }
        verify_function(module, function, &mut work)
            .map_err(|error| error.in_source(function.signature.source))?;
    }
    Ok(())
}

fn verify_function(module: &Module, function: &Function, work: &mut usize) -> Result<(), Error> {
    if function.code.is_empty()
        || !function.locals.starts_with(&function.signature.params)
        || !module.layouts.valid_type(function.signature.result)
        || !function
            .locals
            .iter()
            .all(|&ty| module.layouts.valid_type(ty))
    {
        return Err(invalid(
            function.signature.span,
            "invalid bytecode function layout",
        ));
    }
    // Only control-flow entry points need a persistent state. Straight-line
    // instructions transfer the same working state in place.
    let mut entries = vec![false; function.code.len()];
    entries[0] = true;
    for (pc, &Instruction(op, span)) in function.code.iter().enumerate() {
        let valid = match op {
            Code::Constant(id) => id < module.constants.len(),
            Code::Load(slot) | Code::Store(slot) | Code::Clear(slot) => {
                slot < function.locals.len()
            }
            Code::Jump(target) | Code::Branch { target, .. } => target < function.code.len(),
            Code::Call(id) => id < module.functions.len(),
            Code::Native(id) => id < module.natives.len(),
            Code::Convert(from, to) => from.numeric() && to.numeric(),
            Code::Interpolate(count) => count <= crate::MAX_SOURCE_BYTES,
            Code::Aggregate(op) => aggregate_effect(&module.layouts, op).is_some(),
            Code::Apply(operator) => {
                module.layouts.valid_type(operator.1)
                    && operator.signature().is_some()
                    && !matches!(operator.0, Op::And | Op::Or)
            }
            _ => true,
        };
        if !valid {
            return Err(invalid(span, "invalid bytecode operand"));
        }
        match op {
            Code::Jump(target) => entries[target] = true,
            Code::Branch { target, .. } => {
                entries[target] = true;
                *entries
                    .get_mut(pc + 1)
                    .ok_or_else(|| invalid(span, "branch falls off function"))? = true;
            }
            _ => {}
        }
    }
    let mut states = vec![None; function.code.len()];
    let mut initial = AbstractState {
        stack: Vec::new(),
        initialized: vec![false; function.locals.len()],
    };
    initial.initialized[..function.signature.params.len()].fill(true);
    states[0] = Some(initial);
    let mut queue = VecDeque::from([0]);
    let mut queued = vec![false; function.code.len()];
    queued[0] = true;
    while let Some(mut pc) = queue.pop_front() {
        queued[pc] = false;
        let entry = states[pc].as_ref().expect("queued instructions have state");
        charge(
            work,
            entry.stack.len() + entry.initialized.len(),
            function.code[pc].1,
        )?;
        let mut state = entry.clone();
        loop {
            let &instruction @ Instruction(_, span) = function
                .code
                .get(pc)
                .ok_or_else(|| invalid(function.signature.span, "bytecode falls off function"))?;
            charge(work, 1, span)?;
            let successors = transfer(module, function, &mut state, pc, instruction, work)?;
            if let [Some(next), None] = successors
                && next == pc + 1
                && entries.get(next) == Some(&false)
            {
                pc = next;
                continue;
            }
            for target in successors.into_iter().flatten() {
                charge(work, state.stack.len() + state.initialized.len() + 1, span)?;
                let destination = states
                    .get_mut(target)
                    .ok_or_else(|| invalid(span, "bytecode falls off function"))?;
                if merge(destination, &state, span)? && !queued[target] {
                    queue.push_back(target);
                    queued[target] = true;
                }
            }
            break;
        }
    }
    Ok(())
}

fn charge(work: &mut usize, cost: usize, span: Span) -> Result<(), Error> {
    *work = work.checked_sub(cost).ok_or_else(|| {
        Error::new(
            Category::Semantic,
            span,
            "bytecode verification limit exceeded",
        )
    })?;
    Ok(())
}

fn merge(
    destination: &mut Option<AbstractState>,
    state: &AbstractState,
    span: Span,
) -> Result<bool, Error> {
    let Some(previous) = destination else {
        *destination = Some(state.clone());
        return Ok(true);
    };
    if previous.stack != state.stack {
        return Err(invalid(span, "incompatible bytecode stacks at join"));
    }
    let mut changed = false;
    for (old, &new) in previous.initialized.iter_mut().zip(&state.initialized) {
        changed |= *old && !new;
        *old &= new;
    }
    Ok(changed)
}

fn transfer(
    module: &Module,
    function: &Function,
    state: &mut AbstractState,
    pc: usize,
    Instruction(op, span): Instruction,
    work: &mut usize,
) -> Result<[Option<usize>; 2], Error> {
    let pop = |stack: &mut Vec<Type>, expected| {
        if stack.pop() == Some(expected) {
            Ok(())
        } else {
            Err(invalid(span, "bytecode stack type or height mismatch"))
        }
    };
    let mut successors = [Some(pc + 1), None];
    match op {
        Code::Constant(id) => state.stack.push(module.constants[id].ty()),
        Code::Load(slot) => {
            if !state.initialized[slot] {
                return Err(invalid(span, "bytecode reads uninitialized local"));
            }
            state.stack.push(function.locals[slot]);
        }
        Code::Store(slot) => {
            pop(&mut state.stack, function.locals[slot])?;
            state.initialized[slot] = true;
        }
        Code::Clear(slot) => state.initialized[slot] = false,
        Code::Dup => {
            let ty = *state
                .stack
                .last()
                .ok_or_else(|| invalid(span, "bytecode stack underflow"))?;
            state.stack.push(ty);
        }
        Code::Aggregate(op) => {
            let (inputs, result) = aggregate_effect(&module.layouts, op)
                .ok_or_else(|| invalid(span, "invalid aggregate operand"))?;
            match inputs {
                Inputs::Fixed(types) => {
                    for ty in types.into_iter().rev().flatten() {
                        pop(&mut state.stack, ty)?;
                    }
                }
                Inputs::Repeated(ty, count) => {
                    charge(work, count, span)?;
                    for _ in 0..count {
                        pop(&mut state.stack, ty)?;
                    }
                }
                Inputs::Fields(fields, order) => {
                    charge(work, order.len(), span)?;
                    for &index in order.iter().rev() {
                        pop(&mut state.stack, fields[index].ty)?;
                    }
                }
            }
            state.stack.push(result);
        }
        Code::Drop => {
            state
                .stack
                .pop()
                .ok_or_else(|| invalid(span, "bytecode stack underflow"))?;
        }
        Code::Apply(operator) => {
            let (arity, result) = operator.signature().expect("structurally checked");
            for _ in 0..arity {
                pop(&mut state.stack, operator.1)?;
            }
            state.stack.push(result);
        }
        Code::Jump(target) => successors = [Some(target), None],
        Code::Branch { target, .. } => {
            pop(&mut state.stack, Type::Bool)?;
            successors[1] = Some(target);
        }
        Code::Call(id) | Code::Native(id) => {
            let signature = if matches!(op, Code::Native(_)) {
                &module.natives[id]
            } else {
                &module.functions[id].signature
            };
            charge(work, signature.params.len(), span)?;
            for &ty in signature.params.iter().rev() {
                pop(&mut state.stack, ty)?;
            }
            state.stack.push(signature.result);
        }
        Code::Convert(from, to) => {
            pop(&mut state.stack, from)?;
            state.stack.push(to);
        }
        Code::Interpolate(count) => {
            charge(work, count, span)?;
            for _ in 0..count {
                if !state.stack.pop().is_some_and(Type::printable) {
                    return Err(invalid(span, "invalid interpolation operand"));
                }
            }
            state.stack.push(Type::String);
        }
        Code::Print => {
            if !state.stack.pop().is_some_and(Type::printable) {
                return Err(invalid(span, "invalid bytecode print operand"));
            }
            state.stack.push(Type::Unit);
        }
        Code::Return => {
            pop(&mut state.stack, function.signature.result)?;
            if !state.stack.is_empty() {
                return Err(invalid(span, "extra bytecode return operands"));
            }
            successors = [None, None];
        }
    }
    Ok(successors)
}

#[cfg(test)]
mod tests;

enum Inputs<'a> {
    Fixed([Option<Type>; 3]),
    Repeated(Type, usize),
    Fields(&'a [crate::types::Field], &'a [usize]),
}

fn aggregate_effect(layout: &Layouts, op: Aggregate) -> Option<(Inputs<'_>, Type)> {
    use Aggregate::*;
    let fixed = |a, b, c| Inputs::Fixed([a, b, c]);
    let none = fixed(None, None, None);
    let one = |a| fixed(Some(a), None, None);
    let two = |a, b| fixed(Some(a), Some(b), None);
    let array = |ty| match layout.shape(ty) {
        Some(Shape::Array(element)) => Some(element),
        _ => None,
    };
    let optional = |ty| match layout.shape(ty) {
        Some(Shape::Optional(inner)) => Some(inner),
        _ => None,
    };
    Some(match op {
        Null(ty) => {
            optional(ty)?;
            (none, ty)
        }
        Wrap(ty) => (one(optional(ty)?), ty),
        Unwrap(ty) => (one(ty), optional(ty)?),
        IsNull(ty) => {
            optional(ty)?;
            (one(ty), Type::Bool)
        }
        Array(ty, count) if count <= crate::MAX_SOURCE_BYTES => {
            (Inputs::Repeated(array(ty)?, count), ty)
        }
        Array(..) => return Option::None,
        Index(ty) => (two(ty, Type::Int), array(ty)?),
        IndexStore(ty) => (
            fixed(
                Option::Some(ty),
                Option::Some(Type::Int),
                Option::Some(array(ty)?),
            ),
            Type::Unit,
        ),
        Len(ty) => {
            array(ty)?;
            (one(ty), Type::Int)
        }
        Push(ty) => (two(ty, array(ty)?), Type::Unit),
        Pop(ty, result) if array(ty)? == optional(result)? => (one(ty), result),
        Pop(..) => return Option::None,
        Record(id) => {
            let (record, order) = layout.constructors.get(id)?;
            (
                Inputs::Fields(layout.records.get(*record)?, order),
                Type::Record(*record),
            )
        }
        Field(record, field) => {
            let field = layout.records.get(record)?.get(field)?;
            (one(Type::Record(record)), field.ty)
        }
        FieldStore(record, field) => {
            let field = layout.records.get(record)?.get(field)?;
            if !field.mutable {
                return Option::None;
            }
            (two(Type::Record(record), field.ty), Type::Unit)
        }
        Variant(id, variant) => {
            layout.enums.get(id)?.get(variant)?;
            (none, Type::Enum(id))
        }
    })
}
