# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The names of the regions drawn without a contact after extraction, on a
PDK (step 3 of proposals/uncontacted_stacks.md). Such a region's net has no
metal, so the GDS writer labels it on its diffusion, on the diffusion's
drawing layer, at a grid point strictly inside a grid-shrunk rectangle of
it and off the cell's poly (cell_gds.rs's `on_diffusion`); the extraction names it as it names every net, by where Magic
puts it, from the copy with every net labelled (ledare/toolbox/extraction/
named.rs), and the names check holds it to the schematic.

- Each of step 2's cases (fixture_goldens.py's `UNCONTACTED`: a series
  pair, a chain of three, a mirrored pair and a matched pair, at the least
  length and at twice it), and the series pair of fingers 2 um wide, whose
  node's one resistor the extraction joins under 1 mOhm (#259), has its
  label inside its region and extracts with a clean names check, each
  region's net a node of its schematic name on its two transistors.
- The series pair of PMOS in an n-well (`UNCONTACTED_PMOS`), of the
  narrowest fingers that hold a contact and 2 um wide, whose diffusion
  Magic reads by rules of its own: its label inside the region and the
  well, LVS passes, and x is named.
- Two identical stacks side by side (`UNCONTACTED_STACKS`), of the same
  outer nets and gates, have their inner nodes told apart by where they
  are: each named on the stack that stands where its region is.
- The middle transistor of the chain of three has both its source and its
  drain named, though neither is a port.
- A bench's probe of the series pair's inner node resolves in the block
  made of its extraction (`verified.extract_verified`), whose cards
  simulation reads, by the runner's probe walk (`decode.probed`).
- The series pair's region retiled three ways, where the first
  rectangle's centre as drawn left x unnamed on sky130A: with a square of
  one grid step at its corner, the union of active unchanged; that square
  grown a nanometre off the grid; and with a strip across the left gate's
  channel first, the union unchanged. Each passes LVS, its label stands at
  a grid point strictly inside a grid-shrunk rectangle of x and off the
  poly, and x is named.
- A region cut in two is refused: one piece takes the label and the other
  keeps Magic's name of a corner, which the names check finds on a net that
  the schematic hasn't; and LVS finds the break.
- The series pair placed as X1 in a parent names its node XX1.x in the
  parent's flat extraction, with a clean names check, and a probe of
  DUT.X1.x resolves.

Usage: uncontacted_names_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import dataclasses
import os
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import (
    cell_pb2,
    dummies,
    extraction_check,
    gds,
    names,
    reference_netlist,
    verified,
)
from ledare.layout.cell import from_library
from ledare.layout.geometry import Rect
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec.measurements.framework import decode
from ledare.toolbox.lvs import lvs_check

PDK = MAGIC = NETGEN = ""

# Each case's regions without a contact, by its family: its nets and the
# gates of the two transistors that share each.
_NETS = {
    "series": {"x": ("a", "b")},
    "matched": {"x": ("a", "b")},
    "chain": {"x": ("a", "b"), "z": ("b", "c")},
    "mirrored": {"xl": ("casc", "inp"), "xr": ("casc", "inn")},
}


def _cases() -> list[fixture_goldens.WithoutContacts]:
    """Step 2's cases, and the series pair of fingers 2 um wide."""
    (series, *_) = fixture_goldens.UNCONTACTED
    wide = dataclasses.replace(
        series.case, name="series_wide", parameters=CaseParameters(width=2000)
    )
    return [
        *fixture_goldens.UNCONTACTED,
        dataclasses.replace(series, case=wide),
    ]


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def _directory(name: str) -> Path:
    """A directory of its own for `name`'s files, among the test's outputs."""
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    directory = root / f"uncontacted_names_{name}"
    directory.mkdir(parents=True, exist_ok=True)
    return directory


def _written(library: cell_pb2.Library, name: str) -> Path:
    """`library` written as GDS on the test's PDK, `name`'s."""
    path = _directory(name) / "layout.gds"
    gds.write_library(library, Tech(pdk_testing.load(PDK)), path)
    return path


