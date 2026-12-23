# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The dummy switches' cases on Stick (fixture_goldens.py,
dummy_switches.py), a switch and its dummy switch beside it, sharing its
node's diffusion, at one width and stepped between two, drawn from their
diagram, pass `Layout.finish`'s checks of dummy switches and of the rows'
marks, DRC and LVS on a PDK, and draw the same with every name's order
reversed (ledare/layout/routing/renaming.py), which the pictures' check
test doesn't hold; and their extraction gives each side of
the dummy switch a node of its own and that side's diffusion, as drawn and
as the layout's mirror image, turned a quarter and both, while a transistor
whose sides one diffusion joins, or whose gate bends between its source
and drain, keeps one terminal (third_party/magic's extresist_tied_terminals.patch
and extract_tied_terminal_areas.patch), of which Magic warns, so that the
extraction refuses it and LVS fails, though its netlist matches.

As the pictures' dummy_switches_check_test.py holds their pictures, which
stays until step 7h (proposals/done/stick_blocks.md).

Usage: dummy_switches_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import functools
import math
import os
import sys
import tempfile
import unittest
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2, extraction_testing
from ledare.layout import dummies, eda, extraction_check, gds, reference_netlist
from ledare.layout.cell import Cell
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.fixture_goldens import Fixture
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.signoff.lvs import lvs_report_pb2
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check

PDK = MAGIC = NETGEN = ""

# The ways the extraction tests take a case's layout: as drawn; its mirror
# image about the y axis, which puts MD1 at the row's right end; turned a
# quarter, its gates across y, so that MD1's outer side is below; and
# mirrored and turned, so that it is above.
TRANSFORMS = ("drawn", "mirrored", "turned", "mirrored and turned")


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def cases() -> dict[str, Fixture]:
    """The family's cases on the test's PDK, by name."""
    return {
        f.name: f for f in fixture_goldens.fixtures("dummy_switches") if PDK in f.pdks
    }


def drawn(case: Fixture) -> Cell:
    """`case`'s layout, drawn from its diagram and finished."""
    return case.drawn(PDK).cell


def directory(name: str) -> Path:
    """A directory for `name`'s files, kept with the test's outputs."""
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    path = root / name
    path.mkdir(parents=True, exist_ok=True)
    return path


def gds_layer(tech: Tech, name: str) -> tuple[int, int]:
    """`name`'s GDS layer and datatype."""
    layer = tech.layer(name).gds
    return layer.layer, layer.datatype


def flat_cell(path: Path) -> tuple[gdstk.Library, gdstk.Cell]:
    """The GDS file's top cell, flattened, and its library."""
    library = gdstk.read_gds(str(path))
    (top,) = library.top_level()
    assert isinstance(top, gdstk.Cell)
    return library, top.copy(top.name).flatten()


def write_cell(library: gdstk.Library, cell: gdstk.Cell, path: Path) -> None:
    out = gdstk.Library(library.name, library.unit, library.precision)
    out.add(cell)
    out.write_gds(str(path))


def gates(cell: gdstk.Cell, tech: Tech) -> list[gdstk.Polygon]:
    """The cell's gates, poly over diffusion."""
    diff, poly = gds_layer(tech, "diff"), gds_layer(tech, "poly")
    diffs = [p for p in cell.polygons if (p.layer, p.datatype) == diff]
    polys = [p for p in cell.polygons if (p.layer, p.datatype) == poly]
    return gdstk.boolean(polys, diffs, "and")


def transformed(source: Path, target: Path, how: str) -> None:
    """`source`'s layout, mirrored about the y axis, turned a quarter
    anticlockwise about the origin, or both, as `how` says, into
    `target`."""
    library, cell = flat_cell(source)
    mirror, turn = "mirrored" in how, "turned" in how
    for polygon in cell.polygons:
        if mirror:
            polygon.mirror((0, 0), (0, 1))
        if turn:
            polygon.rotate(math.pi / 2)
    for label in cell.labels:
        x, y = label.origin
        if mirror:
            x = -x
        if turn:
            x, y = -y, x
        label.origin = (x, y)
    write_cell(library, cell, target)


