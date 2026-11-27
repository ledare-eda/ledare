"""Ledare's stick diagrams, their expansion and the lowering on the OTA
(blocks/ota), which draws from its own diagram, ota.stk: the counterparts
on Stick of what its picture's test held (proposals/done/stick_blocks.md, "A
port, steps 4 and 5"), each drawn in the test's process as a tool draws
the block (ledare/layout/stick/diagram.py, `DiagramLayout`), from the
diagram or from a copy changed in memory, at the block's and `ota_fast`'s
parameters:

- its rows, the load, the pair and the bias row between the supplies' tap
  rows, placed natively, which draw none of the routing's layers, and a
  pin of each of its ports;
- either input's free-ended stub without the other's, which the front end
  refuses at the other's free end, as it has no image under the diagram's
  `mirror_x`, where the picture's expansion listed the other's access as
  asymmetric;
- its techniques: `clear` over the load's and the pair's rows, which the
  front end checks against the diagram, refusing a column of vss written
  within the rows' ends, and `finish` against the drawn cell, refusing
  another net's metal over the pair;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell in every variant.

What it says elsewhere is held elsewhere: its routing as expanded by
stick_expansions_golden, the cells that the harness lowers, with DRC and
LVS, by stick_ota_check_test_<pdk>, the expansions and declarations of the
build's actions by stick_chain_test, its cells at its derived gaps against
those gaps by derived_gaps_test, its layouts drawn with the order
completion perturbed by its proof's soundness tests, the points that its
symmetry statement leaves without an image by stick_diagrams_test
(stick/ota_unpaired.txt), and its layout's cells by the block's own
golden.

    ota_stick_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import functools
import importlib
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from blocks.ota import ota_parameters
from blocks.ota.ota import ota
from blocks.ota.ota_pb2 import OtaParameters
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks

_BLOCK = "//blocks/ota:ota"

# The block and its variant, by their targets' names
# (blocks/ota/BUILD.bazel).
_VARIANTS = ("ota", "ota_fast")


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


def params(variant: str, pdk: str) -> OtaParameters:
    """The parameters of the block's `variant` on `pdk`, from its
    parameters library."""
    library = importlib.import_module(f"blocks.ota.{variant}_parameters")
    return library.parameters(pdk)


def _cases() -> list[tuple[str, str]]:
    """Each variant on each PDK."""
    return [(variant, pdk) for variant in _VARIANTS for pdk in ota_parameters.PROCESSES]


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
        path = directory / "ota.stk"
        path.write_text(text)
    return diagram.DiagramLayout(
        ota,
        diagram.Diagram(
            path, _Files.descriptors, tuple(ota_parameters.PROCESSES), _BLOCK
        ),
        _Files.programs,
    )


@functools.cache
def _drawn(variant: str, pdk: str) -> diagram.DrawnLayout:
    """The block's `variant` drawn from its diagram on `pdk`."""
    return _layout().draw(params(variant, pdk), pdks.load(pdk))


class OtaRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # The rows' fingers as the parameters size them, the tail
        # `tail_ratio` times the bias device's, a pin of each port, and the
        # routing lowered from the expansion: the native placement draws
        # none of the routing's layers.
        for variant, pdk in _cases():
            with self.subTest(variant=variant, pdk=pdk):
                p = params(variant, pdk)
                layout = _drawn(variant, pdk)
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
                    {pin.net for pin in layout.cell.pins},
                    {"inp", "inn", "out", "ibias", "vdd", "vss"},
                )
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
                )


# The inputs' wires, each a stub from its gate strap's via to a free end,
# the pin of its port.
_INP = '                    wire("inp", end(), gate(pair, "inp"), pin = True),\n'
_INN = '                    wire("inn", gate(pair, "inn"), end(), pin = True),\n'


class OtaSymmetryTest(unittest.TestCase):
    def test_a_stub_on_either_side_alone_is_refused(self) -> None:
        # One input's stub taken away: the other's free end has no image
        # under the diagram's mirror_x, which pairs inp with inn, and the
        # front end refuses it at its place, before any row is declared.
        for removed, kept in ((_INP, "inn"), (_INN, "inp")):
            with self.subTest(kept=kept):
                with self.assertRaises(diagram.DiagramError) as raised:
                    _layout(_changed(removed, "")).draw(
                        params("ota", "gf180mcuD"), pdks.load("gf180mcuD")
                    )
                self.assertEqual(raised.exception.stage, "declarations")
                self.assertIn(
                    f"{_BLOCK}: its stick diagram fails in the variant:\n",
                    str(raised.exception),
                )
                self.assertRegex(str(raised.exception), rf'wire\("{kept}", .*end\(\)')
                self.assertIn("free end", str(raised.exception))


# The column of out, the last left of the rows' right ends, which a test
# below writes a column of vss beside.
_OUT = (
    '                out := column("out", over = inner(contact_set(right(load), '
    '"out")), pin = True),\n'
)


class OtaTechniquesTest(unittest.TestCase):
    def test_a_column_over_the_pair_breaks_clear(self) -> None:
        # A column of vss written right of out's, within the rows' ends,
        # where it stands over the load's and the pair's rows, which
        # `clear` keeps to their own nets: the front end refuses the
        # diagram before any row is declared.
        moved = _changed(
            _OUT,
            _OUT
            + '                vss_col := column("vss", to = ["top", "bottom"]),\n',
        )
        with self.assertRaises(diagram.DiagramError) as raised:
            _layout(moved).draw(params("ota", "gf180mcuD"), pdks.load("gf180mcuD"))
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertIn(
            '`vss_col` on "vss" stands within the rows\' ends over the bands '
            "that a `clear` keeps clear of other nets",
            str(raised.exception),
        )

    def test_finish_checks_the_rows_kept_clear(self) -> None:
        # Metal of ibias drawn over the pair once the diagram's routing is
        # lowered.
        pdk = pdks.load("gf180mcuD")
        finish = Layout.finish
        # The Python's drawing, whose `finish` the test patches and runs
        # (proposals/layout_in_rust.md, 7c-2a's follow-up).
        with mock.patch.object(Layout, "finish", lambda layout: layout.cell):
            layout = _layout().drawn_by_python(params("ota", pdk.name), pdk).layout
        native = layout.native_rows
        assert native is not None
        rows = {row.declaration.name: row for row in native.rows}
        pair = rows["pair"].active
        layout.cell.add(
            "m3", Rect(pair.x0 + 1000, pair.y0, pair.x0 + 1280, pair.y1), "ibias"
        )
        with self.assertRaisesRegex(LayoutError, re.escape('clear("pair")')):
            finish(layout)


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


class OtaNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, draw
        # the same cell.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        layout = _layout(relabelled)
        for variant, pdk in _cases():
            with self.subTest(variant=variant, pdk=pdk):
                drawn = layout.draw(params(variant, pdk), pdks.load(pdk))
                self.assertEqual(
                    drawn.cell.fingerprint(), _drawn(variant, pdk).cell.fingerprint()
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