def _extracted(
    drawing: Path, package: circuit_pb2.Package, name: str
) -> extraction_pb2.Extraction:
    """`drawing` extracted with its parasitics, its nets named and checked
    against `package`, as the extraction's action extracts it."""
    path = extraction_check.extract_parasitics(
        runfile(MAGIC),
        pdk_testing.load(PDK),
        drawing,
        _directory(name) / "pex",
        package,
    )
    return extraction_pb2.Extraction.FromString(path.read_bytes())


def _lvs(
    drawing: Path, library: cell_pb2.Library, package: circuit_pb2.Package, name: str
) -> lvs_report_pb2.LvsReport:
    """LVS of `drawing`, of `library`'s cells, against `package`."""
    pdk = pdk_testing.load(PDK)
    spice = _directory(name) / "schematic.spice"
    spice.write_text(
        reference_netlist.netlist(
            package, dummies.by_module(from_library(library)), pdk
        )
    )
    return lvs_check.lvs_report(
        runfile(MAGIC), runfile(NETGEN), pdk, drawing, spice, _directory(name) / "lvs"
    )


def _net(node: str) -> str:
    """The net of `node`, a net or a node of its resistor network (`x.n1`)."""
    net, dot, rest = node.rpartition(".")
    if dot and rest[:1].isalpha() and rest[1:].isdigit():
        return net
    return node


def _mosfets(
    extraction: extraction_pb2.Extraction,
) -> dict[str, tuple[str, str, str]]:
    """Each extracted MOSFET by its card's name: the nets of its drain, its
    gate and its source, each a net, not a node of its network."""
    found: dict[str, tuple[str, str, str]] = {}
    for card in extraction.cards:
        if card.WhichOneof("element") != "device" or len(card.device.nets) != 4:
            continue
        drain, gate, source, _ = (_net(n) for n in card.device.nets)
        found[card.name] = (drain, gate, source)
    return found


def _on(
    extraction: extraction_pb2.Extraction, net: str
) -> dict[str, tuple[str, str, str]]:
    """The extracted MOSFETs with their source or drain on `net`."""
    return {
        name: nets
        for name, nets in _mosfets(extraction).items()
        if net in (nets[0], nets[2])
    }


def _net_labels(drawing: Path) -> dict[str, list[tuple[int, int, int, int]]]:
    """The net labels of `drawing`'s top cell: each net's, its GDS layer,
    datatype and position in nm."""
    library = gdstk.read_gds(str(drawing), unit=1e-9)
    (top,) = library.top_level()
    assert isinstance(top, gdstk.Cell)
    found: dict[str, list[tuple[int, int, int, int]]] = {}
    for label in top.labels:
        if (label.get_gds_property(names.NET_LABEL_PROPERTY) or "").rstrip(
            "\0"
        ) != names.NET_LABEL:
            continue
        x, y = label.origin
        found.setdefault(label.text, []).append(
            (label.layer, label.texttype, round(x), round(y))
        )
    return found


def _regions(library: cell_pb2.Library, net: str) -> list[Rect]:
    """`net`'s diffusion in `library`'s top cell."""
    (top,) = [c for c in library.cells if c.name == library.top]
    return [
        Rect(s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)
        for s in top.geometry.shapes
        if s.layer == "diff" and s.net == net
    ]


