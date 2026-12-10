# M3 — Implementation and acceptance gates

Status: experimental M3 contract. See [PLANS.md](../../PLANS.md) for verification and remaining gates.
Date: 28 November 2026

Read [embedding language specification](../specification/embedding-m3.md), [runtime ownership and ABI](native-abi-m3.md), [M1 heap](managed-heap-m1.md), [M2 packages](packages-m2.md) and [PLANS.md](../../PLANS.md). Preserve all 84 Linux M2 tests (83 on Windows/macOS) and existing examples. One coherent milestone PR; if execution limits require a checkpoint, keep the same draft and record remaining work. Do not publish a release, change license, introduce game code or claim stable ABI/security/real-time guarantees.

## Engineering sequence

1. Baseline M2 and design owned verified images and safe Rust persistent runtime API without weakening the core unsafe prohibition. Add declaration/metadata, native calls and explicit app/library modes through frontend/HIR/verifier. Preserve existing CLI output and semantics.
2. Implement linked capability registry, exported call dispatch, typed host roots and persistent GC accounting; implement foreign-resource identity, revocation, restricted native callback context and recoverable/faulted lifecycle. Keep ordinary CLI run unlinked failure explicit.
3. Validate safe Rust embedding with an independent host example and failure/stress tests. Freeze a coherent experimental header and status/ownership contract before adding adapter. Build the isolated C ABI crate, audit every unsafe boundary, callback state and output validation. No duplicate VM implementation.
4. Compile independent C and C++ reference hosts using the release dynamic library on each supported CI OS, with automated exact-output checks, failure cases, and exported-symbol inspection. Extend docs and PLANS evidence. Record measured overhead of repeated calls and retained heaps, separately from existing GC microbenchmark.

## Required conformance

| Area | Positive and negative coverage |
| --- | --- |
| Compatibility | Existing single-file/project CLI and Rust API tests, locks and M0/M1/M2 examples unchanged; library without main; CLI check/lock with externs but run without registrations rejected |
| Declaration and linking | Private/public foreign type visibility; canonical type identity; native call typing and verifier effects; missing/duplicate/surplus/wrong signature registration; unknown function and malformed native instruction; no callback during compile/link |
| Host invocation | Main and public exports, all scalar widths, finite floats, UTF-8 including NUL, optional null/some, aggregate result retained and passed back, arity/type mismatch, private export denied, independent sessions and image release before runtime close |
| Persistence and GC | Host roots retain cycles and optional edges across calls; released roots become reclaimable; stress collection at host allocations, callback transfers and returned values; caller roots, stale and foreign handles; exact live/persistent metadata and cumulative budget boundaries; trap after mutation preserves visible prior state; interrupted GC never resumes invalid heap |
| Resource lifecycle | Same type/cookie distinct identity as specified; revoke invalidates aliases, no cookie read on revoked resource, wrong type/session rejected; resource table bounded; host-owned object retained through callback and deterministically disposed by host after revoke/close; no destructor in GC |
| Native callbacks | Exact typed argument/result transfer, Unit, optional/foreign values, error propagation with frames, wrong/stale result token, borrowed handle misuse, expired context, absent output, output failure, bounded callback count, caught Rust panic policy |
| Lifecycle/threading | Ready/Running/Faulted/Closed, repeated calls, no same-runtime reentry including close and release; owner-thread checks; documented cross-runtime policy; cleanup on thread exit, double close/release and stale handle, no registry guard across host calls |
| C boundary | Fixed ABI version/status values, C99/C++ header compile, null/zero-length combinations, oversized lengths, misaligned detectable pointers, short output buffers, invalid UTF-8/type IDs, neutral failure outputs, caller-owned string copies, diagnostic retrieval, no unwind across exports; do not deliberately dereference invalid nonnull pointers in tests |
| Portability | Release shared library linked and executed by independent C and C++ hosts on Linux, macOS and Windows MSVC; exported symbols verified, no implicit SDK or language runtime install; documented platform architecture and linker requirements |
| Robustness | Existing adversarial suites plus generated callback/link/type/handle cases; bounded repeated invocation and allocation churn; native sanitizer/Miri where supported with exact limitations documented |

## Evidence required

Run cargo fmt --all -- --check; cargo clippy --workspace --locked --all-targets -- -D warnings; cargo test --workspace --locked; cargo test --workspace --locked --release. Build release shared library and compile/run independent native hosts using the published-in-repo header. Record C/C++ compiler, Rust toolchain, architecture, link commands, exported symbols, expected/actual output and test counts. CI must run real native executables on all three platforms, not only build them. Include a header/API ownership guide and a Rust embedding quick start, with complete runnable examples. Inspect exact final PR head for unsafe blocks and review each safety premise; separately document arbitrary pointer/foreign unwinding and process OOM limitations. Report any platform-specific skips, sanitizer limitations and unsupported configurations explicitly.

Measure a small representative repeated native-to-guest and guest-to-native call workload, retained heap and collection work under documented hardware/build settings; compare CLI baseline if meaningful. No claim of frame-time or production performance from synthetic results. Final acceptance requires independent review of the safe core, C adapter, header, native test logs and exact-head CI/Wiki evidence. M4 remains tooling, distribution and stabilization.
