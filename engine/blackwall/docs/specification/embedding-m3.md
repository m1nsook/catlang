# M3 — Native interoperability and host capabilities

Status: experimental M3 contract. See [PLANS.md](../../PLANS.md) for verification and remaining gates.
Date: 28 November 2026

M3 builds on [M1 language semantics](language-m1.md) and [M2 modules](modules-m2.md). It adds explicit host declarations and exported guest calls. No game-specific code, automatic DLL search, arbitrary native memory access, dynamic guest loading, native threads, async callbacks, guest global variables or public bytecode format.

## Host declarations

Add extern and type as reserved words. At module scope, after imports:

```text
pub extern type Counter
extern fn counter_add(counter: Counter, amount: Int) -> Int
extern fn counter_read(counter: Counter) -> Int

pub fn update(counter: Counter, amount: Int) -> Int {
    counter_add(counter, amount)
    return counter_read(counter)
}
```

An extern type introduces a distinct nominal foreign-resource type. It has no fields, constructors, methods, implicit conversions, equality or ordering in M3. A guest can pass, return, store and wrap it in an optional or aggregate, but cannot create a resource or access its native address. The host issues a resource explicitly. Public foreign types follow M2 public-signature rules. Nonpublic foreign types may be used in private declarations; registration metadata must let the host identify them without bypassing guest visibility. No guest close/dispose syntax yet; external resource lifetime is governed by the host.

An extern fn declares a private host function with explicit parameter types and explicit non-Unit return type, no body, no pub, and a newline/semicolon/end-of-file terminator. It shares the function/type/import alias namespace and M1 parameter-name rules. Compile calls exactly as typed calls, with the same evaluation order. A native signature may contain Unit, Bool, all existing numeric widths, String, foreign types, or a single optional of one of these. Arrays, records and enums at the native callback boundary are deferred. Guest functions exported to the host may accept/return all M2 types; a host can retain aggregate results and pass them back without inspecting private layout. Guest functions can call declared host functions only. No dynamic discovery, raw addresses, variadic calls, implicit coercion or function-pointer values.

A declaration has an identity consisting of the exact resolved package identity, module path and declaration name, plus its canonical typed signature. Do not identify capabilities by an unqualified name or unstable display label. Link all declared extern functions against the explicitly supplied host registry before any invocation, including unused declarations; reject duplicate, missing, surplus or mismatched registrations. Provide deterministic declaration/signature enumeration to facilitate host registration. Foreign type identities are distinct even with identical spelling. No host pointer is part of bytecode, lockfile or source.

## Compile, link and run

Compilation remains host-independent: verify typed native-call operands against the declared signatures; no callbacks run during compilation or link. A verified image may be entryless. Existing CLI check and lock accept valid extern declarations without executing or resolving host callbacks; CLI run rejects unlinked extern declarations with an actionable input error before guest execution. The ordinary CLI has only the existing print/output capability. Do not introduce automatic native access through a standard-library module.

Add explicit single-source library compilation (no main requirement) alongside existing application compilation, and preserve project compilation and lock semantics. Exports for host lookup consist of pub guest functions, keyed by package, module and name; private functions and extern declarations are not callable via export lookup. The application main is accessible through an explicit run-main operation and is excluded from export lookup. Project application main must be private. Legacy single-source compilation also accepts the existing public spelling for main. A host may invoke a public function with a checked argument vector and receive its typed return value. No implicit numeric conversions at the host boundary. A compiled image is immutable and may be used by independent runtimes with independent host registries, heap and limits. The safe Rust interface is the reference implementation; a native C adapter uses that interface rather than a second VM.

## Persistent invocation semantics

Existing compile, Program.run and Runtime.invoke behavior remains a compatible single-run path; preserve prior M0–M2 tests. Introduce a persistent embedding session (or clearly separate mode) with one owned heap per runtime, not per exported invocation. Runtime-owned handles retain values between calls; no guest globals are added. Per-call instructions, frames, operand limits, allocation/work and callback budgets reset at invocation start. Live heap, arena metadata, retained-value table and resource table remain bounded across calls. Host operations that allocate outside an invocation have explicit per-operation budgets and persistent live/metadata limits; repeated calls cannot evade lifetime capacity bounds. Clear frames and temporary roots on return/trap. The host observes mutations already made before a defined guest trap or host callback error; no transactional rollback of guest changes or host effects.

State is Ready, Running, Faulted or Closed. A successful call, ordinary guest trap, defined host failure or exhausted pre-mutation budget returns to Ready. Internal invariant failure or an interrupted collection that cannot be rolled back safely faults the runtime, invalidates its outstanding values/resources as appropriate and prevents further execution. Document exactly how fault cleanup and close work. The legacy fresh-invocation path can still discard its invocation heap on failure. Never silently reuse a partially marked persistent heap. Close releases managed roots and storage, invalidates session tokens and does not run guest code. No guest callbacks during collection, teardown or compilation.

Native callbacks are synchronous on the invoking owner thread. No same-runtime reentry (including close, invoke, registration or root-table mutation through the normal API) while Running. The callback has only its explicitly provided restricted context for reading arguments, constructing a permitted result and reporting an error. No context survives return, no nested guest call. Cross-runtime calls on the same owner thread are permitted only if the implementation safely releases all global/registry borrows before callbacks; otherwise explicitly reject them and test that behavior. Do not hold a global lock during host code. Callback counts are bounded; native execution time is not controlled by the VM. A native callback may block or fail, and native side effects cannot be undone.

See the [runtime ownership and C ABI contract](../implementation/native-abi-m3.md) for handles, resource semantics and native interface details.