def _tile(cell: cell_pb2.Cell, tiling: str, grid: int) -> None:
    """`cell`'s region of x retiled by `tiling`
    (`test_a_region_tiled_otherwise_is_named`): "corner" or "channel", its
    union of active unchanged, or "off_grid", the corner's square grown a
    nanometre down and left, 6 nm^2 of active more."""
    (shape,) = [s for s in cell.geometry.shapes if s.layer == "diff" and s.net == "x"]
    x0, y0, x1, y1 = shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1

    def add(left: int, bottom: int, right: int, top: int) -> cell_pb2.Shape:
        added = cell.geometry.shapes.add()
        added.CopyFrom(shape)
        added.rect.x0, added.rect.y0 = left, bottom
        added.rect.x1, added.rect.y1 = right, top
        return added

    if tiling == "channel":
        # A strip a grid step wide at the left, one a grid step tall twice
        # along the bottom, the rest above, and a strip from 120 nm into the
        # left gate's channel to two grid steps into the region, whose
        # centre is the first with room as drawn.
        shape.rect.x1 = x0 + grid
        add(x0, y0 + 2 * grid, x1, y1)
        add(x0 + grid, y0, x1, y0 + grid)
        add(x0 + grid, y0 + grid, x1, y0 + 2 * grid)
        add(x0 - 120, y0 + grid, x0 + 2 * grid, y0 + 3 * grid)
        return
    # The lower-left square of one grid step, the rest to its right and
    # above it.
    shape.rect.x1, shape.rect.y1 = x0 + grid, y0 + grid
    add(x0 + grid, y0, x1, y1)
    add(x0, y0 + grid, x0 + grid, y1)
    if tiling == "off_grid":
        shape.rect.x0, shape.rect.y0 = x0 - 1, y0 - 1


