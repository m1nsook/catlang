from pathlib import Path

from catlang import compile_source


def test_examples_compile():
    for path in Path("examples").glob("*.cat"):
        compile_source(path.read_text(encoding="utf-8"), str(path))
