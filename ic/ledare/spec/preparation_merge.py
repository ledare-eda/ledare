"""Merge independently prepared batches into one canonical request pool."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ic.ledare.spec.preparation import merge


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--manifest", action="append", default=[])
    parser.add_argument("--requests", action="append", default=[])
    parser.add_argument("--output", required=True)
    parser.add_argument("--requests-output", required=True)
    args = parser.parse_args(argv)
    plan = merge(
        [Path(path) for path in args.manifest],
        [Path(path) for path in args.requests],
        Path(args.requests_output),
    )
    Path(args.output).write_bytes(plan.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
