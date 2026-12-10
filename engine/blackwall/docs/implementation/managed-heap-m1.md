# M1 — Managed heap and runtime contract

Status: implemented and merged in M1. See the active plan for verification.
Date: 28 November 2026
Related: ADR-0006, ADR-0007, ADR-0008, ADR-0012, BW-R006, BW-R009

## Representation and safety

Keep the Rust core free of unsafe code. Use a VM-owned non-moving logical object arena; moving the backing Rust Vec is fine because object references are opaque indices plus generations, not addresses. Each live handle resolves to exactly one slot of the expected kind and generation in its own heap. Reuse slots only with checked generation advancement; retire slots at generation exhaustion. Internal handles never cross runtime boundaries or appear as public values. Strings may retain their acyclic immutable representation or move into the arena; choose one clear ownership/accounting model. Store optional payloads in a representation that can be traversed without native unbounded recursion. Nominal type IDs must not recursively expand struct definitions; bound structural type nesting and interning work.

All runtime instances start with independent empty guest heaps per invocation, matching M0 fresh execution. Retain immutable verified program data independently. No externally accessible guest handles, global state, finalizers, weak refs, callbacks during collection or concurrent collection. Defined traps/host errors discard the invocation heap and return Ready; internal faults preserve the existing Faulted contract. Do not expose GC controls as stable guest APIs; test-only hooks or private configuration are sufficient.

## Precise mark and sweep

Collect only at documented safe points (e.g. before allocation, or before instruction dispatch). Root every reference in live operand slots, local slots, temporaries and pending constructor/array operations, including references within optionals. Either preserve operands on the VM stack until allocation finishes or register explicit temporary roots. No collection between removing a root and placing its replacement unless the value is independently rooted. Trace every edge in arrays and structs, including nested optional references. Use an iterative bounded worklist and mark each live slot at most once; do not recursively traverse cyclic graphs. Sweep only unmarked allocated slots; clear marks before subsequent collections. Collection never runs guest or host code. Test stress collection before every eligible allocation, including allocation during nested calls and while evaluating field initializers. Avoid allocating unbounded collector work; reserve/account worklist capacity or use another bounded strategy.

Choose a deterministic threshold/policy for automatic collection and collect before rejecting an allocation that may fit after reclaiming dead storage. GC work must be bounded and charged (e.g. a separate per-invocation work budget or deterministic fuel per scanned slot/edge). Collection failure must not leave reachable objects freed or stale references accepted. Explicitly define mark interruption/rollback or abort the invocation; no partially corrupted heap is reused. Clear or safely retire local references at lexical scope exit when possible; if conservative roots remain until frame return, document retention and demonstrate bounded behavior. Do not conflate reachability with variable lifetime.

## Accounting

Separate live heap budget (reclaimable) from cumulative allocation/work budget (monotone within invocation). Preserve M0 limits and their documented tests: instruction dispatch, frames, operand stack, cumulative guest allocation. Add live heap bytes, heap slots and bounded GC work with configurable defaults documented and justified; distinguish live bytes from peak logical bytes and process RSS. Track record/array storage, optional payloads if heap-allocated, owned strings, handle table and collector work storage; account capacities rather than just lengths where practical. Use checked size calculations and reserve before mutations; failed growth must leave the original array valid. Track metadata/capacity retained after sweep or explicitly cap it separately; do not count freed bytes as available if backing storage is retained and charged to the same limit. Charge string concatenation/interpolation and large array copies/initialization proportional to work. Frame/operand storage remains independently bounded. Document exclusions and allocator failure behavior; these limits are not an OS memory cap or wall-clock sandbox. Host output remains potentially blocking; optional bounded test writer is useful but do not claim cancellation.

## Bytecode and verification

Extend typed HIR and internal typed instructions, retaining source spans. Use canonical type IDs and finite layout tables; verifier validates type and constant IDs, nominal field/variant IDs, constructors, array element types, index types, conversions, optional operations and mutability for field stores. Validate structural operands even in unreachable instructions; all reachable stack effects, joins, initialization, call signatures and return effects must be checked. No public bytecode format or unsafe shortcuts. Lower ?? to a conditional path that evaluates its RHS only if absent, preserving typed stack joins; verifier must model the optional extraction correctly (e.g. branch instruction with distinct successor stack states or a checked unwrap on a proven-present path). Compiler may use conservative checked operations; no optimizations that alter observable order or traps. Source-level local immutability stays in semantic analysis; document whether internal store verifies it. Reject unknown or malformed type descriptors before dispatch and bound verification complexity under richer types.

