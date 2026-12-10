use crate::lexer::Error;
use crate::parser::{Expr, Program, Statement, Stmt};
use std::collections::HashMap;
use std::fmt;
use std::io::Write;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value { Int(i64), Str(String), Bool(bool), None, List(Vec<Value>) }

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(n) => write!(f, "{n}"),
            Self::Str(s) => write!(f, "{s}"),
            Self::Bool(b) => write!(f, "{}", if *b { "prrr" } else { "grrr" }),
            Self::None => write!(f, "voidkitty"),
            Self::List(items) => {
                write!(f, "[")?;
                for (i, item) in items.iter().enumerate() {
                    if i != 0 { write!(f, ", ")?; }
                    if let Self::Str(s) = item { write!(f, "{s:?}")?; }
                    else { write!(f, "{item}")?; }
                }
                write!(f, "]")
            }
        }
    }
}
impl Value {
    fn truth(&self) -> bool {
        match self {
            Self::None => false, Self::Bool(b) => *b, Self::Int(n) => *n != 0,
            Self::Str(s) => !s.is_empty(), Self::List(v) => !v.is_empty(),
        }
    }
    fn int(&self) -> Result<i64, Error> {
        if let Self::Int(n) = self { Ok(*n) } else { Err(Error::runtime("expected an integer")) }
    }
}

#[derive(Clone)]
struct Function { params: Vec<String>, body: Vec<Stmt> }
enum Flow { Next, Break, Continue, Return(Value) }

pub fn run(program: &Program, output: &mut impl Write) -> Result<(), Error> {
    let mut vm = Runtime {
        output, globals: HashMap::from([("__name__".into(), Value::Str("__main__".into()))]),
        locals: Vec::new(), functions: HashMap::new(),
    };
    vm.block(&program.statements)?;
    Ok(())
}

