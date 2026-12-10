//! Independent CatLang frontend and reference interpreter.
mod lexer;
mod parser;
mod runtime;

pub use lexer::{Error, Span};
pub use parser::{parse, Program};
pub use runtime::{run, Value};

pub fn execute(source: &str, output: &mut impl std::io::Write) -> Result<(), Error> {
    let program = parse(source)?;
    run(&program, output)
}
