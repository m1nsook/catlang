# Memory management research and experiment design

Status: Proposed; not executed
Date: 28 November 2026
Related: ADR-0006, BW-R006, BW-R008, BW-R009, BW-R010

## Stage A — first executable slice

Measure and test owned immutable strings, scalar stack values and frame teardown. Exercise string concatenation, return values, repeated calls, allocation-size overflow, allocation budgets and error-path cleanup. Establish explicit accounting semantics. No full tracing collector is required for this acyclic slice.

## Stage B — tracing heap

Use a small reference graph model to validate a precise, non-moving collector. Test roots and transitive reachability, unreachable cycles, deep graphs, temporary roots across allocation, repeated collection, stale handle rejection and cross-runtime separation. Compare reachable object sets to an independent graph traversal oracle. Force collection at each eligible allocation in stress tests. Exercise budget exhaustion during allocation and collector work. Do not introduce arbitrary finalizers.

## Stage C — external resource protocol

Use a mock host object registry and counters. Test retain/release balancing, destruction or invalidation between calls, access leases, double close, early return and error cleanup, runtime shutdown and stale callbacks. Define host/thread assumptions before testing. Do not assume a registry check can prevent a concurrent free without synchronization. Test foreign handle retention and release of host roots.

## Measurements and gates

Require all correctness cases to pass before comparing collectors. Record allocation throughput, collection duration distribution, live bytes, peak accounted bytes and process RSS separately, object counts, and retained roots. Use representative short-lived and long-lived objects and cyclic graphs. Measure both normal and stress modes, release builds and deterministic test configurations. Record hardware, OS, toolchain, revisions, workload, repetitions and limitations. Derive latency and footprint thresholds from independent reference-host needs before interpreting results. Compare incremental collection or hybrid reference counting only if the baseline warrants it.

No prototype, benchmark, safety proof, or guarantee of frame-time performance exists yet.
