use crate::{Category, Error, Span};

const MAX_TOKENS: usize = 100_000;
const MAX_DEPTH: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Type {
    Int,
    Int8,
    Int16,
    Int32,
    UInt8,
    UInt16,
    UInt32,
    UInt64,
    Float,
    Float32,
    Bool,
    String,
    Unit,
    Structural(usize),
    Record(usize),
    Enum(usize),
    Foreign(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Not,
    Neg,
    Coalesce,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Fn,
    Extern,
    Type,
    Import,
    As,
    Pub,
    Struct,
    Enum,
    New,
    Null,
    LBracket,
    RBracket,
    Dot,
    Question,
    Coalesce,
    Let,
    Var,
    If,
    Else,
    While,
    Return,
    True,
    False,
    Name,
    Integer,
    Float,
    String,
    Interpolation,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Colon,
    PathSep,
    Comma,
    Arrow,
    Assign,
    Plus,
    Minus,
    Star,
    Slash,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Bang,
    Sep,
    Nl,
    Eof,
}

struct Token<'a> {
    kind: Kind,
    text: &'a str,
    span: Span,
}

fn error(span: Span, message: impl Into<String>) -> Error {
    Error::new(Category::Syntax, span, message)
}

fn lex(source: &str, cat: bool) -> Result<Vec<Token<'_>>, Error> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut cursor = 0;
    let mut parens = 0usize;
    while let Some(&byte) = bytes.get(cursor) {
        let start = cursor;
        cursor += 1;
        let kind = match byte {
            b' ' | b'\t' => continue,
            b'\r' | b'\n' => {
                if byte == b'\r' {
                    if bytes.get(cursor) != Some(&b'\n') {
                        return Err(error(
                            Span { start, end: cursor },
                            "isolated carriage return",
                        ));
                    }
                    cursor += 1;
                }
                if parens > 0 {
                    continue;
                }
                Kind::Nl
            }
            b'#' if cat => {
                while bytes.get(cursor).is_some_and(|b| !matches!(b, b'\n' | b'\r')) {
                    cursor += 1;
                }
                continue;
            }
            b'/' if bytes.get(cursor) == Some(&b'/') => {
                while bytes
                    .get(cursor)
                    .is_some_and(|b| !matches!(b, b'\n' | b'\r'))
                {
                    cursor += 1;
                }
                continue;
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_'
                if byte != b'f' || bytes.get(cursor) != Some(&b'"') =>
            {
                while bytes
                    .get(cursor)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                {
                    cursor += 1;
                }
                match &source[start..cursor] {
                    "meow" if cat => Kind::Fn,
                    "kitten" if cat => Kind::Var,
                    "mrrp" if cat => Kind::If,
                    "mrrrp" if cat => {
                        if tokens.len() >= MAX_TOKENS - 1 {
                            return Err(error(Span { start, end: cursor }, "token limit exceeded"));
                        }
                        tokens.push(Token { kind: Kind::Else, text: "mrrrp", span: Span { start, end: cursor } });
                        Kind::If
                    }
                    "hiss" if cat => Kind::Else,
                    "zoomies" if cat => Kind::While,
                    "purr" if cat => Kind::Return,
                    "prrr" if cat => Kind::True,
                    "grrr" if cat => Kind::False,
                    "voidkitty" if cat => Kind::Null,
                    "mew" if cat => Kind::And,
                    "nya" if cat => Kind::Or,
                    "nope" if cat => Kind::Bang,
                    "fn" => Kind::Fn,
                    "extern" => Kind::Extern,
                    "type" => Kind::Type,
                    "import" => Kind::Import,
                    "as" => Kind::As,
                    "pub" => Kind::Pub,
                    "struct" => Kind::Struct,
                    "enum" => Kind::Enum,
                    "new" => Kind::New,
                    "null" => Kind::Null,
                    "let" => Kind::Let,
                    "var" => Kind::Var,
                    "if" => Kind::If,
                    "else" => Kind::Else,
                    "while" => Kind::While,
                    "return" => Kind::Return,
                    "true" => Kind::True,
                    "false" => Kind::False,
                    _ => Kind::Name,
                }
            }
            b'0'..=b'9' => {
                while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
                    cursor += 1;
                }
                let mut kind = Kind::Integer;
                if bytes.get(cursor) == Some(&b'.')
                    && bytes.get(cursor + 1).is_some_and(u8::is_ascii_digit)
                {
                    kind = Kind::Float;
                    cursor += 1;
                    while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
                        cursor += 1;
                    }
                }
                if matches!(bytes.get(cursor), Some(b'e' | b'E')) {
                    kind = Kind::Float;
                    cursor += 1;
                    if matches!(bytes.get(cursor), Some(b'+' | b'-')) {
                        cursor += 1;
                    }
                    let exponent = cursor;
                    while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
                        cursor += 1;
                    }
                    if exponent == cursor {
                        return Err(error(
                            Span { start, end: cursor },
                            "expected exponent digits",
                        ));
                    }
                }
                kind
            }
            b'"' | b'f' => {
                let interpolated = byte == b'f';
                if interpolated {
                    cursor += 1;
                }
                loop {
                    match bytes.get(cursor) {
                        Some(b'"') => {
                            cursor += 1;
                            break;
                        }
                        Some(b'\\') => {
                            if !matches!(
                                bytes.get(cursor + 1),
                                Some(b'\\' | b'"' | b'n' | b'r' | b't')
                            ) {
                                return Err(error(
                                    Span {
                                        start: cursor,
                                        end: cursor + 1,
                                    },
                                    "unsupported string escape",
                                ));
                            }
                            cursor += 2;
                        }
                        None | Some(b'\n' | b'\r') => {
                            return Err(error(Span { start, end: cursor }, "unterminated string"));
                        }
                        Some(_) => cursor += 1,
                    }
                }
                if interpolated {
                    Kind::Interpolation
                } else {
                    Kind::String
                }
            }
            b'(' | b'[' => {
                parens += 1;
                if parens > MAX_DEPTH {
                    return Err(error(
                        Span { start, end: cursor },
                        "syntax nesting limit exceeded",
                    ));
                }
                if byte == b'(' {
                    Kind::LParen
                } else {
                    Kind::LBracket
                }
            }
            b')' | b']' => {
                parens = parens.saturating_sub(1);
                if byte == b')' {
                    Kind::RParen
                } else {
                    Kind::RBracket
                }
            }
            b'{' => Kind::LBrace,
            b'}' => Kind::RBrace,
            b':' if bytes.get(cursor) == Some(&b':') => {
                cursor += 1;
                Kind::PathSep
            }
            b':' => Kind::Colon,
            b'.' => Kind::Dot,
            b'?' if bytes.get(cursor) == Some(&b'?') => {
                cursor += 1;
                Kind::Coalesce
            }
            b'?' => Kind::Question,
            b',' => Kind::Comma,
            b';' => Kind::Sep,
            b'+' => Kind::Plus,
            b'*' => Kind::Star,
            b'/' => Kind::Slash,
            b'-' | b'=' | b'!' | b'<' | b'>' | b'&' | b'|' => {
                let (next, pair, single) = match byte {
                    b'-' => (b'>', Kind::Arrow, Some(Kind::Minus)),
                    b'=' => (b'=', Kind::Eq, Some(Kind::Assign)),
                    b'!' => (b'=', Kind::Ne, Some(Kind::Bang)),
                    b'<' => (b'=', Kind::Le, Some(Kind::Lt)),
                    b'>' => (b'=', Kind::Ge, Some(Kind::Gt)),
                    b'&' => (b'&', Kind::And, None),
                    _ => (b'|', Kind::Or, None),
                };
                if bytes.get(cursor) == Some(&next) {
                    cursor += 1;
                    pair
                } else {
                    single.ok_or_else(|| {
                        error(
                            Span { start, end: cursor },
                            "expected doubled logical operator",
                        )
                    })?
                }
            }
            _ => {
                let end = start + source[start..].chars().next().unwrap().len_utf8();
                return Err(error(Span { start, end }, "unexpected character"));
            }
        };
        let span = Span { start, end: cursor };
        if tokens.len() == MAX_TOKENS {
            return Err(error(span, "token limit exceeded"));
        }
        tokens.push(Token {
            kind,
            text: if cat && kind == Kind::Name && &source[start..cursor] == "mraow" { "print" } else { &source[start..cursor] },
            span,
        });
    }
    tokens.push(Token {
        kind: Kind::Eof,
        text: "",
        span: Span {
            start: cursor,
            end: cursor,
        },
    });
    Ok(tokens)
}

