# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Whose code each module that a block places is, as the matching check
reads it (matching.py's `report`, its `foreign`): the modules that another
block's code made, by name, with whose code each is, written by the
block's `<block>_<pdk>_matching_origins` action, which imports the block's
code to build its schematic, for the check's action, which imports none, so
that an edit of the block's code reruns the check only where it changes
what this writes (decisions/signoff.md, "The matching check reads
whose code each placed module is from a file of its own, ...").

    matching_origins origins --generator=<path>
                     --parameters-file=<path> --pdk=<pdk>
                     [--other=<target>|<path>|<module>,... ...]
                     --origins=<path>

`--generator` and `--parameters-file` are the block's generator file
(ledare/block.py) and its parameters, of which it builds the schematic,
reading nothing of its layout; an `--other`
entry is a block whose code another block's is, as the children test reads
it (ledare/child.py). `--origins` is written, a binary MatchingOrigins,
sorted by module."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare import arguments, parameters
from ledare import child as child_lib
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.signoff.matching import matching_origins_pb2


def foreign_modules(
    schematic: Block, others: Sequence[child_lib.Other]
) -> dict[str, str]:
    """The modules that another block's code made, of those that
    `schematic` places and that its own modules place, by name, each with
    whose code it is ("made by <generator>, the code of <target>", the
    generator as messages name it, `Generator.reference`):
    of `others`, the blocks that the block depends on, the one that
    declares the generator that made it, or else that defines it in its
    sources, as the children test classifies modules (ledare/child.py's
    `whose`). Inside such a module, its own block's tests look."""
    parent = schematic.origin.generator if schematic.origin else None
    found: dict[str, str] = {}
    visited: set[int] = set()

    def visit(block: Block) -> None:
        if id(block) in visited:
            return
        visited.add(id(block))
        for placed in block.blocks.values():
            made = placed.origin
            owner = (
                None
                if made is None
                else child_lib.whose(made.generator, parent, others)
            )
            if owner is None:
                # The block's own, or a module without a generator, its
                # maker's: what it places is the block's too.
                visit(placed)
            else:
                reference, other = owner
                found[placed.name] = f"made by {reference}, the code of {other.target}"

    visit(schematic)
    return found


def origins(foreign: dict[str, str]) -> matching_origins_pb2.MatchingOrigins:
    """`foreign` as the check's action reads it, sorted by module."""
    return matching_origins_pb2.MatchingOrigins(
        foreign=[
            matching_origins_pb2.ForeignModule(module=module, whose=whose)
            for module, whose in sorted(foreign.items())
        ]
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Writes whose code each module that a block places is.",
        allow_abbrev=False,
    )
    commands = parser.add_subparsers(dest="command", required=True)
    writing = commands.add_parser("origins", allow_abbrev=False)
    writing.add_argument(
        "--generator", required=True, help="path of the block's generator file"
    )
    writing.add_argument("--parameters-file", required=True, help="path")
    writing.add_argument("--pdk-manifest", required=True, help="path")
    writing.add_argument(
        "--other",
        action="append",
        default=[],
        help="<target>|<generator file>|<module>,...",
    )
    writing.add_argument("--origins", required=True, help="path to write")
    args = arguments.parse(parser, argv)
    generator = child_lib.generator(args.generator)
    params = parameters.read_file(
        Path(args.parameters_file),
        generator.parameters_type,
        args.parameters_file,
    )
    schematic = generator(params, pdk_lib.from_manifest(Path(args.pdk_manifest)))
    found = foreign_modules(schematic, [child_lib.other(entry) for entry in args.other])
    Path(args.origins).write_bytes(origins(found).SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
