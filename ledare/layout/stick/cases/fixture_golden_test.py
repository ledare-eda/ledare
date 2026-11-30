# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Golden runner for one family of Ledare's cases on Stick, each case's
finished drawing on each of its PDKs (fixture_goldens.py), handed to
golden/block_golden.rs, which compares them with the golden file or writes
it with `--update` (block_golden.py's `handed_over`)."""

import sys

from ledare.layout import block_golden
from ledare.layout.stick.cases import fixture_goldens
from third_party.python.shard import Shard


def main() -> None:
    rest = fixture_goldens.configured(sys.argv[1:])
    parser = block_golden.parser()
    parser.add_argument("--family", choices=fixture_goldens.FAMILIES, required=True)
    args = parser.parse_args(rest)
    shard = Shard.from_env()
    made = fixture_goldens.entries(args.family, shard=shard)
    sys.exit(block_golden.handed_over(args, made, [], shard=shard))


if __name__ == "__main__":
    main()
