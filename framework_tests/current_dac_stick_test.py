"""Ledare's stick diagrams, their expansion and the lowering on the current
DAC (blocks/current_dac), which draws from its own diagram,
current_dac.stk: the counterparts on Stick of what its picture's test held
(proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block (ledare/layout/stick/diagram.py,
`DiagramLayout`), from the diagram or from a copy changed in memory:

- its rows, a dummy at each end of each source row, placed natively, which
  draw none of the routing's layers;
- the gaps that the lowering derives, the array's each other's images top
  to bottom, as its `mirror_y` states;
- its techniques: `clear` over the sources' rows, which the front end
  checks against the diagram, refusing vdd's column written within the
  rows' ends, and `finish` against the drawn cell, refusing a control's
  metal over a source row; and vss's wires from m2 up as wide as the
  parameters state (`width`);
- its labels renamed, so that their names sort the other way round, which
  draws the same cell.

What it says elsewhere is held elsewhere: its routing as expanded by
stick_expansions_golden, the cells that the harness lowers, with DRC and
LVS, by stick_current_dac_check_test_<pdk>, the expansions and
declarations of the build's actions by stick_chain_test, its cells at its
derived gaps against those gaps, its rooms and its orders pinned by
derived_gaps_test, the points that its symmetry statement leaves without
an image by stick_diagrams_test (stick/current_dac_unpaired.txt), and its
layout's cells by the block's own golden.

    current_dac_stick_test --diagram=<rlocation> --descriptors=<rlocation>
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

from blocks.current_dac import current_dac_parameters
from blocks.current_dac.current_dac import current_dac
from blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks

_BLOCK = "//blocks/current_dac:current_dac"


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


def params(name: str) -> CurrentDacParameters:
    return current_dac_parameters.parameters(name)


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
        path = directory / "current_dac.stk"
        path.write_text(text)
    return diagram.DiagramLayout(
        current_dac,
        diagram.Diagram(
            path, _Files.descriptors, tuple(current_dac_parameters.PROCESSES), _BLOCK
        ),
        _Files.programs,
    )


@functools.cache
def _drawn(name: str) -> diagram.DrawnLayout:
    """The block drawn from its diagram on `name`, at its parameters."""
    return _layout().draw(params(name), pdks.load(name))


def _gaps(layout: diagram.DrawnLayout) -> tuple[int, ...]:
    """The gaps between `layout`'s rows, from the top, in nm."""
    native = layout.native_rows
    assert native is not None
    return tuple(
        upper.envelope.y0 - lower.envelope.y1
        for upper, lower in zip(native.rows, native.rows[1:])
    )


# The columns' lines left of the rows, which a test below moves.
_VDD = '                vdd := column("vdd", to = "bottom", pin = "bottom"),\n'
_GROUND_LEFT = '                ground_left := column("vss"),\n'
_LEFT_END = (
    "                left_end(top, tapc, tapb, tap3, r5, r4, tap2, r3, r2, tap1, "
    "r1, r0, tap0),\n"
)


class DacRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # Native rows with a dummy at each end of each source row, tied
        # where the rows end on vss, and the routing lowered from the
        # expansion: the native placement draws none of the routing's
        # layers.
        for name in current_dac_parameters.PROCESSES:
            with self.subTest(pdk=name):
                layout = _drawn(name)
                native = layout.native_rows
                assert native is not None
                self.assertEqual(sum(d.mosfet.fingers for d in layout.cell.dummies), 12)
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
                )


