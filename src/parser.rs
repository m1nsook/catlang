use crate::lexer::{lex, Error, Kind, Span, Token};

#[derive(Clone, Debug)]
pub struct Program { pub(crate) statements: Vec<Stmt> }

#[derive(Clone, Debug)]
pub(crate) struct Stmt { pub span: Span, pub kind: Statement }
#[derive(Clone, Debug)]
pub(crate) enum Statement {
    Assign(String, String, Expr),
    Expr(Expr),
    If(Vec<(Expr, Vec<Stmt>)>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    For(String, Expr, Vec<Stmt>),
    Function(String, Vec<String>, Vec<Stmt>),
    Return(Option<Expr>),
    Break, Continue, Pass,
    Assert(Expr, Option<Expr>),
}
#[derive(Clone, Debug)]
pub(crate) enum Expr {
    Int(i64), Str(String), Bool(bool), None, Name(String), List(Vec<Expr>),
    Unary(String, Box<Expr>),
    Binary(Box<Expr>, String, Box<Expr>),
    Call(String, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
}

pub fn parse(source: &str) -> Result<Program, Error> {
    let mut p = Parser { tokens: lex(source)?, pos: 0, depth: 0, loops: 0, in_fn: false, expr_depth: 0 };
    let mut statements = Vec::new();
    while !matches!(p.current().kind, Kind::Eof) { statements.push(p.statement()?); }
    Ok(Program { statements })
}

struct Parser {
    tokens: Vec<Token>, pos: usize, depth: usize, loops: usize, in_fn: bool, expr_depth: usize,
}
impl Parser {
    fn current(&self) -> &Token { &self.tokens[self.pos] }
    fn error(&self, msg: impl Into<String>) -> Error { Error::at(self.current().span, msg) }
    fn bump(&mut self) -> Token {
        let token = self.current().clone();
        if !matches!(token.kind, Kind::Eof) { self.pos += 1; }
        token
    }
    fn at(&self, text: &str) -> bool {
        matches!(&self.current().kind, Kind::Name(s) | Kind::Symbol(s) if s == text)
    }
    fn eat(&mut self, text: &str) -> bool {
        if self.at(text) { self.bump(); true } else { false }
    }
    fn expect(&mut self, text: &str) -> Result<(), Error> {
        if self.eat(text) { Ok(()) } else { Err(self.error(format!("expected {text:?}"))) }
    }
    fn name(&mut self) -> Result<String, Error> {
        let t = self.bump();
        match t.kind {
            Kind::Quoted(s) => Ok(s),
            Kind::Name(s) if !reserved(&s) => Ok(s),
            _ => Err(Error::at(t.span, "expected an identifier; quote reserved words with backticks")),
        }
    }
    fn block(&mut self) -> Result<Vec<Stmt>, Error> {
        self.expect("{")?;
        self.depth += 1;
        if self.depth > 128 { return Err(self.error("block nesting limit exceeded")); }
        let mut body = Vec::new();
        while !self.eat("}") {
            if matches!(self.current().kind, Kind::Eof) { return Err(self.error("missing closing paw '}'")); }
            body.push(self.statement()?);
        }
        self.depth -= 1;
        Ok(body)
    }
    fn flow(&self, name: &str) -> bool {
        self.at(name) && matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind), Some(Kind::Symbol(s)) if s == ";")
    }
    fn statement(&mut self) -> Result<Stmt, Error> {
        let span = self.current().span;
        let kind = if self.eat("meow") {
            if self.depth != 0 { return Err(self.error("nested functions are not supported yet")); }
            let name = self.name()?;
            self.expect("(")?;
            let mut params = Vec::new();
            if !self.eat(")") {
                loop {
                    let p = self.name()?;
                    if params.contains(&p) { return Err(self.error("duplicate parameter")); }
                    params.push(p);
                    if self.eat(")") { break; }
                    self.expect(",")?;
                    if self.eat(")") { break; }
                }
            }
            self.in_fn = true;
            let body = self.block()?;
            self.in_fn = false;
            Statement::Function(name, params, body)
        } else if self.eat("mrrp") {
            let condition = self.expr(0)?;
            let mut branches = vec![(condition, self.block()?)];
            while self.eat("mrrrp") {
                let cond = self.expr(0)?;
                branches.push((cond, self.block()?));
            }
            let fallback = if self.eat("hiss") { self.block()? } else { Vec::new() };
            Statement::If(branches, fallback)
        } else if self.eat("zoomies") {
            let cond = self.expr(0)?;
            self.loops += 1;
            let body = self.block()?;
            self.loops -= 1;
            Statement::While(cond, body)
        } else if self.eat("prowl") {
            let name = self.name()?;
            self.expect("inside")?;
            let iterable = self.expr(0)?;
            self.loops += 1;
            let body = self.block()?;
            self.loops -= 1;
            Statement::For(name, iterable, body)
        } else if self.eat("purr") {
            if !self.in_fn { return Err(Error::at(span, "purr outside a function")); }
            let value = if self.at(";") { None } else { Some(self.expr(0)?) };
            self.expect(";")?;
            Statement::Return(value)
        } else if self.flow("nap") || self.flow("scurry") || self.flow("loaf") {
            let word = self.bump();
            self.expect(";")?;
            match word.kind {
                Kind::Name(s) if s == "loaf" => Statement::Pass,
                Kind::Name(s) if self.loops != 0 => if s == "nap" { Statement::Break } else { Statement::Continue },
                _ => return Err(Error::at(span, "loop control outside a loop")),
            }
        } else if self.eat("stare") {
            let cond = self.expr(0)?;
            let msg = if self.eat(",") { Some(self.expr(0)?) } else { None };
            self.expect(";")?;
            Statement::Assert(cond, msg)
        } else {
            let lhs = self.expr(0)?;
            let op = match &self.current().kind {
                Kind::Symbol(s) if ["=", "+=", "-=", "*=", "/=", "%="].contains(&s.as_str()) => Some(s.clone()),
                _ => None,
            };
            let result = if let Some(op) = op {
                self.bump();
                if let Expr::Name(name) = lhs {
                    Statement::Assign(name, op, self.expr(0)?)
                } else { return Err(Error::at(span, "assignment requires a variable name")); }
            } else { Statement::Expr(lhs) };
            self.expect(";")?;
            result
        };
        Ok(Stmt { span, kind })
    }

