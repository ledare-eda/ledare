"""Run Ruff import sorting and formatting as one formatter, then keep the
routing pictures in `*_picture.py` and `*_layout.py` files in their kept form.
Benches and specs as data, `.bench` and `.spec`, are left to their own
formatter, spec_format."""

import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from tools.format.ruff_runfile import RUFF_RUNFILE

# The suffixes of the files of benches and specs as data
# (tools/format/spec_format.py).
_DATA = (".bench", ".spec")


def _run(ruff: str, args: Sequence[str], files: Sequence[str]) -> int:
    return subprocess.run(
        [ruff, *args, *files],
        env={**os.environ, "RAYON_NUM_THREADS": "1"},
        check=False,
    ).returncode


def _pictures(files: Sequence[str], *, check: bool) -> int:
    pictures = [file for file in files if file.endswith(("_picture.py", "_layout.py"))]
    if not pictures:
        return 0
    # Imported only when needed: it brings the layout library with it.
    from ledare.layout.routing.pictures.formatting import format_files

    return format_files(pictures, check=check)


def main(argv: Sequence[str]) -> int:
    if len(argv) < 2:
        print(f"usage: {argv[0]} <check|fix> [files...]", file=sys.stderr)
        return 2

    runfiles_dir = runfiles.Create()
    if runfiles_dir is None:
        print("failed to initialize Bazel runfiles", file=sys.stderr)
        return 2

    ruff = runfiles_dir.Rlocation(RUFF_RUNFILE)
    if ruff is None:
        print(f"failed to locate Ruff runfile: {RUFF_RUNFILE}", file=sys.stderr)
        return 2

    mode = argv[1]
    given = list(argv[2:])
    # Benches and specs as data are spec_format's, by the format's own
    # formatter, though rules_lint gives every *.spec as Python, by
    # linguist's list.
    files = [file for file in given if not file.endswith(_DATA)]
    if given and not files:
        return 0
    workspace_directory = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if workspace_directory:
        workspace = Path(workspace_directory)
        files = [
            str(path if path.is_absolute() else workspace / path)
            for file in files
            if (path := Path(file))
        ]

    if mode == "check":
        import_status = _run(
            ruff,
            ["check", "--select", "I", "--force-exclude"],
            files,
        )
        format_status = _run(
            ruff,
            ["format", "--check", "--force-exclude", "--diff"],
            files,
        )
        picture_status = _pictures(files, check=True)
        return import_status or format_status or picture_status

    if mode == "fix":
        import_status = _run(
            ruff,
            ["check", "--select", "I", "--fix-only", "--force-exclude"],
            files,
        )
        if import_status != 0:
            return import_status
        format_status = _run(ruff, ["format", "--force-exclude"], files)
        return format_status or _pictures(files, check=False)

    print(f"unknown mode: {mode}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
