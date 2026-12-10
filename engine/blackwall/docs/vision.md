# Blackwall language design charter

Status: Initial charter accepted under delegated technical authority — 28 November 2026. Validation pending.

## Established requirements

Blackwall is an independent, general-purpose, cross-platform programming language. Its source extension is `.bw`, its compiler is `bwc`, and development began on 28 November 2026. The goal is a functional implementation at some level during 2027, not a fixed release deadline. The development model is open source, under MIT OR Apache-2.0 (ADR-0014).

Blackwall must not depend on any specific application, game, existing mod framework or source language for its semantics. The Cyberpunk 2077 SDK is a separate future repository and consumer of Blackwall's public integration interfaces.

## Developer experience requirements

The owner prioritizes an intelligent, easy-to-use language. Prefer readable code, useful inference, predictable defaults, low configuration burden, integrated tooling and actionable diagnostics. Avoid transferring unnecessary implementation complexity to users. Convenience must not conceal unsafe operations or surprising semantics. Evaluate usability with representative programs and diagnostic examples rather than syntax aesthetics alone.

## Selected identity

Blackwall should investigate reliable, readable programming with first-class native application embedding. Its initial audience may include application extension authors, developers building plugin systems and general-purpose utility developers. Embeddability is a candidate specialization, not a restriction on where programs may run.

This is a hypothesis to validate against existing languages, particularly Lua, Luau, AngelScript and Wren. Distinctive syntax alone is not sufficient differentiation.

## Selected principles

- Define observable semantics before choosing a backend.
- Prefer simple, composable features and useful compile-time guarantees.
- Specify external resources, foreign object lifetimes and failure behavior.
- Preserve diagnostic source locations throughout the toolchain.
- Keep host-specific APIs outside the language specification.
- Make standalone execution and independent native embedding testable.
- Prefer measured evidence over popularity or personal preference.

## Non-goals for the first operational milestone

A production-ready SDK, public package registry, optimizing JIT, complete debugger, self-hosting compiler and exhaustive standard library are not prerequisites. Rust is selected as the primary implementation language (see ADR-0003). The initial execution model is a stack-oriented bytecode interpreter (ADR-0004); automatic ordinary memory management is selected (ADR-0006). Collector validation and full resource contracts remain open. The first executable grammar and runtime contracts are documented separately; future language syntax remains open.

## Historical foundation

The original specification compiled a shared typed source into REDscript and Lua with generated bridge code. Its key reusable idea is explicit, typed communication across execution boundaries. Its game/UI blocks and target-specific emitters are not requirements for the independent language.

## Decision authority

The project owner sets product goals and delegates technical design decisions to the AI-assisted engineering process. Routine architectural choices do not require individual owner approval; document the alternatives, evidence, rationale and consequences in ADRs. Escalate changes to product scope, licensing, release commitments or material trade-offs in developer experience to the owner. The owner retains final authority and may revise any decision. Drafts and research findings do not become accepted automatically. Experimental code remains isolated until evidence is reviewed.
