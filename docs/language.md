# CatLang 0.2 reference language (draft)

This is the supported native subset, not the full planned language.

Source files are UTF-8. Names start with an alphabetic Unicode scalar or
underscore, followed by alphanumeric scalars or underscores. Backticks
quote reserved names; quoted names may be used for definitions and references.
Comments start with #. Strings use single or double quotes with common
backslash escapes; interpolation is not implemented. Blocks use braces;
simple statements require a semicolon.

## Values and operators

Values: signed 64-bit integers, strings, booleans (prrr/grrr), voidkitty and
lists. Values have copy semantics for now. Lists support indexing and
concatenation, not mutation. Negative indexing is supported. There are no
floating-point numbers yet. Integer overflow and division by zero are errors.
Slash truncates toward zero; double slash floors; percent uses floor remainder.
Comparisons do not chain as in Python. be and be nope compare singleton values
(booleans and voidkitty) only. mew/nya short-circuit and return an operand.
nope negates truthiness. Strings index Unicode scalar values, not graphemes.

## Statements

    x = 1;
    x += 2;
    meow double(x) { purr x * 2; }
    mrrp x > 0 { mraow(x); } hiss { loaf; }
    prowl i inside wander(5) { mraow(i); }
    zoomies x > 0 { x -= 1; }
    stare x == 0, "expected zero";

Functions are top-level named declarations and are registered when executed.
They accept positional arguments and have local variables with read-only
fallback to globals. There are no closures or first-class functions.
Assignment in a function writes locally. Return uses purr. nap and scurry
control loops, and loaf is a no-op; these words are contextual and remain
valid ordinary names elsewhere. Function calls support recursion to 128
frames. Parser nesting limits are also 128. No automatic identifier renaming.

## Built-ins

mraow: print arguments separated by spaces and a newline.
tail: list or string length.
wander: materialized integer range (1–3 arguments, maximum 100,000 elements).
litter: empty list.
whisker: string conversion.
ear: truthiness conversion.
paw: integer or integer-string conversion.

Built-in function names are not reserved; user-defined functions can replace
them. A variable with the same name is a non-callable value, not implicitly
renamed. The __name__ global begins as "__main__".

## Diagnostics and limits

Lexical and syntax errors report line and column. Runtime errors report the
containing statement location. check validates grammar and basic control-flow
placement, not runtime types or names. There is no module loading, exception
handling, type checker, bytecode, GC, native Discord support or async runtime
in 0.2.0. There are no execution time or general memory limits; this is not
a sandbox. Future language changes may be breaking before 1.0.
