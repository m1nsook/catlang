"""Build and run independent hosts against the existing Cargo release cdylib."""

import argparse
import os
from pathlib import Path
import platform
import re
import shlex
import subprocess


ROOT = Path(__file__).resolve().parent.parent
HEADER = ROOT / "include" / "blackwall.h"
EXPECTED = {
    "counter": "C inventory: 42, retained mutation: 77\n",
    "inventory": "C++ inventory: resource 21, 321 optional round trips\n",
}


def command(args, **kwargs):
    display = args if isinstance(args, str) else shlex.join(map(str, args))
    print("+", display, flush=True)
    return subprocess.run(args, check=True, **kwargs)


def msvc_environment():
    if os.environ.get("VCToolsInstallDir"):
        return os.environ.copy()
    vswhere = (
        Path(os.environ["ProgramFiles(x86)"])
        / "Microsoft Visual Studio"
        / "Installer"
        / "vswhere.exe"
    )
    root = command(
        [
            vswhere, "-latest", "-products", "*", "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-property", "installationPath",
        ],
        capture_output=True,
        text=True,
    ).stdout.strip()
    if not root:
        raise RuntimeError("Visual Studio x64 C++ build tools are required")
    activate = Path(root) / "VC" / "Auxiliary" / "Build" / "vcvars64.bat"
    # cmd parses its own quotes and does not use the CRT's backslash
    # escaping. With /s the outer quotes are stripped before it runs CALL.
    variables = command(
        f'cmd.exe /d /s /c "call "{activate}" >nul && set"',
        capture_output=True,
        text=True,
        errors="replace",
    ).stdout
    result = os.environ.copy()
    for line in variables.splitlines():
        if "=" in line and not line.startswith("="):
            name, value = line.split("=", 1)
            result[name.upper()] = value
    # Python's Windows executable resolution uses the parent's PATH even
    # when a replacement environment is passed to subprocess.
    os.environ["PATH"] = result["PATH"]
    return result


def exports(library, env):
    system = platform.system()
    if system == "Windows":
        output = command(["dumpbin", "/nologo", "/exports", library], env=env, capture_output=True, text=True).stdout
        return set(re.findall(r"^\s+\d+\s+[0-9A-F]+\s+[0-9A-F]+\s+(\w+)", output, re.M | re.I))
    flags = ["-gU"] if system == "Darwin" else ["-D", "--defined-only"]
    output = command(["nm", *flags, library], env=env, capture_output=True, text=True).stdout
    symbols = {line.split()[-1] for line in output.splitlines() if line.strip()}
    return {symbol.removeprefix("_") for symbol in symbols} if system == "Darwin" else symbols


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release-dir", type=Path, default=ROOT / "target" / "release")
    parser.add_argument("--sanitize", action="store_true", help="Instrument native host executables with ASan and UBSan")
    parser.add_argument("--benchmark", action="store_true")
    args = parser.parse_args()
    release = args.release_dir.resolve()
    build = release.parent / ("native-sanitized" if args.sanitize else "native")
    build.mkdir(parents=True, exist_ok=True)
    system = platform.system()
    print(f"{system} {platform.machine()}", flush=True)
    if system == "Windows":
        if args.sanitize:
            parser.error("the combined ASan/UBSan host run requires a POSIX compiler")
        env = msvc_environment()
        library = release / "blackwall_c.dll"
        import_library = release / "blackwall_c.dll.lib"
        env["PATH"] = str(release) + os.pathsep + env["PATH"]
    else:
        env = os.environ.copy()
        loader = "DYLD_LIBRARY_PATH" if system == "Darwin" else "LD_LIBRARY_PATH"
        env[loader] = str(release) + (os.pathsep + env[loader] if loader in env else "")
        library = release / ("libblackwall_c.dylib" if system == "Darwin" else "libblackwall_c.so")

    actual_symbols = exports(library, env)
    declared_symbols = set(re.findall(r"BW_CALL (bw_\w+)\(", HEADER.read_text()))
    if actual_symbols != declared_symbols:
        raise RuntimeError(f"Export mismatch: missing {declared_symbols - actual_symbols}, extra {actual_symbols - declared_symbols}")
    print(f"Verified {len(actual_symbols)} exported symbols", flush=True)

    for name, extension, standard in [("counter", ".c", "c99"), ("inventory", ".cpp", "c++17")]:
        source = ROOT / "examples" / "native" / (name + extension)
        executable = build / (name + (".exe" if system == "Windows" else ""))
        if system == "Windows":
            standard = "c11" if extension == ".c" else standard
            flags = ["/EHsc"] if extension == ".cpp" else []
            command(
                ["cl", "/nologo", "/Bv", "/W4", "/WX", "/O2", f"/std:{standard}",
                 *flags, f"/I{HEADER.parent}", source, import_library, f"/Fe:{executable}"],
                cwd=build, env=env,
            )
        else:
            compiler = shlex.split(os.environ.get("CC", "cc") if extension == ".c" else os.environ.get("CXX", "c++"))
            command([*compiler, "--version"], env=env)
            flags = ["-fsanitize=address,undefined", "-fno-omit-frame-pointer"] if args.sanitize else []
            if args.sanitize and system == "Linux":
                flags += ["-fno-pie", "-no-pie"]
            if extension == ".cpp":
                flags.append("-pthread")
            command(
                [*compiler, f"-std={standard}", "-O2", "-Wall", "-Wextra", "-Werror", "-pedantic",
                 *flags, "-I", HEADER.parent, source, "-L", release, "-lblackwall_c",
                 f"-Wl,-rpath,{release}", "-o", executable],
                env=env,
            )
        extra = [ROOT / "examples" / "m2-project"] if name == "inventory" else []
        observed = command([executable, *extra], env=env, capture_output=True, text=True)
        if observed.stdout != EXPECTED[name] or observed.stderr:
            raise RuntimeError(f"{name}: stdout={observed.stdout!r}, stderr={observed.stderr!r}")
        print(observed.stdout, end="", flush=True)
        if args.benchmark and name == "counter":
            command([executable, "--benchmark"], env=env)


if __name__ == "__main__":
    main()
