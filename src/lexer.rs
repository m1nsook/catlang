use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub span: Option<Span>,
    pub message: String,
}

impl Error {
    pub(crate) fn at(span: Span, message: impl Into<String>) -> Self {
        Self { span: Some(span), message: message.into() }
    }
    pub(crate) fn runtime(message: impl Into<String>) -> Self {
        Self { span: None, message: message.into() }
    }
    pub(crate) fn locate(mut self, span: Span) -> Self {
        if self.span.is_none() { self.span = Some(span); }
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(span) = self.span {
            write!(f, "{}:{}: {}", span.line, span.column, self.message)
        } else {
            write!(f, "{}", self.message)
        }
    }
}
impl std::error::Error for Error {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Name(String), Quoted(String), Int(i64), Str(String),
    Symbol(String), Eof,
}
#[derive(Clone, Debug)]
pub(crate) struct Token { pub kind: Kind, pub span: Span }

pub(crate) fn lex(source: &str) -> Result<Vec<Token>, Error> {
    let mut l = Lexer { chars: source.chars().peekable(), line: 1, column: 1 };
    let mut out = Vec::new();
    while let Some(c) = l.chars.peek().copied() {
        let span = l.span();
        if c.is_whitespace() { l.bump(); continue; }
        if c == '#' {
            while let Some(x) = l.bump() { if x == '\n' { break; } }
            continue;
        }
        let kind = match c {
            '0'..='9' => {
                let text = l.take_while(|x| x.is_ascii_digit());
                Kind::Int(text.parse().map_err(|_| Error::at(span, "integer literal out of range"))?)
            }
            '"' | '\'' => {
                l.bump();
                let mut value = String::new();
                loop {
                    match l.bump() {
                        Some(x) if x == c => break,
                        Some('\\') => match l.bump() {
                            Some('n') => value.push('\n'),
                            Some('r') => value.push('\r'),
                            Some('t') => value.push('\t'),
                            Some('\\') => value.push('\\'),
                            Some('"') => value.push('"'),
                            Some('\'') => value.push('\''),
                            _ => return Err(Error::at(span, "invalid string escape")),
                        },
                        Some('\n') | None => return Err(Error::at(span, "unterminated string")),
                        Some(x) => value.push(x),
                    }
                }
                Kind::Str(value)
            }
            '\x60' => {
                l.bump();
                let name = l.take_while(is_ident_continue);
                if !name.chars().next().is_some_and(is_ident_start) || l.bump() != Some('\x60') {
                    return Err(Error::at(span, "expected identifier between backticks"));
                }
                Kind::Quoted(name)
            }
            x if is_ident_start(x) => Kind::Name(l.take_while(is_ident_continue)),
            x if "{}()[];,+-*/%=!<>".contains(x) => {
                l.bump();
                let mut op = x.to_string();
                if let Some(y) = l.chars.peek().copied() {
                    if (y == '=' && "=!<>+-*/%".contains(x)) || (x == '/' && y == '/') {
                        op.push(l.bump().unwrap());
                    }
                }
                Kind::Symbol(op)
            }
            _ => return Err(Error::at(span, format!("unexpected character {c:?}"))),
        };
        out.push(Token { kind, span });
    }
    out.push(Token { kind: Kind::Eof, span: l.span() });
    Ok(out)
}

fn is_ident_start(c: char) -> bool { c == '_' || c.is_alphabetic() }
fn is_ident_continue(c: char) -> bool { is_ident_start(c) || c.is_alphanumeric() }

struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    line: usize,
    column: usize,
}
impl Lexer<'_> {
    fn span(&self) -> Span { Span { line: self.line, column: self.column } }
    fn bump(&mut self) -> Option<char> {
        let c = self.chars.next()?;
        if c == '\n' { self.line += 1; self.column = 1; } else { self.column += 1; }
        Some(c)
    }
    fn take_while(&mut self, pred: impl Fn(char) -> bool) -> String {
        let mut result = String::new();
        while self.chars.peek().copied().is_some_and(&pred) {
            result.push(self.bump().unwrap());
        }
        result
    }
}
