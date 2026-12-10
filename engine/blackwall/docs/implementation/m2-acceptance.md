# M2 — Implementation and acceptance gates

Status: completed for M2; PR #18 merged after independent review. See PLANS.md for exact-head evidence.
Date: 28 November 2026

Implement [modules and visibility](../specification/modules-m2.md) and [local packages and source loading](packages-m2.md) as one coherent milestone. Read [M1 acceptance](m1-acceptance.md), [managed heap](managed-heap-m1.md) and [PLANS.md](../../PLANS.md). All 49 existing tests are baseline regressions. Do not claim M2 complete before independent review and exact-head checks. Preserve the main branch as stable experimental development; if an execution session ends at a tested checkpoint, keep the same draft PR and record blockers.

## Implementation sequence

1. Baseline the merged M1 head. Design source IDs, located spans and the compiler's project input abstraction; preserve existing compile API semantics. Add a deterministic source graph and local resolver with bounded reads.
2. Parse imports, qualified references, visibility and manifest types. Resolve explicit module/dependency edges and cycles; allocate module-scoped symbol IDs, nominal identities, canonical structural types across the whole graph. Collect declarations before checking bodies, enforce public signatures and export boundaries.
3. Lower all resolved functions into one typed verified bytecode image; support checked libraries with no entry point. Preserve frame and heap semantics, cross-module calls and aliases, deterministic ordering, and source provenance through traps.
4. Implement versioned local lock generation/checking and the explicit CLI modes. Document exact lock schema, dependency choices, resolver and filesystem assumptions. Bundle initial ordinary Blackwall standard-library modules.
5. Add portable examples, negative tests, bounded adversarial cases and documentation. Record reproducibility experiments, exact command results and limitations. Do not add unrelated features.

## Mandatory conformance

| Area | Required coverage |
| --- | --- |
| Legacy | All M0/M1 tests and exact examples, original CLI exit behavior, no filesystem/network access in single-file compile |
| Imports | Same-package and dependency root/nested modules, aliases, unused imports resolved, missing files, duplicate aliases, imports after declarations, unsupported root, alias shadowing, no implicit/transitive imports |
| Visibility | Private functions/types inaccessible even within package; public record/enum access; reject private types in exported signatures recursively; private main; qualified calls/types/new/variants; same-name distinct nominal types |
| Graph | Shared dependency diamond and identity unification; exact-version mismatches; direct and indirect package/module cycles with readable deterministic chains; no execution in check or lock; library without main |
| Paths | Portable syntax, case mismatch, traversal escape, absolute/drive/UNC paths, reserved devices, symlinks/junctions where supported, nonregular files, duplicate canonical paths and overlapping source directories; bounded reads |
| Lock | Clean relocation produces identical bytes; changes to source, dependency, manifest, bundled std or alias invalidate; stale/missing/invalid/version mismatch; unchanged no-op; failed lock preserves prior file; check/run never write; unused unreachable file does not change lock |
| Runtime | Cross-module recursive calls within permitted graph, arrays/record/optional aliasing across module boundaries, nominal identity at verifier joins, collection stress across calls, guest traps retain per-file spans |
| Diagnostics | Multiple files, related declaration in different module, invalid UTF-8, source-specific Unicode locations, deterministic order, correct exit codes and std provenance |
| Limits | Every documented graph/input/work limit at boundary and one over; generated long chains, repeated diamond edges, oversized manifests/locks/sources and malformed import syntax; structured rejection not panic/hang |
| Library seed | math min/max/abs (minimum trap), logic xor/implies; normal language source loaded without disk install, exact output and lock digests |

Create a checked-in application example examples/m2-project with src/main.bw, at least one local module, a local library with its own manifest, and a generated valid root lock. Include std import and an aggregate crossing package boundaries. Test exact stdout, a separate library check, relocated project lock equality, lock refresh after edit and cross-file runtime error. Tests modifying fixtures must work in isolated temporary copies, never rewrite checked-in source in CI. Test symlink/path edge cases per supported OS; record genuinely unavailable privilege-dependent cases as skips, not passed tests. Test malformed internal bytecode with new source/entry metadata separately from language source.

## Completion evidence

Run cargo fmt --all -- --check; cargo clippy --locked --all-targets -- -D warnings; cargo test --locked; cargo test --locked --release. Run exact M0/M1 CLI examples plus bwc check and run on the full M2 example. Test bwc lock explicitly on a temporary copy; verify canonical lock bytes match the checked-in fixture. Prove host execution requires no registry or separately installed library; do not confuse Rust build-time package downloads with Blackwall offline resolution. Verify Linux, Windows and macOS hosted conformance and Wiki validation on exact final PR head. Record dependency review, test counts, observed outputs, limits, reproducibility and remaining risks in PLANS.md.

No release, stable ABI, sandbox guarantee, remote registry or Cyberpunk-specific implementation. M3 remains native embedding and interoperability after M2.
