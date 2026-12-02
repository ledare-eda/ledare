# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that a parent's wire through a placed block's interior takes the
block's fill out from under it, on `crossed` as the build drew, filled,
signed off and extracted it: in the filled GDS, flattened, X2's box holds
rc's whole fill, as rc's own filled GDS holds it, where X2 stands it, and
X1's box less of it, by the squares that the fill's report counts, none of
those that it keeps within the generator's distance of the parent's metal;
the sign-off report lists X1's; and the extracted netlist holds the wire on
t, which t's wire on m5 crosses X1 to reach X1's pin of b. And that each
square left out has to be: on gf180mcuD, one put back beside the wire,
nearer than DM5.3's 2 um, breaks DRC; on each process, one put back on the
wire is refused by the extraction, which would else join it to t.

Usage: crossed_test.py --pdk=<pdk> --magic=<rlocation> --gds=<rlocation>
    --block_gds=<rlocation> --fill_removed=<rlocation> --signoff=<rlocation>
    --extracted=<rlocation>
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.layout import extraction_check
from ledare.layout.fill import fill_removed_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import report_pb2
from ledare.signoff.drc import drc_check

# The wire's metal, as the fill's report names it.
_METAL = "m5"

# gf180mcuD's least space from dummy metal to the circuit's metal (DM.3),
# which DM5.3 checks on m5.
_DM3_NM = 2000

# The generators' distances of their metal fill from a shape, in nm, on the
# same metal and on the metals directly above and below, and whether
# measured as DRC measures a space, edge or corner to edge or corner, else
# along each axis, as ledare/layout/fill/fill_pattern_test.rs's `distances`
# states them: gf180mcuD's DM.3 and DM.4 to DM.7; sky130A's Magic passes.
_DISTANCES = {"gf180mcuD": (2000, 1000, True), "sky130A": (3000, 3000, False)}

# The placements, by the instance name that the GDS writer gives each
# reference (property 61).
_PLACEMENTS = ("X1", "X2")


class _Files:
    """The test's files and tools, from its arguments."""

    pdk: str
    magic: Path
    gds: Path
    block_gds: Path
    fill_removed: Path
    signoff: Path
    extracted: Path


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


# A rectangle's corners in nanometres: x0, y0, x1, y1.
Box = tuple[int, int, int, int]


def _box(polygon: gdstk.Polygon) -> Box:
    (x0, y0), (x1, y1) = polygon.bounding_box()
    return (round(x0), round(y0), round(x1), round(y1))


def _apart(a: Box, b: Box, least: int, euclidean: bool) -> bool:
    """Whether `a` and `b` stand at least `least` apart, as `euclidean`
    says (`_DISTANCES`)."""
    dx = max(b[0] - a[2], a[0] - b[2], 0)
    dy = max(b[1] - a[3], a[1] - b[3], 0)
    if euclidean:
        return dx * dx + dy * dy >= least * least
    return max(dx, dy) >= least


def _within(box: Box, outer: Box) -> bool:
    """Whether `box` lies within `outer`, its edges on `outer`'s too."""
    return (
        outer[0] <= box[0]
        and outer[1] <= box[1]
        and box[2] <= outer[2]
        and box[3] <= outer[3]
    )


def _top(library: gdstk.Library) -> gdstk.Cell:
    """`library`'s one top cell."""
    tops = [t for t in library.top_level() if isinstance(t, gdstk.Cell)]
    assert len(tops) == 1, [t.name for t in tops]
    return tops[0]


def _transformed(box: Box, reference: gdstk.Reference) -> Box:
    """`box`, in the frame of `reference`'s cell, where `reference` places
    it."""
    rectangle = gdstk.rectangle(box[:2], box[2:])
    if reference.x_reflection:
        rectangle.mirror((1, 0), (0, 0))
    rectangle.rotate(reference.rotation)
    rectangle.translate(*reference.origin)
    return _box(rectangle)


