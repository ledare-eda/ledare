# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Format .txtpb files with the repository's pinned clang-format."""

import argparse
import difflib
import os
import subprocess
import sys
from collections.abc import Sequence

from python.runfiles import runfiles

from ledare.format.sources import files
from tools.format.clang_format_runfile import CLANG_FORMAT_RUNFILE

# Set the language explicitly: clang-format does not recognize .txtpb.
_STYLE = "{BasedOnStyle: Google, Language: TextProto, ColumnLimit: 80}"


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
    for file in files(args.files, ".txtpb"):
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
