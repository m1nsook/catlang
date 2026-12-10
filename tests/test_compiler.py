import asyncio
import pytest
from catlang import CatSyntaxError, compile_source, execute, transpile


def test_hello(capsys):
    execute('mraow("meow");')
    assert capsys.readouterr().out == "meow\n"


def test_control_flow():
    scope = execute("""
result = [];
prowl i inside wander(6) {
    mrrp i == 2 { scurry; }
    mrrrp i == 5 { nap; }
    hiss { result.append(i); }
}
""")
    assert scope["result"] == [0, 1, 3, 4]


def test_functions_and_annotations():
    scope = execute('meow f(x: paw = 2) -> paw { purr x + 1; } result = f();')
    assert scope["result"] == 3


def test_classes():
    scope = execute("""
clowder Base { meow call(kitteh) { purr 10; } }
clowder Cat(Base) {
    meow call(kitteh) { purr bigcat().call() + 1; }
}
result = Cat().call();
""")
    assert scope["result"] == 11


def test_async_and_decorator():
    scope = execute("""
fetch asyncio;
meow deco(fn) { purr fn; }
@deco
nyoom meow run() {
    stalk asyncio.sleep(0);
    purr "purr";
}
""")
    assert asyncio.run(scope["run"]()) == "purr"


def test_errors_and_finally():
    scope = execute("""
result = [];
pounce { screech ValueError("hiss"); }
scratch ValueError pretend e { result.append(str(e)); }
groom { result.append("done"); }
""")
    assert scope["result"] == ["hiss", "done"]


def test_nested_dicts_strings_comments():
    scope = execute('x = {"meow": {"x": 1}}; # meow {\ntext = "hiss; }"; y = f"{x[\'meow\'][\'x\']}";')
    assert scope["text"] == "hiss; }"
    assert scope["y"] == "1"


def test_attributes_not_rewritten():
    scope = execute('sniff types fetch SimpleNamespace; obj = SimpleNamespace(); obj.meow = 3; result = obj.meow;')
    assert scope["result"] == 3


def test_empty_block():
    scope = execute('meow f() {} result = f();')
    assert scope["result"] is None


@pytest.mark.parametrize("source", ["x = 1", "mrrp prrr { x = 1; ", "x = (1];", "purr 1;"])
def test_invalid(source):
    with pytest.raises(CatSyntaxError):
        compile_source(source)


def test_diagnostic_filename_and_line():
    with pytest.raises(CatSyntaxError) as error:
        compile_source("x = 1;\ny = ;", "test.cat")
    assert error.value.filename == "test.cat"
    assert error.value.lineno == 2


def test_transpile():
    assert transpile("meow f() { purr prrr; }") == "def f():\n    return True\n"


def test_identity_and_exception_aliases():
    scope = execute("""
fetch math like m;
result = [];
mrrp voidkitty be voidkitty { result.append(m.floor(1.9)); }
pounce { screech ValueError("hiss"); }
scratch ValueError like e { result.append(str(e)); }
""")
    assert scope["result"] == [1, "hiss"]


def test_empty_bowl_short_circuit():
    scope = execute("bowl = []; dry = nope bowl nya bowl[0] be voidkitty;")
    assert scope["dry"] is True


def test_catcafe_example(capsys):
    from pathlib import Path
    path = Path("examples/catcafe.cat")
    execute(path.read_text(encoding="utf-8"), str(path))
    assert capsys.readouterr().out.splitlines() == [
        "Mochi got tuna", "*yawn* nap #1", "tuna", "salmon", "chicken",
        "Empty bowl: list index out of range", "Cleaned up.",
    ]


def test_scopes():
    scope = execute("""
count = 0;
meow outer() {
    n = 2;
    meow inner() {
        territory count;
        hallway n;
        n += 1;
        count = n;
    }
    inner();
    purr n;
}
result = outer();
""")
    assert scope["result"] == scope["count"] == 3


def test_exception_chaining():
    with pytest.raises(ValueError) as error:
        execute('pounce { screech KeyError("orig"); } scratch KeyError like orig { screech ValueError("outer") chase orig; }')
    assert isinstance(error.value.__cause__, KeyError)


def test_pattern_matching():
    scope = execute("""
found = 2;
sniff out [found, 3] {
    found [x, y] mrrp x == 2 { result = x + y; }
    found _ { result = 0; }
}
""")
    assert scope["result"] == 5
    assert scope["found"] == 2


def test_type_alias():
    import sys
    if sys.version_info < (3, 12):
        with pytest.raises(CatSyntaxError):
            compile_source("pedigree Name = whisker;")
    else:
        scope = execute("pedigree Name = whisker;")
        assert scope["Name"].__value__ is str


def test_builtin_shadowing_and_contextual_identifiers():
    scope = execute("tail = 5; paw = 6; pedigree = 7; found = 8; result = tail + paw + pedigree + found;")
    assert scope["result"] == 26


def test_contextual_method_names():
    scope = execute("clowder Cat { meow nap(kitteh) { purr 9; } } result = Cat().nap();")
    assert scope["result"] == 9


def test_match_does_not_capture_import_from_out():
    assert transpile("sniff out fetch value;") == "from out import value\n"
    assert transpile("sniff out.sub fetch value;") == "from out.sub import value\n"


def test_cat_names_and_flow_statements_coexist():
    scope = execute("""
nap = 5;
loaf = 3;
scurry = 2;
claw = 4;
result = [];
prowl i inside wander(4) {
    mrrp i == 1 { scurry; }
    mrrp i == 3 { nap; }
    result.append(i + nap + loaf + scurry + claw);
}
meow blank() { loaf; }
claw claw;
""")
    assert scope["result"] == [14, 16]
    assert "claw" not in scope
    assert scope["blank"]() is None


def test_quoted_keyword_identifiers():
    scope = execute("""
`meow` = 7;
meow `purr`(`hiss`) { purr `hiss` + `meow`; }
result = `purr`(2);
""")
    assert scope["result"] == 9


def test_quoted_import_alias_and_call_keyword():
    scope = execute("""
fetch math like `groom`;
meow f(`like`) { purr `like`; }
result = f(`like`=`groom`.floor(3.9));
""")
    assert scope["result"] == 3


@pytest.mark.parametrize("source", ["`hello world` = 1;", "`class` = 1;", "`meow = 1;"])
def test_invalid_quoted_identifier(source):
    with pytest.raises(CatSyntaxError):
        compile_source(source)
