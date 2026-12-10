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
