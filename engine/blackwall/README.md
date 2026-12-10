# Blackwall

Blackwall is an independent, general-purpose programming language and toolchain with an experimental compiler and interpreter.

- Source extension: `.bw`
- Compiler: `bwc`
- Development started: 28 November 2026
- Goal: an operational language implementation during 2027, without a fixed release deadline
- Target: cross-platform, open-source development

## Scope

This repository establishes the language, compiler, execution model, standard library, tooling and general-purpose interoperability foundation. The planned Cyberpunk 2077 SDK will be developed in a separate repository as the first major integration. Game-specific functionality and dependencies do not belong here.

## Quick start

Install [rustup](https://rustup.rs/) and the platform linker required by Rust. The
repository selects Rust 1.100.1 with rustfmt and Clippy via
[`rust-toolchain.toml`](rust-toolchain.toml). From the checkout root:

```sh
cargo run --locked --bin bwc -- check examples/hello.bw
cargo run --locked --release --bin bwc -- run examples/hello.bw
```

`check` succeeds silently. `run` prints:

```text
Blackwall
3
```

To put `bwc` on your Cargo bin path, run `cargo install --locked --path .`.
The full M1 example runs with
`cargo run --locked --release --bin bwc -- run examples/m1.bw`.
It demonstrates arrays, records, enums, optionals and a collectible reference cycle.
The M1 scalar example runs with
`cargo run --locked --release --bin bwc -- run examples/m1-scalars.bw`.
It demonstrates contextual numeric literals, checked conversion and interpolation.
See the [grammar](docs/specification/grammar-v0.md) for supported constructs and
the [implementation contract](docs/implementation/first-executable.md) for
diagnostics, exit codes and execution limits.

## Work with multiple files

Pass a project directory to `bwc`. Its `Blackwall.toml` declares the project
kind and any local dependencies. Applications start at `src/main.bw`.
Libraries start at `src/lib.bw` and support `check` and `lock`.

```sh
cargo run --locked --bin bwc -- check examples/m2-project
cargo run --locked --release --bin bwc -- run examples/m2-project
```

The application prints `Bolts: 10`. It imports a local module, a local
library, and the compiler's bundled math module. The example passes a mutable
record through the library and reads the update through an optional array
element. See the [example entry point](examples/m2-project/src/main.bw).

Run `bwc lock DIR` after changing a manifest or any reachable source file.
Commit `Blackwall.lock` with the project to share the same dependency graph
and raw input hashes. Both `check` and `run` require a current lock for
directory projects. Blackwall resolves projects offline, and the math and
logic modules ship as ordinary [Blackwall source](stdlib).

## Project documents

The [GitHub Wiki](https://github.com/m1nsook/Blackwall/wiki) is generated from `docs/` on `main`. Edit canonical documentation in the repository, not the generated wiki. The workflow mirrors generated pages (including Home and sidebar), removes obsolete wiki paths, and validates supported relative Markdown links before publication.

- [Language design charter](docs/vision.md)
- [Initial language slice](docs/specification/initial-language.md)
- [Initial grammar](docs/specification/grammar-v0.md)
- [M1 language expansion specification](docs/specification/language-m1.md)
- [M1 managed heap contract](docs/implementation/managed-heap-m1.md)
- [M1 acceptance gates](docs/implementation/m1-acceptance.md)
- [M2 modules and visibility](docs/specification/modules-m2.md)
- [M2 local packages and lockfiles](docs/implementation/packages-m2.md)
- [M2 acceptance gates](docs/implementation/m2-acceptance.md)
- [M3 native interoperability](docs/specification/embedding-m3.md)
- [M3 persistent runtime and experimental C ABI](docs/implementation/native-abi-m3.md)
- [M3 acceptance gates](docs/implementation/m3-acceptance.md)
- [Rust, C and C++ embedding guide](docs/implementation/embedding-guide.md)
- [First executable milestone](docs/implementation/first-executable.md)
- [Active development plan](PLANS.md)
- [Engineering instructions](AGENTS.md)
- [Development roadmap](docs/roadmap.md)
- [Architecture decisions](docs/decisions/README.md)
- [Research and feasibility plan](docs/research/README.md)

## Development principles

Research before implementation. Document significant architectural decisions and alternatives. Verify assumptions through experiments and automated tests. Rust is selected as the primary implementation language. The initial execution backend is a Rust stack-oriented bytecode interpreter ([ADR-0004](docs/decisions/0004-execution-model.md)); its validation remains open. Ordinary memory will be managed automatically, with a tracing collector candidate and separate resource lifetime contracts ([ADR-0006](docs/decisions/0006-memory-management.md)). See [ADR-0003](docs/decisions/0003-technology-stack.md).

## Repository workflow

- `main`: reviewed, stable project state.
- `research/*`: isolated research and feasibility work.
- `feature/*`: individual implementation or documentation changes.
- `fix/*`: corrections.

Use issues to track research questions, architectural decisions, implementation tasks and bugs. Group related work into coherent milestone PRs with focused commits. Use main as the base unless an active integration branch is documented. Review changes and applicable checks before merging.

## Status

M0 implements the first executable language slice. M1 implements scalar types, interpolation, optionals, arrays, nominal structs and enums, and tracing collection. M0 and M1 are merged and reviewed. M2 adds explicit modules, local packages, lockfiles and project commands. M2 is merged and reviewed. M3 adds an experimental Rust embedding interface and C ABI. Milestone acceptance is in progress. See [PLANS.md](PLANS.md) for observed validation results and remaining work. Licensed under MIT OR Apache-2.0.

## License

Blackwall is licensed under either the [MIT License](LICENSE-MIT) or [Apache License, Version 2.0](LICENSE-APACHE), at your option. See [contribution guidance](CONTRIBUTING.md) and [ADR-0014](docs/decisions/0014-licensing.md).