pub(crate) type Name<'a> = (&'a str, Span);
#[derive(Clone, Copy)]
pub(crate) struct Reference<'a> {
    pub alias: Option<Name<'a>>,
    pub name: Name<'a>,
}

impl Reference<'_> {
    fn span(self) -> Span {
        self.alias
            .map_or(self.name.1, |alias| alias.1.through(self.name.1))
    }
}

pub(crate) struct Import<'a> {
    pub root: Name<'a>,
    pub path: Vec<Name<'a>>,
    pub alias: Name<'a>,
    pub span: Span,
}

pub(crate) type Block<'a> = Vec<Stmt<'a>>;

pub(crate) struct TypeSyntax<'a> {
    pub name: Reference<'a>,
    pub element: Option<Box<TypeSyntax<'a>>>,
    pub optional: bool,
}

pub(crate) struct Ast<'a> {
    pub functions: Vec<Function<'a>>,
    pub nominals: Vec<(Name<'a>, Nominal<'a>, bool)>,
    pub imports: Vec<Import<'a>>,
    pub token_count: usize,
}

pub(crate) enum Nominal<'a> {
    Record(Vec<(Name<'a>, bool, TypeSyntax<'a>)>),
    Enum(Vec<Name<'a>>),
    Foreign,
}

pub(crate) struct Function<'a> {
    pub public: bool,
    pub name: Name<'a>,
    pub params: Vec<(Name<'a>, TypeSyntax<'a>)>,
    pub result: Option<TypeSyntax<'a>>,
    pub body: Option<Block<'a>>,
    pub end: Span,
}

