use std::{env, fs, io, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd] if cmd == "--version" || cmd == "-V" => {
            println!("CatLang {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [] => { help(); ExitCode::SUCCESS }
        [cmd] if cmd == "--help" || cmd == "-h" => { help(); ExitCode::SUCCESS }
        [cmd, file] if ["run", "check", "run-vm", "check-vm"].contains(&cmd.as_str()) => {
            let source = match fs::read_to_string(file) {
                Ok(s) => s,
                Err(e) => { eprintln!("{file}: {e}"); return ExitCode::FAILURE; }
            };
            let result = match cmd.as_str() {
                "run" => catlang::execute(&source, &mut io::stdout().lock()),
                "run-vm" => catlang::execute_vm(&source, &mut io::stdout().lock()),
                "check-vm" => catlang::compile_vm(&source).map(|_| ()),
                _ => catlang::parse(&source).map(|_| ()),
            };
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => { eprintln!("{file}:{e}"); ExitCode::FAILURE }
            }
        }
        _ => { help(); ExitCode::from(2) }
    }
}

fn help() {
    println!("CatLang {}\nUsage: catlang run <file.cat> | check <file.cat> | run-vm <file.cat> | check-vm <file.cat> | --version", env!("CARGO_PKG_VERSION"));
}
