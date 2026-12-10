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


/// Compile original CatLang source into the inherited verified bytecode format.
/// This explicitly typed mode is experimental and does not replace dynamic execution.
pub fn compile_vm(source: &str) -> Result<blackwall::Program, Error> {
    blackwall::compile_catlang(source.as_bytes()).map_err(|errors| {
        let error = errors.into_iter().next().expect("compiler returned no diagnostics");
        vm_error(source, error)
    })
}

pub fn execute_vm(source: &str, output: &mut impl std::io::Write) -> Result<(), Error> {
    compile_vm(source)?.run(output).map_err(|error| vm_error(source, error))
}

fn vm_error(source: &str, error: blackwall::Error) -> Error {
    let (line, column) = error.span.line_column(source);
    Error::at(Span { line, column }, format!("VM {:?}: {}", error.category, error.message))
}
