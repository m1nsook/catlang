#![forbid(unsafe_code)]

use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

use blackwall::{
    Category, Error, MAX_SOURCE_BYTES, Program, SourceId, compile_diagnostics,
    project::{self, Action, SourceFile},
};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    ExitCode::from(command(&args))
}

fn command(args: &[OsString]) -> u8 {
    let [action, filename] = args else {
        return usage();
    };
    let action = match action.to_str() {
        Some("run") => Action::Run,
        Some("check") => Action::Check,
        Some("lock") => Action::Lock,
        _ => return usage(),
    };
    let path = Path::new(filename);
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            report(format_args!("{}: Input: {error}", path.display()));
            return Category::Input.exit_code();
        }
    };
    if metadata.is_dir() {
        return match project::load(path, action) {
            Ok(project) if action == Action::Run => {
                run(path, &[], project.sources(), &project.program)
            }
            Ok(_) => 0,
            Err(failure) => diagnostics(path, &[], failure.sources(), &failure.errors),
        };
    }
    if action == Action::Lock || !metadata.is_file() {
        return diagnostic(
            path,
            &[],
            &[],
            &Error::new(
                Category::Input,
                Default::default(),
                if action == Action::Lock {
                    "lock requires a project directory"
                } else {
                    "expected a regular file or project directory"
                },
            ),
        );
    }
    let mut bytes = Vec::new();
    let input = File::open(path).and_then(|file| {
        file.take((MAX_SOURCE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
    });
    if let Err(error) = input {
        report(format_args!("{}: Input: {error}", path.display()));
        return Category::Input.exit_code();
    }
    match compile_diagnostics(&bytes) {
        Ok(program) if action == Action::Run => run(path, &bytes, &[], &program),
        Ok(_) => 0,
        Err(errors) => diagnostics(path, &bytes, &[], &errors),
    }
}

fn run(path: &Path, bytes: &[u8], files: &[SourceFile], program: &Program) -> u8 {
    let mut output = io::stdout().lock();
    if let Err(error) = program.run(&mut output) {
        return diagnostic(path, bytes, files, &error);
    }
    if let Err(error) = output.flush() {
        report(format_args!(
            "{}: Host: output failed: {error}",
            path.display()
        ));
        return Category::Host.exit_code();
    }
    0
}

fn diagnostics(path: &Path, bytes: &[u8], files: &[SourceFile], errors: &[Error]) -> u8 {
    errors
        .iter()
        .map(|error| diagnostic(path, bytes, files, error))
        .max()
        .unwrap_or_else(|| Category::Internal.exit_code())
}

fn diagnostic(path: &Path, bytes: &[u8], files: &[SourceFile], error: &Error) -> u8 {
    let source_file = |id: Option<SourceId>| {
        id.and_then(|id| files.get(id.index()))
            .map_or((path, bytes), |file| (Path::new(&file.path), file.bytes()))
    };
    let position = |id, span: blackwall::Span| {
        let (path, bytes) = source_file(id);
        let (line, column) = span.line_column(valid_prefix(bytes));
        format!("{}:{line}:{column}", path.display())
    };
    let source = valid_prefix(source_file(error.source).1);
    report(format_args!(
        "{}: {error} [{}]",
        position(error.source, error.span),
        error.category.code()
    ));
    if let (Some(prefix), Some(marked)) = (
        source.get(..error.span.start),
        source.get(error.span.start..error.span.end),
    ) {
        let line_prefix = prefix.rsplit_once('\n').map_or(prefix, |(_, tail)| tail);
        let line_suffix = source[error.span.start..].split('\n').next().unwrap_or("");
        // Bound the excerpt while keeping byte cuts on character boundaries.
        let start = line_prefix
            .char_indices()
            .rev()
            .nth(59)
            .map_or(0, |(offset, _)| offset);
        let left = &line_prefix[start..];
        let right = line_suffix.trim_end_matches('\r');
        let end = right
            .char_indices()
            .nth(80)
            .map_or(right.len(), |(offset, _)| offset);
        let leading = if start == 0 { "" } else { "…" };
        let trailing = if end == right.len() { "" } else { "…" };
        let excerpt: String = left
            .chars()
            .chain(right[..end].chars())
            .map(|ch| {
                if ch.is_control() && ch != '\t' {
                    '�'
                } else {
                    ch
                }
            })
            .collect();
        let caret_prefix: String = left
            .chars()
            .map(|ch| if ch == '\t' { '\t' } else { ' ' })
            .collect();
        let width = marked
            .chars()
            .take(80)
            .take_while(|ch| !matches!(ch, '\n' | '\r'))
            .count()
            .max(1);
        let pad = if leading.is_empty() { "" } else { " " };
        report(format_args!("  | {leading}{excerpt}{trailing}"));
        report(format_args!("  | {pad}{caret_prefix}{}", "^".repeat(width)));
    }
    if let Some(span) = error.related {
        report(format_args!(
            "  previous declaration at {}",
            position(error.related_source.or(error.source), span)
        ));
    }
    for frame in &error.frames {
        report(format_args!(
            "  in {} at {}",
            frame.function,
            position(frame.source, frame.span)
        ));
    }
    for note in &error.notes {
        report(format_args!("  {note}"));
    }
    error.category.exit_code()
}

fn valid_prefix(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap_or_else(|utf8| {
        std::str::from_utf8(&bytes[..utf8.valid_up_to()]).expect("valid UTF-8 prefix")
    })
}

fn usage() -> u8 {
    report(format_args!(
        "usage: bwc <check|run> FILE|DIR; bwc lock DIR"
    ));
    Category::Input.exit_code()
}

fn report(message: std::fmt::Arguments<'_>) {
    let _ = writeln!(io::stderr().lock(), "{message}");
}
