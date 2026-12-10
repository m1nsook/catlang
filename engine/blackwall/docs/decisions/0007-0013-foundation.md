# Remaining initial foundation decisions

Date: 28 November 2026
All decisions below are accepted as initial engineering directions under delegated authority; validation is pending. Public interfaces and full language features remain deferred where indicated. This grouped record complements ADR-0003 through ADR-0006 and the initial language specification.

## ADR-0001 — Identity and audience

Select an independent general-purpose language with readable syntax, predictable semantics and native application extensibility as a design focus. Standalone tools and an unrelated reference host must be demonstrated before SDK-specific design is relied on. Lua, Luau, AngelScript and Wren already address related needs; novelty is not assumed. Validate developer experience with representative tasks and compare setup, annotations, diagnostics and integration friction. Reconsider specialization if it fails to provide measurable value.

## ADR-0002 — Principles and minimum executable slice

Select a narrow but complete vertical slice rather than implementing broad syntax without execution. Normative initial behavior lives in the initial language and grammar documents. Correctness, diagnostics, host independence and usability precede optimization. First milestone requires actual source-to-execution, negative tests and bounded runtime failure. It does not require a package registry, full GC, FFI, editor plugin or game integration.

## ADR-0007 — Runtime architecture and lifecycle

Use a single-threaded VM instance with private execution state, explicit call frames, operand stack, local slots and immutable compiled module data. CLI is an ordinary host. Define instance states Ready, Running, Faulted and Closed; construction produces Ready only after validation. An invocation moves Ready to Running and returns to Ready on success or a defined recoverable invocation failure after frames/temporaries are discarded; infrastructure invariant violations fault the instance. M3 specifies persistent host roots and heap lifetime in its separate embedding contract; legacy single-run semantics remain compatible. Closed is terminal. Shutdown is not permitted during a running call in the first model. Reject nested/reentrant invocation on the same runtime. No guest thread creation, global mutable runtime singleton or implicit host access. Use configurable instruction, call-depth and operand-stack limits and explicit heap accounting; no wall-clock guarantee. An API may expose more flexible scheduling later. Validate repeated invocations, budget exhaustion, fault transitions, independent instances and teardown. Wren's documented non-reentrant foreign-call model provides precedent, not proof.

## ADR-0008 — Intermediate representation

Start with source-spanned AST, resolved typed HIR and stack bytecode. HIR contains concrete types, stable per-compilation symbol IDs, explicit calls and operator meanings; it is backend-independent and does not encode host addresses. Lower structured control flow to instruction indices with labels resolved after emission. Defer SSA, optimizer passes and public IR formats until a second backend or optimization requires them. Validate stack effects, local initialization and branch joins in the bytecode verifier; no unchecked indexing in runtime dispatch. Compare against conformance fixtures and, when useful, an independent evaluator. WebAssembly's validation algorithm is useful prior art for stack typing, but Blackwall's instruction semantics are independent.

## ADR-0009 — Embedding and foreign function interface

Start with a safe Rust host abstraction and explicit output capability; use it to run the CLI and an independent reference host. Later expose a versioned C-compatible ABI with opaque handles, explicit status codes, buffer ownership and sizes, type-checked signatures and documented lifetimes. Prefer host-registered functions over unrestricted native library access. Do not pass Rust layout-dependent objects, Rust strings or borrowed pointers with ambiguous lifetimes across C boundaries. No unwinding across non-unwinding ABI boundaries; document panic strategy and limits of catch_unwind. Reject unsupported reentrancy and wrong-thread operations; use host leases/retention for externally owned objects per ADR-0006. The planned [M3 language contract](../specification/embedding-m3.md) and [persistent runtime/C ABI contract](../implementation/native-abi-m3.md) refine this decision. Safe Rust embedding is the reference, with a separately audited C adapter and independent native hosts. Actual implementation and validation are pending. Automatic dynamic library discovery remains deferred. Validate with unrelated C/C++ hosts, stale handles, invalid arguments and teardown before stabilizing ABI. Rust Nomicon and Wren provide reference patterns, not an existing Blackwall ABI.

## ADR-0010 — Error handling

Separate source diagnostics, defined guest execution traps and host/infrastructure failures. Initial CLI exit codes: 0 success, 1 source/semantic error, 2 usage or input/output error, 3 guest execution failure, 4 internal invariant failure. The library returns structured results, never calls process exit or writes directly to process stdout/stderr. Diagnostics include stable category, source byte span, message and related spans where available; render line/column for humans. Traps carry instruction source span and guest call frames. No Rust panics for ordinary guest errors; unexpected invariant failures are defects. Recoverable guest Result-like values and scoped cleanup are later features; no exceptions or panic syntax in the first slice. Test distinct exit categories and error-path cleanup.

## ADR-0011 — Concurrency

Single-threaded synchronous execution initially. Multiple independent instances may be created; no claim of Send/Sync or safe concurrent use until validated. No shared guest memory or async syntax. Prefer future host-controlled cooperative scheduling and explicit message boundaries; compare actors, tasks and threads only after representative needs are understood. Blocking host operations remain a host problem. Validate independent instances and rejection of unsupported reentrancy; do not imply thread safety.

## ADR-0012 — Security and isolation

Default deny ambient capabilities in the runtime. A standalone CLI may deliberately expose output and selected capabilities; an embedded host selects its own. First slice loads source only, with bounded input, token/nesting/diagnostic counts, checked bytecode construction and explicit execution limits. Never execute unvalidated externally supplied bytecode; binary format deferred. Validate internal instruction streams before dispatch and use checked resource accounting. Treat untrusted source, malformed bytecode and hostile native code as distinct threat classes. In-process execution is not a security sandbox against malicious native code, allocator failure or every denial-of-service attack. Stronger isolation may require OS process restrictions. Test malformed input, stack/branch errors, loops, deep calls and budget exhaustion; fuzz only with bounded execution. No security claims before evidence.

## ADR-0013 — Modules and packages

With the M1 single-file slice merged, the [M2 module contract](../specification/modules-m2.md) and [local package contract](../implementation/packages-m2.md) refine this decision: explicit imports and visibility, local manifests, exact-version path dependencies and deterministic content locks. See [PLANS.md](../../PLANS.md) for implementation and validation evidence. Keep host capability and module loading policy separate from syntax. Resolve declared dependencies without implicit network access at runtime; validate normalized paths and disallow traversal outside the configured package root. Public registry, remote resolution, version solver and package signing are distinct later decisions. Cargo's resolver illustrates version and lockfile complexity; do not copy its policy without need. Validate local reproducible builds, import cycles, conflicting names and offline behavior when implemented.

## References and limits

- https://wren.io/embedding/calling-c-from-wren.html
- https://wren.io/embedding/slots-and-handles.html
- https://wren.io/embedding/configuring-the-vm.html
- https://doc.rust-lang.org/nomicon/ffi.html
- https://doc.rust-lang.org/reference/panic.html
- https://webassembly.github.io/spec/core/appendix/algorithm.html
- https://doc.rust-lang.org/cargo/reference/resolver.html
- https://craftinginterpreters.com/a-bytecode-virtual-machine.html

These references substantiate the comparative design concepts, not Blackwall implementation results. No experiments are claimed. Reopen an ADR when correctness, usability, portability, embedding or maintenance evidence contradicts it.