def joined(source: Path, target: Path, tech: Tech) -> None:
    """`source`'s layout with its leftmost gate's two diffusions joined
    round its poly's lower end by a band of n-diffusion, a U."""
    library, cell = flat_cell(source)
    diff, poly, nplus = (gds_layer(tech, n) for n in ("diff", "poly", "nplus"))
    gate = min(gates(cell, tech), key=lambda g: g.bounding_box()[0][0])
    (gx0, gy0), (gx1, _) = gate.bounding_box()
    poly_bottom = min(
        p.bounding_box()[0][1]
        for p in cell.polygons
        if (p.layer, p.datatype) == poly
        and p.bounding_box()[0][0] <= gx0 + 1e-6
        and p.bounding_box()[1][0] >= gx1 - 1e-6
    )
    side = space = 0.3
    bottom = poly_bottom - space - side
    for layer, datatype in (diff, nplus):
        for corners in (
            ((gx0 - side, bottom), (gx0, gy0)),
            ((gx1, bottom), (gx1 + side, gy0)),
            ((gx0 - side, bottom), (gx1 + side, bottom + side)),
        ):
            cell.add(gdstk.rectangle(*corners, layer=layer, datatype=datatype))
    write_cell(library, cell, target)


def bent(path: Path, tech: Tech) -> None:
    """An n-channel transistor whose gate bends a quarter in its
    diffusion, an L, its source outside the bend, left of it and below it,
    and its drain inside, right of it and above it, both joined by the
    conductor above the contacts: its one terminal is beside its gate on
    all four sides."""
    cell = gdstk.Cell("bent")
    conductor = "li" if tech.has("li") else "m1"
    contact = tech.cut_between("diff", conductor).size_nm / 1000

    def add(name: str, x0: float, y0: float, x1: float, y1: float) -> None:
        layer, datatype = gds_layer(tech, name)
        cell.add(gdstk.rectangle((x0, y0), (x1, y1), layer=layer, datatype=datatype))

    add("diff", 0, 0, 4, 4)
    add("nplus", -0.2, -0.2, 4.2, 4.2)
    add("poly", 1.5, 1.5, 2.1, 4.5)
    add("poly", 2.1, 1.5, 4.5, 2.1)
    for x, y in ((0.75, 3), (3, 3)):
        add(
            "contact",
            x - contact / 2,
            y - contact / 2,
            x + contact / 2,
            y + contact / 2,
        )
    add(conductor, 0.5, 2.75, 3.25, 3.25)
    library = gdstk.Library("bent", 1e-6, 1e-9)
    library.add(cell)
    library.write_gds(str(path))


# The bent transistor's diffusion outside its bend: the 4 x 4 um square
# but the gate's L, 0.6 um wide, and the 1.9 x 1.9 um inside it, in um^2.
BENT_OUTSIDE = 4 * 4 - (0.6 * 2.5 + 0.6 * 1.9) - 1.9 * 1.9


def parameters(words: Sequence[str]) -> dict[str, float]:
    """A device line's `key=value` parameters, an area (`ad`, `as`) in µm²
    and the rest in µm, of whichever suffix Magic writes (`0.26p`,
    `93.59999f`, `1.52u`); a value without one as it is."""
    values = {}
    for word in words:
        key, equals, value = word.partition("=")
        if equals:
            power = -12 if key.startswith("a") else -6
            scaled = value[-1:].isalpha()
            values[key] = cards_lib.number(value, power) if scaled else float(value)
    return values


@dataclass(frozen=True)
class Extraction:
    """A layout's netlist extracted with its parasitics, and where Magic
    put the nodes of its nets' resistor networks and its devices."""

    spice: str
    nodes: dict[str, tuple[float, float]]
    devices: dict[str, tuple[int, int]]

    def lines(self) -> list[list[str]]:
        return [
            w
            for w in map(str.split, self.spice.splitlines())
            if w[:1] and w[0][0] == "X"
        ]

    def terminals(self, words: Sequence[str]) -> dict[str, float]:
        """A device's drain's and source's nodes, each with its area."""
        values = parameters(words)
        return {words[1]: values["ad"], words[3]: values["as"]}


