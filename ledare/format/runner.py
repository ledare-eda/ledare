# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Run the block file formatters, or check declared sources in a lint action."""

from __future__ import annotations

import argparse
import difflib
import os
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

import mdformat
from python.runfiles import runfiles

from ledare.format import markdown_links
from ledare.format.sources import project_files
from ledare.format.tool_paths import FIX_WARNINGS, TOOL_RUNFILES

_DATA_TOOLS = {
    ".schi": "schi",
    ".stk": "stick",
    ".spec": "spec",
    ".bench": "spec",
    ".look": "spec",
}
_STAR_NAMES = {"BUILD", "WORKSPACE"}
_FORMATTERS = {
    "schi",
    "stk",
    "spec",
    "bench",
    "look",
    "star",
    "py",
    "bazel",
    "bzl",
    "md",
}
_CHECKERS = (_FORMATTERS - {"py"}) | {"ruff", "markdown_links"}


def _formatter(name: str) -> str:
    file = Path(name)
    if file.name in _STAR_NAMES or file.suffix == ".bazel":
        return "bazel"
    return file.suffix.removeprefix(".")


@dataclass(frozen=True)
class Source:
    name: str
    path: Path


def _kind(name: str) -> str:
    file = Path(name)
    if file.name in _STAR_NAMES or file.suffix in {".bazel", ".bzl", ".star"}:
        return "starlark"
    return file.suffix


def _tool(name: str) -> str:
    files = runfiles.Create()
    found = files.Rlocation(TOOL_RUNFILES[name]) if files else None
    if found is None:
        raise RuntimeError(f"cannot locate {name} in Bazel runfiles")
    return found


def _starlark_type(name: str) -> str:
    basename = Path(name).name
    if basename == "BUILD" or basename.endswith("BUILD.bazel"):
        return "build"
    if basename.endswith("MODULE.bazel"):
        return "module"
    if basename == "WORKSPACE" or basename.endswith("WORKSPACE.bazel"):
        return "workspace"
    return "bzl" if name.endswith(".bzl") else "default"


def _run(
    command: Sequence[str], data: bytes | None = None, *, cwd: Path | None = None
) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(
        command,
        cwd=cwd,
        input=data,
        stdout=subprocess.PIPE,
        env={
            **os.environ,
            "RAYON_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
            "GOMAXPROCS": "1",
        },
        check=False,
    )


def _changed(source: Source, original: bytes, formatted: bytes, fix: bool) -> int:
    if original == formatted:
        return 0
    if fix:
        source.path.write_bytes(formatted)
        return 0
    sys.stdout.writelines(
        difflib.unified_diff(
            original.decode().splitlines(keepends=True),
            formatted.decode().splitlines(keepends=True),
            fromfile=source.name,
            tofile=f"{source.name} (formatted)",
        )
    )
    return 1


def _format(source: Source, fix: bool, lint: bool = False) -> int:
    kind = _kind(source.name)
    if kind not in _DATA_TOOLS and kind not in {"starlark", ".md"}:
        return 0
    original = source.path.read_bytes()
    if kind in _DATA_TOOLS:
        command = [_tool(_DATA_TOOLS[kind]), f"--name={source.name}"]
        # The lint refuses a spec's tests marked `run_only`, a reading's mark
        # that the formatter prints and its check accepts.
        if lint and _DATA_TOOLS[kind] == "spec":
            command.append("--lint")
        result = _run(command, original)
        if result.returncode:
            return 1
        return _changed(source, original, result.stdout, fix)
    if kind == "starlark":
        mode = "fix" if fix else "check"
        warnings = FIX_WARNINGS if fix else "all"
        file_type = _starlark_type(source.name)
        result = _run(
            [
                _tool("buildifier"),
                f"-mode={mode}",
                f"-lint={'fix' if fix else 'warn'}",
                f"-warnings={warnings}",
                f"-type={file_type}",
                f"-path={source.name}",
            ],
            original,
        )
        if result.returncode:
            sys.stdout.buffer.write(result.stdout)
            return 1
        return _changed(source, original, result.stdout, True) if fix else 0
    if kind == ".md":
        formatted = mdformat.text(
            original.decode(),
            options={"wrap": 80, "number": True, "compact_tables": True},
            extensions={"gfm"},
        ).encode()
        return _changed(source, original, formatted, fix)
    return 0