pub(crate) struct Stmt<'a> {
    pub kind: Statement<'a>,
    pub span: Span,
}

pub(crate) enum Statement<'a> {
    Bind(Name<'a>, bool, Option<TypeSyntax<'a>>, Expr<'a>),
    Assign(Expr<'a>, Expr<'a>),
    Return(Option<Expr<'a>>),
    Call(Expr<'a>),
    If(Expr<'a>, Block<'a>, Block<'a>),
    While(Expr<'a>, Block<'a>),
    Block(Block<'a>),
}

pub(crate) struct Expr<'a> {
    pub kind: Expression<'a>,
    pub span: Span,
    height: usize,
}

pub(crate) enum Expression<'a> {
    Null,
    Array(Vec<Expr<'a>>),
    Index(Box<Expr<'a>>, Box<Expr<'a>>),
    Member(Box<Expr<'a>>, Name<'a>),
    New(Reference<'a>, Vec<(Name<'a>, Expr<'a>)>),
    Int(&'a str),
    Float(&'a str),
    Bool(bool),
    String(String),
    Interpolation(Vec<Fragment<'a>>),
    Local(Name<'a>),
    Qualified(Reference<'a>),
    Call(Reference<'a>, Vec<Expr<'a>>),
    Group(Box<Expr<'a>>),
    Unary(Op, Box<Expr<'a>>),
    Binary(Op, Box<Expr<'a>>, Box<Expr<'a>>),
}

pub(crate) enum Fragment<'a> {
    Text(String),
    Binding(Name<'a>),
}

pub(crate) fn parse(source: &str) -> Result<Ast<'_>, Error> {
    parse_dialect(source, false)
}

pub(crate) fn parse_dialect(source: &str, cat: bool) -> Result<Ast<'_>, Error> {
    let mut parser = Parser {
        tokens: lex(source, cat)?,
        cursor: 0,
        cat,
    };
    let mut ast = Ast {
        functions: Vec::new(),
        nominals: Vec::new(),
        imports: Vec::new(),
        token_count: parser.tokens.len() - 1,
    };
    parser.separators();
    while parser.at(Kind::Import) {
        ast.imports.push(parser.import()?);
        parser.separators();
    }
    while !parser.at(Kind::Eof) {
        if parser.at(Kind::Import) {
            return Err(error(
                parser.current().span,
                "imports must precede declarations",
            ));
        }
        let public = parser.take(Kind::Pub);
        let native = parser.take(Kind::Extern);
        match parser.current().kind {
            Kind::Type if native => {
                parser.take(Kind::Type);
                let name = parser.name()?;
                parser.declaration_end()?;
                ast.nominals.push((name, Nominal::Foreign, public));
            }
            _ if native && public => {
                return Err(error(
                    parser.current().span,
                    "extern functions must be private",
                ));
            }
            Kind::Struct | Kind::Enum if !native => {
                let (name, nominal) = parser.nominal()?;
                ast.nominals.push((name, nominal, public));
            }
            _ => ast.functions.push(parser.function(public, native)?),
        }
        parser.separators();
    }
    Ok(ast)
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    cursor: usize,
    cat: bool,
}

impl<'a> Parser<'a> {
    fn current(&self) -> &Token<'a> {
        &self.tokens[self.cursor]
    }
    fn at(&self, kind: Kind) -> bool {
        self.current().kind == kind
    }
    fn take(&mut self, kind: Kind) -> bool {
        if !self.at(kind) {
            return false;
        }
        self.cursor += 1;
        true
    }
    fn expect(&mut self, kind: Kind, label: &str) -> Result<&Token<'a>, Error> {
        if !self.take(kind) {
            return Err(error(self.current().span, format!("expected {label}")));
        }
        Ok(&self.tokens[self.cursor - 1])
    }
    fn name(&mut self) -> Result<Name<'a>, Error> {
        let token = self.expect(Kind::Name, "an identifier")?;
        Ok((token.text, token.span))
    }
    fn import(&mut self) -> Result<Import<'a>, Error> {
        let start = self.expect(Kind::Import, "'import'")?.span;
        let root = self.name()?;
        if !matches!(root.0, "self" | "dep" | "std") {
            return Err(error(root.1, "expected import root self, dep or std"));
        }
        let mut path = Vec::new();
        let mut last_kind = Kind::Name;
        let max_components = crate::modules::MAX_PATH_COMPONENTS + usize::from(root.0 == "dep");
        while self.take(Kind::PathSep) {
            if path.len() == max_components {
                return Err(error(
                    self.current().span,
                    "import path has too many components",
                ));
            }
            let token = self.current();
            if !token
                .text
                .as_bytes()
                .first()
                .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
                || !token
                    .text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err(error(token.span, "expected an identifier in import path"));
            }
            last_kind = token.kind;
            path.push((token.text, token.span));
            self.cursor += 1;
        }
        if root.0 != "self" && path.is_empty() {
            return Err(error(root.1, "expected an import path"));
        }
        let alias = if self.take(Kind::As) {
            self.name()?
        } else {
            let alias = path.last().copied().unwrap_or(root);
            if last_kind != Kind::Name {
                return Err(error(
                    alias.1,
                    "reserved import alias; specify an alias with 'as'",
                ));
            }
            alias
        };
        let span = start.through(alias.1);
        if !self.at(Kind::Eof) && !self.take(Kind::Sep) && !self.take(Kind::Nl) {
            return Err(error(
                self.current().span,
                "expected a newline or ';' after import",
            ));
        }
        Ok(Import {
            root,
            path,
            alias,
            span,
        })
    }

    fn reference(&mut self, first: Name<'a>) -> Result<Reference<'a>, Error> {
        if self.take(Kind::PathSep) {
            Ok(Reference {
                alias: Some(first),
                name: self.name()?,
            })
        } else {
            Ok(Reference {
                alias: None,
                name: first,
            })
        }
    }

    fn ty(&mut self, depth: usize) -> Result<TypeSyntax<'a>, Error> {
        self.depth(depth)?;
        let first = self.name()?;
        let mut name = self.reference(first)?;
        if self.cat && name.alias.is_none() {
            name.name.0 = match name.name.0 {
                "paw" => "Int",
                "floof" => "Float",
                "ear" => "Bool",
                "whisker" => "String",
                _ => name.name.0,
            };
        }
        let element = if name.alias.is_none() && name.name.0 == "Array" {
            self.expect(Kind::Lt, "'<'")?;
            let element = self.ty(depth + 1)?;
            if self.at(Kind::Ge) {
                let token = &mut self.tokens[self.cursor];
                token.kind = Kind::Assign;
                token.span.start += 1;
                token.text = "=";
            } else {
                self.expect(Kind::Gt, "'>'")?;
            }
            Some(Box::new(element))
        } else {
            None
        };
        let optional = self.take(Kind::Question);
        if self.at(Kind::Coalesce) || self.at(Kind::Question) {
            return Err(error(
                self.current().span,
                "nested optionals are not supported",
            ));
        }
        Ok(TypeSyntax {
            name,
            element,
            optional,
        })
    }

    fn nominal(&mut self) -> Result<(Name<'a>, Nominal<'a>), Error> {
        let record = self.take(Kind::Struct);
        if !record {
            self.expect(Kind::Enum, "'enum'")?;
        }
        let name = self.name()?;
        self.newlines();
        self.expect(Kind::LBrace, "'{'")?;
        self.separators();
        let mut fields = Vec::new();
        let mut variants = Vec::new();
        while !self.take(Kind::RBrace) {
            if record {
                let mutable = self.take(Kind::Var);
                if !mutable {
                    self.expect(Kind::Let, "'let' or 'var'")?;
                }
                let field = self.name()?;
                self.expect(Kind::Colon, "':'")?;
                fields.push((field, mutable, self.ty(1)?));
            } else {
                variants.push(self.name()?);
            }
            self.terminator()?;
            self.separators();
        }
        Ok((
            name,
            if record {
                Nominal::Record(fields)
            } else {
                Nominal::Enum(variants)
            },
        ))
    }

    fn terminator(&mut self) -> Result<(), Error> {
        if self.take(Kind::Sep) || self.take(Kind::Nl) || self.at(Kind::RBrace) {
            Ok(())
        } else {
            Err(error(self.current().span, "expected a newline, ';' or '}'"))
        }
    }

    fn newlines(&mut self) {
        while self.take(Kind::Nl) {}
    }
    fn separators(&mut self) {
        while self.take(Kind::Nl) || self.take(Kind::Sep) {}
    }
    fn depth(&self, depth: usize) -> Result<(), Error> {
        if depth > MAX_DEPTH {
            return Err(error(self.current().span, "syntax nesting limit exceeded"));
        }
        Ok(())
    }
    fn declaration_end(&mut self) -> Result<(), Error> {
        if self.at(Kind::Eof) || self.take(Kind::Sep) || self.take(Kind::Nl) {
            Ok(())
        } else {
            Err(error(
                self.current().span,
                "expected a newline, ';' or end of source",
            ))
        }
    }

    fn function(&mut self, public: bool, native: bool) -> Result<Function<'a>, Error> {
        self.expect(Kind::Fn, "'fn'")?;
        let name = self.name()?;
        self.expect(Kind::LParen, "'('")?;
        let mut params = Vec::new();
        if !self.at(Kind::RParen) {
            loop {
                let name = self.name()?;
                self.expect(Kind::Colon, "':'")?;
                params.push((name, self.ty(1)?));
                if !self.take(Kind::Comma) {
                    break;
                }
            }
        }
        self.expect(Kind::RParen, "')'")?;
        let result = if self.take(Kind::Arrow) {
            Some(self.ty(1)?)
        } else {
            None
        };
        let body = if native {
            self.declaration_end()?;
            None
        } else {
            self.newlines();
            Some(self.block(1)?)
        };
        let end = self.tokens[self.cursor - 1].span;
        Ok(Function {
            public,
            name,
            params,
            result,
            body,
            end,
        })
    }
    fn block(&mut self, depth: usize) -> Result<Block<'a>, Error> {
        self.depth(depth)?;
        self.expect(Kind::LBrace, "'{'")?;
        self.separators();
        let mut body = Vec::new();
        while !self.take(Kind::RBrace) {
            body.push(self.statement(depth)?);
            self.separators();
        }
        Ok(body)
    }
    fn statement(&mut self, depth: usize) -> Result<Stmt<'a>, Error> {
        self.depth(depth)?;
        let span = self.current().span;
        let kind = match self.current().kind {
            Kind::If => {
                self.cursor += 1;
                let condition = self.expr(1, depth)?;
                self.newlines();
                let yes = self.block(depth + 1)?;
                self.newlines();
                let no = if self.take(Kind::Else) {
                    self.newlines();
                    if self.at(Kind::If) {
                        vec![self.statement(depth + 1)?]
                    } else {
                        self.block(depth + 1)?
                    }
                } else {
                    Vec::new()
                };
                return Ok(Stmt {
                    span,
                    kind: Statement::If(condition, yes, no),
                });
            }
            Kind::While => {
                self.cursor += 1;
                let condition = self.expr(1, depth)?;
                self.newlines();
                return Ok(Stmt {
                    span,
                    kind: Statement::While(condition, self.block(depth + 1)?),
                });
            }
            Kind::LBrace => {
                return Ok(Stmt {
                    span,
                    kind: Statement::Block(self.block(depth + 1)?),
                });
            }
            Kind::Let | Kind::Var => {
                let mutable = self.at(Kind::Var);
                self.cursor += 1;
                let name = self.name()?;
                let ty = if self.take(Kind::Colon) {
                    Some(self.ty(1)?)
                } else {
                    None
                };
                self.expect(Kind::Assign, "'='")?;
                Statement::Bind(name, mutable, ty, self.expr(1, depth)?)
            }
            Kind::Return => {
                self.cursor += 1;
                let value = match self.current().kind {
                    Kind::Sep | Kind::Nl | Kind::RBrace => None,
                    _ => Some(self.expr(1, depth)?),
                };
                Statement::Return(value)
            }
            Kind::Name
            | Kind::LParen
            | Kind::LBracket
            | Kind::New
            | Kind::String
            | Kind::Interpolation
            | Kind::Integer
            | Kind::Float
            | Kind::True
            | Kind::False
            | Kind::Null => {
                // Parse a postfix target or call, without accepting arbitrary
                // discarded expressions or assignment expressions.
                let target = self.expr(9, depth)?;
                if self.take(Kind::Assign) {
                    if !matches!(
                        target.kind,
                        Expression::Local(_) | Expression::Index(..) | Expression::Member(..)
                    ) {
                        return Err(error(target.span, "invalid assignment target"));
                    }
                    Statement::Assign(target, self.expr(1, depth)?)
                } else if matches!(target.kind, Expression::Call(..)) {
                    Statement::Call(target)
                } else {
                    let message = if matches!(target.kind, Expression::Local(_)) {
                        "expected '(' or '='"
                    } else {
                        "expected assignment or call"
                    };
                    return Err(error(target.span, message));
                }
            }
            _ => return Err(error(span, "expected a statement or '}'")),
        };
        self.terminator()?;
        Ok(Stmt { span, kind })
    }
    fn call(&mut self, name: Reference<'a>, depth: usize) -> Result<Expr<'a>, Error> {
        self.expect(Kind::LParen, "'(' or '='")?;
        let mut args = Vec::new();
        if !self.at(Kind::RParen) {
            loop {
                args.push(self.expr(1, depth + 1)?);
                if !self.take(Kind::Comma) {
                    break;
                }
            }
        }
        let end = self.expect(Kind::RParen, "')'")?.span;
        let height = 1 + args.iter().map(|arg| arg.height).max().unwrap_or(0);
        self.depth(depth + height - 1)?;
        Ok(Expr {
            kind: Expression::Call(name, args),
            span: name.span().through(end),
            height,
        })
    }
    fn prefix(&mut self, depth: usize) -> Result<Expr<'a>, Error> {
        let token = self.current();
        let span = token.span;
        let kind = token.kind;
        let value = token.text;
        if !matches!(
            kind,
            Kind::Integer
                | Kind::Float
                | Kind::True
                | Kind::False
                | Kind::String
                | Kind::Interpolation
                | Kind::Name
                | Kind::LParen
                | Kind::Minus
                | Kind::Bang
                | Kind::LBracket
                | Kind::New
                | Kind::Null
        ) {
            return Err(error(span, "expected an expression"));
        }
        self.cursor += 1;
        Ok(match kind {
            Kind::Name => {
                let name = self.reference((value, span))?;
                if self.at(Kind::LParen) {
                    self.call(name, depth)?
                } else {
                    Expr {
                        kind: if name.alias.is_some() {
                            Expression::Qualified(name)
                        } else {
                            Expression::Local(name.name)
                        },
                        span: name.span(),
                        height: 1,
                    }
                }
            }
            Kind::LBracket => {
                let mut args = Vec::new();
                if !self.at(Kind::RBracket) {
                    loop {
                        args.push(self.expr(1, depth + 1)?);
                        if !self.take(Kind::Comma) {
                            break;
                        }
                    }
                }
                let end = self.expect(Kind::RBracket, "']'")?.span;
                let height = 1 + args.iter().map(|arg| arg.height).max().unwrap_or(0);
                Expr {
                    kind: Expression::Array(args),
                    span: span.through(end),
                    height,
                }
            }
            Kind::New => {
                let first = self.name()?;
                let name = self.reference(first)?;
                self.expect(Kind::LParen, "'('")?;
                let mut args = Vec::new();
                if !self.at(Kind::RParen) {
                    loop {
                        let field = self.name()?;
                        self.expect(Kind::Colon, "':'")?;
                        args.push((field, self.expr(1, depth + 1)?));
                        if !self.take(Kind::Comma) {
                            break;
                        }
                    }
                }
                let end = self.expect(Kind::RParen, "')'")?.span;
                let height = 1 + args.iter().map(|(_, arg)| arg.height).max().unwrap_or(0);
                Expr {
                    kind: Expression::New(name, args),
                    span: span.through(end),
                    height,
                }
            }
            Kind::LParen => {
                let inner = self.expr(1, depth + 1)?;
                let end = self.expect(Kind::RParen, "')'")?.span;
                Expr {
                    height: inner.height + 1,
                    kind: Expression::Group(Box::new(inner)),
                    span: span.through(end),
                }
            }
            Kind::Minus | Kind::Bang => {
                let inner = self.expr(8, depth + 1)?;
                let op = if kind == Kind::Minus {
                    Op::Neg
                } else {
                    Op::Not
                };
                Expr {
                    height: inner.height + 1,
                    span: span.through(inner.span),
                    kind: Expression::Unary(op, Box::new(inner)),
                }
            }
            _ => {
                let kind = match kind {
                    Kind::Null => Expression::Null,
                    Kind::Integer => Expression::Int(value),
                    Kind::Float => Expression::Float(value),
                    Kind::True | Kind::False => Expression::Bool(kind == Kind::True),
                    Kind::String => Expression::String(decode(value)),
                    Kind::Interpolation => Expression::Interpolation(interpolation(value, span)?),
                    _ => Expression::Local((value, span)),
                };
                Expr {
                    kind,
                    span,
                    height: 1,
                }
            }
        })
    }
    fn expr(&mut self, min: u8, depth: usize) -> Result<Expr<'a>, Error> {
        self.depth(depth)?;
        let mut left = self.prefix(depth)?;
        self.depth(depth + left.height - 1)?;
        loop {
            let left_height = left.height;
            let left_span = left.span;
            if self.take(Kind::LBracket) {
                let index = self.expr(1, depth + 1)?;
                let end = self.expect(Kind::RBracket, "']'")?.span;
                let height = 1 + left_height.max(index.height);
                self.depth(depth + height - 1)?;
                left = Expr {
                    kind: Expression::Index(Box::new(left), Box::new(index)),
                    span: left_span.through(end),
                    height,
                };
            } else if self.take(Kind::Dot) {
                let name = self.name()?;
                let height = left_height + 1;
                self.depth(depth + height - 1)?;
                left = Expr {
                    kind: Expression::Member(Box::new(left), name),
                    span: left_span.through(name.1),
                    height,
                };
            } else {
                break;
            }
        }
        while let Some((precedence, op)) = binary(self.current().kind) {
            if precedence < min {
                break;
            }
            self.cursor += 1;
            let right = self.expr(precedence + u8::from(op != Op::Coalesce), depth + 1)?;
            let height = 1 + left.height.max(right.height);
            self.depth(depth + height - 1)?;
            left = Expr {
                height,
                span: left.span.through(right.span),
                kind: Expression::Binary(op, Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }
}

fn binary(kind: Kind) -> Option<(u8, Op)> {
    Some(match kind {
        Kind::Coalesce => (1, Op::Coalesce),
        Kind::Or => (2, Op::Or),
        Kind::And => (3, Op::And),
        Kind::Eq => (4, Op::Eq),
        Kind::Ne => (4, Op::Ne),
        Kind::Lt => (5, Op::Lt),
        Kind::Le => (5, Op::Le),
        Kind::Gt => (5, Op::Gt),
        Kind::Ge => (5, Op::Ge),
        Kind::Plus => (6, Op::Add),
        Kind::Minus => (6, Op::Sub),
        Kind::Star => (7, Op::Mul),
        Kind::Slash => (7, Op::Div),
        _ => return None,
    })
}

fn decode(text: &str) -> String {
    let mut result = String::new();
    let mut chars = text[1..text.len() - 1].chars();
    while let Some(ch) = chars.next() {
        result.push(if ch == '\\' {
            decode_escape(chars.next().expect("lexer checks escapes"))
        } else {
            ch
        });
    }
    result
}

fn interpolation(token: &str, span: Span) -> Result<Vec<Fragment<'_>>, Error> {
    let text = &token[2..token.len() - 1];
    let mut fragments = Vec::new();
    let mut pending = String::new();
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        let start = span.start + 2 + index;
        let brace = Span {
            start,
            end: start + 1,
        };
        match ch {
            '\\' => {
                let (_, escaped) = chars.next().expect("lexer checks escapes");
                pending.push(decode_escape(escaped));
            }
            '{' | '}' if chars.peek().is_some_and(|&(_, next)| next == ch) => {
                chars.next();
                pending.push(ch);
            }
            '{' => {
                let name_start = index + 1;
                let Some((_, first)) = chars.next() else {
                    return Err(error(brace, "unterminated interpolation placeholder"));
                };
                if !(first.is_ascii_alphabetic() || first == '_') {
                    return Err(error(
                        brace,
                        "expected an identifier in interpolation placeholder",
                    ));
                }
                while chars
                    .peek()
                    .is_some_and(|&(_, ch)| ch.is_ascii_alphanumeric() || ch == '_')
                {
                    chars.next();
                }
                let Some((end, '}')) = chars.next() else {
                    return Err(error(brace, "expected '}' after interpolation identifier"));
                };
                if !pending.is_empty() {
                    fragments.push(Fragment::Text(std::mem::take(&mut pending)));
                }
                fragments.push(Fragment::Binding((
                    &text[name_start..end],
                    Span {
                        start: start + 1,
                        end: span.start + 2 + end,
                    },
                )));
            }
            '}' => return Err(error(brace, "unmatched '}' in interpolation")),
            ch => pending.push(ch),
        }
    }
    if !pending.is_empty() {
        fragments.push(Fragment::Text(pending));
    }
    Ok(fragments)
}

fn decode_escape(escaped: char) -> char {
    match escaped {
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        escaped => escaped,
    }
}
