# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's stick diagrams, their expansion and the lowering on the inverter
(blocks/inverter), which draws from its own diagram, inverter.stk, at its
own parameters and at inverter_x3's (blocks/buffer), with the well tap
between its rows on sky130A: the counterparts on Stick of what its
pictures' test held (proposals/done/stick_blocks.md, "A port, steps 4 and 5"),
each drawn in the test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the diagram or from
a copy changed in memory:

- its rows, the PMOS and the NMOS between their taps, and the well tap
  between them where the parameters ask, placed natively, which draw none
  of the routing's layers;
- both rows' gates on one via between the rows, which their gate straps,
  facing each other on one wire, share; with the well tap between them,
  each row's gates on a via of their own, as the tap's rail stands between
  them;
- its filled GDS marking its box on m3 and m4, as on every layer that the
  PDK fills, under the buffer's wires over it, which its fill gives way to
  in the buffer's layout alone;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell.

Its pictures' test held what the edit tools accept on its two pictures,
which go with the pictures (Acceptance, "The pictures' removal, step 7").
What it says elsewhere is held elsewhere: the points that its symmetry
statements leave without an image, none, by stick_diagrams_test
(stick/inverter_unpaired.commented.txt); its routing as expanded by
stick_expansions_golden; the cells that the harness lowers, with DRC and
LVS, by its check tests; its cells at their derived gaps against those gaps
stated by derived_gaps_test; its layouts drawn with the order completion
perturbed by its proof's soundness test; the well tap's reach by the
block's own layout test; and its layouts' cells by the blocks' goldens.

    inverter_stick_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --draw=<rlocation>
        --gds=<variant>:<pdk>=<rlocation> ...
"""

from __future__ import annotations

import argparse
import functools
import re
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from blocks.inverter.inverter_pb2 import InverterParameters
from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.fill.fill_cells import SUFFIX
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

INVERTER_X3 = block_lib.load("//blocks/buffer:inverter_x3")
INVERTER = block_lib.load("//blocks/inverter:inverter")
inverter = INVERTER.generator

_PDKS = ("gf180mcuD", "sky130A")
_BLOCK = "//blocks/inverter:inverter"

# Each variant by its name, the inverter's and inverter_x3's.
_VARIANTS = {
    "inverter": INVERTER,
    "inverter_x3": INVERTER_X3,
}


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
    gds: dict[tuple[str, str], Path]


def _params(name: str, pdk: str) -> InverterParameters:
    found = _VARIANTS[name].parameters(pdk, InverterParameters)
    assert isinstance(found, InverterParameters)
    return found


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _layout(text: str | None = None) -> diagram_drawer.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "inverter.stk"
        path.write_text(text)
    return diagram_drawer.DiagramLayout(
        inverter,
        diagram.Diagram(path, _Files.descriptors, _PDKS, _BLOCK),
        _Files.programs,
    )


@functools.cache
def _drawn(name: str, pdk: str) -> diagram_drawer.DrawnLayout:
    """The variant `name` drawn from the block's diagram on `pdk`."""
    return _layout().draw(_params(name, pdk), pdk_testing.load(pdk))


def _box_of(polygons: list[gdstk.Polygon]) -> tuple[int, int, int, int]:
    """The box of `polygons`, read in nm, as whole nm."""
    xs = [round(x) for p in polygons for x, _ in p.points]
    ys = [round(y) for p in polygons for _, y in p.points]
    return (min(xs), min(ys), max(xs), max(ys))


def _rectangle(polygon: gdstk.Polygon) -> tuple[int, int, int, int] | None:
    """`polygon`'s box where it is an axis-aligned rectangle, else None:
    four corners, in order, each edge horizontal or vertical, by turns, so
    that a polygon of the same corners that crosses itself isn't one."""
    points = [(round(x), round(y)) for x, y in polygon.points]
    if len(points) != 4:
        return None
    edges = list(zip(points, points[1:] + points[:1]))
    across = [a[1] == b[1] and a[0] != b[0] for a, b in edges]
    up = [a[0] == b[0] and a[1] != b[1] for a, b in edges]
    if not all(h != v for h, v in zip(across, up)):
        return None
    if not all(across[i] != across[i - 1] for i in range(4)):
        return None
    box = _box_of([polygon])
    corners = {(box[0], box[1]), (box[0], box[3]), (box[2], box[1]), (box[2], box[3])}
    return box if set(points) == corners else None