def _lint_python(ruff: str, files: Sequence[Source], config: str | None) -> int:
    command = [ruff, "check", "--no-fix", "--force-exclude"]
    if config:
        command.append(f"--config={Path(config).absolute()}")
    status = 0
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        # Ruff looks for modules at their original paths when sorting imports.
        # It only needs their names for that lookup and reads the text on stdin.
        for source in files:
            name = Path(source.name)
            if name.is_absolute() or ".." in name.parts:
                raise RuntimeError(f"expected a project-relative source name: {name}")
            module = root / name
            module.parent.mkdir(parents=True, exist_ok=True)
            module.touch()
        for source in files:
            result = _run(
                [*command, f"--stdin-filename={source.name}", "-"],
                source.path.read_bytes(),
                cwd=root,
            )
            sys.stdout.buffer.write(result.stdout)
            status |= bool(result.returncode)
    return int(status)


def _python(files: Sequence[Source], mode: str, config: str | None) -> int:
    if not files:
        return 0
    ruff = _tool("ruff")
    if mode == "lint":
        return _lint_python(ruff, files, config)
    paths = [str(file.path) for file in files]
    imports = [ruff, "check", "--select", "I", "--force-exclude"]
    formatting = [ruff, "format", "--force-exclude"]
    if mode == "fix":
        imports.append("--fix-only")
    else:
        imports.append("--no-fix")
        formatting.extend(["--check", "--diff"])
    status = 0
    for command in [imports, formatting]:
        result = _run([*command, *paths])
        sys.stdout.buffer.write(result.stdout)
        status |= bool(result.returncode)
    return int(status)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, fromfile_prefix_chars="@")
    parser.add_argument("mode", choices=["fix", "check", "lint"])
    parser.add_argument("files", nargs="*")
    parser.add_argument("--source", action="append", default=[])
    parser.add_argument("--name", action="append", default=[])
    parser.add_argument("--path", action="append", default=[])
    parser.add_argument("--python-config")
    parser.add_argument("--report", type=Path)
    parser.add_argument("--formatters", default=",".join(sorted(_FORMATTERS)))
    parser.add_argument("--checkers", default=",".join(sorted(_CHECKERS)))
    args = parser.parse_intermixed_args(argv)
    selection = args.checkers if args.mode == "lint" else args.formatters
    enabled = set(selection.split(",")) if selection else set()
    allowed = _CHECKERS if args.mode == "lint" else _FORMATTERS
    if unknown := enabled - allowed:
        parser.error(f"unknown formatter/checker: {', '.join(sorted(unknown))}")
    if args.mode == "lint":
        if len(args.source) != len(args.name):
            parser.error("each --source needs one --name")
        sources = [
            Source(name, Path(path))
            for name, path in zip(args.name, args.source, strict=True)
        ]
    else:
        directory = os.environ.get("BUILD_WORKING_DIRECTORY") or os.environ.get(
            "BUILD_WORKSPACE_DIRECTORY"
        )
        if directory:
            os.chdir(directory)
        sources = [Source(str(path), path) for path in project_files(args.files)]
    status = 0
    if ("ruff" if args.mode == "lint" else "py") in enabled:
        status = _python(
            [source for source in sources if _kind(source.name) == ".py"],
            args.mode,
            args.python_config,
        )
    for source in sources:
        if _kind(source.name) != ".py" and _formatter(source.name) in enabled:
            status |= _format(source, args.mode == "fix", args.mode == "lint")
    if args.mode == "lint" and "markdown_links" in enabled:
        documents = {
            source.name: markdown_links.parse(source.path.read_text())
            for source in sources
            if _kind(source.name) == ".md"
        }
        errors = markdown_links.problems(documents, set(args.path))
        for error in errors:
            print(error, file=sys.stderr)
        status |= bool(errors)
    if args.mode == "lint" and not status and args.report:
        args.report.touch()
    if args.mode == "check":
        print("format.check: FAILED" if status else "format.check: PASSED", flush=True)
    return int(bool(status))


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except KeyboardInterrupt:
        print("format.check: INTERRUPTED", file=sys.stderr)
        sys.exit(130)
    except (
        OSError,
        RuntimeError,
        UnicodeError,
        subprocess.CalledProcessError,
    ) as error:
        print(error, file=sys.stderr)
        sys.exit(2)
