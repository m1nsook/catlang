# Initial language slice

Status: M0 language specification
Date: 28 November 2026

## Design

Keep the first program small enough to test from source through the VM. The [initial grammar](grammar-v0.md) defines lexical rules, operator precedence, statement termination and remaining M0 semantic details. Use braces for blocks, parentheses for calls, colon for type annotations and -> for return types. Comments: // line comments initially. No automatic string interpolation in this first slice.

Example:

```text
fn add(a: Int, b: Int) -> Int {
    return a + b
}

fn main() {
    let name = "Blackwall"
    var counter = 0
    while counter < 3 {
        counter = add(counter, 1)
    }
    print(name)
    print(counter)
}
```

Expected output: Blackwall, then 3, each on its own line. The minimal print is a host-provided intrinsic accepting Int, Bool or String; no general overload feature is implied.

## Scope and semantics

- One source file, top-level named functions, one main() returning Unit for the initial CLI host. No module system or global variables initially. Functions may call other declared functions and themselves.
- Int, Bool, String and Unit; let/var declarations with initialized values and optional explicit type annotations. Function parameter types and non-Unit return type are explicit.
- Blocks with lexical scopes, if/else, while, return, assignment to var, calls, arithmetic, comparison, boolean operators and string concatenation.
- Evaluate operands and call arguments left to right. Logical && and || short circuit. Conditions require Bool. Int arithmetic is checked; no implicit coercion. Equality initially compares Int, Bool or String values of the same type; ordered comparison is initially Int-only. String equality compares UTF-8 bytes; no implicit normalization.
- Bare return is valid only in Unit functions; falling off the end is valid only for Unit. Every reachable path in a non-Unit function must return a matching value. Expression statements are initially calls; assignment is a statement.
- Deferred: float, const evaluation, interpolation, optional values, arrays, records, enums, generics, exceptions, modules, FFI, concurrency and advanced memory management.

## Conformance examples

| Case | Expected result |
| --- | --- |
| let x = 1 | inferred Int |
| var x: Int = 1; x = 2 | valid |
| let x: Bool = 1 | type error at initializer |
| let x = 1; x = 2 | immutable binding error |
| var x = 1; x = "text" | type error at assignment |
| if 1 { } | condition type error |
| add(1, true) | argument type error |
| fn f() -> Int { return true } | return type error |
| fn f() -> Int { } | missing return error |
| unknown() | unresolved name error |
| 9223372036854775807 + 1 | defined overflow trap |
| -9223372036854775808 / -1 | defined overflow trap |
| 1 / 0 | defined division-by-zero trap |
| false && (1 / 0 == 0) | false, right operand not evaluated |

The lexical grammar and initial VM contract are specified separately; exact diagnostic codes and public instruction encoding are not yet specified. See the [conformance tests](../../tests/conformance.rs) and [validation status](../../PLANS.md).
