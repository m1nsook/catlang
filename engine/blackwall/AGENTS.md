# Blackwall engineering instructions

Read this file, README.md, docs/vision.md, docs/decisions/README.md, docs/specification/initial-language.md, docs/specification/grammar-v0.md, and docs/implementation/first-executable.md before substantial work. Read the relevant ADRs before changing semantics. The repository is the source of truth; verify the actual branch, PRs, files and CI state at the start of each session.

## Mission and authority

Build an independent, general-purpose, cross-platform language that is intelligent, predictable and easy to use. Rust and Cargo are the core implementation stack; use a stack bytecode interpreter initially. The .bw extension, bwc command, MIT OR Apache-2.0 licensing and operational 2027 target are established. No Cyberpunk-specific code or dependencies belong here. The owner delegates ordinary technical choices and merges after verification; do not infer authority to change licensing, product scope, security settings, credentials, releases or unrelated repositories.

## Work in coherent batches

Use a single feature/research branch and PR for a meaningful deliverable, with focused commits. Do not open one PR per ADR, trivial document or small internal step. Read PLANS.md and its linked milestone specifications for the active milestone. When assigned a milestone, carry it through implementation, integration, tests, documentation and review within the available execution session; do not stop merely because a subtask is finished. Record progress, remaining work, evidence and blockers in PLANS.md so another session can resume. Do not claim ongoing work after a session ends. Respect task and tool boundaries.

## Engineering rules

- Treat accepted ADRs as initial decisions subject to validation, not immutable truths. Record significant deviations and evidence.
- Keep language semantics independent of bytecode, Rust implementation details and hosts. Do not expand scope just to make architecture look extensible.
- Prefer safe Rust, minimal dependencies, deterministic diagnostics and explicit resource bounds. Keep the compiler and VM under forbid(unsafe_code). M3 permits narrowly scoped unsafe code only in a separate C ABI adapter after safe Rust interface validation, with explicit safety comments and independent boundary review. No unrestricted FFI.
- Build positive and negative conformance tests. Preserve source spans through lowering and errors. Verify checked arithmetic in both debug and release. Test failure and resource exhaustion.
- Never invent test results or claim a feature works because code exists. Run applicable commands when tooling is available; state exact failures or missing tools. A metadata-only GitHub Actions success is not a compiler test.
- Before adding dependencies, check license, maintenance, necessity and supply-chain exposure. Preserve notices.
- Use the current default branch as base unless an active integration branch is documented. Avoid destructive branch operations, bypassing required checks or unreviewed changes to workflows. Merge only reviewed, complete PRs with applicable engineering checks passing, using the exact reviewed head when possible. Automatic labeling is administrative, not a merge gate unless explicitly required by GitHub.
- Keep production code separate from discarded experiments. Use the simplest design that meets stated requirements; do not create empty ecosystem crates or speculative public APIs.

## Completion standard

For a coding batch: reproduce the feature from a clean checkout, run formatting, linting and tests appropriate to the change (including release-mode semantic tests), review the diff for correctness and regressions, update user and developer docs, and report remaining limitations. If an essential tool is missing, preserve work on the branch and report the blocker rather than treating it as verified. No secrets, private machine paths or personal information in public commits.