def extracted(
    path: Path, files: Path, package: circuit_pb2.Package | None
) -> Extraction:
    """`path`'s layout extracted in `files`, with the places of its
    network's nodes (`rnode` lines of the `.res.ext` file) and devices
    (the netlist's marks), in Magic's units."""
    pdk = pdk_testing.load(PDK)
    spice = extraction_testing.text_of(
        extraction_check.extract_parasitics(
            runfile(MAGIC),
            pdk,
            path,
            files,
            package,
        )
    )
    nodes = {}
    for res_ext in files.glob("*.res.ext"):
        for words in map(str.split, res_ext.read_text().splitlines()):
            if words[:1] == ["rnode"]:
                nodes[words[1].strip('"')] = (float(words[4]), float(words[5]))
    devices = {}
    for line in spice.splitlines():
        words = line.split()
        if line.startswith("* ledare: device"):
            devices[words[3]] = (int(words[5]), int(words[6]))
    return Extraction(spice, nodes, devices)


@functools.cache
def case_extraction(name: str, how: str) -> Extraction:
    """`name`'s case's layout, drawn, mirrored or turned (`how`), extracted
    once for every test."""
    case = cases()[name]
    pdk = case.pdk(PDK)
    files = directory(f"{name}_{how.replace(' ', '_')}_extracted")
    drawing = files / "layout.gds"
    gds.write(drawn(case), Tech(pdk), drawing)
    if how in TRANSFORMS[1:]:
        transformed(drawing, drawing, how)
    return extracted(drawing, files, case.block(PDK).package)


def outer_area(name: str) -> float:
    """The area of MD1's outer diffusion, between its gate and the row's
    end, as drawn, in µm²: the diffusion left of the leftmost gate, across
    its width."""
    pdk = pdk_testing.load(PDK)
    tech = Tech(pdk)
    files = directory(f"{name}_drawn_area")
    drawing = files / "layout.gds"
    gds.write(drawn(cases()[name]), tech, drawing)
    _, cell = flat_cell(drawing)
    gate = min(gates(cell, tech), key=lambda g: g.bounding_box()[0][0])
    (gx0, gy0), (_, gy1) = gate.bounding_box()
    diff = gds_layer(tech, "diff")
    diffs = [p for p in cell.polygons if (p.layer, p.datatype) == diff]
    box = gdstk.rectangle((gx0 - 100, gy0), (gx0, gy1))
    return sum(p.area() for p in gdstk.boolean(diffs, [box], "and"))


def neighbour(extraction: Extraction, dummy: Sequence[str]) -> list[str]:
    """M1's finger nearest MD1, gated by clk."""
    x, y = extraction.devices[dummy[0]]
    fingers = [w for w in extraction.lines() if w[2].startswith("clk.")]
    return min(
        fingers,
        key=lambda w: (
            abs(extraction.devices[w[0]][0] - x) + abs(extraction.devices[w[0]][1] - y)
        ),
    )


def nearest_first(extraction: Extraction, nodes: Sequence[str], to: str) -> list[str]:
    """`nodes`, the nearest to node `to` first, by where Magic put them."""
    x, y = extraction.nodes[to]
    return sorted(
        nodes,
        key=lambda node: (
            abs(extraction.nodes[node][0] - x) + abs(extraction.nodes[node][1] - y)
        ),
    )


def lvs_of(
    case: Fixture, cell: Cell, drawing: Path, files: Path
) -> lvs_report_pb2.LvsReport:
    """LVS, in `files`, of `drawing`, the GDS of `case`'s layout `cell` or of
    a change to it, against the case's circuit."""
    pdk = case.pdk(PDK)
    spice = files / "schematic.spice"
    spice.write_text(
        reference_netlist.netlist(case.block(PDK).package, dummies.by_module(cell), pdk)
    )
    return lvs_check.lvs_report(
        runfile(MAGIC), runfile(NETGEN), pdk, drawing, spice, files / "lvs"
    )


def dummy_of(extraction: Extraction) -> list[str]:
    """MD1's line, the device gated by clkb."""
    (dummy,) = (w for w in extraction.lines() if w[2].startswith("clkb"))
    return dummy


