"""Ledare's stick diagrams, their expansion and the lowering on the
resistor-load preamplifier (blocks/resistor_preamp), which draws from its
own diagram, resistor_preamp.stk: the counterparts on Stick of what its
picture's test held (proposals/done/stick_blocks.md, "A port, steps 4 and 5"),
each drawn in the test's process as a tool draws the block
(ledare/layout/stick/diagram.py, `DiagramLayout`), from the diagram or
from a copy changed in memory:

- its rows, the loads, a row of resistors with its own tap, the quad's two
  rows, the replica and the reference, the tail's two rows and the tap
  rows between them, placed natively, which draw none of the routing's
  layers, and a pin of each of its ports;
- the gaps between the rows that its one lowering derives;
- its techniques: `clear` over the quad, which the front end checks
  against the diagram, refusing a column of another net written within
  the rows' ends, and `finish` against the drawn cell, refusing another
  net's metal over the quad;
- its crossings, each net's step and the other net's free end on each
  outer track mirror images about the axis, which the diagram's
  `mirror_x` over each outer track holds, and the steps by the axis, where
  the lowering's lengths stand them;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell, as the picture's relabelled columns and lines and
  its objects' reversed names drew the same.

What it says elsewhere is held elsewhere: the points that its symmetry
statements leave without an image, none, as its picture's
`Expansion.asymmetric` had none, by stick_diagrams_test
(stick/resistor_preamp_unpaired.txt); its routing as expanded, its orders
among it, by stick_expansions_golden; the cell that the harness lowers,
with DRC and LVS, by stick_resistor_preamp_check_test_sky130A; the
expansions and declarations of the build's actions by stick_chain_test;
its cell at its derived gaps against those gaps stated by
derived_gaps_test; its layouts drawn with the order completion perturbed
by its proof's soundness test; its pins, its landings on the loads, vdd's
width, its `require`s and other sizes by the block's own layout test; and
its layout's cell by the block's own golden. The picture's test's
explanation of its overlays and its edits went with the picture: a
diagram has neither.

    resistor_preamp_stick_test --diagram=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import dataclasses
import functools
import re
import shlex
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from blocks.resistor_preamp import resistor_preamp_parameters
from blocks.resistor_preamp.resistor_preamp import resistor_preamp
from blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks

_PDK = "sky130A"
_BLOCK = "//blocks/resistor_preamp:resistor_preamp"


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


def params() -> ResistorPreampParameters:
    return resistor_preamp_parameters.parameters(_PDK)


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _changed(old: str, new: str) -> str:
    """The diagram with its one `old` written `new`."""
    text = _text()
    assert text.count(old) == 1, old
    return text.replace(old, new)


def _layout(text: str | None = None) -> diagram.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "resistor_preamp.stk"
        path.write_text(text)
    return diagram.DiagramLayout(
        resistor_preamp,
        diagram.Diagram(path, _Files.descriptors, (_PDK,), _BLOCK),
        _Files.programs,
    )


@functools.cache
def _drawn() -> diagram.DrawnLayout:
    """The block drawn from its diagram."""
    return _layout().draw(params(), pdks.load(_PDK))


def _gaps(layout: diagram.DrawnLayout) -> tuple[int, ...]:
    """The gaps between the rows' envelopes, top to bottom, in nm."""
    native = layout.native_rows
    assert native is not None
    rows = native.rows
    return tuple(
        upper.envelope.y0 - lower.envelope.y1 for upper, lower in zip(rows, rows[1:])
    )


# The rows, top to bottom: the loads, whose own tap is their body; the
# quad's two rows between three tap rows; the replica and the reference;
# and the tail's two rows, each between two tap rows.
_ROWS = (
    "loads",
    "upper",
    "quad1",
    "mid",
    "quad2",
    "lower",
    "replica",
    "reference",
    "bias",
    "tail1",
    "tails",
    "tail2",
    "base",
)


class ResistorPreampRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # The rows' fingers as the parameters size them, the tail
        # `tail_ratio` times the reference's and the replica's an eighth of
        # the pair's, the loads' strips, the rows in their order, a pin of
        # each port, and the routing lowered from the expansion: the native
        # placement draws none of the routing's layers.
        p = params()
        layout = _drawn()
        native = layout.native_rows
        assert native is not None
        self.assertEqual(
            native.fingers,
            {
                "M0": p.bias.fingers * p.tail_ratio,
                "M1": p.input.fingers,
                "M2": p.input.fingers,
                "M5": p.bias.fingers,
                "M6": p.input.fingers // p.tail_ratio,
                "M7": p.input.fingers // p.tail_ratio,
            },
        )
        self.assertEqual(
            native.strips, {"R1": p.load_multiplier, "R2": p.load_multiplier}
        )
        self.assertEqual(tuple(row.declaration.name for row in native.rows), _ROWS)
        self.assertEqual(
            {pin.net for pin in layout.cell.pins},
            {"ibias", "inn", "inp", "outn", "outp", "vdd", "vss"},
        )
        self.assertFalse(
            any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
        )


