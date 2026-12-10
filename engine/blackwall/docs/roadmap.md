# Development roadmap

Status: Draft. Dates are targets, not deadlines.

Development began 28 November 2026. The required direction is an operational language during 2027, with no fixed release date. AI assistance may accelerate implementation and documentation, but does not replace verification.

## Phase 0 — Foundations (start now)

- Establish project charter, requirements and architecture decision process.
- Compare existing language and embedding architectures.
- Define a minimal executable language slice and its observable semantics.
- Specify experiments with acceptance criteria before choosing technologies.
- Licensing selected: MIT OR Apache-2.0. Review external contributions and third-party code for license compatibility.

Exit: Documented design goals consistent with the owner's requirements and a ranked research backlog. Technical decisions proceed under delegated authority; escalate changes to product scope or major usability trade-offs.

## Phase 1 — Feasibility

Validate the selected Rust implementation stack and evaluate execution backends, type semantics, memory representation and host integration. Use bounded experiments; record failures, benchmarks and reproducible commands.

Exit: Enough evidence to select an initial implementation architecture, with unresolved risks documented.

## Phase 2 — First executable vertical slice (2027 target)

Proposed minimum: accept a .bw file; parse and check a small program; execute functions, variables, arithmetic and control flow; report invalid programs with source locations; run conformance tests. Rust is the selected implementation language; the first execution route is a stack-oriented bytecode interpreter, subject to experimental validation.

Exit: A reproducible standalone demonstration on at least one supported host, with a documented route to cross-platform operation.

## Phase 3 — Usable pre-alpha

Expand the type model, modules, basic library and diagnostics. Validate resource management and native interoperability. Test on multiple platforms and with an unrelated native reference host.

Exit: Programs are useful beyond the initial demonstration, and integration contracts are documented and exercised.

## Phase 4 — Tooling and ecosystem

Prioritize formatter, editor integration, debugging, local packages and distribution as justified by usage. A public registry, native optimization and additional backends require separate decisions.

The independent Cyberpunk SDK is a separate repository and roadmap. It may consume early experimental builds, but game-specific requirements must not silently redefine core semantics.

## Active development batch

M0, [first executable Blackwall program](implementation/first-executable.md), and M1, [language expansion and managed heap](implementation/m1-acceptance.md), are merged. M2, [modules and local packages](implementation/m2-acceptance.md), is also merged. The active milestone is M3, [native embedding and interoperability](implementation/m3-acceptance.md). See [PLANS.md](../PLANS.md) for handoff and validation status. Feasibility work and the first implementation can overlap where bounded experiments support the selected contracts. Avoid one PR per small decision.

## Scheduling policy

Progress is gated by evidence, not calendar quarters. Scope may be reduced to keep the 2027 functional target realistic; correctness and reproducible tests are not optional. Parallel work is appropriate when dependencies are understood.
