# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes what a block's generator is one of,
`<name>_generator_identity.binpb`, a binary `ledare.GeneratorIdentity`
(ledare/block.proto), from the block's generator file: its table with each
record's identity alone (generator_file.py, `identity`), for a program that
compares generators and reads none, as the pool's readings. An edit of a
schematic's text, which the generator file holds, reruns this action alone,
whose output stays the same.

Usage (see `_block` in ledare/ledare.bzl):

    generator_identity --generator=<name_generator.binpb>
        --output=<name_generator_identity.binpb>
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.block_pb2 import SchematicGenerator
from ledare.schematic.procedural.generator_file import GeneratorError, identity


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--generator", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args(argv)
    try:
        found = identity(SchematicGenerator.FromString(args.generator.read_bytes()))
    except GeneratorError as error:
        print(f"{args.generator}: {error}", file=sys.stderr)
        return 1
    args.output.write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
