# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's stick diagrams, their expansion and the lowering on the
StrongARM (blocks/strongarm), which draws from its own diagram,
strongarm.stk: the counterparts on Stick of what its pictures' test held
(proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the diagram
or from a copy changed in memory, its three levels' crossing the block's,
and its four tracks' the variant strongarm_four_tracks's:

- its rows, the PMOS row, the NMOS latch, the pair and the tail between
  three tap rows, placed natively, which draw none of the routing's
  layers;
- `keep_clear(pair)` refused at its place by the front end, as the clock's
  columns rise within the pair's ends, as the picture's `expand` refused
  it, the pair's shortfall of "no_unrelated_conductors" on sky130A;
- the clock's metal kept twice each layer's least spacing from the
  outputs', which the block stated until its dummy switches, stated on the
  diagram: it holds in the drawn cell, and the rows widen for it;
- its rows pinned too near (`exact_gap`), which the lowering refuses, at
  the diagram's places, with the room that it needs;
- the four tracks' crossing: on its outer tracks, each output's step and
  the other's free end stand mirror images about the axis, held apart by
  at least the space that the layout draws two nets' m2 at;
- its labels renamed, so that their names sort the other way round, which
  draws the same cells.

What it says elsewhere is held elsewhere: the points that its symmetry
statements leave without an image, the crossing's, as its picture's
`Expansion.asymmetric` listed them, by stick_diagrams_test
(stick/strongarm_unpaired.commented.txt); its routing as expanded, its orders among
it, by stick_expansions_golden; the cell that the harness lowers, with DRC
and LVS, by stick_strongarm_check_test_<pdk>; its cells at its derived gaps
against those gaps stated by derived_gaps_test; its layouts drawn with the
order completion perturbed by its proof's soundness tests; its pins, its
rails and a crossing that it doesn't draw by the block's own layout test;
and its layout's cells by the block's own goldens.

    strongarm_stick_test --diagram=<rlocation> --descriptors=<rlocation>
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

from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing

STRONGARM = block_lib.load("//blocks/strongarm:strongarm")
strongarm = STRONGARM.generator

_BLOCK = "//blocks/strongarm:strongarm"
_VARIANTS = ("strongarm", "strongarm_four_tracks")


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


def params(variant: str, pdk: str) -> StrongArmParameters:
    """The parameters of the block's `variant` on `pdk`, from its
    description."""
    return block_lib.load(f"//blocks/strongarm:{variant}").parameters(
        pdk, StrongArmParameters
    )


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
        path = directory / "strongarm.stk"
        path.write_text(text)
    return diagram_drawer.DiagramLayout(
        strongarm,
        diagram.Diagram(path, _Files.descriptors, tuple(STRONGARM.processes), _BLOCK),
        _Files.programs,
    )


@functools.cache
def _drawn(variant: str, pdk: str) -> diagram_drawer.DrawnLayout:
    """`variant` drawn from the block's diagram on `pdk`."""
    return _layout().draw(params(variant, pdk), pdk_testing.load(pdk))


def _gaps(layout: diagram_drawer.DrawnLayout) -> tuple[int, ...]:
    """The gaps between the rows' envelopes, top to bottom, in nm."""
    native = layout.rows
    assert native is not None
    rows = native.rows
    return tuple(
        upper.envelope.y0 - lower.envelope.y1 for upper, lower in zip(rows, rows[1:])
    )


# The statements of the diagram's layout, where a test adds one.
_STATEMENTS = "    statements = [\n"

# The clock's metal twice each layer's least spacing from the outputs',
# which the block's pictures stated until its dummy switches' clkb track,
# between the clock's track and the outputs' gate accesses, left it 4.2 to
# 4.5 aF of the clock's coupling into each output to take (the block's
# README, "The clock and the outputs"): a spacing on a real diagram.
_CLOCK_FROM_OUTPUTS = (
    '        spacing([net("clk")], [net("outn"), net("outp")], times = 2),\n'
)


class StrongArmRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # The rows' fingers as the parameters size them, a pin of each
        # port, and the routing lowered from the expansion: the native
        # placement draws none of the routing's layers.
        for pdk in STRONGARM.processes:
            with self.subTest(pdk=pdk):
                layout = _drawn("strongarm", pdk)
                native = layout.rows
                assert native is not None
                self.assertEqual(
                    [row.name for row in native.rows],
                    ["vdd", "pmos", "latch", "vss2", "pair", "tail", "vss"],
                )
                p = params("strongarm", pdk)
                self.assertEqual(
                    layout.fingers["M1"],
                    p.input.fingers * p.input.multiplier,
                )
                self.assertEqual(
                    {pin.net for pin in layout.cell.pins},
                    {"clk", "clkb", "inn", "inp", "outn", "outp", "vdd", "vss"},
                )
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
                )

    def test_its_clock_over_the_pair_breaks_clear(self) -> None:
        # The pair's matching shortfall, "no_unrelated_conductors" on
        # sky130A (the block's BUILD.bazel): the clock's columns rise from
        # the tail's gate within the pair's ends to the jog, so the front
        # end refuses `keep_clear(pair)` at their places, on either PDK, as the
        # diagram is one text, before any row is declared.
        kept_clear = _changed(_STATEMENTS, _STATEMENTS + "        keep_clear(pair),\n")
        for pdk in STRONGARM.processes:
            with self.subTest(pdk=pdk):
                with self.assertRaises(diagram.DiagramError) as raised:
                    _layout(kept_clear).draw(
                        params("strongarm", pdk), pdk_testing.load(pdk)
                    )
                self.assertEqual(raised.exception.stage, "declarations")
                for column in ("clk_left", "clk_right"):
                    self.assertIn(
                        f'`{column}` on "clk" stands within the rows\' ends over the '
                        "bands that a `keep_clear` keeps clear of other nets",
                        str(raised.exception),
                    )


