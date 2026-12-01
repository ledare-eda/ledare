# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A table's writer for the tests of ledare/tables: it writes its
`--line`s, then the lines of each file after its comment header, to the
path that `--output` gives, as a block's table's writer does."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from itertools import dropwhile
from pathlib import Path

from python.runfiles import runfiles


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--line", action="append", default=[])
    parser.add_argument("--output", required=True)
    parser.add_argument("sources", nargs="+")
    args = parser.parse_args(argv)
    files = runfiles.Create()
    texts = []
    for source in args.sources:
        located = files.Rlocation(source) if files is not None else None
        if located is None:
            print(f"{source} isn't in the runfiles", file=sys.stderr)
            return 1
        lines = Path(located).read_text(encoding="utf-8").splitlines(keepends=True)
        texts.extend(
            dropwhile(lambda line: line.startswith("#") or not line.strip(), lines)
        )
    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text("".join(line + "\n" for line in args.line) + "".join(texts))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
