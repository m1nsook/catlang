# Execution model research and experiment design

Status: Research survey and proposed protocol, not executed
Date: 28 November 2026
Related: ADR-0004, BW-R003, BW-R004, BW-R005, BW-R009, BW-R012

## Common workload

After the minimal semantic slice is specified, implement equivalent integer arithmetic, branching, local variables, bounded loops, nested function calls and recursion in the candidates. Include divide-by-zero, overflow, invalid control flow and depth-limit negative cases consistent with the eventual specification. Use the same input and expected output; prevent benchmark optimizers from deleting the work. Add allocation and host-call workloads only once their semantics are defined.

## Candidate implementations

1. Minimal stack interpreter using a Rust enum instruction representation; no unsafe code needed for initial dispatch.
2. Comparable virtual-register interpreter using identical value semantics and error handling.
3. WebAssembly comparison via an existing Rust host runtime only if equivalent semantics and configuration can be established. Record compilation versus execution time separately.

Use the simplest implementation capable of answering each question. No commitment to a specific third-party runtime or dependency.

## Acceptance and measurements

Correctness gates: every shared conformance case returns the expected value or defined failure; negative bytecode cases fail before execution or are impossible through the trusted compiler interface; no panic on ordinary guest errors; source spans match expected locations. Test budget exhaustion and frame limits with deterministic small limits. Do not claim protection against unbounded native functions.

Measure cold start, compilation time, dispatch throughput, function call overhead, peak process memory and release binary size. Record machine, OS, Rust toolchain, target, build flags, dependency revisions, warmup, sample counts, medians and variability. Distinguish full host process size from runtime-only size. For latency, report percentiles only with adequate samples. Evaluate code complexity and test coverage alongside metrics.

Provisional selection rule: retain stack VM unless an alternative meets all correctness and integration gates and demonstrates a meaningful benefit on representative workloads that justifies increased complexity. Numerical footprint and latency targets are to be set before representative embedding benchmarks, based on the reference host requirements; no invented performance targets or results are recorded.

## Deliverable

A reproducible report with source revisions, commands, raw results, limitations and a recommendation. Keep the experimental code on research branches until reviewed. Public bytecode and native API stability remain deferred.