class _Fill:
    """The fill that a parent's filled GDS, read in nanometres, holds within
    each placement's box, flattened, against the whole fill that the
    block's own filled GDS holds, each by its fill layer's metal (`metal`,
    the descriptor's `FillLayer.layer`), and the parent's own metal."""

    def __init__(self, gds: Path, block_gds: Path, pdk: pdk_lib.Pdk) -> None:
        self.pdk = pdk
        top = _top(gdstk.read_gds(str(gds), unit=1e-9))
        block = _top(gdstk.read_gds(str(block_gds), unit=1e-9))
        metals = list(pdk.descriptor.layout.metals)
        filled = {
            f.layer: (f.gds.layer, f.gds.datatype)
            for f in pdk.descriptor.verification.fill.layers
            if f.layer in metals
        }
        # The metals that the block's own fill holds squares on: over those
        # that it leaves open, m3 and m4, the parent's own fill stands.
        self.layers = {
            metal: gds
            for metal, gds in filled.items()
            if block.get_polygons(layer=gds[0], datatype=gds[1])
        }
        drawn = {
            layer.name: (layer.gds.layer, layer.gds.datatype)
            for layer in pdk.descriptor.layout.layers
            if layer.name in metals
        }
        self.metals = metals
        # Each placement of the block, by its instance's name, which GDS
        # pads to an even length with a NUL.
        self.placements = {
            str(r.get_gds_property(61)).rstrip("\0"): r
            for r in top.references
            if isinstance(r.cell, gdstk.Cell) and r.cell.name == block.name
        }
        # The squares, the parent's flattened and the block's own.
        self.squares = {
            metal: [_box(p) for p in top.get_polygons(layer=l, datatype=d)]
            for metal, (l, d) in self.layers.items()
        }
        self.whole = {
            metal: [_box(p) for p in block.get_polygons(layer=l, datatype=d)]
            for metal, (l, d) in self.layers.items()
        }
        # The parent's own metal, the top cell's shapes alone.
        self.own = {
            metal: [_box(p) for p in top.polygons if (p.layer, p.datatype) == gds]
            for metal, gds in drawn.items()
        }

    def held(self, instance: str, metal: str) -> Counter[Box]:
        """The squares on `metal` within `instance`'s box."""
        reference = self.placements[instance]
        (x0, y0), (x1, y1) = reference.bounding_box()
        outer = (round(x0), round(y0), round(x1), round(y1))
        return Counter(b for b in self.squares[metal] if _within(b, outer))

    def expected(self, instance: str, metal: str) -> Counter[Box]:
        """The block's whole fill on `metal` where `instance` stands it."""
        reference = self.placements[instance]
        return Counter(_transformed(b, reference) for b in self.whole[metal])

    def problems(self, removed: fill_removed_pb2.FillRemoved) -> list[str]:
        """What the placements' fill breaks, on each metal that the block's
        own fill holds squares on: X2's that isn't the block's whole fill
        where X2 stands; X1's that isn't a strict subset of it, missing as
        many squares of each layer as `removed` counts, or that stands within
        the generator's distance of the parent's metal. And what `removed`
        counts that the geometry can't hold: a placement or a layer counted
        twice, squares of a layer that the block's own fill holds none of,
        or of X2."""
        found: list[str] = []
        if sorted(self.placements) != list(_PLACEMENTS):
            return [f"the placements are {sorted(self.placements)}"]
        counts: dict[str, dict[str, int]] = {}
        for p in removed.placements:
            path = "/".join(step.name for step in p.path)
            if path in counts:
                found.append(f"the report counts {path} twice")
            layers = counts.setdefault(path, {})
            for layer in p.removed:
                if layer.layer in layers:
                    found.append(f"the report counts {path} on {layer.layer} twice")
                layers[layer.layer] = layers.get(layer.layer, 0) + layer.polygons
        if sorted(counts) != list(_PLACEMENTS):
            found.append(f"the report's placements are {sorted(counts)}")
        for path, layers in counts.items():
            for layer, polygons in layers.items():
                if layer not in self.layers:
                    found.append(
                        f"the report counts {polygons} squares of {path} on {layer}, where "
                        "the block's own fill holds none"
                    )
        if counts.get("X2"):
            found.append(
                f"the report counts X2's {counts['X2']}, which holds the whole fill"
            )
        same, beside, euclidean = _DISTANCES[self.pdk.name]
        fewer = 0
        for metal in self.layers:
            held = self.held("X2", metal)
            whole = self.expected("X2", metal)
            if held != whole:
                found.append(
                    f"X2 on {metal}: {sum((held - whole).values())} squares not of the "
                    f"block's fill there, {sum((whole - held).values())} of it missing"
                )
            held = self.held("X1", metal)
            whole = self.expected("X1", metal)
            if held - whole:
                found.append(
                    f"X1 on {metal}: {sorted(held - whole)} not of the block's fill"
                )
            missing = sum((whole - held).values())
            fewer += missing
            if missing != counts.get("X1", {}).get(metal, 0):
                found.append(
                    f"X1 on {metal}: {missing} squares missing, the report counts "
                    f"{counts.get('X1', {}).get(metal, 0)}"
                )
            k = self.metals.index(metal)
            for square in held:
                for j, least in ((k, same), (k - 1, beside), (k + 1, beside)):
                    if not 0 <= j < len(self.metals):
                        continue
                    near = [
                        w
                        for w in self.own[self.metals[j]]
                        if not _apart(square, w, least, euclidean)
                    ]
                    if near:
                        found.append(
                            f"X1's square {square} on {metal} within {least} nm of the "
                            f"parent's {self.metals[j]} {near[0]}"
                        )
        if fewer == 0:
            found.append("X1 holds the block's whole fill")
        return found


