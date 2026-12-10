# ADR-0006 — Memory and resource management

Status: Accepted for initial development; collector and resource protocol validation pending
Date: 28 November 2026

## Decision

Blackwall manages ordinary language memory automatically. The programmer does not manually allocate or free ordinary values, and no mandatory ownership/borrowing syntax is required. The initial collector candidate for general heap objects is a precise, non-moving, stop-the-world mark-and-sweep collector using VM-owned storage and checked internal object handles. The collector algorithm is an implementation choice, not a language guarantee.

The first executable slice (ADR-0005) has no cyclic aggregates. Use owned immutable string storage, potentially reference-counted internally, and inline scalar values as appropriate. Do not block the first executable program on a full collector. Before adding arbitrary reference-bearing aggregates or closures, validate a tracing heap and migrate relevant values. Representation is not part of the public ABI.

External resources (files, sockets, subscriptions and host objects) have a separate lifetime contract. Investigate scoped deterministic cleanup, including early return and defined failure paths. Explicit close/dispose and scoped cleanup syntax remain to be specified. Do not depend on collection timing for correct resource release; user finalizers, resurrection and arbitrary host callbacks during collection are deferred.

## Alternatives and rationale

Manual memory management and user-visible ownership impose unnecessary burdens for the target audience. Reference counting is viable for acyclic immutable values but cannot alone reclaim strong cycles. AngelScript combines reference counting and cycle collection; that is a credible alternative, with two interacting mechanisms. Lua demonstrates incremental and generational collectors; those may reduce pause costs for suitable workloads but add barriers, scheduling and validation complexity. A simple tracing collector handles unreachable cycles and provides a correctness baseline. Wren demonstrates explicit host handles that keep VM objects alive across collection.

Sources:
- https://www.lua.org/manual/5.4/manual.html (section 2.5 and to-be-closed variables)
- https://angelcode.com/angelscript/sdk/docs/manual/doc_memory.html
- https://wren.io/embedding/slots-and-handles.html
- https://wren.io/embedding/storing-c-data.html

## Heap and root invariants

Each runtime owns its guest heap; no raw guest pointer is exposed across a host ABI. Candidate roots include operand stacks, live local slots, globals when introduced, temporaries during allocation, and explicit host-root handles. Trace every reference-bearing field. Marking must handle cycles and avoid unbounded native recursion; sweeping reclaims only unreachable objects. Collection starts only at defined safe points. No arbitrary native or guest code runs during collection. Handle identity must reject stale references, prevent accidental reuse (including generation wraparound), and distinguish runtimes. Internal object handles and externally issued handles need not share a representation.

Allocation accounting must cover documented runtime-owned allocations, including backing buffers, root tables and temporary collector work; logical accounting is not an operating-system RSS limit. Use checked sizes, enforce configured limits before allocation where feasible, and distinguish budget exhaustion from allocator or process failure. Do not promise recovery from all OOM conditions. Runtime shutdown invalidates outstanding handles and releases managed storage under a specified lifecycle.

## External objects and resources

A guest reference does not automatically keep an externally owned object alive. A host adapter must provide an appropriate retain/release contract or a validated handle with liveness and thread-affinity checks. Checking liveness alone is insufficient if destruction can race with access; require a borrow/lease or host synchronization covering the actual operation. Reject stale and cross-runtime handles before dispatch. Host-owned and VM-owned resources must be distinguished, and cleanup must release only resources the runtime owns or has retained. Resource shutdown order, failure policy, reentrancy and cancellation semantics are deferred to runtime and FFI ADRs.

## Validation

See [memory experiments](../research/memory-management.md). Require reachability, cycle reclamation, allocation-root safety, bounded accounting, stale handle rejection, and deterministic cleanup tests before claiming support. Measure latency and throughput before choosing incremental/generational optimizations. A stop-the-world collector can pause execution; this design makes no real-time, leak-free or security guarantee. M0 implements the initial acyclic runtime; no tracing collector or collector benchmark exists yet. The planned [M1 managed heap contract](../implementation/managed-heap-m1.md) specifies the collector and accounting validation in greater detail.
