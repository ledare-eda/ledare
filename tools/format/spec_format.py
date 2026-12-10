# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Format .bench, .spec and .look files, benches, specs and looks as data, with
the format's own formatter, spec_fmt (docs/bench_format.md, "Formatting")."""

import argparse
import difflib
import os
import subprocess
import sys
from collections.abc import Sequence

from python.runfiles import runfiles

from ledare.format.sources import files
from tools.format.spec_fmt_runfile import SPEC_FMT_RUNFILE

# The suffixes of the format's files, which say to spec_fmt which kind each
# is.
SUFFIXES = (".bench", ".spec", ".look")


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["check", "fix"])
    parser.add_argument("files", nargs="*")
    args = parser.parse_args(argv)

    runfiles_dir = runfiles.Create()
    formatter = runfiles_dir.Rlocation(SPEC_FMT_RUNFILE) if runfiles_dir else None
    if formatter is None:
        print("failed to locate spec_fmt in Bazel runfiles", file=sys.stderr)
        return 2

    directory = os.environ.get("BUILD_WORKING_DIRECTORY") or os.environ.get(
        "BUILD_WORKSPACE_DIRECTORY"
    )
    if directory:
        os.chdir(directory)

    status = 0
    for file in sorted(
        found for suffix in SUFFIXES for found in files(args.files, suffix)
    ):
        original = file.read_bytes()
        # A text that doesn't read is left as it is, and its diagnostics,
        # which spec_fmt prints to stderr, fail either mode.
        result = subprocess.run(
            [formatter, f"--name={file}"],
            input=original,
            stdout=subprocess.PIPE,
            check=False,
        )
        if result.returncode != 0:
            status = 1
            continue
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