class StrongArmClockTest(unittest.TestCase):
    def test_keeps_the_clock_from_the_outputs_as_stated(self) -> None:
        # The clock's metal twice each layer's least spacing from the
        # outputs', stated on the diagram, holds in the drawn cell on both
        # PDKs, which `finish` checks
        # (`techniques::stated_metal::unspaced_nets`); and the lowering widens
        # the rows for it, as its gaps derive: the jog's channel, where the
        # clock's jog stands below the outputs' drain tracks, as the
        # picture's did.
        spaced = _changed(_STATEMENTS, _STATEMENTS + _CLOCK_FROM_OUTPUTS)
        widened = {"gf180mcuD": None, "sky130A": None}
        for pdk in STRONGARM.processes:
            with self.subTest(pdk=pdk):
                layout = _layout(spaced).draw(
                    params("strongarm", pdk), pdk_testing.load(pdk)
                )
                without, with_ = _gaps(_drawn("strongarm", pdk)), _gaps(layout)
                self.assertEqual(len(without), len(with_))
                self.assertTrue(
                    all(b >= a for a, b in zip(without, with_)), (without, with_)
                )
                widened[pdk] = (without, with_)
        self.assertEqual(widened, _CLOCK_GAPS)


# The rows' gaps, top to bottom, drawn from the diagram, and with the
# clock's spacing from the outputs stated (`_CLOCK_FROM_OUTPUTS`).
_CLOCK_GAPS: dict[str, tuple[tuple[int, ...], tuple[int, ...]] | None] = {
    "gf180mcuD": ((100, 1840, 1570, 160, 1455, 160), (100, 1840, 1820, 160, 1455, 160)),
    "sky130A": ((65, 310, 705, 65, 300, 65), (65, 310, 845, 65, 300, 65)),
}


class StrongArmGapsTest(unittest.TestCase):
    def test_rows_too_near_report_the_room_that_the_diagram_needs(self) -> None:
        # Every gap pinned as near as the rules let them: the lowering
        # refuses, at the diagram's places, with the least gaps at which
        # that conflict holds, as the rows are placed: the room, which the
        # derived gaps exceed where a later solve needs more
        # (derived_gaps_test holds the cells at the derived gaps stated to
        # the derived ones).
        bands = ("vdd", "pmos", "latch", "vss2", "pair", "tail", "vss")
        found = {}
        for pdk in STRONGARM.processes:
            with self.subTest(pdk=pdk):
                text = _text()
                # The diagram pins vss2 to the pair at 0 on gf180mcuD; the
                # others pinned to 0 here.
                gaps = "".join(
                    f"        exact_gap({a}, {b}, 0),\n"
                    for a, b in zip(bands, bands[1:])
                    if (a, b) != ("vss2", "pair")
                )
                assert text.count(_STATEMENTS) == 1
                pinned = text.replace(_STATEMENTS, _STATEMENTS + gaps)
                # The drawing program's refusal, whose record holds the
                # room that its words say (draw_failure.proto).
                with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
                    _layout(pinned).drawn(
                        params("strongarm", pdk), pdk_testing.load(pdk)
                    )
                self.assertIsInstance(caught.exception.lowering, ConstraintError)
                room = caught.exception.room
                assert room is not None and room.gaps is not None
                found[pdk] = tuple(g.least for g in room.gaps)
                self.assertIn("strongarm.stk:", str(caught.exception))
        self.assertEqual(found, _ROOM)