def _variants() -> list[tuple[str, str]]:
    return [(name, pdk) for name in _VARIANTS for pdk in _PDKS]


class InverterRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # One finger each, a pin of each port, the well tap where the
        # parameters ask for it, and the routing lowered from the
        # expansion: the native placement draws none of the routing's
        # layers.
        for name, pdk in _variants():
            with self.subTest(variant=name, pdk=pdk):
                layout = _drawn(name, pdk)
                native = layout.rows
                assert native is not None
                self.assertEqual(layout.fingers, {"MN": 1, "MP": 1})
                self.assertEqual(
                    {pin.net for pin in layout.cell.pins}, {"a", "y", "vdd", "vss"}
                )
                well = _params(name, pdk).well_tap_between_rows
                self.assertEqual('tap("vdd", name="well")' in layout.describe(), well)
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
                )

    def test_the_gates_share_one_via_between_the_rows(self) -> None:
        # Both rows' gate straps face each other on a's one wire between
        # the rows and share its via (`gate(pmos, "a"), gate(nmos, "a")`),
        # as the picture strapped both to one via: one via1 of a's, of one
        # cut or two. With the well tap between the rows, whose rail stands
        # between the gates, each row's gates have their own via and wire
        # to a's column: two, the tap's rail between them.
        for name, pdk in _variants():
            with self.subTest(variant=name, pdk=pdk):
                heights = sorted(
                    s.rect.cy
                    for s in _drawn(name, pdk).cell.shapes
                    if s.net == "a" and s.layer == "via1"
                )
                # A via's cuts stand within a pad of each other (at most 520 nm
                # on gf180mcuD and 320 nm on sky130A); two vias with the tap's
                # rail between them stand further apart.
                vias = 1 + sum(b - a > 700 for a, b in zip(heights, heights[1:]))
                well = _params(name, pdk).well_tap_between_rows
                self.assertEqual(vias, 2 if well else 1, heights)

    def test_its_fill_marks_its_box_on_m3_and_m4(self) -> None:
        # The buffer's wires run over it on m3 and m4, where its fill gives
        # way to them in the buffer's layout; its own GDS keeps its marks
        # there, as on every layer that the PDK fills, each one rectangle
        # exactly over the cell's drawn box, which keep a chip's fill off it.
        for name, pdk in _variants():
            with self.subTest(variant=name, pdk=pdk):
                library = gdstk.read_gds(str(_Files.gds[name, pdk]), unit=1e-9)
                (top,) = library.top_level()
                assert isinstance(top, gdstk.Cell)
                (holder,) = [c for c in library.cells if c.name == top.name + SUFFIX]
                assert isinstance(holder, gdstk.Cell)
                box = _box_of(top.polygons)
                fill = pdk_testing.load(pdk).descriptor.verification.fill
                marks = [m for m in fill.marks if {"m3", "m4"} & set(m.keeps)]
                self.assertEqual(len(marks), 2, [m.name for m in marks])
                for mark in marks:
                    gds = (mark.gds.layer, mark.gds.datatype)
                    on = [p for p in holder.polygons if (p.layer, p.datatype) == gds]
                    self.assertEqual(len(on), 1, mark.name)
                    self.assertEqual(_rectangle(on[0]), box, mark.name)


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


class InverterNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, draw
        # the same cell in every variant, as the pictures' names reversed
        # did.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        layout = _layout(relabelled)
        for name, pdk in _variants():
            with self.subTest(variant=name, pdk=pdk):
                drawn = layout.draw(_params(name, pdk), pdk_testing.load(pdk))
                self.assertEqual(
                    drawn.cell.fingerprint(), _drawn(name, pdk).cell.fingerprint()
                )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    p.add_argument("--gds", action="append", default=[], help="variant:pdk=rlocation")
    args, rest = p.parse_known_args(argv[1:])
    _Files.gds = {}
    for given in args.gds:
        which, rlocation = given.split("=", 1)
        name, pdk = which.split(":")
        _Files.gds[name, pdk] = _runfile(rlocation)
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
