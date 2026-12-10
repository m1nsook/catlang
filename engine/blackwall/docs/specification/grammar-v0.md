# Initial grammar and lexical contract (M0)

Status: accepted initial implementation contract, subject to conformance validation.

This document refines the syntax of the initial language slice; it is not the eventual full language grammar. See the [conformance tests](../../tests/conformance.rs) for the implemented lexer and parser.

## Lexical rules

Source is valid UTF-8. Reject malformed input with an input error; UTF-8 byte offsets are half-open spans. Accept LF and CRLF as line terminators (CRLF counts as one); reject isolated CR. ASCII space and tab are whitespace. Identifiers are ASCII [A-Za-z_][A-Za-z0-9_]* initially; Unicode identifiers are deferred. Keywords: fn, let, var, if, else, while, return, true, false. Built-in type names Int, Bool, String, Unit are reserved in value/type declarations; print is a reserved intrinsic name. Decimal integers use ASCII digits; no separators, prefixes, float tokens or suffixes. Allow leading zeroes as decimal. Do not combine a sign with an integer token. Maximal munch recognizes ->, ==, !=, <=, >=, &&, || before single-character punctuation. Single & and | are errors. Line comments begin // and terminate before the newline. No block comments initially.

Double-quoted strings accept valid UTF-8 text except literal newline and unescaped double quote/backslash; supported escapes are \\, \", \n, \r and \t. Reject unsupported escapes and unterminated strings. No interpolation. Whitespace and newlines within parentheses are ignored (except in strings); outside parentheses newlines are tokens. No automatic continuation after operators. Developers can wrap multiline expressions in parentheses. Source input size and nesting must be bounded before or during parsing.

## Grammar

EBNF notation: { X } zero or more, [ X ] optional, | alternatives. NL is a newline token. SEP is NL or ;. Types are concrete. NEWLINES is zero or more NL. Quoted strings below are grammar terminals.

```ebnf
program      = { SEP } { function { SEP } } EOF ;
function     = "fn" IDENT "(" [ parameters ] ")" [ "->" type ]
               NEWLINES block ;
parameters   = parameter { "," parameter } ;
parameter    = IDENT ":" type ;
type         = "Int" | "Bool" | "String" | "Unit" ;
block        = "{" { SEP } { statement { SEP } } "}" ;
statement    = simple terminator | if_stmt | while_stmt | block ;
terminator   = SEP | /* implicit only immediately before } */ ;
simple       = binding | assignment | return_stmt | call ;
binding      = ("let" | "var") IDENT [ ":" type ] "=" expression ;
assignment   = IDENT "=" expression ;
return_stmt  = "return" [ expression ] ;
if_stmt      = "if" expression NEWLINES block
               [ NEWLINES "else" NEWLINES (block | if_stmt) ] ;
while_stmt   = "while" expression NEWLINES block ;
expression   = logical_or ;
logical_or   = logical_and { "||" logical_and } ;
logical_and  = equality { "&&" equality } ;
equality     = comparison { ("==" | "!=") comparison } ;
comparison   = sum { ("<" | "<=" | ">" | ">=") sum } ;
sum          = product { ("+" | "-") product } ;
product      = unary { ("*" | "/") unary } ;
unary        = ("!" | "-") unary | primary ;
primary      = INTEGER | STRING | "true" | "false" | call
               | IDENT | "(" expression ")" ;
call         = IDENT "(" [ expression { "," expression } ] ")" ;
NEWLINES     = { NL } ;
```

The parser may consume newlines before else only if else follows; otherwise they remain separators or are consumed as block separators. A semicolon between if block and else is invalid. Compound statements do not require terminators. Simple statements require a separator unless immediately before closing brace. Return followed by newline, semicolon or closing brace is a bare return. No trailing commas initially. Binary operators are left-associative, unary operators right-associative. The parser distinguishes call and assignment by lookahead; a bare name or expression is not a valid statement. All source must parse; no silent trailing garbage.

## Semantic clarifications

Function signatures are collected before checking bodies; top-level duplicate functions and shadowing reserved names are errors. Parameters and locals share the function body's outer lexical scope; nested blocks may shadow outer names. A binding initializer resolves before the new binding is introduced. Variables and function calls are distinct syntactic forms; a visible local with the same name as a function cannot be called, so report an error rather than silently calling the function. No function values in M0. All branches are type-checked, including unreachable code. A conservative return analysis treats loops as potentially exiting and accepts a non-Unit function only if all paths return according to these structural rules. Bare return produces Unit; Unit has no literal in M0 but is produced by Unit calls. Allow Unit bindings and parameters; equality/ordering on Unit is not supported. main is required for run and check in M0 and must take no arguments and return Unit.

Int literals represent a nonnegative magnitude within Int range, except the direct unary minus on literal 9223372036854775808 yields Int minimum. Reject larger magnitudes and positive use of that exceptional literal, including inside parentheses before unary minus. Runtime checked arithmetic must not rely on Rust debug overflow behavior. Do not constant-fold arithmetic in M0, so arithmetic failures occur at execution consistently; literal range errors remain compile-time errors. Division truncates toward zero. Logical operators short-circuit left to right. String concatenation and equality follow the initial slice. print takes exactly one Int, Bool or String, returns Unit, and writes the canonical decimal/true/false/UTF-8 value followed by LF via host output. A failed output is a host I/O failure, not an unchecked panic.

This M0 contract intentionally excludes float, optional values, string interpolation, packages, user-defined types, FFI and async. The planned [M1 extension](language-m1.md) specifies additions without changing ordinary M0 string behavior or existing operator semantics.
