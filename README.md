# CatLang

**Statically adorable. Dynamically typed.**

CatLang is a cat-themed esoteric programming language with a CPython backend.
The syntax is a joke; the compiler is not. This is an experimental v0.1.2
foundation, not a production-ready Python replacement.

```cat
meow greet(name: whisker) {
    purr f"Meow, {name}!";
}

mraow(greet("world"));
```

## Getting started

Requires Python 3.11 or newer.

```sh
python -m pip install -e ".[dev]"
catlang run examples/hello.cat
catlang check examples/discord_bot.cat
catlang transpile examples/hello.cat
catlang keywords
python -m pytest
```

See [language specification](docs/language.md) and [Discord example](examples/discord_bot.cat).
Install the optional Discord extra with `python -m pip install -e ".[discord]"`.
Set the DISCORD_TOKEN environment variable and enable Message Content Intent in
the Discord developer portal before using the example. Never commit tokens.

The [CatCafe example](examples/catcafe.cat) exercises inheritance, generators, identity checks and exceptions.

## Architecture

Python tokenizer → CatLang recursive block parser → statement tree →
Python source generator → Python AST → CPython bytecode.

No regex-based keyword substitution. Python handles expressions and runtime
semantics. The runtime exposes cat-themed built-in aliases. Third-party Python
APIs keep their original names.

## Status

- Supported: brace blocks, semicolon statements, basic control flow, functions,
  classes, exceptions, decorators, async functions, and Python imports.
- Experimental: Python interoperability. Only covered syntax is guaranteed.
- Pending: native .cat module imports, exact runtime source maps, formatter,
  REPL, package tooling, language server, performance and live Discord testing.
- Generated Python uses runtime aliases; it is not yet a standalone export.
- CatLang runs with normal Python privileges. It is not a security sandbox.

## Roadmap

0.2: module loader, diagnostics and Discord integration tests.
0.3: formatting, project metadata and dependency workflows.
Later: editor tooling, conformance suite, production migration and stable spec.