def _gap(a: Box, b: Box) -> int:
    """How far apart two rectangles are: 0 where they touch or overlap,
    else the larger of their gaps in x and y, as an orthogonal space rule
    measures a square beside a straight wire."""
    dx = max(a[0] - b[2], b[0] - a[2], 0)
    dy = max(a[1] - b[3], b[1] - a[3], 0)
    return max(dx, dy)


class _Placed:
    """crossed's filled GDS, read in nanometres, and where X1's fill
    stands in it: X1's pruned fill cell, the reference that places it,
    and rc's whole fill, the cell that X2's reference places."""

    def __init__(self, gds: Path, removed: fill_removed_pb2.FillRemoved) -> None:
        self.gds = gds
        self.library = gdstk.read_gds(str(gds), unit=1e-9)
        self.cells = {
            cell.name: cell
            for cell in self.library.cells
            if isinstance(cell, gdstk.Cell)
        }
        tops = [t for t in self.library.top_level() if isinstance(t, gdstk.Cell)]
        assert len(tops) == 1, [t.name for t in tops]
        self.top = tops[0]
        placements = {
            "/".join(step.name for step in p.path): p for p in removed.placements
        }
        self.first = placements["X1"]
        self.second = placements["X2"]
        self.pruned = self.cells[self.first.fill_cell]
        self.whole = self.cells[self.second.fill_cell]
        # The top places its fill cell where it stands, and the fill cell
        # places each placement's fill cell at the placement's place and
        # turn.
        fill = self.cells[self.top.name + "_fill"]
        (filled,) = [r for r in self.top.references if r.cell is fill]
        assert tuple(filled.origin) == (0, 0), filled.origin
        assert filled.rotation == 0 and not filled.x_reflection
        references = [r for r in fill.references if r.cell is self.pruned]
        assert len(references) == 1, len(references)
        self.reference = references[0]

    def wire(self, layer: tuple[int, int]) -> list[Box]:
        """The top cell's own shapes on the wire's metal: t's wire and its
        vias' pads."""
        return [_box(p) for p in self.top.polygons if (p.layer, p.datatype) == layer]

    def _placed(self, cell: gdstk.Cell, layer: tuple[int, int]) -> dict[Box, Box]:
        """`cell`'s polygons on `layer`, each by its box in its own frame,
        to its box where X1's reference places it."""
        own = [p for p in cell.polygons if (p.layer, p.datatype) == layer]
        placed = []
        for polygon in own:
            copy = polygon.copy()
            if self.reference.x_reflection:
                copy.mirror((1, 0), (0, 0))
            copy.rotate(self.reference.rotation)
            copy.translate(*self.reference.origin)
            placed.append(copy)
        return {_box(p): _box(q) for p, q in zip(own, placed, strict=True)}

    def left_out(self, layer: tuple[int, int]) -> dict[Box, Box]:
        """The squares of rc's whole fill on `layer` that X1's fill leaves
        out, each by its box in rc's frame, to its box in crossed's."""
        whole = self._placed(self.whole, layer)
        kept = self._placed(self.pruned, layer)
        return {own: placed for own, placed in whole.items() if own not in kept}

    def put_back(self, square: Box, layer: tuple[int, int], path: Path) -> None:
        """Writes to `path` the GDS with `square`, in rc's frame, put back
        into X1's fill on `layer`: a copy read in the file's own units, as
        the extraction refuses a GDS of others."""
        library = gdstk.read_gds(str(self.gds))
        (pruned,) = [c for c in library.cells if c.name == self.pruned.name]
        assert isinstance(pruned, gdstk.Cell)
        # The file's user unit in nanometres: 1000 for a micrometre.
        per = round(library.unit / 1e-9)
        corners = [(x / per, y / per) for x, y in (square[:2], square[2:])]
        pruned.add(gdstk.rectangle(*corners, layer=layer[0], datatype=layer[1]))
        library.write_gds(str(path))


