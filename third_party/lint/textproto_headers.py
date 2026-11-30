# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Require the proto file and message at the start of a textproto."""

import argparse
import itertools
import re
import sys
from collections.abc import Sequence
from pathlib import Path, PurePosixPath

_PROTO_FILE = re.compile(r"# proto-file: ([A-Za-z0-9_./-]+\.proto)")
_PROTO_MESSAGE = re.compile(
    r"# proto-message: [A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)*"
)


def problems(header: Sequence[str]) -> list[tuple[int, str]]:
    """Return malformed or missing header lines, with their expected form."""
    offset = 0
    if (
        len(header) >= 3
        and header[0].startswith("# SPDX-FileCopyrightText: ")
        and header[1].startswith("# SPDX-License-Identifier: ")
        and header[2] == ""
    ):
        offset = 3
        header = header[offset:]
    first = _PROTO_FILE.fullmatch(header[0]) if header else None
    issues = []
    if (
        first is None
        or PurePosixPath(first[1]).is_absolute()
        or ".." in PurePosixPath(first[1]).parts
    ):
        issues.append((offset + 1, "# proto-file: path/from/repository/root.proto"))
    if len(header) < 2 or _PROTO_MESSAGE.fullmatch(header[1]) is None:
        issues.append((offset + 2, "# proto-message: package.Message"))
    return issues


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--source-root", type=Path, default=Path("."))
    parser.add_argument("files", nargs="*", type=Path)
    args = parser.parse_args(argv)
    errors = []
    for path in args.files:
        with path.open() as source:
            header = [line.rstrip("\r\n") for line in itertools.islice(source, 5)]
        name = path.relative_to(args.source_root)
        errors.extend(
            f"{name}:{line}: expected {expected!r} at the top of the file"
            for line, expected in problems(header)
        )
    report = "\n".join(errors) + ("\n" if errors else "")
    args.out.write_text(report)
    if report:
        print(report, end="", file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
