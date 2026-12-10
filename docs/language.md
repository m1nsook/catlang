# CatLang 0.1 draft specification

A program is a sequence of statements. Simple statements end in a semicolon.
Compound statements introduce a brace-delimited block. Empty blocks are
equivalent to Python pass. Decorators terminate at a newline or semicolon.
Comments begin with #. Strings and expressions use Python lexical syntax.

    program   := statement*
    statement := simple ";" | header "{" statement* "}" | decorator
    decorator := "@" expression (newline | ";")

Headers include meow, clowder, mrrp, mrrrp, hiss, prowl, zoomies, pounce,
scratch, groom, cuddle and nyoom. The first unparenthesized opening brace
in a header starts the body; wrap dictionary and set expressions in
parentheses in headers. Continuation clauses use the same syntax as headers.

| CatLang | Python |
|---|---|
| meow, clowder | def, class |
| fetch, sniff, pretend | import, from, as |
| mrrp, mrrrp, hiss | if, elif, else |
| prowl, zoomies, inside | for, while, in |
| purr, gift | return, yield |
| pounce, scratch, groom, screech | try, except, finally, raise |
| nap, scurry, loaf | break, continue, pass |
| nyoom, stalk | async, await |
| prrr, grrr, voidkitty | True, False, None |
| mew, nya, nope | and, or, not |
| cuddle, claw, stare, hairball | with, del, assert, lambda |

Built-in aliases: mraow (print), pspsps (input), paw (int), floof (float),
whisker (str), ear (bool), litter (list), catbox (dict), beans (tuple),
colony (set), kibble (bytes), tail (len), wander (range), unbox (open),
bigcat (super), breed (type). These are runtime names and may be shadowed.
Keyword aliases are reserved except after a dot. Python identifiers and
built-ins remain available; kitteh is a conventional instance parameter.
F-string interpolations currently use Python syntax, not CatLang keywords.

The grammar is deliberately partial. Python validates expression and
statement semantics after structural parsing. Python syntax errors are mapped
to approximate original lines; runtime tracebacks show generated Python.
Original indentation is not semantic inside braces; top-level Python tokenizer
indentation restrictions still apply. Multi-line string content is retained.
Python match/case and type alias statements are not guaranteed. Importing .cat
files as modules is not supported in this release.