struct Runtime<'a, W: Write> {
    output: &'a mut W,
    globals: HashMap<String, Value>,
    locals: Vec<HashMap<String, Value>>,
    functions: HashMap<String, Function>,
}
impl<W: Write> Runtime<'_, W> {
    fn get(&self, name: &str) -> Result<Value, Error> {
        self.locals.last().and_then(|frame| frame.get(name)).or_else(|| self.globals.get(name))
            .cloned().ok_or_else(|| Error::runtime(format!("cat not found: {name}")))
    }
    fn set(&mut self, name: &str, value: Value) {
        self.locals.last_mut().unwrap_or(&mut self.globals).insert(name.into(), value);
    }
    fn block(&mut self, body: &[Stmt]) -> Result<Flow, Error> {
        for stmt in body {
            let flow = self.statement(&stmt.kind).map_err(|err| err.locate(stmt.span))?;
            if !matches!(flow, Flow::Next) { return Ok(flow); }
        }
        Ok(Flow::Next)
    }
    fn statement(&mut self, stmt: &Statement) -> Result<Flow, Error> {
        match stmt {
            Statement::Assign(name, op, expr) => {
                let value = self.eval(expr)?;
                let value = if op == "=" { value } else {
                    binary(self.get(name)?, &op[..op.len()-1], value)?
                };
                self.set(name, value);
            }
            Statement::Expr(expr) => { self.eval(expr)?; }
            Statement::Function(name, params, body) => {
                self.functions.insert(name.clone(), Function { params: params.clone(), body: body.clone() });
            }
            Statement::If(branches, fallback) => {
                for (cond, body) in branches {
                    if self.eval(cond)?.truth() { return self.block(body); }
                }
                return self.block(fallback);
            }
            Statement::While(cond, body) => {
                while self.eval(cond)?.truth() {
                    match self.block(body)? {
                        Flow::Break => break, Flow::Next | Flow::Continue => (),
                        r @ Flow::Return(_) => return Ok(r),
                    }
                }
            }
            Statement::For(name, expr, body) => {
                let values = match self.eval(expr)? {
                    Value::List(items) => items,
                    Value::Str(s) => s.chars().map(|c| Value::Str(c.to_string())).collect(),
                    _ => return Err(Error::runtime("prowl requires a list or string")),
                };
                for value in values {
                    self.set(name, value);
                    match self.block(body)? {
                        Flow::Break => break, Flow::Next | Flow::Continue => (),
                        r @ Flow::Return(_) => return Ok(r),
                    }
                }
            }
            Statement::Return(expr) => return Ok(Flow::Return(match expr {
                Some(e) => self.eval(e)?, None => Value::None,
            })),
            Statement::Break => return Ok(Flow::Break),
            Statement::Continue => return Ok(Flow::Continue),
            Statement::Pass => (),
            Statement::Assert(cond, msg) => {
                if !self.eval(cond)?.truth() {
                    let text = match msg { Some(e) => self.eval(e)?.to_string(), None => "assertion failed".into() };
                    return Err(Error::runtime(text));
                }
            }
        }
        Ok(Flow::Next)
    }
    fn eval(&mut self, expr: &Expr) -> Result<Value, Error> {
        match expr {
            Expr::Int(n) => Ok(Value::Int(*n)), Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Bool(b) => Ok(Value::Bool(*b)), Expr::None => Ok(Value::None),
            Expr::Name(s) => self.get(s),
            Expr::List(items) => Ok(Value::List(items.iter().map(|e| self.eval(e)).collect::<Result<_, _>>()?)),
            Expr::Unary(op, e) => {
                let v = self.eval(e)?;
                match op.as_str() {
                    "nope" => Ok(Value::Bool(!v.truth())),
                    "+" => Ok(Value::Int(v.int()?)),
                    "-" => Ok(Value::Int(v.int()?.checked_neg().ok_or_else(overflow)?)),
                    _ => Err(Error::runtime("unknown unary operator")),
                }
            }
            Expr::Binary(l, op, r) => {
                let left = self.eval(l)?;
                if op == "mew" { return if left.truth() { self.eval(r) } else { Ok(left) }; }
                if op == "nya" { return if left.truth() { Ok(left) } else { self.eval(r) }; }
                binary(left, op, self.eval(r)?)
            }
            Expr::Call(name, args) => {
                let values = args.iter().map(|e| self.eval(e)).collect::<Result<Vec<_>, _>>()?;
                self.call(name, values)
            }
            Expr::Index(target, index) => {
                let value = self.eval(target)?;
                let i = self.eval(index)?.int()?;
                match value {
                    Value::List(items) => Ok(items[index_at(i, items.len())?].clone()),
                    Value::Str(s) => {
                        let chars: Vec<char> = s.chars().collect();
                        Ok(Value::Str(chars[index_at(i, chars.len())?].to_string()))
                    }
                    _ => Err(Error::runtime("value cannot be indexed")),
                }
            }
        }
    }
    fn call(&mut self, name: &str, args: Vec<Value>) -> Result<Value, Error> {
        if self.get(name).is_ok() { return Err(Error::runtime(format!("{name} is not callable"))); }
        if let Some(function) = self.functions.get(name).cloned() {
            if args.len() != function.params.len() { return Err(Error::runtime(format!("{name} expects {} arguments", function.params.len()))); }
            if self.locals.len() >= 128 { return Err(Error::runtime("out of lives: recursion limit exceeded")); }
            self.locals.push(function.params.into_iter().zip(args).collect());
            let result = self.block(&function.body);
            self.locals.pop();
            return match result? { Flow::Return(v) => Ok(v), _ => Ok(Value::None) };
        }
        match name {
            "mraow" => {
                let line = args.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ");
                writeln!(self.output, "{line}").map_err(|e| Error::runtime(e.to_string()))?;
                Ok(Value::None)
            }
            "tail" if args.len() == 1 => {
                let len = match &args[0] {
                    Value::List(v) => v.len(), Value::Str(s) => s.chars().count(),
                    _ => return Err(Error::runtime("tail expects a list or string")),
                };
                Ok(Value::Int(i64::try_from(len).map_err(|_| overflow())?))
            }
            "litter" if args.is_empty() => Ok(Value::List(Vec::new())),
            "whisker" if args.len() == 1 => Ok(Value::Str(args[0].to_string())),
            "ear" if args.len() == 1 => Ok(Value::Bool(args[0].truth())),
            "paw" if args.len() == 1 => match &args[0] {
                Value::Int(n) => Ok(Value::Int(*n)),
                Value::Str(s) => Ok(Value::Int(s.parse().map_err(|_| Error::runtime("invalid integer string"))?)),
                _ => Err(Error::runtime("paw expects an integer or integer string")),
            },
            "wander" if (1..=3).contains(&args.len()) => {
                let (mut start, end) = if args.len() == 1 { (0, args[0].int()?) } else { (args[0].int()?, args[1].int()?) };
                let step = if args.len() == 3 { args[2].int()? } else { 1 };
                if step == 0 { return Err(Error::runtime("wander step cannot be zero")); }
                let mut items = Vec::new();
                while if step > 0 { start < end } else { start > end } {
                    if items.len() >= 100_000 { return Err(Error::runtime("wander list limit exceeded")); }
                    items.push(Value::Int(start));
                    match start.checked_add(step) { Some(next) => start = next, None => break }
                }
                Ok(Value::List(items))
            }
            _ => Err(Error::runtime(format!("unknown function or invalid argument count: {name}"))),
        }
    }
}