# The least gaps at which the rows pinned at the least hold, by PDK.
_ROOM: dict[str, tuple[int, ...]] = {
    "gf180mcuD": (100, 1840, 1570, 160, 895, 160),
    "sky130A": (65, 260, 635, 65, 300, 65),
}


class FourTracksTest(unittest.TestCase):
    def test_draws_the_crossing_mirrored_a_space_apart(self) -> None:
        # On the crossing's outer tracks, `high` and `low`, each output's
        # step and the other output's free end (`free_end`) face each other
        # across the axis, mirror images about it, their wires and the
        # steps' via pads, and G13's widening of them, each pair of the m2
        # of outp and outn that faces across the axis at one height; held
        # apart by at least the space that the layout draws two nets' m2 at
        # (`Tech.drawn_space`, G13's relaxed space on gf180mcuD). The
        # picture held its ends half that space from the axis, rounded up
        # to the grid; the diagram places each end at the mirror place of
        # the other output's step, by a `mirror_x` of its track alone that
        # leaves the steps unpaired (_CROSSING_GAPS).
        found = {}
        for pdk_name in STRONGARM.processes:
            with self.subTest(pdk=pdk_name):
                space = Tech(pdk_testing.load(pdk_name)).drawn_space("m2")
                shapes = _drawn("strongarm_four_tracks", pdk_name).cell.shapes
                outp = [s.rect for s in shapes if s.layer == "m2" and s.net == "outp"]
                outn = [s.rect for s in shapes if s.layer == "m2" and s.net == "outn"]
                facing = [
                    (a, b)
                    for left, right in ((outp, outn), (outn, outp))
                    for a in left
                    for b in right
                    if (a.y0, a.y1) == (b.y0, b.y1)
                    and a.x1 <= 0 <= b.x0
                    and b.x0 - a.x1 < 4 * space
                ]
                self.assertTrue(facing)
                for left, right in facing:
                    self.assertEqual(left.x1 + right.x0, 0, (left, right))
                    self.assertGreaterEqual(right.x0 - left.x1, space)
                found[pdk_name] = sorted({b.x0 - a.x1 for a, b in facing})
        self.assertEqual(found, _CROSSING_GAPS)


# The gaps across the axis between the outputs' m2 that face each other on
# the crossing's outer tracks, by PDK, in nm. On gf180mcuD the outputs' m2
# is 310 nm wide (decisions/blocks.md, "On GF180MCU the StrongARM with four
# tracks draws its outputs' `m2` 310 nm wide, ..."), which takes one gap from
# 530 to 500. On sky130A each outer track's free end faces the other
# output's step at m2's drawn space, 140 nm, as the end stands at the step's
# mirror place.
_CROSSING_GAPS: dict[str, list[int]] = {
    "gf180mcuD": [310, 500, 1110],
    "sky130A": [140, 200, 220, 380, 400],
}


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


class StrongArmNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, the
        # crossings' tracks, their columns and the joins that its
        # `no_end_pads` names among them, draw the same cells, both
        # crossings, on gf180mcuD, as the pictures' columns and lines
        # relabelled and their names reversed did.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        for variant in _VARIANTS:
            with self.subTest(variant=variant):
                drawn = _layout(relabelled).draw(
                    params(variant, "gf180mcuD"), pdk_testing.load("gf180mcuD")
                )
                self.assertEqual(
                    drawn.cell.fingerprint(),
                    _drawn(variant, "gf180mcuD").cell.fingerprint(),
                )


class StrongArmRulesTest(unittest.TestCase):
    def test_the_drawings_rules_keep_the_layouts_own_options(self) -> None:
        # On gf180mcuD the diagram keeps diff's rows at the PDK's least
        # (`allow_min_space(layers = ["diff"])`), a layout's own option of its
        # rules, which the drawing's `Tech` keeps, as the Python's `Layout`
        # kept it once drawn (commit afcbb585b), which it no longer
        # draws to compare (proposals/done/layout_in_rust.md, "The tests of the
        # Python drawing's own state").
        drawn = _drawn("strongarm", "gf180mcuD")
        self.assertEqual(drawn.tech.least_rows, {"diff"})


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
