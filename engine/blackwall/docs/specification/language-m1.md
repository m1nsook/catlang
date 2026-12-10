# M1 — Language expansion specification

Status: implemented in M1; see the active plan for verification.
Date: 28 November 2026

This specification extends M0; the existing grammar and observable behavior remain normative except for explicitly described additions. Do not remove existing working syntax. Newly reserved words are a pre-alpha compatibility exception; document them. No game APIs, modules, FFI, concurrency, user-defined generics, exceptions or public bytecode encoding are introduced.

M1 reserves the keywords `struct`, `enum`, `new` and `null`. It also
reserves the new built-in type names, aliases and intrinsic names in
declarations. See the [active plan](../../PLANS.md) for verification.

## Numeric types

Int is signed 64-bit and Int64 is its exact alias. Add Int8, Int16, Int32, UInt8, UInt16, UInt32, UInt64, Float (IEEE binary64, alias Float64), and Float32 (IEEE binary32). Canonicalize aliases before checking signatures and verifier types. Existing default Int is unchanged. Float literals require digits before and after a decimal point, optionally followed by e/E, optional sign and digits; exponent-only decimal syntax such as 1e3 is also allowed. Lex maximal valid numeric tokens and reject malformed exponent forms; 1.field is not a float. No separators, bases, suffixes or leading-dot literals.

An unannotated integer literal defaults to Int; an unannotated decimal/exponent literal defaults to Float. Direct numeric literals use an expected numeric type from annotations, arguments, return types, field initializers, array element types or assignment. Signed integer unary minus directly on a literal permits that type's minimum magnitude. Reject out-of-range literals at compile time; reject negative unsigned literals, including -0. Integral literal tokens can initialize integer types only; float literal tokens can initialize float types only. Do not infer across operators: without an enclosing expected numeric type, operands must resolve to the same type independently; an expected type may propagate through arithmetic/unary minus, but not comparisons or conversions. Mixed typed values require explicit conversion. Keep M0 integer range, checked arithmetic, truncating division and exact left-to-right evaluation. All integer widths trap on overflow/underflow, zero division and signed minimum divided by -1. Unary minus is defined for signed integers and floats only.

Float literals are rounded to the target precision (nearest, ties to even); reject nonfinite literals. Float operations round to their own precision, without implicit promotion or fused operations. Adopt finite-only floats for this initial language: arithmetic overflow to infinity, division by either signed zero and any nonfinite result trap; underflow and signed zero are allowed. Equality and ordering use IEEE numeric comparison for finite values, so signed zeros compare equal. No NaN or infinity constants. This is an explicit language choice, not inherited blindly from Rust.

Use Type(expr) for numeric conversion only, with exactly one operand: integer-to-integer checked mathematical range, integer-to-float rounded (may lose precision), float-to-integer truncation toward zero then mathematical range check, float-to-float rounded and finite-checked. Never rely on Rust saturating float casts without proving bounds; test the exclusive upper limit 2^63/2^64. No bool/string numeric coercion. No implicit conversions between typed numeric values. Print extends to numeric types; decimal formatting is locale-independent, shortest round-trip for the corresponding precision (allow equivalent exponent spelling in non-golden tests), no thousands separators; preserve negative zero as "-0". M0 output remains byte-for-byte unchanged.

## Optional values

T? is a distinct optional type. Nonoptional values cannot contain null. Add null (requires expected T?), some(expr) (constructs T?, infers T from expr if no expected optional type), unwrap(expr) (requires T?, returns T or traps on null), and expr ?? fallback (requires T? on left and matching T on right; evaluates fallback only on null). No automatic wrapping or implicit unwrapping. Direct nested optionals T?? are rejected in M1; optionals inside arrays/fields are allowed. Unit? is permitted. Equality on T? is deferred; use is_null(expr) returning Bool. No optional flow narrowing in M1. An expected optional type is propagated to null and some, not used to silently convert an ordinary expression.

## Arrays

Array<T> is an invariant built-in generic type constructor, not user-defined generics. Literal [a, b] has one element type; infer from first element absent expected type and check subsequent elements with that expected type. Empty [] and a first null require expected Array<T>. No heterogeneous arrays. Array elements may be any M1 type. Array values are mutable shared references: assigning/passing copies reference identity, not contents. let freezes the binding, not the array object. Indexing a[i] requires Int, zero-based; negative/out-of-range indexes trap. Index assignment evaluates receiver then index then RHS once, left-to-right, and bounds-checks at store; reads bounds-check at read. No slices or implicit growth on assignment. len(a) returns Int; push(a, value) returns Unit and appends; pop(a) returns T? (reject pop for Array<T?> in M1, since nested optional types are deferred). pop on empty returns null. Mutations must preserve the type invariant, including through aliases. Length must fit Int and configured budgets. Array equality/ordering are not defined.

## Records and enums

Use nominal struct declarations with fields introduced by let (immutable field) or var (mutable field), and mandatory types. Example:

