# ADR-0004 — Execution model and initial backend

Status: Accepted for initial development; experimental validation pending
Date: 28 November 2026

## Context

Blackwall must execute independently of any game or existing scripting language. It should support both standalone programs and native embedding with useful diagnostics, predictable semantics, low deployment burden and explicit host access. ADR-0003 selects Rust. The 2027 operational milestone calls for a small executable vertical slice, not a production-grade optimizing runtime.

## Decision

Start with a custom compiler targeting typed, stack-oriented bytecode executed by a Rust interpreter. Use an internal executable instruction representation first; do not freeze a binary format, public opcode ABI or artifact extension until the instruction semantics and verifier are understood. Compile from a semantically checked representation, not directly from syntax in a way that couples language semantics to the instruction set.

Standalone execution and embedding should use the same execution engine and semantic contracts. The CLI will be an ordinary host. Compile source in-process for the initial run path; external bytecode loading is deferred until validation, versioning and resource limits are implemented. A future file format is optional, not necessary for the first program.

This selection establishes the initial implementation strategy, not a permanent mandate. Register-oriented bytecode, WebAssembly, native AOT and JIT remain alternatives. Do not build several production backends simultaneously. An AST evaluator may serve as a small independent test oracle where justified, not a mandatory product component.

## Alternatives and evidence

- AST interpretation: lowest initial infrastructure, but less direct control of an executable instruction stream. Useful as a test oracle.
- Stack bytecode: simpler temporary value handling and initial code generation; potentially higher dispatch count and stack traffic. Chosen to reduce initial implementation and verification scope.
- Register bytecode: Lua demonstrates a practical register architecture. Fewer dispatches may matter, but operand encoding, virtual register assignment and validation complicate the first backend. Measure before switching.
- WebAssembly: existing validation and execution engines, portable modules, resource control mechanisms. Host objects, marshalling, language-specific memory and embedding footprint still require evaluation. Wasmtime documents that fuel and epoch interruption do not interrupt a guest blocked inside a host call.
- Native AOT/JIT: performance potential, but code generation, platform support, precise failure semantics, runtime safety and diagnostics raise initial cost. LLVM IR has its own undefined behavior and poison semantics that require careful lowering.
- Source transpilation: inherits another language's runtime and semantic constraints; rejected as the initial route.

Sources (consulted 28 November 2026):
- Lua, About: https://www.lua.org/about.html
- Luau, Performance: https://luau.org/performance/
- Robert Nystrom, A Bytecode Virtual Machine: https://craftinginterpreters.com/a-bytecode-virtual-machine.html
- Wasmtime, Config documentation: https://docs.wasmtime.dev/api/wasmtime/struct.Config.html
- LLVM, IR Undefined Behavior Manual: https://llvm.org/docs/UndefinedBehavior.html
- Wren, Embedding: https://wren.io/embedding/

These are documented precedents, not Blackwall benchmark results.

## Invariants and boundary conditions

- Source semantics are normative; optimization must not change observable behavior.
- Checked arithmetic, evaluation order, failure semantics and type representation must be specified separately.
- Instructions have defined operand and stack effects; control-flow joins must agree on stack shape and types.
- Call frames, local slots, return values, stack depth, recursion and resource limits require explicit contracts.
- Source locations survive lowering for errors and stack traces.
- Invalid instruction streams must never be executed as trusted input. Before external loading, verify decoding, version, bounds, branch targets, stack and type effects, imports and resource constraints.
- Instruction accounting can bound guest computation but not guarantee wall-clock limits or stop arbitrary native callbacks. Host APIs need independent restrictions. No sandbox-security claim is made.
- Keep foreign object management and memory strategy independent of this decision. Do not use Rust references as guest object identity without a validated lifetime model.

## Validation

See [execution experiments](../research/execution-model.md). Run equivalent tests for correctness and diagnostic locations, then compare stack and register prototypes and a WebAssembly candidate where justified. Reconsider if results show unacceptable embedding footprint, execution latency, implementation complexity or safety limitations. Do not interpret synthetic benchmark throughput as a game frame-time guarantee.

No opcode set, implementation, benchmark or binary format has been validated yet.
