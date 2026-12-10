# ADR-0003 — Implementation language and technology stack

Status: Accepted for initial development
Date: 28 November 2026

## Context

Blackwall needs a cross-platform compiler and toolchain, an independently distributable execution environment, strong implementation-level safety, and an eventual native embedding interface. Developer usability and predictable behavior are product priorities. The owner accepted the proposed technology stack. This decision is about implementation technology, not Blackwall's own language semantics.

## Alternatives

- Rust: native binaries, ownership-based memory safety in safe code, expressive data modeling, integrated Cargo tooling, explicit unsafe boundaries for FFI. Costs include learning complexity and careful design of shared runtime object graphs.
- C++: mature native tooling and direct C++ ecosystem integration; memory safety and undefined behavior require additional engineering discipline.
- C#: productive managed implementation, with self-contained and Native AOT deployment options. Native AOT has restrictions and a different hosting model; these would need validation for an embedded runtime.
- Other candidates, including C, Zig, Go and TypeScript, remain possible for specific tools or experiments but are not necessary as additional core implementation languages.

## Decision

Use Rust as the primary implementation language for the compiler (bwc), runtime and execution backend implementation, formatter, package manager and language server. Use Cargo for Rust builds and testing. Implement portable standard library functionality in Blackwall where practical once it can execute; provide native primitives in Rust as needed.

Use TypeScript for future VS Code integration. Investigate a C-compatible ABI as the preferred host interface; the actual ABI and safety contracts remain subject to ADR-0009. The separate Cyberpunk SDK may choose Rust, C++ or a combination on its own evidence. No game-specific dependency enters the core repository.

Do not introduce a direct LLVM dependency initially. This does not prohibit LLVM as an underlying Rust compiler backend. Custom VM, WebAssembly, native compilation and other execution strategies remain open under ADR-0004. Memory management, concurrency, IR and the type system remain separate decisions.

## Rationale and sources

Rust supports native library and executable outputs, safe-code ownership guarantees and explicit FFI boundaries. Cargo supplies an integrated build and test workflow. These properties align with the proposed compact, maintainable, embeddable toolchain. C# Native AOT and C++ are credible alternatives; the preference for Rust is qualitative, not a measured performance claim.

- Rust ownership: https://doc.rust-lang.org/book/ch04-00-understanding-ownership.html
- Rust linkage: https://doc.rust-lang.org/reference/linkage.html
- Rust FFI: https://doc.rust-lang.org/nomicon/ffi.html
- Cargo: https://doc.rust-lang.org/cargo/
- .NET Native AOT: https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/

## Consequences and validation

Prefer safe Rust; isolate and document unsafe operations, with explicit invariants and targeted tests. Rust safety does not prove Blackwall's type system, garbage collector, foreign object lifetimes or security isolation. No comparative benchmark or native integration prototype has yet been executed. Keep dependencies minimal and evaluate their licensing and maintenance.

Before stabilizing the architecture, demonstrate standalone distribution, cross-platform builds, representative compiler data structures, native calls and callbacks, failure containment and runtime shutdown. Record toolchain versions, commands, results and limitations. Reconsider this choice if measurements expose unacceptable footprint, integration constraints, maintainability or performance. Exact Rust edition, minimum supported Rust version, dependencies and workspace layout are deferred until implementation planning.

## Scope

This ADR authorizes the technology direction, not production implementation or an SDK repository. No compiler, runtime or API is claimed to exist yet.
