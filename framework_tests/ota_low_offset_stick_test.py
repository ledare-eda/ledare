"""Ledare's stick diagrams, their expansion and the lowering on the
low-offset OTA (blocks/ota), which draws from its own diagram,
ota_low_offset.stk: the counterparts on Stick of what its pictures' test
held (proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in
the test's process as a tool draws the block
(ledare/layout/stick/diagram.py, `DiagramLayout`), from the diagram or from
a copy changed in memory, at the block's parameters on both PDKs:

- its rows, the load's and the pair's quads, each with a tap row between
  its rows, the bias row below the pair, and the supplies' tap rows,
  placed natively, which draw none of the routing's layers, and a pin of
  each of its ports;
- its techniques: `clear` over the quads, which the front end checks
  against the diagram, refusing a column of vss written within the rows'
  ends, and `finish` against the drawn cell, refusing another net's metal
  over the pair;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell on both PDKs, as the pictures' relabelled columns and
  lines and their objects' reversed names drew the same.

What it says elsewhere is held elsewhere: its routing as expanded, with the
orders that its pictures' test pinned of the upper pair row's gates'
accesses below the inputs' crossing, by stick_expansions_golden, the cells
that the harness lowers, with DRC and LVS, by
stick_ota_low_offset_check_test_<pdk>, the expansions and declarations of
the build's actions by stick_chain_test, its cells at its derived gaps
against those gaps by derived_gaps_test, its layouts drawn with the order
completion perturbed by its proof's soundness tests, the points that its
symmetry statements leave without an image by stick_diagrams_test
(stick/ota_low_offset_unpaired.txt), and its layout's cells by the block's
own golden. The pictures' test's explanation of the overlay and its edits
went with the pictures: a diagram has neither.

    ota_low_offset_stick_test --diagram=<rlocation> --descriptors=<rlocation>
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
from unittest import mock

from python.runfiles import runfiles

from blocks.ota import ota_low_offset_parameters
from blocks.ota.ota import ota
from blocks.ota.ota_pb2 import OtaParameters
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, NativeRows
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk import pdk as pdks

_BLOCK = "//blocks/ota:ota_low_offset"

PDKS = ota_low_offset_parameters.PROCESSES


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


def params(pdk: str) -> OtaParameters:
    """The block's parameters on `pdk`."""
    return ota_low_offset_parameters.parameters(pdk)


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
        path = directory / "ota_low_offset.stk"
        path.write_text(text)
    return diagram.DiagramLayout(
        ota,
        diagram.Diagram(path, _Files.descriptors, tuple(PDKS), _BLOCK),
        _Files.programs,
    )


@functools.cache
def _drawing(pdk: str) -> tuple[Layout, expansion_pb2.Expanded]:
    """The block drawn from its diagram on `pdk`, and the expansion that it
    was drawn from, which the draw step is given (`diagram.draw`)."""
    expansions: list[expansion_pb2.Expanded] = []
    draw = diagram.draw

    def kept(
        layout: Layout,
        parameters: OtaParameters,
        native: NativeRows,
        expanded: expansion_pb2.Expanded,
        source: diagram.Diagram,
        declared: Declarations | None = None,
    ) -> DrawnGraph:
        expansions.append(expanded)
        return draw(layout, parameters, native, expanded, source, declared)

    with mock.patch.object(diagram, "draw", kept):
        layout = _layout().draw(params(pdk), pdks.load(pdk))
    (expanded,) = expansions
    return layout, expanded


def _drawn(pdk: str) -> Layout:
    """The block drawn from its diagram on `pdk`."""
    return _drawing(pdk)[0]


# The rows, top to bottom: the load's quad between the well's tap rows,
# with one between its rows, and the pair's between the substrate's, with
# one between its rows and the bias row below them.
_ROWS = (
    "vdd",
    "load1",
    "vdd_load",
    "load2",
    "vdd2",
    "vss2",
    "pair1",
    "vss_pair",
    "pair2",
    "bias",
    "vss",
)


class OtaLowOffsetRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # The rows' fingers as the parameters size them, the tail
        # `tail_ratio` times the bias device's, the rows in their order, a
        # pin of each port, and the routing lowered from the expansion: the
        # native placement draws none of the routing's layers.
        for pdk in PDKS:
            with self.subTest(pdk=pdk):
                p = params(pdk)
                layout = _drawn(pdk)
                native = layout.native_rows
                assert native is not None
                self.assertEqual(
                    native.fingers,
                    {
                        "M1": p.input.fingers,
                        "M2": p.input.fingers,
                        "M3": p.load.fingers,
                        "M4": p.load.fingers,
                        "M5": p.bias.fingers * p.tail_ratio,
                        "M6": p.bias.fingers,
                    },
                )
                self.assertEqual(
                    tuple(row.declaration.name for row in native.rows), _ROWS
                )
                self.assertEqual(
                    {pin.net for pin in layout.cell.pins},
                    {"inp", "inn", "out", "ibias", "vdd", "vss"},
                )
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
                )


# x's column, the first right of the bias row's left end, which a test
# below writes a column of vss beside.
_X = '                X := column("x"),\n'


class OtaLowOffsetTechniquesTest(unittest.TestCase):
    def test_a_column_over_the_quads_breaks_clear(self) -> None:
        # A column of vss written right of x's, within every row's ends,
        # where it stands over the load's and the pair's rows, which
        # `clear` keeps to their own nets: the front end refuses the
        # diagram before any row is declared.
        moved = _changed(
            _X,
            _X + '                vss_col := column("vss", to = ["top", "bottom"]),\n',
        )
        with self.assertRaises(diagram.DiagramError) as raised:
            _layout(moved).draw(params("gf180mcuD"), pdks.load("gf180mcuD"))
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertIn(
            '`vss_col` on "vss" stands within the rows\' ends over the bands '
            "that a `clear` keeps clear of other nets",
            str(raised.exception),
        )

    def test_finish_checks_the_quads_kept_clear(self) -> None:
        # Metal of ibias drawn over the pair's upper row once the diagram's
        # routing is lowered.
        pdk = pdks.load("gf180mcuD")
        finish = Layout.finish
        with mock.patch.object(Layout, "finish", lambda layout: layout.cell):
            layout = _layout().draw(params(pdk.name), pdk)
        native = layout.native_rows
        assert native is not None
        rows = {row.declaration.name: row for row in native.rows}
        pair = rows["pair1"].active
        layout.cell.add(
            "m3", Rect(pair.x0 + 1000, pair.y0, pair.x0 + 1280, pair.y1), "ibias"
        )
        with self.assertRaisesRegex(LayoutError, r'clear\("pair1"'):
            finish(layout)


# A label, `name :=`, outside the diagram's strings.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")

# A string of the diagram's: a net, a layer, a pattern or a reason.
_STRING = re.compile(r'"[^"]*"')


# Each half turn's window, as the diagram writes it: the outputs' channel
# below the load, the inputs' crossing and the outputs' channel below the
# upper pair row, each a statement that pairs points, where their column
# landings meet mid-run.
_HALF_TURNS = ("out_low, x_low", "i3, i0", "x1, out1")


class OtaLowOffsetSymmetryTest(unittest.TestCase):
    def test_each_half_turn_emits_a_correspondence(self) -> None:
        # Every half turn of the diagram reaches the expanded graph as a
        # correspondence with pairs, which the lowering holds: one that
        # pairs nothing gets none, which the expansion leaves out, and
        # would else stand in the text holding nothing, as its half turns
        # over the upper load row's channel and the lower pair row's did.
        text = _Files.diagram.read_bytes()
        self.assertEqual(text.count(b"half_turn("), len(_HALF_TURNS))
        for pdk in PDKS:
            with self.subTest(pdk=pdk):
                expanded = _drawing(pdk)[1]
                where = diagram.places(expanded)
                windows = []
                for correspondence in expanded.graph.correspondences:
                    place = where[correspondence.name]
                    entry = text[place.start : place.end].decode()
                    if entry.startswith("half_turn("):
                        self.assertTrue(correspondence.pairs, entry)
                        found = re.search(r"within = \[([^\]]*)\]", entry)
                        assert found is not None, entry
                        windows.append(found.group(1))
                self.assertEqual(sorted(windows), sorted(_HALF_TURNS))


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


class OtaLowOffsetNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, the
        # vias that `no_end_pads` names by their joins' labels among them,
        # draw the same cell.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        layout = _layout(relabelled)
        for pdk in PDKS:
            with self.subTest(pdk=pdk):
                drawn = layout.draw(params(pdk), pdks.load(pdk))
                self.assertEqual(
                    drawn.cell.fingerprint(), _drawn(pdk).cell.fingerprint()
                )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
    )
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