def _bench(dut: Block) -> Block:
    """A bench of `dut`, its ports y, a, b and vss on nets of their names,
    vss the ground: enough for the runner's probe walk."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, y="y", a="a", b="b", vss="vss")
    return netlist.build("bench", [ground("vss")])


def _parent(
    library: cell_pb2.Library, package: circuit_pb2.Package
) -> tuple[cell_pb2.Library, circuit_pb2.Package]:
    """`library`'s top placed as X1, where it stands, in a parent of its
    ports, each instance's port on the parent's net of its name, the
    parent's pins its own copies of the child's: the parent's library and
    circuit."""
    placed = cell_pb2.Library()
    placed.CopyFrom(library)
    parents = circuit_pb2.Package()
    parents.CopyFrom(package)
    (child,) = [m for m in parents.modules if m.name == package.top]
    parent = parents.modules.add(name="parent", kind=child.kind)
    parent.ports.extend(child.ports)
    parent.netlist.nets.extend(sorted(p.name for p in child.ports))
    instance = parent.netlist.instances.add(name="X1", module=child.name)
    for net in parent.netlist.nets:
        instance.connections.add(port=net, net=net)
    parents.top = parent.name
    (cell,) = [c for c in placed.cells if c.name == placed.top]
    top = placed.cells.add(name=parent.name)
    top.geometry.placements.add(name="X1", cell=cell.name)
    top.geometry.pins.extend(cell.geometry.pins)
    placed.top = top.name
    return placed, parents


class UncontactedNamesTest(unittest.TestCase):
    def test_each_case_extracts_with_its_regions_named(self) -> None:
        tech = Tech(pdk_testing.load(PDK))
        diffusion = tech.layer("diff").gds
        for case in _cases():
            fixture = case.case
            family = fixture.name.removesuffix("_longer").removesuffix("_wide")
            with self.subTest(case=fixture.name):
                library = case.drawn(PDK).cell.library(PDK)
                drawing = _written(library, fixture.name)
                labels = _net_labels(drawing)
                for net in _NETS[family]:
                    # One label, on the diffusion's drawing layer, inside
                    # the region, off its edges.
                    (region,) = _regions(library, net)
                    ((layer, datatype, x, y),) = labels[net]
                    self.assertEqual(
                        (layer, datatype), (diffusion.layer, diffusion.datatype)
                    )
                    self.assertTrue(region.x0 < x < region.x1, (net, region, x))
                    self.assertTrue(region.y0 < y < region.y1, (net, region, y))
                extraction = _extracted(
                    drawing, fixture.block(PDK).package, fixture.name
                )
                self.assertEqual(extraction.naming_problem, "")
                for net, gates in _NETS[family].items():
                    # The node of its name on the two transistors that
                    # share it, each by its gate.
                    on = _on(extraction, net)
                    self.assertEqual(
                        sorted(nets[1] for nets in on.values()), list(gates), on
                    )

    def test_two_identical_stacks_are_told_apart_by_where_they_are(self) -> None:
        # MNA0 MNB0 MNB1 MNA1, xa between the first two and xb between the
        # last two, each stack from vss to y gated by a then b: the four
        # transistors' outer nets and gates are the same two by two, and
        # each inner node is named on the stack that stands where its
        # region is, xa's left of xb's.
        case = fixture_goldens.UNCONTACTED_STACKS
        fixture = case.case
        drawn = case.drawn(PDK)
        library = drawn.cell.library(PDK)
        package = fixture.block(PDK).package
        drawing = _written(library, fixture.name)
        lvs = _lvs(drawing, library, package, fixture.name)
        self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)
        extraction = _extracted(drawing, package, fixture.name)
        self.assertEqual(extraction.naming_problem, "")
        mosfets = _mosfets(extraction)
        outer = sorted(
            (gate, drain if source in ("xa", "xb") else source)
            for drain, gate, source in mosfets.values()
        )
        self.assertEqual(outer, [("a", "vss"), ("a", "vss"), ("b", "y"), ("b", "y")])
        points = {p.device: p.x_nm for p in extraction.points}
        (xa,) = _regions(library, "xa")
        (xb,) = _regions(library, "xb")
        self.assertLess(xa.x1, xb.x0)
        for net, region in (("xa", xa), ("xb", xb)):
            on = _on(extraction, net)
            self.assertEqual(sorted(nets[1] for nets in on.values()), ["a", "b"], on)
            # Each a transistor beside the region, one each side of it, by
            # its channel's point, on the channel's left edge.
            beside = sorted(points[name] for name in on)
            self.assertLess(beside[0], region.x0)
            self.assertGreaterEqual(beside[1], region.x1)
            other = xb if net == "xa" else xa
            self.assertFalse(
                any(other.x0 <= at <= other.x1 for at in beside), (net, beside)
            )

    def test_the_middle_of_a_chain_has_both_its_nodes_named(self) -> None:
        # MNB, between MNA and MNC, has its source on x and its drain on z,
        # neither a port, so only their labels name them; the gates beside
        # each, a and b for x and b and c for z, would tell them apart.
        (case,) = [c for c in fixture_goldens.UNCONTACTED if c.case.name == "chain"]
        fixture = case.case
        library = case.drawn(PDK).cell.library(PDK)
        package = fixture.block(PDK).package
        (module,) = [m for m in package.modules if m.name == package.top]
        ports = {p.name for p in module.ports}
        extraction = _extracted(
            _written(library, "chain_middle"), package, "chain_middle"
        )
        self.assertEqual(extraction.naming_problem, "")
        (middle,) = [nets for nets in _mosfets(extraction).values() if nets[1] == "b"]
        self.assertEqual({middle[0], middle[2]}, {"x", "z"})
        self.assertFalse({"x", "z"} & ports)

    def test_a_probe_of_an_inner_node_resolves_after_layout(self) -> None:
        # The series pair's x, probed as DUT.x in a bench of the block made
        # of its extraction, which passes LVS and names its nets: the
        # runner's probe walk finds it among the block's cards' nets, the
        # node that simulation saves.
        (case, *_) = fixture_goldens.UNCONTACTED
        drawn = case.drawn(PDK)
        library = drawn.cell.library(PDK)
        block = case.case.block(PDK)
        drawing = _written(library, "probe")
        post = verified.extract_verified(
            runfile(MAGIC),
            runfile(NETGEN),
            pdk_testing.load(PDK),
            drawing,
            block,
            _directory("probe") / "verified",
            dummies.by_module(drawn.cell),
            library,
        )
        self.assertEqual(post.extraction.naming_problem, "")
        (module,) = [m for m in post.block.package.modules if m.HasField("cards")]
        nets = {
            net
            for card in module.cards.cards
            for net in (
                card.device.nets
                if card.WhichOneof("element") == "device"
                else getattr(card, card.WhichOneof("element")).nets
            )
        }
        self.assertIn("x", nets)
        self.assertEqual(
            decode.probed(_bench(post.block).package, "DUT.x"),
            decode.Probed(("DUT",), "x", "v(xDUT.x)"),
        )

    def test_a_pmos_pairs_node_is_named(self) -> None:
        # The series pair of PMOS in an n-well, of the narrowest fingers
        # that hold a contact and 2 um wide: Magic reads PMOS diffusion by
        # rules of its own, and step 1 found a label datatype that named a
        # PMOS node and not an NMOS one, so x's name is held here apart.
        # Its label, on the diffusion's drawing layer, stands inside the
        # region and the well, the pair passes LVS, and x is named on both
        # its transistors.
        diffusion = Tech(pdk_testing.load(PDK)).layer("diff").gds
        for case in fixture_goldens.UNCONTACTED_PMOS:
            fixture = case.case
            with self.subTest(case=fixture.name):
                library = case.drawn(PDK).cell.library(PDK)
                package = fixture.block(PDK).package
                drawing = _written(library, fixture.name)
                ((layer, datatype, x, y),) = _net_labels(drawing)["x"]
                self.assertEqual(
                    (layer, datatype), (diffusion.layer, diffusion.datatype)
                )
                (region,) = _regions(library, "x")
                self.assertTrue(region.x0 < x < region.x1, (region, x))
                self.assertTrue(region.y0 < y < region.y1, (region, y))
                (top,) = [c for c in library.cells if c.name == library.top]
                self.assertTrue(
                    any(
                        s.layer == "nwell"
                        and s.rect.x0 < x < s.rect.x1
                        and s.rect.y0 < y < s.rect.y1
                        for s in top.geometry.shapes
                    )
                )
                lvs = _lvs(drawing, library, package, fixture.name)
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)
                extraction = _extracted(drawing, package, fixture.name)
                self.assertEqual(extraction.naming_problem, "")
                on = _on(extraction, "x")
                self.assertEqual(
                    sorted(nets[1] for nets in on.values()), ["a", "b"], on
                )

    def test_a_region_tiled_otherwise_is_named(self) -> None:
        # x's region retiled as reviews drew it, where the centre snapped
        # down of the first rectangle with room as drawn left x unnamed on
        # sky130A: "corner", three rectangles, the union of active
        # unchanged, the lower-left a square of one grid step, whose centre
        # is the region's corner; "off_grid", that square grown a nanometre
        # past the grid at its lower left, 6 nm^2 of active more, its centre
        # inside it as drawn but on its corner once shrunk to the grid; and
        # "channel", the union unchanged, the first rectangle with room a
        # strip that spans the left gate's channel, its centre under the
        # gate. Each passes LVS, its label stands at a point on the grid
        # strictly inside a rectangle of x shrunk to the grid and off the
        # cell's poly, and x is named on both its transistors.
        (case, *_) = fixture_goldens.UNCONTACTED
        package = case.case.block(PDK).package
        grid = Tech(pdk_testing.load(PDK)).grid
        for tiling in ("corner", "off_grid", "channel"):
            with self.subTest(tiling=tiling):
                library = case.drawn(PDK).cell.library(PDK)
                (top,) = [c for c in library.cells if c.name == library.top]
                _tile(top, tiling, grid)
                name = f"tiled_{tiling}"
                drawing = _written(library, name)
                lvs = _lvs(drawing, library, package, name)
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)
                extraction = _extracted(drawing, package, name)
                self.assertEqual(extraction.naming_problem, "")
                on = _on(extraction, "x")
                self.assertEqual(
                    sorted(nets[1] for nets in on.values()), ["a", "b"], on
                )
                ((_, _, x, y),) = _net_labels(drawing)["x"]
                self.assertEqual((x % grid, y % grid), (0, 0), (x, y))
                shrunk = [
                    (-(-r.x0 // grid) * grid, -(-r.y0 // grid) * grid)
                    + (r.x1 // grid * grid, r.y1 // grid * grid)
                    for r in _regions(library, "x")
                ]
                self.assertTrue(
                    any(x0 < x < x1 and y0 < y < y1 for x0, y0, x1, y1 in shrunk),
                    (x, y, shrunk),
                )
                self.assertFalse(
                    any(
                        s.layer == "poly"
                        and s.rect.x0 <= x <= s.rect.x1
                        and s.rect.y0 <= y <= s.rect.y1
                        for s in top.geometry.shapes
                    ),
                    (x, y),
                )

    def test_a_region_cut_in_two_is_refused(self) -> None:
        # x's region drawn as two pieces with a gap of no diffusion between
        # them, each against its transistor's gate: the left piece takes x's
        # one label, and the right keeps Magic's name of a corner, which the
        # names check finds MNB's source on, a net that the schematic
        # hasn't; LVS finds the break too.
        (case, *_) = fixture_goldens.UNCONTACTED
        library = case.drawn(PDK).cell.library(PDK)
        package = case.case.block(PDK).package
        (top,) = [c for c in library.cells if c.name == library.top]
        (shape,) = [
            s for s in top.geometry.shapes if s.layer == "diff" and s.net == "x"
        ]
        third = (shape.rect.x1 - shape.rect.x0) // 3
        other = top.geometry.shapes.add()
        other.CopyFrom(shape)
        shape.rect.x1 = shape.rect.x0 + third
        other.rect.x0 = other.rect.x1 - third
        drawing = _written(library, "cut")
        ((_, _, x, _),) = _net_labels(drawing)["x"]
        self.assertTrue(shape.rect.x0 < x < shape.rect.x1)
        lvs = _lvs(drawing, library, package, "cut")
        self.assertFalse(lvs.netlists_match, lvs)
        extraction = _extracted(drawing, package, "cut")
        problem = extraction.naming_problem
        self.assertIn("which the schematic has no net of", problem)
        self.assertIn("or one that is two pieces in the layout", problem)
        self.assertNotIn("two nets are labelled", problem)
        (cut,) = [
            (name, nets)
            for name, nets in _mosfets(extraction).items()
            if "x" not in (nets[0], nets[2])
        ]
        # MNB, gated by b, its source on the unlabelled piece.
        self.assertEqual(cut[1][1], "b")
        self.assertTrue(cut[1][2].startswith("a_"), cut)
        self.assertIn(cut[1][2], problem)

    def test_a_placed_blocks_region_is_named_in_its_parent(self) -> None:
        # The series pair placed as X1 in a parent: flat, its x is XX1.x,
        # as a net inside a block is named, on both its transistors; the
        # parent passes LVS and its names check, and a probe of DUT.X1.x
        # resolves in the block made of its extraction.
        (case, *_) = fixture_goldens.UNCONTACTED
        drawn = case.drawn(PDK)
        library, package = _parent(
            drawn.cell.library(PDK), case.case.block(PDK).package
        )
        drawing = _written(library, "parent")
        self.assertIn("x", _net_labels(_written(drawn.cell.library(PDK), "child")))
        post = verified.extract_verified(
            runfile(MAGIC),
            runfile(NETGEN),
            pdk_testing.load(PDK),
            drawing,
            Block(package),
            _directory("parent") / "verified",
            dummies.by_module(from_library(library)),
            library,
        )
        self.assertEqual(post.extraction.naming_problem, "")
        on = _on(post.extraction, "XX1.x")
        self.assertEqual(sorted(nets[1] for nets in on.values()), ["a", "b"], on)
        self.assertEqual(
            decode.probed(_bench(post.block).package, "DUT.X1.x"),
            decode.Probed(("DUT", "X1"), "x", "v(xDUT.XX1.x)"),
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
