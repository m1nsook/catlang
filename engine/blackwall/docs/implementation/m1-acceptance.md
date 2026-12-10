# M1 — Implementation and acceptance gates

Status: completed for M1; PR #16 merged after independent review. See PLANS.md for exact-head evidence.
Date: 28 November 2026

Implement one integrated milestone PR with focused commits. Read [M1 language specification](../specification/language-m1.md), [managed heap contract](../implementation/managed-heap-m1.md), [M0 grammar](../specification/grammar-v0.md), and the [active plan](../../PLANS.md). Preserve existing M0 tests and behavior. A larger milestone may be split only at a tested, coherent integration boundary if agent execution or review limits genuinely require it. Do not mark M1 complete until all required gates are met.

## Sequence

1. Baseline: verify clean main, run existing test suite, record toolchain and results. Audit M0 parser recursion/AST height, verifier work bounds, host output and memory accounting. Preserve existing CLI exit codes and no-dependency Rust core where feasible.
2. Type foundation: replace fixed four-type assumptions with canonical type IDs, nominal tables and bounded structural type interning. Extend parser/lexer/HIR/diagnostics; add numeric types/conversions and their bytecode support, with full boundary tests.
3. Optionals and aggregates: implement optional values, arrays, nominal structs and unit enums, with grammar, type checking, lowering, verification and runtime support. Define allocation safe points before enabling reference-bearing values. Add interpolation without changing M0 strings.
4. Heap integration: precise tracing collector, checked arena handles, temporary roots, live and cumulative accounting, collector work bounds, stress mode and independent reachability tests. Test actual cyclic objects, not only a standalone toy graph.
5. Diagnostics and robustness: stable diagnostic codes for common categories, precise spans and related locations, CLI source excerpt/caret for valid UTF-8 spans (tabs/multibyte behavior documented); bounded multi-error reporting across independent function bodies/declarations when parser state is valid, with first-error fallback for fatal lex/parse failures. Prevent cascades and cap diagnostics at 100. Preserve existing public compile API if practical; any breaking Rust API changes are documented (no stable ABI promised).
6. Validation and docs: run formatting, Clippy, debug/release tests, actual M1 example and existing M0 example. Extend CI conformance on all three OSes and add bounded deterministic adversarial tests. Update README, grammar extension, implementation details and PLANS.md with evidence. Do not publish releases or introduce additional workflows with write access.

## Required conformance matrix

| Area | Positive cases | Negative and boundary cases |
| --- | --- | --- |
| Numeric | All widths; aliases; literal context; finite Float32/64; exact signed minimum; explicit conversion | Every integer min/max overflow, underflow, zero division, mixed types, literal overflow, nonfinite results, 2^63/2^64 float-to-int boundary, negative unsigned, invalid exponent |
| Optional | null with annotation; some; nested array/record edges; ?? short circuit; unwrap present | untyped null, implicit wrapping, wrong fallback, nested optional, unwrap null, is_null on nonoptional |
| Arrays | Empty annotated, inferred, indexing, alias mutation, push/pop, left-to-right effects | Heterogeneous/mixed elements, empty untyped, bad index type, negative/large index, wrong store, pop of optional element array |
| Structs | Forward nominal types, named constructor order, immutable binding/mutable field, recursive optional edges, alias mutation | Duplicate types/fields, missing/unknown/repeated fields, immutable field store, wrong type, invalid receiver, shadowed constructors |
| Enums | Forward enum types, same-type equality | Cross-type equality, missing variants, duplicate variants, unknown variant, unsupported payload/order |
| Interpolation | Legacy braces unchanged, escaped braces, identifiers, Unicode text, scalar formatting | Invalid placeholder, unmatched braces, unknown binding, aggregate/optional/Unit interpolation |
| Verification | Typed joins, initialization, valid constructors/index/field/optional effects | Invalid type/field/variant IDs, incompatible stack shapes, wrong element type, invalid mutability, malformed conversions, out-of-range branches, work-budget exhaustion |
| Heap | Reachable cycles retained, unreachable cycles reclaimed, stress roots, independent runtime heaps | Stale/reused handles, tiny budgets, interrupted GC, failed array growth, allocation overflow, repeated traps |
| Diagnostics | Stable codes, multiple independent errors, source spans and CLI output | Invalid UTF-8, malformed input, deeply nested/flat expressions/types, very large input, diagnostic cap |

All runtime failures must remain ordinary structured failures, not Rust panic or process crash on bounded valid or malformed guest input. Prove no new unsafe code. Add generated bounded lexer/parser/typechecker cases and internal malformed-bytecode cases with fixed seeds, bounded input and test time; use subprocess timeouts for hostile stack-depth cases where appropriate. Coverage-guided fuzzing is encouraged if toolchain/dependency cost is justified, but a reproducible deterministic adversarial suite is mandatory. Do not advertise exhaustive fuzz coverage.

## Completion evidence

Run the current lockfile and pinned Rust toolchain:
- cargo fmt --all -- --check
- cargo clippy --locked --all-targets -- -D warnings
- cargo test --locked
- cargo test --locked --release
- cargo run --locked --release --bin bwc -- run examples/hello.bw
- cargo run --locked --release --bin bwc -- run examples/m1.bw

Assert exact expected outputs in automated tests; verify Linux, macOS and Windows CI at the exact PR head. Record test counts, commands, observed results and any residual limitations. Wiki generator check must pass when docs change. Administrative labeling is not an engineering gate unless required by GitHub. No claim of sandboxing, production readiness, real-time GC or stable API. M2 remains modules and local packages after M1.
