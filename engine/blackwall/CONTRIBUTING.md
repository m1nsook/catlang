# Contributing to Blackwall

Blackwall is in the research and foundations phase. Contributions should respect the independent, general-purpose scope of the language.

## Development workflow

Use issues for research, proposals and defects. Start a coherent milestone batch on a focused branch from main (unless an active integration branch is documented) and submit a pull request. Read AGENTS.md and PLANS.md, group related work, and update the living plan with verification and blockers. Document significant architectural decisions, alternatives, evidence and unresolved questions. Include applicable tests and report what was actually verified. Keep experimental work separate from accepted implementation. The project owner delegates routine technical decisions and merging of sufficiently verified changes.

## Local checks

From the repository root, use the toolchain pinned in the project:

```sh
rustup show
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --release
cargo run --locked --release --bin bwc -- run examples/hello.bw
cargo run --locked --release --bin bwc -- run examples/m1-scalars.bw
cargo run --locked --release --bin bwc -- run examples/m1.bw
cargo run --locked --release --bin bwc -- check examples/m2-project
cargo run --locked --release --bin bwc -- run examples/m2-project
node --test scripts/build-wiki.test.cjs
```

The Rust workflow runs these checks on Linux, macOS and Windows. The tests cover
exact example output, diagnostic and exit categories, runtime limits and
malformed internal bytecode. The project tests regenerate locks in isolated
temporary directories and cover relocation, stale inputs and failed
publication. Use `cargo test --locked --test project_cli -- --show-output`
to inspect filesystem test skips on hosts that restrict symlink creation.

## Licensing

Unless explicitly agreed otherwise, contributions intentionally submitted for inclusion in Blackwall are licensed under both the MIT License and Apache License 2.0, permitting recipients to choose either. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE). By submitting a contribution under these terms, you confirm that you have the right to do so. Preserve applicable third-party notices and identify externally sourced material. Do not submit incompatible or unlicensed third-party code.

No copyright assignment or separate contributor license agreement is required by this policy.