# The rows' gaps, top to bottom, drawn from the diagram.
_GAPS: tuple[int, ...] = (3120, 1325, 550, 1325, 550, 95, 750, 95, 410, 200, 200, 405)


class ResistorPreampGapsTest(unittest.TestCase):
    def test_derives_its_gaps(self) -> None:
        # One lowering of the diagram's graph, whose solve derives the rows'
        # gaps with the vias' cuts and the orders that the diagram writes:
        # between the loads and the top tap the outputs' and the inputs'
        # crossings, eight tracks; above each quad row its outputs' two
        # tracks and its sources' between them, and below it its inputs'
        # two; below the lower tap the replica's gates' track; between the
        # replica and the reference its drains', its sources' and the
        # reference's sources' tracks; and below the reference, each gap with
        # one track or none. The picture's came to 3410, 1760, 620, 1760,
        # 620, 95, 1000, 95, 500, 205, 205 and 500 nm. The first is 3240 nm,
        # where the rows' span's strict order took 3040: the lowering's
        # lengths trade 200 nm of height for 1.2 um of the cell's width and
        # 3.4 um of wire (proposals/done/lowering_objective.md, step 7).
        self.assertEqual(_gaps(_drawn()), _GAPS)


# The left vss strap's column, the first within the rows' ends, which a test
# below writes a column of ibias beside.
_VSS = (
    '                vss_left := column("vss", to = ["top", "bottom"], pin = True),\n'
)


class ResistorPreampTechniquesTest(unittest.TestCase):
    def test_a_column_over_the_quad_breaks_clear(self) -> None:
        # A column of ibias written right of the left vss strap's, within
        # every row's ends, where it stands over the quad's rows, which
        # `clear` keeps to their own nets: the front end refuses the
        # diagram before any row is declared.
        moved = _changed(
            _VSS,
            _VSS
            + '                ibias_col := column("ibias", to = ["top", "bottom"]),\n',
        )
        with self.assertRaises(diagram.DiagramError) as raised:
            _layout(moved).draw(params(), pdks.load(_PDK))
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertIn(
            '`ibias_col` on "ibias" stands within the rows\' ends over the bands '
            "that a `clear` keeps clear of other nets",
            str(raised.exception),
        )

    def test_finish_checks_the_quad_kept_clear(self) -> None:
        # Metal of ibias drawn over the quad's upper row once the diagram's
        # routing is lowered.
        pdk = pdks.load(_PDK)
        finish = Layout.finish
        # The Python's drawing, whose `finish` the test patches and runs
        # (proposals/layout_in_rust.md, 7c-2a's follow-up).
        with mock.patch.object(Layout, "finish", lambda layout: layout.cell):
            layout = _layout().drawn_by_python(params(), pdk).layout
        native = layout.native_rows
        assert native is not None
        rows = {row.declaration.name: row for row in native.rows}
        quad = rows["quad1"].active
        layout.cell.add(
            "m3", Rect(quad.x0 + 1000, quad.y0, quad.x0 + 1300, quad.y1), "ibias"
        )
        with self.assertRaisesRegex(LayoutError, re.escape('clear("quad1"')):
            finish(layout)


# The gaps across the axis between the m2 of each crossing's nets that face
# each other on its outer tracks, by the crossing's first net, in nm: the
# picture's, 140 nm.
_CROSSING_GAPS: dict[str, list[int]] = {"outn": [140], "inn": [140]}

# Each net's step's centre across, in nm, at the picture's, 140 nm from the
# axis: the outputs' m2 is at its least width but their straps to the loads,
# which are 170 nm wide (`strap(..., width = 170)`).
_STEP_CENTRES: dict[str, int] = {"outn": 140, "outp": -140, "inn": 140, "inp": -140}


