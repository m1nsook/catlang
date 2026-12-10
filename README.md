# CatLang

**Statically adorable. Dynamically typed.**

An independent cat-themed programming language, inspired by Python and Nim.
CatLang 0.3.0 is a Rust reference interpreter with its own lexer, parser, AST,
values and execution semantics. No Python installation or Python libraries
are required. This is a new experimental language, not a production release.

```cat
meow greet(name) {
    purr "Meow, " + name + "!";
}
mraow(greet("world"));
```

## Build and run

Developers need a Rust toolchain (Rust 1.100+). The built executable does not
require Rust or Python.

```sh
cargo build --release --locked
cargo run -- run examples/hello.cat
cargo run -- check examples/fizzbuzz.cat
cargo test --locked
```

The executable is in target/release/catlang (catlang.exe on Windows).
CI builds and uploads platform executables for Windows, Linux and macOS.

## Blackwall consolidation

CatLang is the successor to [Blackwall](https://github.com/m1nsook/Blackwall).
The independent Blackwall compiler/runtime is now vendored in
`engine/blackwall` as the migration baseline. CatLang's existing reference
interpreter remains operational while the verified bytecode, managed heap,
module resolver and native embedding infrastructure are adapted.

The complete upstream snapshot is tracked directly in this repository. No submodule checkout or access to the archived repository is required. To test the migration baseline:

```sh
cd engine/blackwall
cargo test --locked --workspace
```

The experimental typed VM mode now uses the vendored compiler and verified bytecode directly. The dynamic reference interpreter remains the default. See [consolidation plan](docs/consolidation.md)
and [CatImGui acceptance target](docs/catimgui.md).

## Experimental bytecode mode

```sh
cargo run --locked -- run-vm examples/typed.cat
cargo run --locked -- check-vm examples/typed.cat
```

Typed VM programs use explicit function signatures, a main entry point and
kitten mutable bindings. See [VM mode](docs/vm-mode.md) for limitations.
The two execution modes are intentionally explicit.

## Architecture

Source → native lexer → recursive statement parser and Pratt expression parser
→ independent CatLang AST → reference interpreter.

The VM uses the vendored Blackwall engine and its locked Rust dependencies. The interpreter is
not the planned bytecode VM; it serves as a semantic reference for that VM.
See [language specification](docs/language.md).

## Migration

The earlier Python-backed prototype is preserved on the
[legacy/python-prototype branch](https://github.com/m1nsook/catlang/tree/legacy/python-prototype).
Version 0.2.0 is intentionally not source-compatible with all prototype
features. Imports, classes, exceptions, generators, async, decorators,
interpolation and type annotations are not implemented yet.
No Discord library or Python bridge is included.

## Roadmap

- Native bytecode, verification, serialization and stack VM.
- Modules, lexical closures, classes, heap values and memory management.
- Static types and inference, exceptions, async runtime and native libraries.
- Discord gateway/REST library, TLS, databases and project tooling.
- Optional Python bridge and native compiler backend.

CatLang is experimental and executes trusted code only; it is not a sandbox.