## Validation

Use independent reachability oracle tests over generated small graphs (roots, cycles, disconnected components, repeated edges). Verify stale handle rejection after slot reuse, generation exhaustion behavior with a test fixture, and isolation of heaps. Assert exact reachable sets and reclaimed allocation counts without relying on collector timing from guest code. Include array/record cycles, optional edges, temporary roots during construction, caller roots across nested calls, failed allocations and repeated collection. Verify reclamation actually permits future allocations under live limits while cumulative budgets still trap endless churn. Test every limit at boundary and one over; include zero/tiny budgets and failed host writes. Measure representative allocation throughput, collection pauses, peak accounted memory and process RSS separately; record command, revision, build mode and machine. Benchmark data is exploratory; no universal performance or game-frame guarantees.

Reference: [Crafting Interpreters — Garbage Collection](https://craftinginterpreters.com/garbage-collection.html) illustrates tracing and temporary roots; [Lua 5.4 manual](https://www.lua.org/manual/5.4/manual.html) describes incremental and generational alternatives. Do not copy implementations without license review. Stop-the-world is a correctness baseline, not a commitment to real-time behavior.


## Implementation and budget details

The VM stores arrays, structs and generated strings in the same arena.
Constants are borrowed from immutable program data. Optional values use an
inline presence flag and atom, which allows tracing an optional reference
without allocating a wrapper. Handle ownership is checked using arena-local
identity, slot index and generation. Arena metadata is preserved for reuse.
Generation exhaustion retires the slot.

Collection runs before a managed object allocation or array buffer growth.
The default interval is 256 such attempts, with an early collection when the
requested storage or slot would exceed its limit, or slot reuse could avoid
exhausting the cumulative budget. Setting the interval to one
stresses every eligible safe point. At a safe point the VM has retained all
pending operands on the operand stack. It scans all occupied operands and
all local slots in active frames, including callers. Lexical scope exits
clear reference-capable local slots on fallthrough, and returning drops the
entire frame. Instructions that take temporary ownership of operands perform
no collection until the result or updated edge has been installed.

The collector uses one intrusive worklist link per arena slot. Each collection
charges one unit per arena slot, root slot, and visited array element or struct
field, including elements holding scalars. It reserves the sweep's work before
marking. Any error aborts the invocation and drops its heap, so partially marked
slots are never reused.

| Limit | Default | Accounting |
| --- | ---: | --- |
| Instructions | 1,000,000 | Guest bytecode dispatches |
| Call frames | 128 | Active guest calls |
| Operand slots | 65,536 | Values on the shared operand stack |
| Cumulative allocation | 64 MiB | Local slots, object headers and payloads, geometric arena table reservations, and the full new array buffer when growing |
| Live heap | 16 MiB | Logical bytes for currently allocated object headers and requested string/aggregate capacities. Sweep releases those charges |
| Arena slots | 65,536 | Arena table capacity is separately bounded. Swept slots can be reused and retired slots still count |
| Collection work | 16,777,216 units | Monotone per invocation, as described above |

Exact reservations preflight checked byte counts and charge capacity before
requesting storage. Interpolation and concatenation measure the output before
allocating a single buffer. Numeric formatting uses bounded scalar scratch.
Array growth reserves before changing length or contents and charges the new
buffer in full to account for copy work. Live accounting charges only the
capacity delta. Allocator metadata, retained allocator pages, transient copies
of allocations during allocator reallocation, immutable program data and
bounded formatting scratch are outside logical heap bytes. Frame and operand
buffer storage have separate slot limits. These limits bound guest accounting,
while process RSS and the time spent in host output depend on the host.

The verifier checks canonical structural descriptors in dependency order,
bounds descriptor depth and count, verifies nominal layouts and constructor
permutations, and checks the stack effects of aggregate operations. The emitter
lowers coalescing to a null test and a branch, with a checked unwrap on the
present path. The verifier checks the common result type at the join. Binding
immutability is checked by the compiler, and field stores also verify field
mutability.

Rust hosts can configure the new heap fields through `Limits`. Existing
struct literals that enumerate every field need the new fields or
`..Limits::default()`. The synchronous compile APIs use a scoped frontend
thread with an 8 MiB stack reserve so valid depth has consistent behavior
on hosts with smaller default thread stacks.