fn overflow() -> Error { Error::runtime("integer overflow") }
fn index_at(i: i64, len: usize) -> Result<usize, Error> {
    let len = i64::try_from(len).map_err(|_| overflow())?;
    let i = if i < 0 { len + i } else { i };
    if i < 0 || i >= len { Err(Error::runtime("empty bowl: index out of range")) } else { Ok(i as usize) }
}
fn binary(l: Value, op: &str, r: Value) -> Result<Value, Error> {
    match op {
        "==" => return Ok(Value::Bool(l == r)),
        "!=" => return Ok(Value::Bool(l != r)),
        "be" | "be nope" => {
            if !matches!(&l, Value::None | Value::Bool(_)) || !matches!(&r, Value::None | Value::Bool(_)) {
                return Err(Error::runtime("identity comparison currently supports only booleans and voidkitty"));
            }
            return Ok(Value::Bool(if op == "be" { l == r } else { l != r }));
        }
        "+" => match (&l, &r) {
            (Value::Str(a), Value::Str(b)) => return Ok(Value::Str(format!("{a}{b}"))),
            (Value::List(a), Value::List(b)) => return Ok(Value::List(a.iter().chain(b).cloned().collect())),
            _ => (),
        },
        _ => (),
    }
    let a = l.int()?;
    let b = r.int()?;
    let n = match op {
        "+" => a.checked_add(b), "-" => a.checked_sub(b), "*" => a.checked_mul(b),
        "/" | "//" | "%" => {
            if b == 0 { return Err(Error::runtime("division by zero")); }
            if op == "/" { a.checked_div(b) } else {
                let q = a.checked_div(b).ok_or_else(overflow)?;
                let rem = a.checked_rem(b).ok_or_else(overflow)?;
                let adjust = rem != 0 && (a < 0) != (b < 0);
                if op == "//" { q.checked_sub(i64::from(adjust)) }
                else if adjust { rem.checked_add(b) } else { Some(rem) }
            }
        }
        "<" => return Ok(Value::Bool(a < b)), ">" => return Ok(Value::Bool(a > b)),
        "<=" => return Ok(Value::Bool(a <= b)), ">=" => return Ok(Value::Bool(a >= b)),
        _ => return Err(Error::runtime(format!("unknown operator: {op}"))),
    };
    Ok(Value::Int(n.ok_or_else(overflow)?))
}
