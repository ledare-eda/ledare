"""Format .txtpb files with the repository's pinned clang-format."""

import argparse
import difflib
import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from tools.format.clang_format_runfile import CLANG_FORMAT_RUNFILE

# Set the language explicitly: clang-format does not recognize .txtpb.
_STYLE = "{BasedOnStyle: Google, Language: TextProto, ColumnLimit: 80}"


def _files(paths: Sequence[str]) -> list[Path]:
    if paths:
        candidates = [
            file
            for name in paths
            for file in (
                Path(name).rglob("*.txtpb") if Path(name).is_dir() else [Path(name)]
            )
        ]
    else:
        result = subprocess.run(
            ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
            check=True,
            stdout=subprocess.PIPE,
        )
        candidates = [
            Path(os.fsdecode(name)) for name in result.stdout.split(b"\0") if name
        ]
    files = sorted(
        {file for file in candidates if file.suffix == ".txtpb" and file.is_file()}
    )
    if not files:
        return []
    # Match rules_lint's exclusions, including for explicit file arguments.
    attributes = subprocess.run(
        [
            "git",
            "check-attr",
            "-z",
            "--stdin",
            "rules-lint-ignored",
            "linguist-generated",
            "gitlab-generated",
        ],
        input=b"".join(os.fsencode(file) + b"\0" for file in files),
        stdout=subprocess.PIPE,
        check=True,
    ).stdout.split(b"\0")
    ignored = {
        Path(os.fsdecode(attributes[index]))
        for index in range(0, len(attributes) - 1, 3)
        if attributes[index + 2] in (b"set", b"true")
    }
    return [file for file in files if file not in ignored]


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["check", "fix"])
    parser.add_argument("files", nargs="*")
    args = parser.parse_args(argv)

    runfiles_dir = runfiles.Create()
    formatter = runfiles_dir.Rlocation(CLANG_FORMAT_RUNFILE) if runfiles_dir else None
    if formatter is None:
        print("failed to locate clang-format in Bazel runfiles", file=sys.stderr)
        return 2

    directory = os.environ.get("BUILD_WORKING_DIRECTORY") or os.environ.get(
        "BUILD_WORKSPACE_DIRECTORY"
    )
    if directory:
        os.chdir(directory)

    status = 0
    for file in _files(args.files):
        original = file.read_bytes()
        result = subprocess.run(
            [formatter, "--assume-filename=message.textproto", f"--style={_STYLE}"],
            input=original,
            stdout=subprocess.PIPE,
            check=True,
        )
        if result.stdout == original:
            continue
        if args.mode == "fix":
            file.write_bytes(result.stdout)
        else:
            status = 1
            sys.stdout.writelines(
                difflib.unified_diff(
                    original.decode().splitlines(keepends=True),
                    result.stdout.decode().splitlines(keepends=True),
                    fromfile=str(file),
                    tofile=f"{file} (formatted)",
                )
            )
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
