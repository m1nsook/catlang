"""Token-aware CatLang structural parser and CPython AST backend."""
from __future__ import annotations

import ast
import builtins
import io
import keyword
import linecache
import token
import tokenize
from dataclasses import dataclass
from types import CodeType

KEYWORDS = {
    "meow": "def", "clowder": "class", "fetch": "import", "sniff": "from",
    "purr": "return", "mrrp": "if", "mrrrp": "elif", "hiss": "else",
    "prowl": "for", "zoomies": "while", "inside": "in", "prrr": "True",
    "grrr": "False", "voidkitty": "None", "pounce": "try",
    "scratch": "except", "groom": "finally", "screech": "raise",
    "nyoom": "async",
    "stalk": "await", "gift": "yield", "stare": "assert",
    "cuddle": "with", "hairball": "lambda", "mew": "and", "nya": "or",
    "nope": "not", "pretend": "as", "like": "as", "be": "is",
    "territory": "global", "hallway": "nonlocal", "chase": "from",
    "bigcat": "super",
}
SOFT_FLOW = {"nap": "break", "scurry": "continue", "loaf": "pass"}
# A token kind outside Python’s tokenizer range, for explicitly quoted names.
QUOTED_NAME = -1

ALIASES = {
    "mraow": "print", "pspsps": "input", "paw": "int", "floof": "float",
    "whisker": "str", "ear": "bool", "litter": "list", "catbox": "dict",
    "beans": "tuple", "colony": "set", "kibble": "bytes", "tail": "len",
    "wander": "range", "unbox": "open", "breed": "type",
}
HEADERS = {"meow", "clowder", "mrrp", "mrrrp", "hiss", "prowl", "zoomies",
           "pounce", "scratch", "groom", "cuddle", "nyoom"}
OPEN = {"(": ")", "[": "]", "{": "}"}
CLOSE = set(OPEN.values())


class CatSyntaxError(SyntaxError):
    """Invalid CatLang source."""


@dataclass(frozen=True)
class Lexeme:
    kind: int
    text: str
    start: tuple[int, int]
    end: tuple[int, int]


@dataclass(frozen=True)
class Statement:
    tokens: tuple[Lexeme, ...]
    body: tuple[Statement, ...] | None = None
    decorator: bool = False
    contextual: str = ""


@dataclass(frozen=True)
class Translation:
    source: str
    line_map: tuple[int, ...]


def fail(message, filename, source, position):
    line, col = position
    lines = source.splitlines()
    original = lines[line - 1] if 0 < line <= len(lines) else ""
    return CatSyntaxError(message, (filename, line, col + 1, original))


def lex(source: str, filename: str) -> list[Lexeme]:
    """Reuse Python's lexical rules for literals and operators, not its grammar."""
    result = []
    lines = source.splitlines(keepends=True)
    offsets = [0]
    for line in lines:
        offsets.append(offsets[-1] + len(line))
    def absolute(pos):
        return offsets[pos[0] - 1] + pos[1]
    try:
        stream = iter(tokenize.generate_tokens(io.StringIO(source).readline))
        for t in stream:
            kind = token.tok_name[t.type]
            if kind == "FSTRING_START":
                # CPython 3.12+ exposes f-string internals. Keep them opaque.
                depth = 1
                end = t.end
                for part in stream:
                    name = token.tok_name[part.type]
                    if name == "FSTRING_START":
                        depth += 1
                    elif name == "FSTRING_END":
                        depth -= 1
                    if not depth:
                        end = part.end
                        break
                if depth:
                    raise fail("Unterminated f-string", filename, source, t.start)
                result.append(Lexeme(token.STRING, source[absolute(t.start):absolute(end)], t.start, end))
                continue
            if t.type in {tokenize.COMMENT, tokenize.NL, tokenize.NEWLINE,
                          tokenize.INDENT, tokenize.DEDENT}:
                continue
            if t.type == tokenize.ERRORTOKEN:
                if t.string == "`":
                    name = next(stream, None)
                    end = next(stream, None)
                    if (name is None or end is None or name.type != token.NAME
                            or keyword.iskeyword(name.string) or end.string != "`"
                            or name.start != t.end or end.start != name.end):
                        raise fail("Expected a Python-compatible identifier between backticks", filename, source, t.start)
                    result.append(Lexeme(QUOTED_NAME, name.string, t.start, end.end))
                    continue
                if t.string.isspace():
                    continue
                raise fail("Unexpected character: " + repr(t.string), filename, source, t.start)
            result.append(Lexeme(t.type, t.string, t.start, t.end))
    except tokenize.TokenError as exc:
        raise fail(str(exc.args[0]), filename, source, exc.args[1]) from None
    except IndentationError as exc:
        raise fail(exc.msg, filename, source, (exc.lineno or 1, max((exc.offset or 1) - 1, 0))) from None
    return result