def _drawn_layer(pdk: pdk_lib.Pdk) -> tuple[int, int]:
    """The GDS layer and datatype of the wire's metal on `pdk`."""
    for layer in pdk.descriptor.layout.layers:
        if layer.name == _METAL:
            return (layer.gds.layer, layer.gds.datatype)
    raise AssertionError(f"{pdk.name} has no {_METAL}")


def _fill_layer(pdk: pdk_lib.Pdk) -> tuple[int, int]:
    """The GDS layer and datatype of the wire's metal's fill on `pdk`."""
    for layer in pdk.descriptor.verification.fill.layers:
        if layer.layer == _METAL:
            return (layer.gds.layer, layer.gds.datatype)
    raise AssertionError(f"{pdk.name} has no fill on {_METAL}")


class CrossedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load(_Files.pdk)
        self.removed = fill_removed_pb2.FillRemoved.FromString(
            _Files.fill_removed.read_bytes()
        )
        self.placed = _Placed(_Files.gds, self.removed)
        self.drawn = _drawn_layer(self.pdk)
        self.fill = _fill_layer(self.pdk)
        outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        self.outputs = Path(outputs) if outputs else Path(tempfile.mkdtemp())

    def test_the_two_placements_hold_different_fill(self) -> None:
        first, second = self.placed.first, self.placed.second
        self.assertEqual(first.cell, second.cell)
        self.assertEqual(second.fill_cell, second.cell + "_fill")
        self.assertEqual(list(second.removed), [])
        self.assertNotEqual(first.fill_cell, second.fill_cell)
        counts = {layer.layer: layer.polygons for layer in first.removed}
        self.assertGreater(counts.get(_METAL, 0), 0, counts)
        if self.pdk.name == "gf180mcuD":
            # Each square that X1 leaves out is one that the wire would
            # stand on, or within DM.3's space of.
            wire = self.placed.wire(self.drawn)
            for square in self.placed.left_out(self.fill).values():
                self.assertLess(min(_gap(square, w) for w in wire), _DM3_NM, square)

    def test_each_placement_holds_its_fill_where_it_stands(self) -> None:
        """In the filled GDS, flattened, as DRC and the extraction read it:
        X2 holds the block's whole fill where it stands it, and X1 the
        squares that the generator keeps from the parent's metal, missing
        those that the fill's report counts."""
        fill = _Fill(_Files.gds, _Files.block_gds, self.pdk)
        self.assertIn(_METAL, fill.layers)
        self.maxDiff = None
        self.assertEqual(fill.problems(self.removed), [])

    def test_a_placement_whose_fill_stands_elsewhere_is_caught(self) -> None:
        """The check above, of a copy of the filled GDS whose top fill cell
        places X2's whole fill 50 um off X2 (the review's mutation of step
        2), finds it: the cells are as before, but X2 holds none of it."""
        library = gdstk.read_gds(str(_Files.gds))
        top = _top(library)
        (fill_cell,) = [c for c in library.cells if c.name == top.name + "_fill"]
        assert isinstance(fill_cell, gdstk.Cell)
        (whole,) = [
            r
            for r in fill_cell.references
            if isinstance(r.cell, gdstk.Cell)
            and r.cell.name == self.placed.second.fill_cell
        ]
        per = round(library.unit / 1e-9)
        x, y = whole.origin
        whole.origin = (x + 50_000 / per, y)
        directory = self.outputs / "moved"
        directory.mkdir(parents=True)
        moved = directory / "crossed.gds"
        library.write_gds(str(moved))
        found = _Fill(moved, _Files.block_gds, self.pdk).problems(self.removed)
        self.assertTrue(any(p.startswith("X2 on ") for p in found), found)

    def test_a_report_of_squares_that_the_block_never_had_is_caught(self) -> None:
        """The check above, of a copy of the fill's report that counts 37
        squares of X1's on m4, which rc leaves open and holds no fill on
        (the review's mutation of step 2), finds it."""
        report = fill_removed_pb2.FillRemoved()
        report.CopyFrom(self.removed)
        (first,) = [p for p in report.placements if [s.name for s in p.path] == ["X1"]]
        first.removed.add(layer="m4", polygons=37)
        found = _Fill(_Files.gds, _Files.block_gds, self.pdk).problems(report)
        self.assertIn(
            "the report counts 37 squares of X1 on m4, where the block's own fill holds none",
            found,
        )

    def test_the_sign_off_lists_x1s_squares(self) -> None:
        report = report_pb2.SignoffReport.FromString(_Files.signoff.read_bytes())
        listed = [
            (r.path, r.cell, [(layer.layer, layer.polygons) for layer in r.layers])
            for r in report.removed_fill
        ]
        self.assertEqual(
            listed,
            [
                (
                    "X1",
                    self.placed.first.cell,
                    [
                        (layer.layer, layer.polygons)
                        for layer in self.placed.first.removed
                    ],
                )
            ],
        )

    def test_the_extracted_netlist_holds_the_wire_on_t(self) -> None:
        netlist = _Files.extracted.read_text()
        subcircuit = re.search(r"^\.subckt \S+ (.*)$", netlist, re.MULTILINE)
        assert subcircuit is not None, netlist
        self.assertIn("t", subcircuit.group(1).split())
        # The wire's resistance, from t's pin to X1's pin of b, on t, and
        # X1's resistor and capacitor on t at its other end.
        node = re.compile(r"t(?:\.t\d+)?")
        resistances = [
            line.split()[1:3]
            for line in netlist.splitlines()
            if re.match(r"R\d+ ", line)
        ]
        self.assertTrue(
            any(all(node.fullmatch(n) for n in ends) for ends in resistances), netlist
        )
        devices = [
            line.split() for line in netlist.splitlines() if re.match(r"X\d+ ", line)
        ]
        self.assertEqual(
            sum(1 for d in devices if any(node.fullmatch(n) for n in d[1:4])),
            2,
            netlist,
        )

    def test_a_square_put_back_on_the_wire_is_refused_by_the_extraction(self) -> None:
        wire = self.placed.wire(self.drawn)
        on = [
            own
            for own, placed in self.placed.left_out(self.fill).items()
            if min(_gap(placed, w) for w in wire) == 0
        ]
        self.assertTrue(on, "no square that X1 leaves out is on the wire")
        directory = self.outputs / "on"
        directory.mkdir(parents=True)
        gds = directory / "crossed.gds"
        self.placed.put_back(on[0], self.fill, gds)
        with self.assertRaisesRegex(Exception, "touches a"):
            extraction_check.extract_parasitics(
                _Files.magic, self.pdk, gds, directory / "extraction"
            )

    def test_a_square_put_back_beside_the_wire_breaks_dm5_3(self) -> None:
        if self.pdk.name != "gf180mcuD":
            self.skipTest("DM5.3 is gf180mcuD's")
        wire = self.placed.wire(self.drawn)
        beside = [
            own
            for own, placed in self.placed.left_out(self.fill).items()
            if 0 < min(_gap(placed, w) for w in wire) < _DM3_NM
        ]
        self.assertTrue(beside, "no square that X1 leaves out is beside the wire")
        directory = self.outputs / "beside"
        directory.mkdir(parents=True)
        gds = directory / "crossed.gds"
        self.placed.put_back(beside[0], self.fill, gds)
        report = drc_check.drc_report(self.pdk, gds, directory / "drc")
        broken = {rule.name: rule.violations for rule in report.rules}
        self.assertEqual(broken, {"DM5.3": 1}, report)


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--pdk",
        "--magic",
        "--gds",
        "--block_gds",
        "--fill_removed",
        "--signoff",
        "--extracted",
    ):
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    _Files.pdk = args.pdk
    _Files.magic = _runfile(args.magic)
    _Files.gds = _runfile(args.gds)
    _Files.block_gds = _runfile(args.block_gds)
    _Files.fill_removed = _runfile(args.fill_removed)
    _Files.signoff = _runfile(args.signoff)
    _Files.extracted = _runfile(args.extracted)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
