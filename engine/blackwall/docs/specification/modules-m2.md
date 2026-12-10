# M2 — Modules and visibility

Status: implementation and acceptance evidence tracked in [PLANS.md](../../PLANS.md).
Date: 28 November 2026

M2 extends the completed [M1 language](language-m1.md). The language remains independent of any host or game. Preserve M0/M1 source behavior except documented new reserved words and compatible diagnostic extensions. M2 has no global mutable variables, module initializers, wildcard imports, implicit imports, re-exports, function values, remote packages, native plugins or public bytecode format.

## Source units and module identity

A package has a manifest and one root source module: src/main.bw for an application or src/lib.bw for a library. Other modules are files under src/ with a path-derived identity: src/math.bw is math, src/tools/format.bw is tools::format. No module declaration is required. A directory is a namespace, not an implicit module; src/tools.bw and src/tools/format.bw may coexist. No index-file search or extension inference beyond the specified .bw mapping. Non-root modules cannot be named main or lib at the first path component. Module names use portable lowercase ASCII identifiers; see the [package contract](../implementation/packages-m2.md).

Module identity is the resolved package identity plus the full module path (empty path for the root). Nominal types and function symbols belong to their defining module; two records with identical names and fields in different modules are different types. A diamond dependency to the same resolved package shares exactly one definition of each type.

## Imports

Add import, as and pub as reserved words and :: as a maximal-munch token. self, dep and std are contextual roots in import syntax, not globally reserved names.

```text
import self::math
import self::tools::format as fmt
import dep::utilities as util
import dep::utilities::numbers as numbers
import std::math as maths
```

Imports are top-level declarations before any function or nominal declaration, separated by newline or semicolon. A module may import its own package's root as self (cycles still rejected), or an exact module path relative to that package's src directory. dep::alias resolves the library root of the direct dependency named alias in this package's manifest; further components resolve a module in that dependency. std::module resolves an explicitly bundled standard-library module. No bare external names, parent-relative imports, filesystem path strings or indirect access to another package's dependencies. The default local alias is the last component (self for a bare self import); as IDENT replaces it. A portable module or dependency name that is a keyword requires an explicit local alias. Reject duplicate aliases even if targeting the same module. Imports do not introduce unqualified members. Aliases share a namespace with top-level functions and nominal types in that file and cannot be reserved names. Local bindings may not shadow an import alias (diagnose at declaration); this makes qualified paths predictable. Identifiers retain M1 case rules outside portable module/package names.

Imports are resolved before declaration checking, independent of file discovery order. All explicit import edges must resolve, even if unused. Detect import cycles and reject them with an ordered cycle chain including the import locations. Recursion among functions within one module remains permitted. Cyclic nominal references within a module remain permitted. Cross-module recursion or mutually recursive types requiring a cycle are deferred, not silently initialized in arbitrary order. No runtime module loading: the graph is fixed at compilation.

## Public and private declarations

Functions, structs and enums are private to their source module by default. Add pub before fn, struct or enum. Private top-level declarations cannot be accessed through an import, including from another module in the same package. There is no package-private visibility in M2. A pub function or nominal type can be referenced via an explicit import of its defining module. Imported aliases cannot be exported. No implicit export of main; only an application's root must contain main() with no arguments and Unit result; root main must be private. Other modules and library roots may define an ordinary function called main subject to ordinary visibility; it is never an entry point. A library has no required entry point.

A public signature may expose only public nominal types (recursively through optional/array type constructors), in addition to built-in types. Enforce this for public function parameters/results and public struct field types, including publicly readable immutable fields. All fields of a public struct and variants of a public enum are visible wherever the type is accessible; no individual field visibility yet. Existing let/var field mutability is unchanged. Private struct members are accessible in the defining module; a private type cannot leak indirectly through a public signature. Implement visibility at resolution time, not by string matching on emitted bytecode.

A qualified reference must start with a local import alias and one declaration name: alias::name. Extend type annotations (alias::Record, Array<alias::Record?>), function calls (alias::add(1, 2)), constructors (new alias::Record(value: 1)) and enum expressions (alias::Status.Ready). There are no nested namespace traversals from an alias, method calls or qualified assignment to globals. Local and unqualified function/type lookup works as in M1. Built-ins remain reserved and available in all modules. Enum variant and field resolution use M1 rules after the nominal identity is resolved. Source-level aliases do not alter type identity.

## Example

src/math.bw:

```text
pub fn add(a: Int, b: Int) -> Int {
    return a + b
}
```

src/main.bw:

```text
import self::math
import std::math as numbers

fn main() {
    let result = math::add(3, 4)
    print(numbers::max(result, 10))
}
```

Expected output is 10 followed by LF. The standard library alias avoids collision with the local math import.

## Standard library seed

Bundle a small ordinary Blackwall source package with the compiler (not an installed SDK or separately downloaded runtime). Modules std::math and std::logic are initially sufficient: public math min(a: Int, b: Int) -> Int, max(a: Int, b: Int) -> Int, abs(x: Int) -> Int; abs of Int minimum traps using existing checked unary minus. Public logic xor(a: Bool, b: Bool) -> Bool and implies(a: Bool, b: Bool) -> Bool. Write these in .bw using M1 features, with ordinary eager evaluation of function arguments and no special compiler recognition of function names. No filesystem, network, time, random, native access or implicit capability. Imports in the bundled library are confined to its own modules and resolved without filesystem access. The source files are [math.bw](../../stdlib/math.bw) and [logic.bw](../../stdlib/logic.bw). They use the same compiler and runtime as project source. Lock the used bundled source content; compiler upgrades may require explicit lock regeneration.

## Compatibility

Existing bwc check FILE and bwc run FILE keep the single-file behavior, and the existing compile(bytes) and compile_diagnostics(bytes) do not perform ambient filesystem or package resolution. Single-file mode allows pub on declarations (no external consumer), but rejects imports with a source diagnostic explaining how to use a project. No change to guest VM lifecycle or heap ownership. Multi-source programs still lower to a single private verified module/program image with stable per-compilation IDs. No serialized executable or stable ABI promise. The [acceptance criteria](../implementation/m2-acceptance.md) define completion.