    fn expr(&mut self, min: u8) -> Result<Expr, Error> {
        self.expr_depth += 1;
        if self.expr_depth > 128 { return Err(self.error("expression nesting limit exceeded")); }
        let result = self.expr_inner(min);
        self.expr_depth -= 1;
        result
    }
    fn expr_inner(&mut self, min: u8) -> Result<Expr, Error> {
        let token = self.bump();
        let mut lhs = match token.kind {
            Kind::Int(n) => Expr::Int(n),
            Kind::Str(s) => Expr::Str(s),
            Kind::Quoted(s) => Expr::Name(s),
            Kind::Name(s) if s == "prrr" => Expr::Bool(true),
            Kind::Name(s) if s == "grrr" => Expr::Bool(false),
            Kind::Name(s) if s == "voidkitty" => Expr::None,
            Kind::Name(s) if s == "nope" => Expr::Unary(s, Box::new(self.expr(3)?)),
            Kind::Name(s) if !reserved(&s) => Expr::Name(s),
            Kind::Symbol(s) if s == "-" || s == "+" => Expr::Unary(s, Box::new(self.expr(6)?)),
            Kind::Symbol(s) if s == "(" => {
                let value = self.expr(0)?;
                self.expect(")")?;
                value
            }
            Kind::Symbol(s) if s == "[" => Expr::List(self.arguments("]")?),
            _ => return Err(Error::at(token.span, "expected an expression")),
        };
        loop {
            if self.at("(") || self.at("[") {
                if min > 7 { break; }
                if self.eat("(") {
                    if let Expr::Name(name) = lhs {
                        lhs = Expr::Call(name, self.arguments(")")?);
                    } else { return Err(self.error("only named functions can be called in v0.2")); }
                } else {
                    self.expect("[")?;
                    let index = self.expr(0)?;
                    self.expect("]")?;
                    lhs = Expr::Index(Box::new(lhs), Box::new(index));
                }
                continue;
            }
            let (mut op, power) = match &self.current().kind {
                Kind::Name(s) if s == "nya" => (s.clone(), 1),
                Kind::Name(s) if s == "mew" => (s.clone(), 2),
                Kind::Name(s) if s == "be" => (s.clone(), 3),
                Kind::Symbol(s) if ["==", "!=", "<", ">", "<=", ">="].contains(&s.as_str()) => (s.clone(), 3),
                Kind::Symbol(s) if ["+", "-"].contains(&s.as_str()) => (s.clone(), 4),
                Kind::Symbol(s) if ["*", "/", "//", "%"].contains(&s.as_str()) => (s.clone(), 5),
                _ => break,
            };
            if power < min { break; }
            self.bump();
            if op == "be" && self.eat("nope") { op = "be nope".into(); }
            let rhs = self.expr(power + 1)?;
            lhs = Expr::Binary(Box::new(lhs), op, Box::new(rhs));
        }
        Ok(lhs)
    }
    fn arguments(&mut self, end: &str) -> Result<Vec<Expr>, Error> {
        let mut result = Vec::new();
        if self.eat(end) { return Ok(result); }
        loop {
            result.push(self.expr(0)?);
            if self.eat(end) { return Ok(result); }
            self.expect(",")?;
            if self.eat(end) { return Ok(result); }
        }
    }
}

fn reserved(s: &str) -> bool {
    matches!(s, "meow" | "mrrp" | "mrrrp" | "hiss" | "zoomies" | "prowl" |
        "inside" | "purr" | "stare" | "prrr" | "grrr" | "voidkitty" | "nope" |
        "mew" | "nya" | "be")
}
