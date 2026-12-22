# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's stick diagrams, their expansion and the lowering on the folded
cascode (blocks/folded_cascode), which draws from its own diagram,
folded_cascode.stk: the counterparts on Stick of what its picture's test
held (proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in
the test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the diagram or
from a copy changed in memory, on gf180mcuD:

- its rows, the mirror, the cascodes, the sinks' quad, the input pair's
  quad and the tail between their tap rows, placed natively, which draw
  none of the routing's layers;
- the rows' gaps that the lowering derives, in one lowering of the
  diagram's graph;
- its three crossings, of p1 and p2, f1 and f2, and the inputs: on each
  one's outer tracks, each net's step and the other's free end stand
  mirror images about the axis, which the diagram's `mirror_x` over each
  outer track holds, as the picture's mirror image held them;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell, as the picture's columns and lines relabelled and
  its objects' names reversed did.

What it says elsewhere is held elsewhere: the points that its symmetry
statements leave without an image, x's access to the mirror's gates and
out's pin, as its picture's `Expansion.asymmetric` listed them, by
stick_diagrams_test (stick/folded_cascode_unpaired.commented.txt); its routing as
expanded, its orders among it, by stick_expansions_golden; the cell that
the harness lowers, with DRC and LVS, by
stick_folded_cascode_check_test_gf180mcuD; its cell at its derived gaps
against those gaps stated by derived_gaps_test; its layout drawn with the
order completion perturbed by its proof's soundness test; its pins and the
parameters that it refuses by the block's own layout test; and its
layout's cell by the block's own golden. What the picture's test held of
a picture's edit tools, every edit that they accept keeping its routing,
has no counterpart: they go with the pictures.

    folded_cascode_stick_test --diagram=<rlocation> --descriptors=<rlocation>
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

from blocks.folded_cascode.folded_cascode_pb2 import FoldedCascodeParameters
from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing

FOLDED_CASCODE = block_lib.load("//blocks/folded_cascode:folded_cascode")
folded_cascode = FOLDED_CASCODE.generator

_PDK = "gf180mcuD"
_BLOCK = "//blocks/folded_cascode:folded_cascode"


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


def params() -> FoldedCascodeParameters:
    return FOLDED_CASCODE.parameters(_PDK, FoldedCascodeParameters)


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _layout(text: str | None = None) -> diagram_drawer.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "folded_cascode.stk"
        path.write_text(text)
    return diagram_drawer.DiagramLayout(
        folded_cascode,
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


class FoldedCascodeRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # The rows' fingers as the parameters size them, a pin of each
        # port, and the routing lowered from the expansion: the native
        # placement draws none of the routing's layers.
        layout = _drawn()
        native = layout.rows
        assert native is not None
        self.assertEqual(
            [row.name for row in native.rows],
            [
                "vdd_top",
                "mirror",
                "pcas",
                "vdd_mid",
                "vss_mid",
                "ncas",
                "sink1",
                "vss_sink",
                "sink2",
                "quad1",
                "quad2",
                "tail_tap",
                "vss_tail",
                "tail",
                "vdd_bot",
            ],
        )
        p = params()
        self.assertEqual(layout.fingers["M1"], p.input.fingers * p.input.multiplier)
        self.assertEqual(
            {pin.net for pin in layout.cell.pins},
            {"ibias", "inn", "inp", "out", "vdd", "vss"},
        )
        self.assertFalse(
            any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
        )

    def test_derives_its_gaps(self) -> None:
        # One lowering of the diagram's graph, whose solve derives the rows'
        # gaps with the vias' cuts and the orders that the diagram writes;
        # the picture's came to 1015, 9675, 610, 510, 3530, 750, 2225, 925,
        # 9800, 3190, 4555, 570, 1015 and 1630 nm (its 244 vias' two cuts
        # stated, which the diagram leaves to the lowering).
        self.assertEqual(_gaps(_drawn()), _GAPS)


# The rows' gaps, top to bottom, drawn from the diagram.
_GAPS: tuple[int, ...] = (
    815,
    8500,
    395,
    255,
    4275,
    640,
    1575,
    815,
    8510,
    3195,
    3660,
    420,
    815,
    1645,
)


class FoldedCascodeCrossingsTest(unittest.TestCase):
    def test_draws_each_crossing_mirrored_on_its_outer_tracks(self) -> None:
        # On each crossing's outer tracks (pc3 and pc0, fc3 and fc0, ic3 and
        # ic0), each net's step and the other net's free end (`end()`) face
        # each other across the axis, mirror images about it, as the
        # diagram's `mirror_x` over each outer track holds them: each pair of
        # the two nets' m2 that faces across the axis at one height, held
        # apart by at least the space that the layout draws two nets' m2 at
        # (`Tech.drawn_space`, G13's relaxed space on gf180mcuD), the
        # inputs' by the least, which the diagram's `allow_min_space` lets them
        # stand at (`Tech.space`). Without
        # those statements f1's free end beside ibias's diode track stood
        # other than f2's step, and the capacitances between f1 and ibias
        # and between f2 and ibias stood 86 % of the symmetry test's
        # tolerance apart (the block's README, "The stick diagram").
        tech = Tech(pdk_testing.load(_PDK))
        shapes = _drawn().cell.shapes
        found = {}
        for a, b in (("p1", "p2"), ("f1", "f2"), ("inn", "inp")):
            with self.subTest(nets=(a, b)):
                space = tech.space("m2") if a == "inn" else tech.drawn_space("m2")
                ones = [s.rect for s in shapes if s.layer == "m2" and s.net == a]
                others = [s.rect for s in shapes if s.layer == "m2" and s.net == b]
                facing = [
                    (left, right)
                    for lefts, rights in ((ones, others), (others, ones))
                    for left in lefts
                    for right in rights
                    if (left.y0, left.y1) == (right.y0, right.y1)
                    and left.x1 <= 0 <= right.x0
                    and right.x0 - left.x1 < 4 * space
                ]
                self.assertTrue(facing)
                for left, right in facing:
                    self.assertEqual(left.x1 + right.x0, 0, (left, right))
                    self.assertGreaterEqual(right.x0 - left.x1, space)
                found[a] = sorted({right.x0 - left.x1 for left, right in facing})
        self.assertEqual(found, _CROSSING_GAPS)


# The gaps across the axis between the m2 of each crossing's nets that face
# each other, by the crossing's first net, in nm.
_CROSSING_GAPS: dict[str, list[int]] = {
    "p1": [310, 530],
    "f1": [310, 530],
    "inn": [280],
}


# A label, `name :=`, outside the diagram's strings.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")

# A string of the diagram's: a net, a layer, a pattern or a reason.
_STRING = re.compile(r'"""[\s\S]*?"""|"[^"]*"')


def _relabelled(text: str) -> str:
    """`text` with each of its labels renamed, wherever it names one
    outside a string, so that the names sort the other way round: not where
    a word of the format is called, as the label `gate` is also the word
    `gate(row, net)`, which a label never is."""
    labels = sorted(set(_LABEL.findall(text)))
    renamed = {label: f"z{len(labels) - k:03d}" for k, label in enumerate(labels)}
    word = re.compile(r"\b(" + "|".join(map(re.escape, labels)) + r")\b(?!\s*\()")
    parts = []
    start = 0
    for string in _STRING.finditer(text):
        parts.append(word.sub(lambda m: renamed[m[1]], text[start : string.start()]))
        parts.append(string[0])
        start = string.end()
    parts.append(word.sub(lambda m: renamed[m[1]], text[start:]))
    return "".join(parts)


class FoldedCascodeNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, its
        # rows, tracks and columns, the joins that its `no_end_pads` names
        # among them, draw the same cell, as the picture's columns and lines
        # relabelled and its objects' names reversed did.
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