class DummySwitchesCheckTest(unittest.TestCase):
    def refused(
        self, path: Path, files: Path, package: circuit_pb2.Package | None, node: str
    ) -> Extraction:
        """`path`'s layout, a transistor of which has its source's and its
        drain's one terminal, on `node`, extracted in `files`: refused, for
        what Magic warns of. Its netlist as Magic wrote it, which stays
        there."""
        with self.assertRaisesRegex(
            eda.ToolError,
            f"^magic's extraction of .*\\.gds on {PDK} warns, so its netlist may "
            "not be of the layout as drawn:\n  device missing 1 terminal; "
            f"connecting remainder to node {node}, at \\(.*\\) to \\(.*\\) um$",
        ):
            extracted(path, files, package)
        return Extraction((files / "extracted.spice").read_text(), {}, {})

    def test_dummy_switches_pass_drc_and_lvs(self) -> None:
        for name, case in cases().items():
            with self.subTest(case=name):
                pdk = case.pdk(PDK)
                cell = drawn(case)
                files = directory(name)
                drawing = files / "layout.gds"
                gds.write(cell, Tech(pdk), drawing)
                drc = drc_check.drc_report(pdk, drawing, files / "drc")
                self.assertEqual(drc.violations, 0, drc)
                lvs = lvs_of(case, cell, drawing, files)
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)

    def test_a_head_stated_to_keep_one_cut_draws_one(self) -> None:
        """The case `heads` states MD1's head, on clkb, to keep one cut
        (`head_cuts = "one"`): it draws one cut on each cut layer of its
        stack up to m1, where `switch`, the same diagram without it, draws
        two, one below the other; M1's head, on clk, keeps its two in both.
        The cell records the head's cuts by its pin, `sw.clkb.gate.1` (its
        row, its net, and its place among the row's terminals: clk's head
        is `sw.clk.gate.0`), which the statement of single cuts that the
        expansion writes names, and nothing else's."""
        stack = ("contact", "mcon")

        def head_cuts(cell: Cell, net: str) -> dict[str, int]:
            return {
                layer: sum(1 for s in cell.shapes if s.layer == layer and s.net == net)
                for layer in stack
                if any(s.layer == layer for s in cell.shapes)
            }

        stated, plain = drawn(cases()["heads"]), drawn(cases()["switch"])
        self.assertEqual(set(head_cuts(stated, "clkb").values()), {1})
        self.assertEqual(set(head_cuts(plain, "clkb").values()), {2})
        self.assertEqual(head_cuts(stated, "clk"), head_cuts(plain, "clk"))
        self.assertEqual(set(head_cuts(stated, "clk").values()), {2})
        heads = [n for n in stated.named_cuts if n.head]
        self.assertEqual({n.via for n in heads}, {"sw.clkb.gate.1"})
        self.assertEqual(
            sorted(n.cut.layer for n in heads),
            sorted(head_cuts(stated, "clkb")),
        )
        self.assertFalse(any(n.head for n in plain.named_cuts))
        self.assertIn(
            ("clkb",),
            [tuple(s.nets) for s in stated.single_cuts if "sw.clkb.gate.1" in s.at],
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each case's graph the same whatever its objects
        # are called (ledare/layout/routing/renaming.py).
        for name, case in cases().items():
            with self.subTest(case=name):
                first, renamed = case.fingerprints(PDK)
                self.assertEqual(renamed, first)

    def test_a_dummy_switch_keeps_a_node_on_each_side(self) -> None:
        """y's resistor network gives MD1's drain and source a node each,
        one on each side of its gate, as its sides are apart in the
        layout. Magic's extresist made them one node where MD1 shares y's
        region with M1, stepped between their widths, on both PDKs, and so
        joined y's two regions through it
        (third_party/magic/extresist_tied_terminals.patch)."""
        for name in cases():
            for how in TRANSFORMS:
                with self.subTest(case=name, layout=how):
                    extraction = case_extraction(name, how)
                    dummy = dummy_of(extraction)
                    drain, source = dummy[1], dummy[3]
                    self.assertTrue(
                        drain.startswith("y.") and source.startswith("y."), dummy
                    )
                    self.assertNotEqual(drain, source, dummy)

    def test_each_side_of_a_dummy_switch_has_its_own_diffusion(self) -> None:
        """MD1's node beside M1 has its share of the diffusion that the two
        share, as much as M1's finger there has, and its node at the row's
        end the diffusion between its gate and the end, as drawn, as the
        layout's mirror image and turned a quarter. Magic's extraction gave
        such a transistor one side's share as its drain's and none as its
        source's (third_party/magic/extract_tied_terminal_areas.patch), and with
        each side's share, put them on the other side's nodes where the
        side reached first was the right or top one
        (third_party/magic/extresist_tied_terminals.patch)."""
        for name in cases():
            outer = outer_area(name)
            for how in TRANSFORMS:
                with self.subTest(case=name, layout=how):
                    extraction = case_extraction(name, how)
                    dummy = dummy_of(extraction)
                    finger = neighbour(extraction, dummy)
                    beside, shared = next(
                        (node, area)
                        for node, area in extraction.terminals(finger).items()
                        if node.startswith("y.")
                    )
                    areas = extraction.terminals(dummy)
                    near, far = nearest_first(extraction, list(areas), beside)
                    self.assertAlmostEqual(areas[near], shared, places=4, msg=dummy)
                    self.assertAlmostEqual(areas[far], outer, places=4, msg=dummy)

    def test_a_transistor_whose_sides_one_diffusion_joins_keeps_one_terminal(
        self,
    ) -> None:
        """With MD1's two diffusions joined round its poly's end, a U, its
        diffusion is one region, which it shares with M1's finger beside
        it: MD1 keeps one terminal, with its share of the region, as much
        as the finger's, and none for the other, rather than a terminal
        for each side that each counts the whole region. Magic warns of it,
        so the extraction refuses the layout, and LVS fails it, whose
        netlist netgen matches with the circuit's."""
        case = cases()["switch"]
        tech = Tech(case.pdk(PDK))
        cell = drawn(case)
        files = directory("switch_joined_extracted")
        drawing = files / "layout.gds"
        gds.write(cell, tech, drawing)
        joined(drawing, drawing, tech)
        extraction = self.refused(drawing, files, case.block(PDK).package, "y")
        dummy = dummy_of(extraction)
        values = parameters(dummy)
        self.assertEqual((values["as"], values["ps"]), (0, 0), dummy)
        (shared,) = (
            extraction.terminals(finger)[dummy[1]]
            for finger in extraction.lines()
            if finger[2].startswith("clk.") and dummy[1] in (finger[1], finger[3])
        )
        self.assertAlmostEqual(values["ad"], shared, places=4, msg=dummy)
        lvs = lvs_of(case, cell, drawing, files)
        self.assertEqual(lvs.result, "Circuits match uniquely.")
        self.assertTrue(lvs.properties_match)
        self.assertFalse(lvs.netlists_match)
        (warning,) = lvs.warnings
        self.assertEqual(
            warning.text, "device missing 1 terminal; connecting remainder to node y"
        )
        gate = min(
            gates(flat_cell(drawing)[1], tech), key=lambda g: g.bounding_box()[0][0]
        )
        (x0, y0), (x1, y1) = gate.bounding_box()
        self.assertEqual(
            (warning.x0_nm, warning.y0_nm, warning.x1_nm, warning.y1_nm),
            tuple(round(1000 * um) for um in (x0, y0, x1, y1)),
        )

    def test_a_transistor_whose_gate_bends_keeps_one_terminal(
        self,
    ) -> None:
        """A transistor whose gate bends, its source and drain on one net,
        has its terminal on all four sides of its gate: it keeps one
        terminal, with the area round its lowest tile, outside the bend,
        as Magic gives it, and none for the other, as a bent or annular
        gate's W and L are found from a terminal's own edges."""
        pdk = pdk_testing.load(PDK)
        files = directory("bent_extracted")
        drawing = files / "bent.gds"
        bent(drawing, Tech(pdk))
        (device,) = self.refused(drawing, files, None, "a_0_0#").lines()
        values = parameters(device)
        self.assertEqual((values["as"], values["ps"]), (0, 0), device)
        self.assertAlmostEqual(values["ad"], BENT_OUTSIDE, places=4, msg=device)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
