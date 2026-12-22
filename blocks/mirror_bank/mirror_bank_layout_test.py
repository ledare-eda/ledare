# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The bank's layout, drawn from its stick diagram (mirror_bank.stk): the
cells that its layout actions drew have every finger, a dummy at each end
of each row and a pin of each port, on both PDKs; each of the diagram's
symmetry statements pairs nodes in the expansion that the actions drew
from, on both PDKs; and the diagram refuses other than four reference
fingers, before anything is placed.

What the layout draws is pinned by the block's layout golden, which also
recognises its fingers against the schematic. The tests of Ledare that
use the bank's diagram are in framework_tests.

    mirror_bank_layout_test --cells=<pdk>=<rlocation>
        --circuit=<pdk>=<rlocation> --stick <pdk> <rlocation>... ...
        --diagram=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import sys
import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParameters
from ledare import block as block_lib
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, fingers
from ledare.layout.cell import from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

MIRROR_BANK = block_lib.load("//blocks/mirror_bank:mirror_bank")
mirror_bank = MIRROR_BANK.generator

_BLOCK = "//blocks/mirror_bank:mirror_bank"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: each PDK's cells and circuit
    as the layout action wrote them, and its expansion as text, as the
    actions that draw from the diagram wrote it; the diagram; and what
    draws the diagram in the test's process."""

    cells: dict[str, Path] = {}
    circuits: dict[str, Path] = {}
    expanded: dict[str, Path] = {}
    diagram: Path
    layout: diagram_drawer.DiagramLayout


def params(name: str) -> MirrorBankParameters:
    return MIRROR_BANK.parameters(name, MirrorBankParameters)


_STATEMENT = re.compile(r"\b(mirror_x|mirror_y|half_turn)\(")

# A correspondence's first line in the expansion's text, `<name>: <transform>
# about <a>, <b>`, its name the statement's text, of the diagram's one frame;
# each of its pairs follows on a line of its own, indented further.
_CORRESPONDENCE = re.compile(r"  ((mirror_x|mirror_y|half_turn)\(.*\)): \2 about ")


def _correspondences(text: str) -> dict[str, int]:
    """Each correspondence of an expansion's text, by its statement's text,
    and how many pairs it has."""
    found: dict[str, int] = {}
    name: str | None = None
    lines = iter(text.splitlines())
    for line in lines:
        if line == "correspondences:":
            break
    for line in lines:
        if not line.startswith("  "):
            break
        if line.startswith("    "):
            assert name is not None, line
            found[name] += 1
            continue
        match = _CORRESPONDENCE.match(line)
        assert match is not None, line
        name = match.group(1)
        found[name] = 0
    return found


class BankLayoutTest(unittest.TestCase):
    def test_draws_every_finger_and_a_pin_of_each_port(self) -> None:
        # outa's and outb's pins are their m4 crossing tracks, the others'
        # lengths of their columns right of the array.
        for name in MIRROR_BANK.processes:
            with self.subTest(pdk=name):
                library = cell_pb2.Library.FromString(_Files.cells[name].read_bytes())
                package = circuit_pb2.Package.FromString(
                    _Files.circuits[name].read_bytes()
                )
                cell = from_library(library)
                found = fingers.fingers(
                    cell, package, pdk_testing.load(name).descriptor.layout
                )
                self.assertEqual(
                    Counter(f.device for f in found if not f.dummy),
                    Counter(M0=4, M1=4, M2=4, M3=8, M4=16),
                )
                self.assertEqual(sum(f.dummy for f in found), 12)
                self.assertEqual(
                    {(pin.net, pin.layer) for pin in cell.pins},
                    {
                        ("outa", "m4"),
                        ("outb", "m4"),
                        ("ibias", "m3"),
                        ("vss", "m3"),
                        ("outc", "m3"),
                        ("outd", "m3"),
                    },
                )

    def test_each_symmetry_statement_pairs_nodes(self) -> None:
        # Every symmetry statement of the diagram reaches the expanded
        # graph as a correspondence with pairs, which the lowering holds:
        # the frame's mirror_y, the crossing's accesses' mirror_x and the
        # lower accesses' half turn about their own column. One that pairs
        # nothing gets none, which the expansion leaves out, and would
        # else stand in the text holding nothing, as a half turn of the
        # crossing's tracks about the array's centre did, whose columns
        # leave the tracks downward on both sides, as no half turn's
        # images do (README.md, "Layout").
        written = Counter(_STATEMENT.findall(_Files.diagram.read_text()))
        for name in MIRROR_BANK.processes:
            with self.subTest(pdk=name):
                found = _correspondences(_Files.expanded[name].read_text())
                self.assertEqual(
                    Counter(entry.partition("(")[0] for entry in found), written
                )
                for entry, pairs in found.items():
                    self.assertGreater(pairs, 0, entry)
        # The statements counted, so that the test can't pass on a
        # diagram's text that it no longer reads.
        self.assertEqual(written, Counter(mirror_y=1, mirror_x=1, half_turn=1))

    def test_refuses_other_than_four_reference_fingers(self) -> None:
        # The diagram's `require`, which its front end checks in the
        # variant before it declares any row.
        for name in MIRROR_BANK.processes:
            with self.subTest(pdk=name):
                p = params(name)
                p.unit.fingers = 4
                with self.assertRaises(diagram.DiagramError) as raised:
                    _Files.layout.draw(p, pdk_testing.load(name))
                self.assertEqual(raised.exception.stage, "declarations")
                self.assertRegex(
                    str(raised.exception),
                    re.escape(
                        "the bank's rows are written for four reference "
                        "fingers, one per place"
                    ),
                )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", action="append", default=[], help="pdk=rlocation")
    p.add_argument("--circuit", action="append", default=[], help="pdk=rlocation")
    p.add_argument(
        "--stick",
        action="append",
        nargs="+",
        default=[],
        help="pdk, then the rlocations of what its stick actions wrote",
    )
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    for given, into in ((args.cells, _Files.cells), (args.circuit, _Files.circuits)):
        for item in given:
            pdk, _, rlocation = item.partition("=")
            into[pdk] = _runfile(rlocation)
    for pdk, *rlocations in args.stick:
        (expanded,) = [r for r in rlocations if r.endswith("_stick_expanded.txt")]
        _Files.expanded[pdk] = _runfile(expanded)
    _Files.diagram = _runfile(args.diagram)
    _Files.layout = diagram_drawer.DiagramLayout(
        mirror_bank,
        diagram.Diagram(
            _Files.diagram,
            _runfile(args.descriptors),
            tuple(MIRROR_BANK.processes),
            _BLOCK,
        ),
        diagram.Programs(
            _runfile(args.stick_declarations),
            _runfile(args.stick_expand),
            _runfile(args.pdk_descriptors),
            _runfile(args.draw),
        ),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
