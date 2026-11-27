"""Ledare's stick diagrams, their expansion and the lowering on the Miller
OTA (blocks/miller_ota), which draws from its own diagram, miller_ota.stk:
the counterparts on Stick of what its pictures' test held
(proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block (ledare/layout/stick/diagram.py,
`DiagramLayout`), from the diagram or from a copy changed in memory:

- its frames per PDK, three on gf180mcuD and two on sky130A, by the
  frames' `when`, the compensation's capacitor and resistor rows among
  them, placed natively, which draw none of the routing's lower layers;
- its techniques: `clear` over the input pair's row and the mirror's,
  which the front end checks against the diagram, refusing sky130A's out
  column written within the rows' ends, and `finish` against the drawn
  cell, refusing ibias's metal over the mirror;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell.

What it says elsewhere is held elsewhere: its routing as expanded by
stick_expansions_golden, the cells that the harness lowers, with DRC and
LVS, by stick_miller_ota_check_test_<pdk>, the expansions and declarations
of the build's actions by stick_chain_test, its gaps, rooms and orders by
derived_gaps_test, the points that its symmetry statements leave without
an image by stick_diagrams_test (stick/miller_ota_unpaired.txt), its
frames' gaps, rails and widths by the block's layout test, and its
layout's cells by the block's own golden.

    miller_ota_stick_test --diagram=<rlocation> --descriptors=<rlocation>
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

from blocks.miller_ota import miller_ota_parameters
from blocks.miller_ota.miller_ota import miller_ota
from blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks

_BLOCK = "//blocks/miller_ota:miller_ota"
_PDKS = miller_ota_parameters.PROCESSES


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


def params(name: str) -> MillerOtaParameters:
    return miller_ota_parameters.parameters(name)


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
        path = directory / "miller_ota.stk"
        path.write_text(text)
    return diagram.DiagramLayout(
        miller_ota,
        diagram.Diagram(path, _Files.descriptors, tuple(_PDKS), _BLOCK),
        _Files.programs,
    )


@functools.cache
def _drawn(name: str) -> diagram.DrawnLayout:
    """The block drawn from its diagram on `name`, at its parameters."""
    return _layout().draw(params(name), pdks.load(name))


# sky130A's out column left of the core, between the rows' left ends and
# the input pair's, which a test below moves within the pair's and the
# mirror's.
_OUT_COLUMN = (
    "                out_left := column(\n"
    '                    "out",\n'
    "                    unordered = [top, source, well_tail, well, substrate, ground],\n"
    '                    to = ["top", "bottom"],\n'
    "                    pin = True,\n"
    "                ),\n"
)
_OUT_LEFT = (
    "                left_end(top, source, well_tail, well, substrate, ground),\n"
    + _OUT_COLUMN
    + "                left_end(input),\n"
)
_LEFT_ENDS = "                left_end(top, source, well_tail, input, well, substrate, ground),\n"
_TAIL_END = "                left_end(tail, load, driver),\n"


class MillerOtaFramesTest(unittest.TestCase):
    def test_drawn_on_native_frames(self) -> None:
        # Native frames, three on gf180mcuD and two on sky130A, whose
        # second stage the core's rows hold, the compensation's capacitor
        # and resistor rows among them, and the routing lowered from the
        # expansion: the native placement draws none of the routing's lower
        # layers (the capacitor's bottom plate is m3 on sky130A).
        for name in _PDKS:
            with self.subTest(pdk=name):
                native = _drawn(name).native_rows
                assert native is not None
                self.assertEqual(
                    [f.name for f in native.frames],
                    ["core", "second", "compensation"]
                    if name == "gf180mcuD"
                    else ["core", "compensation"],
                )
                self.assertEqual(native.plates, {"CC": 1})
                self.assertEqual(native.strips, {"RZ": params(name).rz_multiplier})
                self.assertFalse(
                    any(s.layer in ("m2", "via1", "via2") for s in native.shapes)
                )


class MillerOtaTechniquesTest(unittest.TestCase):
    def test_a_column_over_the_pair_breaks_clear(self) -> None:
        # sky130A's out column written right of the rows' left ends, where
        # it stands within the input pair's row and the mirror's, which
        # `clear` keeps to their own nets: the front end refuses the
        # diagram before any row is declared.
        text = _changed(_OUT_LEFT, _LEFT_ENDS)
        assert text.count(_TAIL_END) == 1
        moved = text.replace(_TAIL_END, _TAIL_END + _OUT_COLUMN)
        with self.assertRaises(diagram.DiagramError) as raised:
            _layout(moved).draw(params("sky130A"), pdks.load("sky130A"))
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertRegex(
            str(raised.exception),
            re.escape(
                '`out_left` on "out" stands within the rows\' ends over the bands '
                "that a `clear` keeps clear of other nets (in miller_ota on sky130A)"
            ),
        )

    def test_finish_checks_the_rows_kept_clear(self) -> None:
        # Metal of ibias drawn over the mirror once the diagram's routing
        # is lowered.
        pdk = pdks.load("gf180mcuD")
        finish = Layout.finish
        # The Python's drawing, whose `finish` the test patches and runs
        # (proposals/layout_in_rust.md, 7c-2a's follow-up).
        with mock.patch.object(Layout, "finish", lambda layout: layout.cell):
            layout = _layout().drawn_by_python(params(pdk.name), pdk).layout
        native = layout.native_rows
        assert native is not None
        rows = {row.declaration.name: row for row in native.rows}
        load = rows["load"].active
        layout.cell.add(
            "m3", Rect(load.x0 + 1000, load.y0, load.x0 + 1280, load.y1), "ibias"
        )
        with self.assertRaisesRegex(LayoutError, re.escape("clear(")):
            finish(layout)


# A label, `name :=`, outside the diagram's strings.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")

# A string of the diagram's: a net, a layer, a pattern or a reason.
_STRING = re.compile(r'"[^"]*"')


def _relabelled(text: str) -> str:
    """`text` with each of its labels renamed, wherever it names one
    outside a string, so that the names sort the other way round. A frame's
    label is the rows' declarations' frame's name, so it stays."""
    labels = sorted(set(_LABEL.findall(text)) - {"core", "second", "compensation"})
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


class MillerOtaNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, draw
        # the same cell, across frames as within them.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        for name in _PDKS:
            with self.subTest(pdk=name):
                layout = _layout(relabelled).draw(params(name), pdks.load(name))
                self.assertEqual(
                    layout.cell.fingerprint(), _drawn(name).cell.fingerprint()
                )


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
