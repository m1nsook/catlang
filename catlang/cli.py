"""Command-line entry point."""
import argparse
from pathlib import Path
import sys
import traceback

from . import __version__, compile_source, execute, transpile


def main(argv=None):
    parser = argparse.ArgumentParser(prog="catlang")
    parser.add_argument("--version", action="version", version=__version__)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("run", "check", "transpile"):
        sub = commands.add_parser(name)
        sub.add_argument("file", type=Path)
        if name == "run":
            sub.add_argument("args", nargs=argparse.REMAINDER)
    args = parser.parse_args(argv)
    try:
        path = args.file.resolve()
        source = path.read_text(encoding="utf-8")
        if args.command == "check":
            compile_source(source, str(path))
        elif args.command == "transpile":
            compile_source(source, str(path))
            print(transpile(source, str(path)), end="")
        else:
            old_argv, old_path = sys.argv, sys.path[:]
            try:
                sys.argv = [str(path), *args.args]
                sys.path.insert(0, str(path.parent))
                execute(source, str(path))
            finally:
                sys.argv = old_argv
                sys.path[:] = old_path
        return 0
    except Exception as exc:
        traceback.print_exception(exc)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