class DacSymmetryTest(unittest.TestCase):
    def test_derived_gaps_keep_the_array_symmetric(self) -> None:
        # The diagram states the array's symmetry top to bottom, within
        # tap3 and tap0, about the middle channel's track of xd (its
        # mirror_y), so that the gaps that the lowering derives between
        # the array's rows read the same from the top as from the bottom,
        # the members' centroids at the array's middle. The gaps from the
        # top tap row down: the switches' six, then the array's nine. On
        # sky130A the switches' last gap is 795 nm, where the rows' span's
        # strict order took 395: the lowering's lengths trade 400 nm of
        # height for 1 um of the cell's width and 1.8 um of wire
        # (proposals/done/lowering_objective.md, step 7). On gf180mcuD the
        # array's gaps came 370 to 460 nm narrower, 910, 1325 and 925 to
        # 465, 955 and 465, where ibias's gate accesses' via1s, two cuts
        # along y under the via2s of its column, stand along x with them
        # since the end pads' room holds them uncrossed (step 8).
        derived = {
            "gf180mcuD": (
                *(2665, 1885, 2665, 1885, 3625, 2375),
                *(465, 955, 465, 465, 1770, 465, 465, 955, 465),
            ),
            "sky130A": (
                *(925, 390, 925, 390, 1275, 795),
                *(200, 240, 200, 200, 590, 200, 200, 240, 200),
            ),
        }
        for name, gaps in derived.items():
            with self.subTest(pdk=name):
                found = _gaps(_drawn(name))
                array = found[6:]
                self.assertEqual(len(array), 9)
                self.assertEqual(array, array[::-1])
                self.assertEqual(found, gaps)


class DacTechniquesTest(unittest.TestCase):
    def test_a_column_over_the_sources_breaks_clear(self) -> None:
        # vdd's column written right of the rows' left ends, where it
        # stands within the sources' rows, which `clear` keeps to their own
        # nets: the front end refuses the diagram before any row is
        # declared.
        moved = _changed(
            _VDD + _GROUND_LEFT + _LEFT_END, _GROUND_LEFT + _LEFT_END + _VDD
        )
        with self.assertRaises(diagram.DiagramError) as raised:
            _layout(moved).draw(params("gf180mcuD"), pdks.load("gf180mcuD"))
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertEqual(
            str(raised.exception),
            f"{_BLOCK}: its stick diagram fails in the variant:\n"
            'current_dac.stk:13:17: `vdd` on "vdd" stands within the rows\' ends '
            "over the bands that a `clear` keeps clear of other nets (in "
            "current_dac on gf180mcuD)\n"
            '                vdd := column("vdd", to = "bottom", pin = "bottom"),\n'
            "                " + "^" * 51,
        )

    def test_finish_checks_the_rows_kept_clear(self) -> None:
        # Metal of a control drawn over the sources once the diagram's
        # routing is lowered.
        pdk = pdks.load("gf180mcuD")
        finish = Layout.finish
        # The Python's drawing, whose `finish` the test patches and runs
        # (proposals/layout_in_rust.md, 7c-2a's follow-up).
        with mock.patch.object(Layout, "finish", lambda layout: layout.cell):
            layout = _layout().drawn_by_python(params(pdk.name), pdk).layout
        native = layout.native_rows
        assert native is not None
        rows = {row.declaration.name: row for row in native.rows}
        r3 = rows["r3"].active
        layout.cell.add("m3", Rect(r3.x0 + 1000, r3.y0, r3.x0 + 1280, r3.y1), "a")
        with self.assertRaisesRegex(LayoutError, re.escape("clear(")):
            finish(layout)

    def test_vss_wires_are_as_wide_as_stated(self) -> None:
        # The parameters' vss_width, 0.5 um on both PDKs, which the
        # diagram's `width(["vss"], p().vss_width)` states: vss's wires
        # from m2 up, its tracks over the source rows on m2 and its
        # columns beside the array on m3, are as wide, their pads where
        # they meet at a via aside.
        for name in current_dac_parameters.PROCESSES:
            with self.subTest(pdk=name):
                width = params(name).vss_width.um * 1000
                wires = {
                    layer: {
                        min(s.rect.width, s.rect.height)
                        for s in _drawn(name).cell.shapes
                        if s.layer == layer
                        and s.net == "vss"
                        and max(s.rect.width, s.rect.height) >= 10_000
                    }
                    for layer in ("m2", "m3")
                }
                self.assertEqual(wires, {"m2": {width}, "m3": {width}})


# A label, `name :=`, outside the diagram's strings.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")

# A string of the diagram's: a net, a layer, a pattern or a reason.
_STRING = re.compile(r'"[^"]*"')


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


class DacNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, draw
        # the same cell.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        for name in current_dac_parameters.PROCESSES:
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