class ResistorPreampCrossingsTest(unittest.TestCase):
    def test_draws_each_crossing_mirrored_by_the_axis(self) -> None:
        # On each crossing's outer tracks (o3 and o0, i3 and i0), each net's
        # step and the other net's free end (`end()`) face each other across
        # the axis, mirror images about it, as the diagram's `mirror_x` over
        # each outer track holds them, at least the space that the layout
        # draws two nets' m2 at apart (`Tech.drawn_space`), and as near the
        # axis as the picture drew them, 140 nm apart across it, the steps'
        # centres 140 nm from it, or 170 nm for the outputs' wider m2: each
        # step stands within the quad's tail contacts second from the axis,
        # where the lowering's lengths stand it unstated, as the port's
        # `left_of`s held it (docs/proposals/done/lowering_objective.md, step 7).
        # Without them, under the rows' span's strict order, the lowering
        # stood the steps 3.26 um from the axis, where the outer tracks left
        # the middle ones' runs across it open to the loads' body above the
        # outputs' crossing and to the inputs below it, and the inputs' and
        # the outputs' capacitances to each other and to vss stood up to 5.0
        # times the symmetry test's tolerance apart (the block's README,
        # "Layout").
        tech = Tech(pdks.load(_PDK))
        space = tech.drawn_space("m2")
        shapes = _drawn().cell.shapes
        found = {}
        for a, b in (("outn", "outp"), ("inn", "inp")):
            with self.subTest(nets=(a, b)):
                ones = [s.rect for s in shapes if s.layer == "m2" and s.net == a]
                others = [s.rect for s in shapes if s.layer == "m2" and s.net == b]
                facing = [
                    (left, right)
                    for lefts, rights in ((ones, others), (others, ones))
                    for left in lefts
                    for right in rights
                    if (left.y0, left.y1) == (right.y0, right.y1)
                    and left.x1 <= 0 <= right.x0
                    and right.x0 - left.x1 < 2 * space
                ]
                self.assertTrue(facing)
                for left, right in facing:
                    self.assertEqual(left.x1 + right.x0, 0, (left, right))
                    self.assertGreaterEqual(right.x0 - left.x1, space)
                found[a] = sorted({right.x0 - left.x1 for left, right in facing})
        self.assertEqual(found, _CROSSING_GAPS)
        # A step is its net's m2 that runs up and down, from one track to
        # the next, within a micrometre of the axis.
        steps = {
            s.net: s.rect.cx
            for s in shapes
            if s.layer == "m2"
            and s.net in _STEP_CENTRES
            and s.rect.height > s.rect.width
            and abs(s.rect.cx) < 1000
        }
        self.assertEqual(steps, _STEP_CENTRES)


# A label, `name :=`, outside the diagram's strings.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")

# A string of the diagram's: a net, a layer, a pattern or a reason.
_STRING = re.compile(r'"""[\s\S]*?"""|"[^"]*"')


def _relabelled(text: str) -> str:
    """`text` with each of its labels renamed, wherever it names one
    outside a string and a field's name, so that the names sort the other
    way round."""
    labels = sorted(set(_LABEL.findall(text)))
    renamed = {label: f"z{len(labels) - k:03d}" for k, label in enumerate(labels)}
    # Not a field of `p()`'s, as `p().bias`, which a label may spell too.
    word = re.compile(r"(?<![.\w])(" + "|".join(map(re.escape, labels)) + r")\b")
    parts = []
    start = 0
    for string in _STRING.finditer(text):
        parts.append(word.sub(lambda m: renamed[m[1]], text[start : string.start()]))
        parts.append(string[0])
        start = string.end()
    parts.append(word.sub(lambda m: renamed[m[1]], text[start:]))
    return "".join(parts)


class ResistorPreampNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, the
        # crossings' tracks and their steps among them, draw the same cell,
        # as the picture's columns and lines relabelled and its objects'
        # names reversed did.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        drawn = _layout(relabelled).draw(params(), pdks.load(_PDK))
        self.assertEqual(drawn.cell.fingerprint(), _drawn().cell.fingerprint())


class RowsHeldTest(unittest.TestCase):
    """The program's outputs that a drawer asked it for, lost or unreadable,
    by a program that removes or empties them once it has drawn: refused as
    a fault of Ledare's naming the file, never the rows placed in the
    process given in their place, which the lowering placed further apart
    here (Sol's review of !1415 and its re-check)."""

    def _drawn_by(self, losing: str) -> diagram.DrawnLayout:
        """The block drawn by the program, which then runs `losing`, a
        shell command given `$word`, each of its words in turn."""
        assert _Files.programs.draw is not None
        with tempfile.TemporaryDirectory() as directory:
            program = Path(directory) / "draw"
            program.write_text(
                "#!/bin/sh\n"
                f'{shlex.quote(str(_Files.programs.draw))} "$@" || exit $?\n'
                f'for word in "$@"; do {losing}; done\n'
            )
            program.chmod(0o755)
            layout = dataclasses.replace(
                _layout(),
                programs=dataclasses.replace(_Files.programs, draw=program),
            )
            return layout.draw(params(), pdks.load(_PDK))

    def test_a_drawing_that_writes_no_rows_that_it_drew_on_is_refused(self) -> None:
        for flags in (["--lowered-rows"], ["--drawn", "--lowered-rows"], ["--drawn"]):
            with self.subTest(flags=flags):
                removing = "; ".join(
                    f'case "$word" in {flag}=*) rm -f "${{word#{flag}=}}";; esac'
                    for flag in flags
                )
                written = "drawn.binpb" if flags == ["--drawn"] else "lowered_rows"
                with self.assertRaisesRegex(LayoutError, f"wrote no {written}"):
                    self._drawn_by(removing)

    def test_an_empty_file_of_its_rows_is_refused_naming_it(self) -> None:
        emptying = (
            'case "$word" in --lowered-rows=*) : > "${word#--lowered-rows=}";; esac'
        )
        with self.assertRaisesRegex(LayoutError, "lowered-rows.*lack the rows"):
            self._drawn_by(emptying)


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