class Parser:
    def __init__(self, source: str, filename: str):
        self.source, self.filename = source, filename
        self.tokens = lex(source, filename)
        self.index = 0

    @property
    def current(self):
        return self.tokens[self.index]

    def error(self, message):
        return fail(message, self.filename, self.source, self.current.start)

    def advance(self):
        self.index += 1

    def parse(self):
        return self.block(False)

    def block(self, nested, match_body=False):
        statements = []
        while self.current.kind != token.ENDMARKER:
            if self.current.text == "}":
                if not nested:
                    raise self.error("Unexpected closing paw")
                self.advance()
                return tuple(statements)
            statements.append(self.statement(match_body))
        if nested:
            raise self.error("Missing closing paw '}'")
        return tuple(statements)

    def statement(self, match_body=False):
        head = self.current.text if self.current.kind != QUOTED_NAME else ""
        following = self.tokens[self.index + 1:self.index + 3]
        contextual = ""
        if (head == "sniff" and len(following) == 2 and following[0].text == "out"
                and following[1].text not in {"fetch", "import", "."}):
            contextual = "match"
        elif head == "found" and match_body:
            contextual = "case"
        elif head in SOFT_FLOW and following and following[0].text == ";":
            contextual = SOFT_FLOW[head]
        elif head == "claw" and following and (following[0].kind in {token.NAME, QUOTED_NAME}):
            contextual = "del"
        elif (head == "pedigree" and len(following) == 2
              and following[0].kind == token.NAME and following[1].text in {"=", "["}):
            contextual = "type"
        compound = head in HEADERS or contextual in {"match", "case"}
        decorator = head == "@"
        parts = []
        stack = []
        while self.current.kind != token.ENDMARKER:
            t = self.current
            if decorator and parts and not stack and t.start[0] > parts[-1].end[0]:
                return Statement(tuple(parts), decorator=True)
            if not stack:
                if compound and t.text == "{":
                    self.advance()
                    return Statement(tuple(parts), self.block(True, contextual == "match"), contextual=contextual)
                if t.text == ";":
                    if compound or not parts:
                        raise self.error("Expected a block or statement")
                    self.advance()
                    return Statement(tuple(parts), decorator=decorator, contextual=contextual)
                if t.text == "}":
                    raise self.error("Missing ';' before closing paw")
            if t.kind != QUOTED_NAME and t.text in OPEN:
                stack.append(OPEN[t.text])
            elif t.text in CLOSE:
                if not stack or stack.pop() != t.text:
                    raise self.error("Mismatched paws")
            parts.append(t)
            self.advance()
        if decorator and parts and not stack:
            return Statement(tuple(parts), decorator=True)
        raise self.error("Expected '{' for block" if compound else "Missing ';'")


def render(tokens, contextual=""):
    if contextual:
        last = tokens[1] if contextual == "match" else tokens[0]
        first = Lexeme(token.NAME, contextual, tokens[0].start, last.end)
        tokens = (first,) + tokens[2 if contextual == "match" else 1:]
    pieces = []
    prev = None
    for i, t in enumerate(tokens):
        if prev is not None:
            gap = t.start[1] - prev.end[1] if t.start[0] == prev.end[0] else 1
            if gap > 0:
                pieces.append(" " * gap)
        name = t.text
        if t.kind == token.NAME and (prev is None or prev.text != "."):
            name = KEYWORDS.get(name, name)
        pieces.append(name)
        prev = t
    return "".join(pieces)


def translate(source: str, filename: str = "<catlang>") -> Translation:
    statements = Parser(source, filename).parse()
    lines, mapping = [], []
    def emit(text, origin):
        for i, line in enumerate(text.split("\n")):
            lines.append(line)
            mapping.append(origin + i)
    def walk(nodes, depth):
        for stmt in nodes:
            prefix = "    " * depth
            origin = stmt.tokens[0].start[0]
            text = prefix + render(stmt.tokens, stmt.contextual)
            if stmt.body is not None:
                emit(text + ":", origin)
                if stmt.body:
                    walk(stmt.body, depth + 1)
                else:
                    emit(prefix + "    pass", origin)
            else:
                emit(text, origin)
    walk(statements, 0)
    return Translation("\n".join(lines) + "\n", tuple(mapping))


def transpile(source: str, filename: str = "<catlang>") -> str:
    """Return generated Python text (runtime aliases are supplied by execute)."""
    return translate(source, filename).source


def compile_source(source: str, filename: str = "<catlang>") -> CodeType:
    generated = translate(source, filename)
    synthetic = f"<catlang generated: {filename}>"
    try:
        tree = ast.parse(generated.source, filename=synthetic)
        code = compile(tree, synthetic, "exec", dont_inherit=True)
    except SyntaxError as exc:
        index = (exc.lineno or 1) - 1
        original = generated.line_map[index] if 0 <= index < len(generated.line_map) else max(len(source.splitlines()), 1)
        raise fail(exc.msg, filename, source, (original, 0)) from None
    linecache.cache[synthetic] = (len(generated.source), None, generated.source.splitlines(True), synthetic)
    return code


def execute(source: str, filename: str = "<catlang>", namespace: dict | None = None) -> dict:
    """Execute trusted CatLang code with Python privileges, not in a sandbox."""
    code = compile_source(source, filename)
    scope = {} if namespace is None else namespace
    scope.setdefault("__name__", "__main__")
    scope.setdefault("__file__", filename)
    scope.setdefault("__builtins__", dict(vars(builtins), **{alias: getattr(builtins, real) for alias, real in ALIASES.items()}))
    exec(code, scope)
    return scope
