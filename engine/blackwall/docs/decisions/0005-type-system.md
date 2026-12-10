# ADR-0005 — Type system and local inference

Status: Accepted for initial development; validation pending
Date: 28 November 2026

## Decision

Use mandatory static checking with local, initializer-based type inference and explicit function parameter and return types (omitted return type means Unit). Types are fixed after declaration. No implicit dynamic escape hatch, general subtyping, overload resolution or global inference in the initial subset. Use expected types for literals where available; otherwise default integer literals to Int and floating-point literals to Float when implemented.

Bindings use let (immutable) and var (mutable); both require an initializer. This intentionally revises the historical mutable let. Binding immutability does not yet define deep immutability of future aggregate types. Function parameters are immutable initially. Require Bool conditions, exact argument counts and compatible argument and result types. Use lexical scope and reject duplicate names in the same scope.

## Initial and planned types

The first executable slice uses Int (signed 64-bit), Bool, String (valid UTF-8) and Unit (one value, no meaningful result). Int64 will be an alias of Int if introduced. Float (IEEE binary64), explicit signed and unsigned integer widths, Float32/Float64, optional T?, arrays, records, enums, generic types and first-class functions are planned directions, not part of this first slice. Aggregate identity, copying and mutation remain open. No raw pointer type is implied.

Int arithmetic is checked in every build mode. Overflow, zero division and minimum Int divided by -1 are defined traps. Integer division truncates toward zero. Literal range errors are compile-time diagnostics, including support for the most negative Int via unary minus. No implicit numeric/string/bool coercion; explicit conversion operations are deferred until additional numeric types exist. String + is concatenation only between strings. String indexing, Unicode iteration, normalization and locale behavior are deferred.

Optional values will be explicit: nonoptional values cannot be null, T? is a distinct optional type, and access requires checked unwrapping or a suitable flow rule. No general null literal is introduced in the first slice. The precise representation, nesting, syntax and flow analysis of optional values require a later specification; foreign values must be validated at their boundary.

## Alternatives and evidence

Luau's gradual typing offers ease of inference but permits unchecked regions; a mandatory checker is preferable for our initial reliability goal. Kotlin's nullable/nonnullable distinction is useful, but its full subtyping and flow analysis are not necessary initially. Go's contextual constants illustrate usability without requiring unchecked conversions. Rust's explicit casts illustrate why conversion semantics must be specified rather than inherited from the implementation language.

Primary sources:
- https://luau.org/typecheck/
- https://kotlinlang.org/docs/null-safety.html
- https://kotlinlang.org/spec/type-inference.html
- https://go.dev/ref/spec
- https://doc.rust-lang.org/reference/expressions/operator-expr.html

These support the comparison, not proof of Blackwall's soundness.

## Consequences and validation

The initial checker can resolve concrete types before bytecode lowering. Reject mismatched initializers, assignments, conditions, arguments, return types, immutable reassignment and unknown names before execution. Check all reachable control-flow paths for non-Unit returns. Validate identical overflow behavior across compiler build profiles. Run positive/negative conformance cases and assert diagnostic locations. No implementation, soundness proof or experimental result exists yet. Reconsider if representative programs reveal excessive annotation burden or if interoperability requires additional explicit types. See the [initial language slice](../specification/initial-language.md).
