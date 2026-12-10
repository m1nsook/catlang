# Blackwall active development plan

Updated 28 November 2026

Maintain this handoff in the same PR as substantial changes. Record observed
results and any remaining validation before closing a milestone.

## M0 — first executable Blackwall program

The milestone implements a standalone, single-file Blackwall compiler and
interpreter. See the [implementation contract](docs/implementation/first-executable.md),
[language slice](docs/specification/initial-language.md),
[grammar](docs/specification/grammar-v0.md) and [architecture decisions](docs/decisions/README.md).

- [x] Bootstrap the dependency-free Cargo package, pinned Rust toolchain and conformance fixtures.
- [x] Implement source spans, UTF-8 validation, lexer, parser and structured diagnostics.
- [x] Resolve symbols, enforce concrete types and lexical scope, and check returns.
- [x] Lower typed HIR to stack bytecode, verify it and execute it with configurable limits.
- [x] Implement `bwc check`, `bwc run` and host-provided `print`.
- [x] Run debug and release conformance suites locally. Configure a Linux, macOS and Windows CI matrix.
- [x] Document setup, examples, exit codes, resource accounting and constraints.
- [x] Verify the hosted CI matrix on the implementation PR.

### Verified on Linux

The checks below passed from a clean checkout of the implementation commit.

Toolchain: Rust and Cargo 1.100.1, rustfmt 1.11.0, Clippy 0.1.100, host
`x86_64-unknown-linux-gnu`.

| Command | Observed result |
| --- | --- |
| `rustc -Vv`, `cargo -V`, `rustup show`, `rustfmt --version`, `cargo clippy --version` | Confirmed compiler, Cargo, toolchain and check components |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --all-targets -- -D warnings` | Passed |
| `cargo test --locked` | 19 passed |
| `cargo test --locked --release` | 19 passed |
| `cargo run --locked --bin bwc -- check examples/hello.bw` | Exit 0; empty program output |
| `cargo run --locked --release --bin bwc -- run examples/hello.bw` | Exit 0; exact output `Blackwall\n3\n` also asserted in both test profiles |

Evidence lives with the [CLI tests](tests/cli.rs),
[language and runtime tests](tests/conformance.rs) and
[verifier tests](src/bytecode/tests.rs). The [Rust workflow](.github/workflows/rust.yml)
passed on Linux, macOS and Windows for implementation commit `f045761`.
See [PR #11](https://github.com/m1nsook/Blackwall/pull/11) and its
[hosted conformance run](https://github.com/m1nsook/Blackwall/actions/runs/46160800815).

### Remaining limitations

M0 reports one compile error at a time. Verified bytecode is internal and compiled
in-process. Resource limits are deterministic accounting limits for documented
guest allocations and instruction dispatch. Blocking host output and process OOM
remain outside the VM's control. Backend benchmarking, tracing collection and
native host integration remain future work.

## M1 — language expansion and managed heap (completed)

M0 is merged (PR #11). Final head 44b375d passed all three hosted conformance jobs: https://github.com/m1nsook/Blackwall/actions/runs/46160895164. M1 is a single integrated implementation milestone, not a production release.

Read the [language specification](docs/specification/language-m1.md), [heap contract](docs/implementation/managed-heap-m1.md), and [acceptance gates](docs/implementation/m1-acceptance.md). These contracts are initial engineering selections; validate and document any necessary corrections before departing from them.

- [x] Baseline M0 and inspect the frontend, verifier and runtime.
- [x] Implement canonical scalar aliases, contextual numeric literals, checked conversions and interpolation through verified bytecode.
- [x] Add category codes, bounded independent diagnostic reporting and CLI excerpts.
- [x] Intern structural types and implement optionals, arrays and nominal structs/enums.
- [x] Integrate the managed heap, precise bounded tracing and allocation accounting.
- [x] Add heap stress, reachability oracle, limit-boundary and aggregate conformance cases.
- [x] Verify the full M1 example and three-platform CI at the reviewed M1 head.
- [x] Record collector measurements and reviewed completion.

### Scalar implementation evidence

Rust 1.100.1 on `x86_64-unknown-linux-gnu`. Clean baseline
`de04bbf` passed all 19 tests with `cargo test --locked`.

| Command | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --all-targets -- -D warnings` | Passed |
| `cargo test --locked` | 30 passed |
| `cargo test --locked --release` | 30 passed |
| `cargo run --locked --release --bin bwc -- run examples/hello.bw` | Exit 0; exact output `Blackwall\n3\n` |
| `cargo run --locked --release --bin bwc -- run examples/m1-scalars.bw` | Exit 0; exact output `Count: 4\n1.6\n` |
| `node --test scripts/build-wiki.test.cjs` | 2 passed |
| `node scripts/build-wiki.cjs <new-output-dir>` | Generated 20 wiki files |

