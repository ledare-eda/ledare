# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's stick diagrams, their expansion and the lowering on the
preamplifier (blocks/preamp), which draws from its own diagram, preamp.stk:
the counterparts on Stick of what its picture's test held
(proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the diagram
or from a copy changed in memory:

- its rows, the loads, the quad's two rows and the tail with the bias
  diode between the supplies' taps, placed natively, which draw none of
  the routing's layers;
- the tail's columns, which land on the track that collects the tail's
  drains where they stand, between its first and second drains and its
  fifth and sixth (`among(contacts(tail), tail_left, tail_right)`);
- its rows pinned too near (`exact_gap`), which the lowering refuses, at
  the diagram's places, its ground tap's rail among them, with the room
  that it needs, as the rows are placed, said by the diagram's `exact_gap`
  statements that must widen, each at its line, a `least_gap` among them
  said among the gaps that the lowering widens itself;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell.

What it says elsewhere is held elsewhere: the points that its symmetry
statements leave without an image, none, as its picture's
`Expansion.asymmetric` had none, by stick_diagrams_test
(stick/preamp_unpaired.commented.txt); its routing as expanded, its orders among
it, by stick_expansions_golden; the cell that the harness lowers, with DRC
and LVS, by stick_preamp_check_test_gf180mcuD; the expansions and
declarations of the build's actions by stick_chain_test; its cell at its
derived gaps against those gaps stated by derived_gaps_test; its layouts
drawn with the order completion perturbed by its proof's soundness test;
its pins, its `require` and other tail ratios by the block's own layout
test; and its layout's cell by the block's own golden.

    preamp_stick_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import functools
import re
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.preamp.preamp_pb2 import PreampParameters
from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

PREAMP = block_lib.load("//blocks/preamp:preamp")
preamp = PREAMP.generator

_PDK = "gf180mcuD"
_BLOCK = "//blocks/preamp:preamp"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments, and a directory for the
    diagram's changed copies."""

    diagram: Path
    descriptors: Path
    programs: diagram.Programs
    copies: Path


def params() -> PreampParameters:
    return PREAMP.parameters(_PDK, PreampParameters)


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _changed(old: str, new: str) -> str:
    """The diagram with its one `old` written `new`."""
    text = _text()
    assert text.count(old) == 1, old
    return text.replace(old, new)


def _layout(text: str | None = None) -> diagram_drawer.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "preamp.stk"
        path.write_text(text)
    return diagram_drawer.DiagramLayout(
        preamp,
        diagram.Diagram(path, _Files.descriptors, (_PDK,), _BLOCK),
        _Files.programs,
    )


@functools.cache
def _drawn() -> diagram_drawer.DrawnLayout:
    """The block drawn from its diagram."""
    return _layout().draw(params(), pdk_testing.load(_PDK))


def _gaps(layout: diagram_drawer.DrawnLayout) -> tuple[int, ...]:
    """The gaps between the rows' envelopes, top to bottom, in nm."""
    native = layout.rows
    assert native is not None
    rows = native.rows
    return tuple(
        upper.envelope.y0 - lower.envelope.y1 for upper, lower in zip(rows, rows[1:])
    )


class PreampRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # The rows' fingers as the parameters size them, the tail six
        # times the bias diode's, a pin of each port, and the routing
        # lowered from the expansion: the native placement draws none of
        # the routing's layers.
        p = params()
        layout = _drawn()
        native = layout.rows
        assert native is not None
        self.assertEqual(
            layout.fingers,
            {
                "M0": p.bias.fingers * p.tail_ratio,
                "M1": p.input.fingers,
                "M2": p.input.fingers,
                "M3": p.load.fingers,
                "M4": p.load.fingers,
                "M5": p.bias.fingers,
            },
        )
        self.assertEqual(
            {pin.net for pin in layout.cell.pins},
            {"ibias", "inn", "inp", "outn", "outp", "vdd", "vss"},
        )
        self.assertFalse(
            any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
        )

    def test_the_tails_columns_land_between_its_drains(self) -> None:
        # One wire takes the tail's six drains, and its two columns stand
        # in brackets with them, landing on it where they stand: between
        # the first and second drains and the fifth and sixth, as the
        # picture's ◆ landed them, at -6.325 and 6.325 um, where the
        # picture's drew them at -6.865 and 6.865 um. The tail's drains'
        # vias, one cut each (`single_cuts([net("tail")])`), are the tail's
        # lowest via1s, and its columns' landings on their track its lowest
        # via2s.
        cell = _drawn().cell

        def lowest(layer: str) -> list[int]:
            cuts = [s.rect for s in cell.shapes if s.net == "tail" and s.layer == layer]
            y = min(r.cy for r in cuts)
            return sorted(r.cx for r in cuts if r.cy == y)

        drains, (a, z) = lowest("via1"), lowest("via2")
        self.assertEqual(len(drains), 6)
        self.assertLess(drains[0], a)
        self.assertLess(a, drains[1])
        self.assertLess(drains[4], z)
        self.assertLess(z, drains[5])
        # As far out as the rooms of the end pads stand the tail's columns
        # (decisions/routing.md, "The lowering keeps the room of
        # the end pad ...": -6325 and 6325 nm before them).
        self.assertEqual((a, z), (-7095, 7095))


class PreampGapsTest(unittest.TestCase):
    def test_rows_too_near_report_the_room_that_the_diagram_needs(self) -> None:
        # The rows' gaps derive, the least that the routing draws in: 100,
        # 1260, 1510, 1290 and 1335 nm from the top, the first what the
        # rules ask between the supply's tap and the loads, the others wider
        # by the rooms of the end pads (decisions/routing.md, "The
        # lowering keeps the room of the end pad ...": 1185, 1325, 1105 and
        # 1185 nm before them). Pinned as near
        # as the rules let them, alone or but for the loads and the quad
        # 590 nm apart, the lowering refuses, at the diagram's places, with
        # the least gaps at which that conflict holds, as the rows are
        # placed: the room, which the derived gaps exceed where a later
        # solve needs more (derived_gaps_test holds the cell at the derived
        # gaps stated to the derived one's).
        self.assertEqual(_gaps(_drawn()), (100, 1245, 1510, 1180, 1225))
        bands = ("vdd", "load", "quad1", "quad2", "tail", "vss")
        for given in ((0, 0, 0, 0, 0), (0, 590, 0, 0, 0)):
            with self.subTest(gaps=given):
                gaps = "".join(
                    f"        exact_gap({a}, {b}, {n}),\n"
                    for a, b, n in zip(bands, bands[1:], given)
                )
                pinned = _changed("    statements = [\n", "    statements = [\n" + gaps)
                # The drawing program's refusal, whose record holds the
                # lowering's conflict and the room that its words say, each
                # apart (draw_failure.proto).
                with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
                    _layout(pinned).drawn(params(), pdk_testing.load(_PDK))
                room = caught.exception.room
                assert room is not None and room.gaps is not None
                self.assertEqual(
                    tuple(g.least for g in room.gaps), (100, 1245, 1510, 1180, 1205)
                )
                # Every thing of the diagram's in the conflict at its place,
                # the ground tap's rail among them, which only the order
                # completion names, at its band's definition.
                said = str(caught.exception)
                lowering = caught.exception.lowering
                assert isinstance(lowering, ConstraintError)
                conflict = lowering.conflict
                assert conflict is not None
                named = {n for row in conflict.rows for n in row.names}
                self.assertIn("native.vss.rail", named)
                for name in sorted(named):
                    self.assertIn(f"{name} (preamp.stk:", said)
                self.assertIn("native.vss.rail (preamp.stk:135:17)", said)
                self.assertIn(
                    "preamp.stk:135:17: native.vss.rail: the rail of `vss`, as the rows "
                    "place it\n",
                    said,
                )
                # The room said by the diagram's statements that pin the
                # gaps, in place of rows' gaps: each of the four
                # that must widen at its line, the least that would hold and
                # where it stands placed; the first, between the supply's
                # tap and the loads, which the room keeps, nowhere.
                self.assertNotIn("rows' gaps=", said)
                lines = pinned.splitlines()
                for (a, b, n), gap in zip(
                    zip(bands, bands[1:], given), room.gaps, strict=True
                ):
                    statement = f"exact_gap({a}, {b}, {n})"
                    if gap.least <= gap.placed:
                        self.assertNotIn(statement, said)
                        continue
                    line = lines.index(f"        {statement},") + 1
                    self.assertIn(
                        f"preamp.stk:{line}:9: {statement}: {gap.least} nm at the "
                        f"least (placed {gap.placed})\n        {statement},\n",
                        said,
                    )
                self.assertEqual(
                    [g.least for g in room.gaps if g.least > g.placed],
                    [1245, 1510, 1180, 1205],
                )

    def test_a_least_gap_is_widened_by_the_lowering_not_named_to_change(
        self,
    ) -> None:
        # The loads pinned onto the quad's upper row, and the quad's two
        # rows stated at least 0 nm apart, which the room widens as the
        # lowering widens a gap that no statement states, binding nothing:
        # the exact_gap alone is named to raise, at its line; the least_gap
        # among the gaps that the lowering widens itself, by its rows'
        # names, with its statement's place, never quoted as one to change.
        stated = (
            "        exact_gap(load, quad1, 0),\n        least_gap(quad1, quad2, 0),\n"
        )
        pinned = _changed("    statements = [\n", "    statements = [\n" + stated)
        # The drawing program's refusal, with the room that its record
        # holds, as above.
        with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
            _layout(pinned).drawn(params(), pdk_testing.load(_PDK))
        room = caught.exception.room
        assert room is not None and room.gaps is not None
        gaps = {(g.upper, g.lower): g for g in room.gaps}
        exact, least = gaps["load", "quad1"], gaps["quad1", "quad2"]
        self.assertFalse(exact.free)
        self.assertGreater(exact.least, exact.placed)
        self.assertTrue(least.free)
        self.assertGreater(least.least, least.placed)
        said = str(caught.exception)
        lines = pinned.splitlines()
        at = lines.index("        exact_gap(load, quad1, 0),") + 1
        self.assertIn(
            f"preamp.stk:{at}:9: exact_gap(load, quad1, 0): {exact.least} nm at the "
            f"least (placed {exact.placed})\n        exact_gap(load, quad1, 0),\n",
            said,
        )
        at = lines.index("        least_gap(quad1, quad2, 0),") + 1
        self.assertIn(
            f"quad1 to quad2 {least.least} nm (placed {least.placed}), stated at "
            f"least at preamp.stk:{at}",
            said,
        )
        self.assertNotIn("least_gap(quad1, quad2, 0)", said)
        self.assertNotIn("rows' gaps=", said)


# A label, `name :=`, outside the diagram's strings.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")

# A string of the diagram's: a net, a layer, a pattern or a reason.
_STRING = re.compile(r'"""[\s\S]*?"""|"[^"]*"')


def _relabelled(text: str) -> str:
    """`text` with each of its labels renamed, wherever it names one
    outside a string, so that the names sort the other way round."""
    labels = sorted(set(_LABEL.findall(text)))
    renamed = {label: f"z{len(labels) - k:03d}" for k, label in enumerate(labels)}
    word = re.compile(r"\b(" + "|".join(map(re.escape, labels)) + r")\b")
    parts = []
    start = 0
    for string in _STRING.finditer(text):
        parts.append(word.sub(lambda m: renamed[m[1]], text[start : string.start()]))
        parts.append(string[0])
        start = string.end()
    parts.append(word.sub(lambda m: renamed[m[1]], text[start:]))
    return "".join(parts)


class PreampNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, the
        # crossings' tracks and their columns among them, draw the same
        # cell, as the picture's columns and lines relabelled did.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        drawn = _layout(relabelled).draw(params(), pdk_testing.load(_PDK))
        self.assertEqual(drawn.cell.fingerprint(), _drawn().cell.fingerprint())


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
