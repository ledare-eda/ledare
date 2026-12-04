# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The buffer's lowering draws each node at its decide pass's point
(docs/proposals/done/lowering_objective.md, "The invariant"): its stick diagram,
a parent's row of the inverters' cells joined by tracks over them, drawn on
both PDKs in the test's process from the diagrams that its arguments give,
by the build's steps, the drawing program's drawing among them, the
inverters' cells drawn first (ledare/layout/child_cells.py), its lowering
read from what the program wrote (`--drawn`, `DrawnLayout.lowered`).

Every other block's lowering is held so where it is drawn already: each
stick diagram's variants in their check tests (stick_layouts_check_test.py),
the buck stage's and the voltage divider's among them, and the layouts
whose rows' gaps derive, the double tail's procedural layout among them, in
derived_gaps_test.py. The buffer draws in neither, as no harness's diagram
is a parent's and its gaps don't derive. A lowering whose decide pass drew,
nothing being open, has no decided point to hold: the voltage divider's
procedural layout's (decisions/routing.md, "The lowering's objective is
lexicographic: ...")."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.buffer.buffer_pb2 import BufferParameters
from ledare import block as block_lib
from ledare.layout import child_cells
from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.derived_gaps import points_decided, points_unlike
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

BUFFER = block_lib.load("//blocks/buffer:buffer")
buffer = BUFFER.generator
inverter = block_lib.load("//blocks/inverter:inverter").generator

_PDKS = ("gf180mcuD", "sky130A")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """What draws the buffer and the inverter from their diagrams, from the
    test's arguments."""

    buffer: diagram_drawer.DiagramLayout
    inverter: diagram_drawer.DiagramLayout


class DecidedPointsTest(unittest.TestCase):
    def test_the_buffer_draws_its_decide_passs_point(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                # The buffer by the drawing program, and the inverters'
                # cells, as `child_cells.drawn` draws them.
                parameters = BUFFER.parameters(pdk, BufferParameters)
                rules = pdk_testing.load(pdk)
                drawn = (
                    _Files.buffer.drawn(
                        parameters,
                        rules,
                        child_cells.drawn(
                            _Files.buffer.schematic(parameters, rules),
                            rules,
                            [_Files.inverter],
                        ),
                    ).lowered,
                )
                # Its own lowering's decide pass solves, as its tracks'
                # vias' cuts are open; the inverters' are drawn as cells.
                self.assertGreater(points_decided(drawn), 0)
                self.assertEqual(points_unlike(drawn), ())


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--diagram",
        action="append",
        default=[],
        help="<block>:<diagram rlocation>:<code descriptors rlocation>",
    )
    parser.add_argument("--stick-declarations", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--draw", required=True)
    args, rest = parser.parse_known_args(argv[1:])
    diagrams = dict(
        (block, (path, descriptors))
        for block, path, descriptors in (given.split(":") for given in args.diagram)
    )
    programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    for name, generator, attribute in (
        ("buffer", buffer, "buffer"),
        ("inverter", inverter, "inverter"),
    ):
        path, descriptors = diagrams[name]
        setattr(
            _Files,
            attribute,
            diagram_drawer.DiagramLayout(
                generator,
                diagram.Diagram(
                    _runfile(path),
                    _runfile(descriptors),
                    _PDKS,
                    f"//blocks/{name}:{name}",
                ),
                programs,
            ),
        )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