The scalar tests exercise all integer widths, float precision and nonfinite
failures, exclusive signed and unsigned 64-bit conversion limits, malformed
bytecode operands, interpolation, and bounded generated inputs. Compiler
spellings of scalar aliases resolve to the same internal type. The existing
VM has no cyclic guest object representation.

A fresh export of scalar implementation commit `1f5f257` also passed
formatting, Clippy and both 30-test profiles. Hosted conformance for that
commit passed on Linux, macOS and Windows in [Rust run 46163284349](https://github.com/m1nsook/Blackwall/actions/runs/46163284349).
The [wiki validation job](https://github.com/m1nsook/Blackwall/actions/runs/46163284387)
passed. [Draft PR #16](https://github.com/m1nsook/Blackwall/pull/16) received an
independent scalar review at `a9cca93`. The review is interim and applies
to the scalar checkpoint.

The scalar checkpoint predates the integrated results below.

### Integrated M1 verification

The aggregate implementation uses one canonical structural type table, separate
nominal identities, and a verified generational-handle heap with precise
mark/sweep. The independent scalar review's interpolation finding is addressed
by checked sizing and a single charged reservation. Boundary tests also cover
concatenation and array growth. Adversarial tests cover deep expressions and
types, typed joins, foreign and stale handles, interrupted collection and real
guest record/array cycles. The collector uses non-moving logical handles;
generations protect slot reuse after reclamation.

#### Local checks

Linux x86-64, Rust 1.100.1. A clean export of `05eaca3` passed both test
profiles, formatting and Clippy. The follow-up adds a regression case for
collection under cumulative arena metadata pressure.

| Command | Result with metadata-pressure regression |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --all-targets -- -D warnings` | Passed |
| `cargo test --locked` | 49 passed |
| `cargo test --locked --release` | 49 passed |
| `cargo run --locked --release --bin bwc -- run examples/hello.bw` | Exact output `Blackwall\n3\n` |
| `cargo run --locked --release --bin bwc -- run examples/m1.bw` | Exact output `Count: 4\n1\n4\n1.5\nfalse\n` |
| `node --test scripts/build-wiki.test.cjs` | 2 passed on `05eaca3` |
| `node scripts/build-wiki.cjs <new-output-dir>` | 20 wiki files generated on `05eaca3` |

The exploratory probe is ignored in the normal profiles and was run separately
on release commit `05eaca3`. Build it with
`cargo test --locked --release --lib --no-run --message-format=json` and run
the reported test binary with
`--exact vm::heap::tests::collector_probe --ignored --nocapture`.
On a Linux 6.18.57 x86-64 VM with three vCPUs on an Intel Xeon Platinum
8573C, one run allocated 204,800 objects and ran 200 sweeps over workloads
mixing reachable cycles and discarded objects. Total time was 12.63 ms
(about 16.2 million arena allocations/s including collection). Mean
collection pause was 19.05 µs and maximum pause was 105.15 µs. Peak accounted
live bytes were 163,984 and retained arena slot storage was 147,456 bytes.
The child process peak RSS reported by Python's `resource.getrusage` was
8,448 KiB. This is one synthetic arena measurement, with allocator and test
harness effects included in process RSS.

#### Hosted checks and review

Implementation commit `05eaca3` passed Linux, macOS and Windows in
[Rust run 46165385563](https://github.com/m1nsook/Blackwall/actions/runs/46165385563)
and [wiki validation](https://github.com/m1nsook/Blackwall/actions/runs/46165385506).
Final reviewed head 506d685d3165364f40b0e971ed1ff5ed537fa4e2 passed all three Rust jobs in [run 46165532589](https://github.com/m1nsook/Blackwall/actions/runs/46165532589) and [wiki validation](https://github.com/m1nsook/Blackwall/actions/runs/46165532596). Independent review verified the hosted checks and Linux logs (49 passed per profile; one ignored exploratory probe), inspected the integrated compiler, verifier, VM and tracing heap, and confirmed the previous interpolation accounting finding was addressed. No independent local rebuild was performed. The [reviewed PR #16](https://github.com/m1nsook/Blackwall/pull/16) was merged at 126b2183d14c25f86569d66edab177a03d746cb3. M1 is complete for the experimental slice; synthetic GC results are not application frame-time guarantees, and compiler resource usage, output/comparison cost and broader fuzzing still require evaluation before untrusted deployment.

## M2 — modules and local packages (completed)

Read the [module specification](docs/specification/modules-m2.md), [package and lockfile contract](docs/implementation/packages-m2.md), and [acceptance gates](docs/implementation/m2-acceptance.md). The contracts specify initial delegated engineering decisions subject to implementation evidence.

- [x] Baseline M1 and establish source graph/provider, source IDs and cross-file diagnostic provenance.
- [x] Implement module syntax, visibility, qualified resolution and canonical type identity.
- [x] Resolve bounded offline dependency graphs and enforce portable path policy.
- [x] Implement deterministic lockfiles, project commands, entryless library verification and the bundled library seed.
- [x] Exercise cross-source compiler, verifier, VM and collector behavior alongside the M0/M1 regressions.
- [x] Test relocation, stale-lock rejection, failure atomicity, path and input limits, and adversarial graphs.
- [x] Verify debug and release tests, exact example output, formatting, Clippy, hosted three-platform CI and Wiki validation at the implementation commit.
- [x] Obtain independent review of the final PR head and verify any follow-up changes before closing M2.

Implementation delivered in [PR #18](https://github.com/m1nsook/Blackwall/pull/18), merged into main.
The implementation is based on merged M1/M2 specification commit `2df2a58`.
The unmodified baseline passed all 49 regular tests on Linux.

### Clean-export verification

A fresh export of `330c360fca1ab9ddcc1d8b1080acad345c4dd93f` was tested on
Linux x86-64 with Rust and Cargo 1.100.1, Clippy 0.1.100, rustfmt 1.11.0
and Node 24.22.3. Cargo used its populated compiler dependency cache.

| Command or experiment | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --offline --all-targets -- -D warnings` | Passed |
| `cargo test --locked --offline` | 81 passed, one exploratory M1 collector probe ignored |
| `cargo test --locked --offline --release` | 81 passed, one exploratory M1 collector probe ignored |
| `bwc check examples/hello.bw` and `bwc check examples/m2-project` | Exit 0 with empty stdout |
| Release `bwc run examples/hello.bw` | Exact stdout `Blackwall\n3\n` |
| Release `bwc run examples/m1-scalars.bw` | Exact stdout `Count: 4\n1.6\n` |
| Release `bwc run examples/m1.bw` | Exact stdout `Count: 4\n1\n4\n1.5\nfalse\n` |
| Release `bwc run examples/m2-project` | Exact stdout `Bolts: 10\n` |
| Release `bwc lock DIR` on a relocated copy with its lock removed | Exit 0 with empty stdout and byte-identical lock, SHA-256 `ed3a4e20509e76e32ed99c4bcc9b0893f3aba5c7d504170b83bb6ac4ff9a60d4` |
| `strace -f -qq -e trace=network` around the built binary with an empty environment | Empty network traces when locking and running the relocated project |
| `node --test scripts/build-wiki.test.cjs` and `node scripts/build-wiki.cjs <new-output-dir>` | 2 passed and 23 Wiki files generated |

The graph tests cover the 256-package and 512-module boundaries, 4,096
combined dependency and import edges, 1 MiB per source, 8 MiB total source,
100,000 tokens per source, 500,000 tokens per build, 100 diagnostics and
portable path limits. Filesystem tests cover 64 KiB per manifest, 4 MiB
total manifests, bounded source and lock reads, and the 100,000-entry
directory inspection budget. Verifier and type tests retain the global
work, count and depth bounds. The cross-package diamond runs with collection
at every allocation opportunity and checks aliasing through optional arrays.
See the [provider tests](tests/project.rs) and [CLI tests](tests/project_cli.rs).

### Hosted checks and review

The implementation commit `330c360` passed all three named jobs in
[Rust run 46168257971](https://github.com/m1nsook/Blackwall/actions/runs/46168257971)
and the validation job in
[Wiki run 46168257887](https://github.com/m1nsook/Blackwall/actions/runs/46168257887).
The evidence follow-up `e084702` passed all three platforms in
[Rust run 46168569602](https://github.com/m1nsook/Blackwall/actions/runs/46168569602)
and [Wiki run 46168569693](https://github.com/m1nsook/Blackwall/actions/runs/46168569693).
Linux exercised symbolic links locally. Windows exercised both junction
rejection and symbolic link rejection. The Windows job reported that its
symbolic link cases ran. [Windows conformance job](https://github.com/m1nsook/Blackwall/actions/runs/46168569602/job/141051561977)

The M1 exploratory collector probe also passed when invoked separately with
`cargo test --locked --release --lib vm::heap::tests::collector_probe -- --ignored --exact --nocapture`.
An offline `cargo install --locked --offline --path . --root DIR` from the
clean export produced a standalone executable that checked the M2 example
and reproduced its output with an empty environment.

The final coverage patch added filesystem tests for canonical alias
unification and socket rejection, exact dependency path limit tests, and
per-entry checks of the generated lock size. On Linux, formatting and
Clippy passed, debug and release each passed 84 tests with the one
exploratory probe ignored, and the M2 example again checked and printed
`Bolts: 10`. See the draft PR for the exact-head hosted runs.

Final reviewed head `83dd19e65d7f9a30aec4107b469b2943241b7329` passed [three-platform Rust CI](https://github.com/m1nsook/Blackwall/actions/runs/46168864655) and [Wiki validation](https://github.com/m1nsook/Blackwall/actions/runs/46168864673). Independent review inspected the resolver, filesystem and lock adapter, module/type checking, verifier, source provenance and test coverage; hosted logs confirmed 84 regular tests per profile on Linux, 83 on macOS and Windows, zero failures, one ignored exploratory GC probe and actual Windows symbolic-link coverage. PR #18 was merged at `69138137657ba7441d243b6212fc7abf6ba66923`. No independent local rebuild, relocation/network-trace rerun or exhaustive security/dependency audit was performed. M2 is complete for the experimental scope. Diagnostic qualification for a package directory named std and lock refresh ergonomics are follow-up improvements.

### Dependency review and limits

| Direct dependency | Choice |
| --- | --- |
| `toml_edit 0.22.27`, MIT OR Apache-2.0 | TOML 1.0 parser from the maintained [toml-rs project](https://github.com/toml-rs/toml). Pin the TOML 1.0 line and enable only parsing, with the parser's nesting guard enabled. |
| `sha2 0.10.9`, MIT OR Apache-2.0 | Vetted SHA-256 from the maintained [RustCrypto hashes project](https://github.com/RustCrypto/hashes). Use the fixed digest API with default features disabled. |

`cargo tree --locked --target all` resolved 14 transitive packages,
including target-specific and build dependencies. `Cargo.lock` also records
one optional transitive package (`memchr`), for 15 transitive packages in
the lockfile. Cargo package metadata reports MIT, Apache-2.0, or an MIT
license choice for each locked dependency. The manual RustSec check at
advisory database revision `3eebb903ba6c` found three relevant package
entries. The pinned SHA-256, generic-array and hashbrown versions are in
the published patched ranges. The compiler's own Cargo builds depend on
registry artifacts and their checksums. The project loader uses local
paths and bundled source, and the VM gains no host capabilities.

Project filesystem guarantees cover static local layouts. Concurrent
external mutations, full host-process resource isolation and durability
of the directory update across power loss remain outside the contract.
Language and lock formats remain experimental. See the
[package implementation contract](docs/implementation/packages-m2.md).

## Active milestone M3 — native embedding and interoperability

Read the [embedding language specification](docs/specification/embedding-m3.md), [persistent runtime and native ABI contract](docs/implementation/native-abi-m3.md), and [acceptance gates](docs/implementation/m3-acceptance.md). These are delegated initial engineering choices, subject to implementation and independent review.

- [x] Baseline M2 and implement explicit native declarations and export metadata through verified bytecode.
- [x] Establish the safe Rust linked embedding API and independent persistent sessions.
- [x] Implement retained typed values, persistent collection and accounting, resource revocation, and scoped callbacks.
- [x] Verify the Rust embedding reference host and the legacy Linux conformance suite.
- [x] Implement the isolated C adapter, experimental versioned header, ownership guide and diagnostics.
- [x] Build and execute both native reference applications against the release shared library on Linux x86-64, macOS arm64 and Windows x64 MSVC.
- [x] Record embedding measurements and the unsafe boundary premises.
- [ ] Obtain independent review of the final draft head and confirm its workspace, native and Wiki checks.

### Implementation and local evidence

The compiler and VM retain `#![forbid(unsafe_code)]`. The adapter depends
only on the existing compiler crate and the Rust standard library. The
workspace lock records the adapter and introduces no third-party package.
The [embedding guide](docs/implementation/embedding-guide.md) describes
session ownership, the resource contract, commands and platform linkers.

Development and exact-head checks are tracked in [draft PR #20](https://github.com/m1nsook/Blackwall/pull/20).
The unmodified M2 baseline passed 84 Linux tests, with its collector probe
ignored. A clean Git export of `b79badb` passed formatting, workspace Clippy,
99 tests per profile and the legacy examples with exact output. Local checks
of production commit `bb8a7a126dc5b93e6fdac4da0f283cefd75eb87d`, using Rust
and Cargo 1.100.1 on Linux x86-64, confirmed the following results.

| Command | Observed result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --workspace --locked --offline --all-targets -- -D warnings` | Passed |
| `cargo test --workspace --locked --offline` and the same command with `--release` | 99 passed, zero failures and two exploratory probes ignored per profile |
| `cargo build --locked --release --package blackwall-c` and `python scripts/test-native.py` | Both release-native apps passed and the dynamic library exported exactly the header's 32 symbols |
| `cargo run --locked --release --example embed` and the legacy CLI examples | `41\n42\n` for the Rust embedding host. The M0 example printed `Blackwall\n3\n`, the M1 scalar example printed `Count: 4\n1.6\n`, the M1 example printed `Count: 4\n1\n4\n1.5\nfalse\n`, and the M2 project printed `Bolts: 10\n`. M0 and M2 checks succeeded silently. |
| `node --test scripts/build-wiki.test.cjs` and `node scripts/build-wiki.cjs <new-output-dir>` | Two tests passed and 27 Wiki pages generated |

The [hosted Rust run](https://github.com/m1nsook/Blackwall/actions/runs/46173395995)
and [Wiki validation](https://github.com/m1nsook/Blackwall/actions/runs/46173396009)
passed at `bb8a7a1`. The hosted logs show 99 regular tests per profile
on Linux and 98 per profile on macOS and Windows, two ignored probes, and
zero failures. Both native hosts executed on each of the runners below.
Each job compared exact stdout and required empty stderr. The C host printed
`C inventory: 42, retained mutation: 77`. The C++ host printed
`C++ inventory: resource 21, 321 optional round trips`. Each job checked
the same 32 public names against the header. Earlier Windows jobs exposed
`cmd.exe` argument quoting and an MSVC shadowing warning in the C host.
The passing run includes both fixes.

| Runner | Native compiler and linkage evidence |
| --- | --- |
| Linux x86-64 | GCC/G++ 15.2.0. C99 and C++17 link with `-L target/release -lblackwall_c` and an rpath, with `nm -D --defined-only` on the SO. [Logs](https://github.com/m1nsook/Blackwall/actions/runs/46173395995/job/141066647062) |
| macOS arm64 | Apple Clang 21.0.0. C99 and C++17 link with `-L target/release -lblackwall_c` and an rpath, with `nm -gU` on the dylib. [Logs](https://github.com/m1nsook/Blackwall/actions/runs/46173395995/job/141066647203) |
| Windows x64 MSVC | MSVC 19.52.37029. The C99-compatible host compiles in `/std:c11`, and the C++ host uses `/std:c++17`. Both link `blackwall_c.dll.lib` and load `blackwall_c.dll`. Export inspection uses `dumpbin /exports`. [Logs](https://github.com/m1nsook/Blackwall/actions/runs/46173395995/job/141066646912) |

Linux ASan/UBSan host runs passed locally and in CI using the stock Rust
release library. Both native executables also passed locally against a
separately built Linux release cdylib instrumented with nightly Rust
`-Zsanitizer=address`. GCC/G++ 14.2.0 provided ASan and UBSan for the hosts.
The nightly Miri strict-provenance run of the Rust adapter's reentrant
callback test passed, and Miri passed all 11 regular Rust embedding tests
with the timing probe ignored. The wider workspace Miri attempt under
default isolation stopped at the filesystem suite's unsupported `mkdir`
operation. Native sanitizers were exercised on Linux.

### Embedding measurements

The probes ran in a Linux x86-64 VM exposing three vCPUs on an AMD EPYC
7763, with Rust 1.100.1 in release mode and GCC 14.2.0 with `-O2`. One run
of `python scripts/test-native.py --benchmark` at `bb8a7a1` measured
95.043 ms of C process CPU time for 200,000 native-to-guest scalar calls
and releases (0.475 µs per call). The same count of calls including a
guest-to-native callback, retained record mutation and result release took
176.019 ms (0.880 µs per call, checksum 400042).

The release `persistent_heap_probe` at that commit performed 200,000
updates to an inventory rooted across calls. Every update copied a string
through a host callback and replaced a record field with the concatenated
result. One run took 265.099 ms of elapsed time and observed a peak of
7,662 logical heap bytes, 4,004 logical heap bytes at the end, and 415,488
collector work units across 1,562 collections. Reproduce with
`cargo test --locked --release --test embedding persistent_heap_probe -- --ignored --exact --nocapture`.
The call timings include guest work, callback marshalling and root
management. These synthetic probes provide no application latency or
process-memory bound.

### Unsafe boundary and remaining gates

Unsafe operations are confined to the adapter. Numeric pointer checks cover
counts, multiplication, alignment, null and detectable overlap before
borrowing a buffer. Valid accessible storage and non-overlap remain caller
preconditions. Scalar outputs use raw writes and require writable aligned
storage. The callback pointer and userdata must be valid until close.
The owner-thread context uses a synchronous, exclusive borrow published for
the duration of the callback and removed on every return; it cannot call
guest code. The runtime lease releases the registry borrow before user code
and restores or faults the slot on exit. The adapter excludes cross-runtime
operations during callbacks and keeps their explicit error messages
separate from nested ABI diagnostics. See the [header](include/blackwall.h)
and the [boundary source](crates/blackwall-c/src/boundary.rs).

Foreign unwind or longjmp, forged nonnull pointers, abrupt termination,
allocator aborts and library unload with active handles are outside the
recoverable contract. The collector prepays one arena scan for sweep or mark rollback. A
collection budget failure rolls marks back within that allowance and leaves
the session Ready. An invariant failure or Rust callback panic faults the
session and discards the arena and resource registrations. Faulted sessions
allow release of outstanding invalidated value tokens and close. A callback
or guest trap with an intact heap leaves earlier mutations and host effects
in place. No guest or native
callback executes during cleanup.

The code-bearing commit and the documentation follow-up `91aeb23` passed
the hosted native matrix. Watch the [draft PR checks](https://github.com/m1nsook/Blackwall/pull/20/checks)
for the follow-up coverage of the native registry capacity, bounded
diagnostics and mutation before instruction-budget exhaustion.
Independent review of the safe core, unsafe boundary, C header and
final-head evidence remains required. M3 remains open.

### Next milestone

M4 covers tooling, distribution and stabilization. SDK work belongs in a separate repository.