```text
struct Node {
    let value: Int
    var next: Node?
}

enum Status {
    Ready
    Busy
}
```

Fields separated by newline or semicolon; implicit terminator before }. Enum variants separated by newline or semicolon; require at least one variant, no payloads, explicit integer tags, associated values or ordering. Structs require at least one field. Collect type names first, then resolve field types and signatures, supporting mutually recursive nominal definitions. Types and global functions share a namespace; reject duplicates and reserved names. Type names are not ordinary values. Construct a record with new Node(value: 1, next: null); require every field exactly once, no unknown fields or defaults, evaluate initializers in written order, then store in declared field order. Field reads use receiver.name; assignment requires a var field, independently of whether the binding is let. Structs are mutable shared reference objects with stable identity internal to the runtime; assignment/passing aliases, no implicit copying. Equality/ordering on records is deferred. Enums are nominal scalar values, e.g. Status.Ready. Equality/inequality only for the same enum type. Use if/else for branching; pattern matching and payload enums deferred. Local value shadowing of a type name blocks that name in constructor/variant expressions (type annotations still resolve in the type namespace); diagnose clearly. No methods or implicit self.

## Interpolation and grammar

M0 strings remain literal, including braces. Add f"Hello {name}" for interpolation, allowing only an identifier inside each placeholder (not arbitrary expressions yet). Double {{ and }} produce literal braces; a single unmatched brace is a syntax error. Existing string escapes remain; no newline within a string. Resolve identifiers at the interpolation site and accept the same scalar types as print (including enum only if formatting is later explicitly specified; for M1 reject enum/Unit/aggregate/optional). Concatenate in lexical order and charge generated strings. No implicit conversion outside print/interpolation.

Add tokens [, ], ., ?, ?? and keywords struct, enum, new, null. Reserve built-in type names and intrinsic names (some, unwrap, is_null, len, push, pop, print). Bracketed array literals and indexing suppress newline tokens just like parentheses; angle brackets in types do not suppress newlines. Type grammar: a built-in scalar or nominal identifier or Array<type>, followed by at most one ?. Nested array type closers are separate > tokens; no shift operator. Postfix index and field read bind tighter than unary; ?? binds below || and is right-associative. All old precedences and termination rules remain. Assignment targets are a mutable local, a final array index or a final mutable field; evaluate receiver/index before RHS, without rereading target. Call statements include intrinsic and ordinary calls; no general discarded-expression statements. new is an expression, not a statement. Named initializers/array elements use comma separation, no trailing commas for M1. No assignment expressions, chained assignment, or implicit field calls.

The following productions extend the [M0 grammar](grammar-v0.md). The scalar
productions, statement separators and precedence rules above apply throughout.

```text
declaration = function | struct-declaration | enum-declaration
type        = (IDENT | "Array" "<" type ">") ["?"]
postfix     = primary { "[" expression "]" | "." IDENT }
primary    += "null" | "[" [expression {"," expression}] "]"
             | "new" IDENT "(" [initializer {"," initializer}] ")"
             | FLOAT | INTERPOLATED_STRING
initializer = IDENT ":" expression
coalesce    = logical-or ["??" coalesce]
assignment  = target "=" expression
target      = IDENT | postfix ending in an index or a field selection
```

Struct field declarations use `let` or `var`, name, colon and type. Enum
members are bare identifiers. Each member ends with a newline, semicolon or
the closing brace. A `>` at the end of an array annotation may immediately
precede the initializer's `=`.

## Example target program

```text
struct Node {
    let value: Int
    var next: Node?
}

enum Status {
    Ready
    Busy
}

fn main() {
    let values = [1, 2, 3]
    push(values, 4)
    let count = len(values)
    print(f"Count: {count}")
    let first = new Node(value: values[0], next: null)
    first.next = some(first)
    let other = unwrap(first.next)
    print(other.value)
    let fallback = pop(values) ?? 0
    print(fallback)
    let ratio: Float = 3.0 / 2.0
    print(ratio)
    print(Status.Ready == Status.Busy)
}
```

Expected output: Count: 4, 1, 4, 1.5, false, each on its own line. This example deliberately creates a self-cycle. The collector must safely reclaim it once unreachable; the exact time of collection is not observable.

## Evidence and design limits

Reference comparisons: [Swift optional types](https://docs.swift.org/latest/documentation/the-swift-programming-language/thebasics/), [Swift value/reference distinction](https://docs.swift.org/swift-book/LanguageGuide/ClassesAndStructures.html), [Rust floating-point primitives](https://doc.rust-lang.org/std/primitive.f64.html). Blackwall deliberately chooses reference semantics for mutable aggregates (unlike Swift arrays/structs), explicit optional construction and finite-only floating arithmetic. These are delegated initial design choices, not claims of superiority or verified behavior. Full grammar fixtures, diagnostics and conformance tests must validate this contract; clarify contradictions here before implementing divergent semantics.
