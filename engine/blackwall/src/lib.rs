#![forbid(unsafe_code)]

mod bytecode;
mod hir;
mod modules;
mod numeric;
pub mod project;
mod syntax;
mod types;
mod vm;

use std::{fmt, io::Write, sync::Arc};
pub use vm::{Frame, Limits, Runtime, State, embed};

pub const MAX_SOURCE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceId(u16);

impl SourceId {
    fn from_index(index: usize) -> Self {
        Self(u16::try_from(index).expect("project module limit fits in a source ID"))
    }

    /// Index in the source list returned with the project compilation.
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    fn through(self, end: Self) -> Self {
        Self {
            start: self.start,
            end: end.end,
        }
    }

    pub fn line_column(self, source: &str) -> (usize, usize) {
        let prefix = source.get(..self.start).unwrap_or(source);
        let (line, column) = prefix
            .rsplit_once('\n')
            .map_or((1, prefix), |(head, tail)| {
                (2 + head.bytes().filter(|&byte| byte == b'\n').count(), tail)
            });
        (line, 1 + column.chars().count())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Input,
    Syntax,
    Semantic,
    Trap,
    Host,
    Internal,
}

impl Category {
    pub fn code(self) -> &'static str {
        match self {
            Self::Input => "BW001",
            Self::Syntax => "BW002",
            Self::Semantic => "BW003",
            Self::Trap => "BW004",
            Self::Host => "BW005",
            Self::Internal => "BW006",
        }
    }

    pub fn exit_code(self) -> u8 {
        match self {
            Self::Syntax | Self::Semantic => 1,
            Self::Input | Self::Host => 2,
            Self::Trap => 3,
            Self::Internal => 4,
        }
    }
}

#[derive(Debug)]
pub struct Error {
    pub category: Category,
    pub span: Span,
    pub message: String,
    pub related: Option<Span>,
    pub source: Option<SourceId>,
    pub related_source: Option<SourceId>,
    pub notes: Box<[String]>,
    pub frames: Vec<Frame>,
}

impl Error {
    fn in_source(mut self, source: Option<SourceId>) -> Self {
        self.source = source;
        if self.related.is_some() {
            self.related_source = self.related_source.or(source);
        }
        self
    }

    pub fn new(category: Category, span: Span, message: impl Into<String>) -> Self {
        Self {
            category,
            span,
            message: message.into(),
            related: None,
            source: None,
            related_source: None,
            notes: Box::default(),
            frames: Vec::new(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.category, self.message)
    }
}

impl std::error::Error for Error {}

/// An internally verified program. Its representation is private.
#[derive(Clone)]
pub struct Program(Arc<bytecode::Module>, u32);

pub fn compile(bytes: &[u8]) -> Result<Program, Error> {
    compile_diagnostics(bytes).map_err(|errors| {
        errors
            .into_iter()
            .next()
            .expect("compilation errors are nonempty")
    })
}

/// Reports up to 100 independent errors, in source order within each pass.
/// Lexing and parsing report the first fatal error.
pub fn compile_diagnostics(bytes: &[u8]) -> Result<Program, Vec<Error>> {
    compile_mode(bytes, true, false)
}

/// Compiles a single source file without an application entry point.
pub fn compile_library(bytes: &[u8]) -> Result<Program, Vec<Error>> {
    compile_mode(bytes, false, false)
}

/// Compile the experimental explicitly typed CatLang dialect without translating source text.
pub fn compile_catlang(bytes: &[u8]) -> Result<Program, Vec<Error>> {
    compile_mode(bytes, true, true)
}

fn compile_mode(bytes: &[u8], app: bool, cat: bool) -> Result<Program, Vec<Error>> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(vec![Error::new(
            Category::Input,
            Span::default(),
            "source exceeds 1 MiB",
        )]);
    }
    let source = utf8(bytes).map_err(|error| vec![error])?;
    compiler_worker(|| compile_source(source, app, cat))
}

fn utf8(bytes: &[u8]) -> Result<&str, Error> {
    std::str::from_utf8(bytes).map_err(|error| {
        let start = error.valid_up_to();
        Error::new(
            Category::Input,
            Span {
                start,
                end: start + error.error_len().unwrap_or(bytes.len() - start),
            },
            "source is not valid UTF-8",
        )
    })
}

fn compiler_worker<T: Send, E: From<Vec<Error>> + Send>(
    task: impl FnOnce() -> Result<T, E> + Send,
) -> Result<T, E> {
    // The parser bounds both nesting and AST height. Give the recursive
    // frontend a known stack reserve independent of the embedding thread,
    // particularly for debug builds on hosts with small default stacks.
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("blackwall-compiler".into())
            .stack_size(8 * 1024 * 1024)
            .spawn_scoped(scope, task)
            .map_err(|error| {
                vec![Error::new(
                    Category::Host,
                    Span::default(),
                    format!("could not start compiler: {error}"),
                )]
            })?;
        worker.join().map_err(|_| {
            vec![Error::new(
                Category::Internal,
                Span::default(),
                "compiler thread failed",
            )]
        })?
    })
}

fn compile_source(source: &str, app: bool, cat: bool) -> Result<Program, Vec<Error>> {
    let ast = syntax::parse_dialect(source, cat).map_err(|error| vec![error])?;
    if let Some(import) = ast.imports.first() {
        return Err(vec![Error::new(
            Category::Semantic,
            import.span,
            "imports require a project directory; use bwc check DIR or bwc run DIR",
        )]);
    }
    compile_units(
        &[modules::Unit {
            ast,
            aliases: Default::default(),
            prefix: String::new(),
            package: ".",
            module: "",
        }],
        app.then_some(0),
        false,
    )
}

fn compile_units(
    units: &[modules::Unit<'_>],
    entry: Option<usize>,
    project: bool,
) -> Result<Program, Vec<Error>> {
    let hir = hir::check(units, entry, project)?;
    let module = bytecode::lower(hir, if project { units.len() } else { 0 });
    bytecode::verify(&module).map_err(|error| vec![error])?;
    let image = embed::next_image().map_err(|error| vec![error])?;
    Ok(Program(Arc::new(module), image))
}

impl Program {
    pub fn run(&self, output: &mut impl Write) -> Result<(), Error> {
        Runtime::new(self, Limits::default()).invoke(output)
    }
}
