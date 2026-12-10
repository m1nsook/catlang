# Blackwall → CatLang consolidation

Decision: 2026-12-10. CatLang is the sole active language product; Blackwall
is the historical engineering baseline, not a second language to develop.

## Baselines

- Blackwall: [3559ad5](https://github.com/m1nsook/Blackwall/commit/3559ad5b18d51ba3a61be70773bc20dfc5955eff).
- CatLang reference interpreter: [619155c](https://github.com/m1nsook/catlang/commit/619155ca5fb79393d2a86a595755809438f9b182).
- Python prototype: legacy/python-prototype branch, not a required runtime.

Blackwall is vendored as ordinary tracked files under engine/blackwall. The
complete 87-file upstream snapshot was copied without alteration: its Git tree
hash is 1fc898ea04f709bf78c2612787736d1ebe2b8d13. No Git submodule or archived
repository access is needed. The snapshot preserves source, tests, original
engineering documentation and MIT OR Apache-2.0 notices. Keep the baseline
intact while porting reviewed components into CatLang; preserve their notices
and attribution. This is a transitional source baseline, not an end-user
runtime dependency. All new development takes place in CatLang.

## Reuse and compatibility

| Blackwall subsystem | Plan |
|---|---|
| syntax.rs | Study spans, diagnostics and grammar; adapt CatLang frontend independently |
| hir.rs / types.rs | Reuse typed analysis where compatible; design dynamic values explicitly |
| bytecode.rs | Retain verifier and instruction contracts, extend through tests |
| vm.rs / vm/heap.rs | Reuse stack VM and generational-handle tracing heap |
| numeric.rs | Reuse checked arithmetic; define CatLang division and numeric semantics |
| modules.rs / project.rs | Adapt local resolver, manifests and reproducible lockfiles |
| vm/embed.rs / crates/blackwall-c | Adapt embedding and host API only after boundary review |
| stdlib / examples / tests | Preserve baseline tests; port language-facing fixtures |

Blackwall has concrete static types; CatLang targets dynamic defaults and
optional checked annotations. Do not claim compatibility or merely rewrite
keywords. Specify dynamic boxing, type checks, aliasing/reference identity,
exception unwinding, closure captures and host handle lifetimes before
changing the VM. CatLang's reference interpreter currently uses copy values;
Blackwall's managed aggregates have different semantics. Resolve that
difference deliberately, not by silently changing existing programs.

## Migration gates

1. Preserve and run both baselines independently on Windows, Linux and macOS.
2. Establish independent CatLang semantic tests, including reserved-name
   collisions, short-circuiting, numeric behavior, source locations and errors.
3. Lower a small explicitly typed CatLang subset into adapted Blackwall HIR
   and verified bytecode; compare outputs with reference interpreter.
4. Implement dynamic values, local scope and closures without weakening
   verifier or heap invariants. Test invalid bytecode and guest allocation limits.
5. Port modules, project metadata, cache format and native embedding.
6. Deliver CatImGui sample through the reviewed host boundary.
7. Retire the duplicate interpreter only after documented parity and tests.

No Python runtime is permitted in the core execution path. Rust is a build
dependency; C/C++ and platform graphics dependencies may be required for
native packages. Python bridge remains optional and unimplemented.
No stable bytecode format or native ABI is promised yet.

## First integration

CatImGui is the flagship library and GUI acceptance target, ahead of Discord.
See [CatImGui](catimgui.md). The language stays general-purpose; ImGui
dependencies do not belong in the core compiler.

## First integrated slice (0.3.0)

The local engine now exposes a CatLang lexer dialect and the main CatLang crate
links it directly. The experimental run-vm/check-vm commands compile original
source to verified bytecode. Dynamic execution remains separate. The imported
baseline's historical hash refers to the original snapshot, before the dialect
changes. See [VM mode](vm-mode.md).
