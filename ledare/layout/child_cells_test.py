"""Tests child_cells.py: the cells of the blocks that a layout places, given
to it as data, as the build reads them from the children's layout actions
(`read`) and as a tool draws them in its process (`drawn`), by the layouts
of the children that the parent's target declares (`child_layouts`), and
what placing them refuses: cells of another PDK, of another module, or at
other parameters; a cell found by its module's name, as a row of cells
finds it, whether given with what drew it or by its module alone; and a
declared child that draws a placed module's other cells, which a row of
cells refuses, as the build's does."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ledare import units, units_pb2
from ledare.layout import child_cells
from ledare.layout.child_cells import ChildCell, ChildCells, ChildLayout
from ledare.layout.child_cells_test_pb2 import Pair, Styled, Styles
from ledare.layout.inverter_case import draw_inverter, draw_stage
from ledare.layout.layout import Layout, LayoutError, layout
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, generator, ground, inp, out, supply

_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=_PORTS)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    draw_inverter(layout)


@generator(parameters=units_pb2.Length, ports=_PORTS)
def chain(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters in a chain, the first 1 um wide and the second `p`."""
    netlist.add("X1", inverter(units.um(1), pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


def _side_by_side(layout: Layout) -> None:
    """X1 and X2 side by side, their nets joined."""
    layout.side_by_side(layout.instance("X1"), layout.instance("X2"))
    layout.connect("vss")
    layout.connect("vdd", width=1000)
    for net in ("a", "mid", "y"):
        layout.connect(net)


@layout(schematic=chain)
def chain_layout(p: units_pb2.Length, layout: Layout) -> None:
    _side_by_side(layout)


@generator(parameters=units_pb2.Length, ports=_PORTS)
def chains(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A chain, its second inverter `p` wide: a block of blocks of blocks."""
    netlist.add("X1", chain(p, pdk), a="a", y="y", vdd="vdd", vss="vss")


@layout(schematic=chains)
def chains_layout(p: units_pb2.Length, layout: Layout) -> None:
    x1 = layout.cell.place(
        "X1", layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk)
    )
    for net in ("a", "y", "vdd", "vss"):
        for pin in x1.pins(net):
            layout.add(pin.layer, pin.rect, net)
            layout.pin(net, pin.layer, pin.rect)


@layout(schematic=inverter)
def low_offset_layout(p: units_pb2.Length, layout: Layout) -> None:
    """Another layout of the inverter, as a block's low-offset variant has
    one of its block's schematic generator."""
    draw_inverter(layout)


@generator(parameters=Pair, ports=_PORTS)
def pair(p: Pair, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters in a chain, `p.first` and `p.second` wide, each a
    child of its own field."""
    netlist.add("X1", inverter(p.first, pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p.second, pdk), a="mid", y="y", vdd="vdd", vss="vss")


@layout(schematic=pair)
def pair_layout(p: Pair, layout: Layout) -> None:
    _side_by_side(layout)


@generator(parameters=Styled, ports=_PORTS)
def styled(p: Styled, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The inverter, `p.width` wide; `p.stage` is its layout's alone."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p.width), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=styled)
def styled_layout(p: Styled, layout: Layout) -> None:
    """The inverter's cells, or, with `stage`, a stage's routing of them,
    other cells of the same module."""
    (draw_stage if p.stage else draw_inverter)(layout)


@generator(parameters=Styles, ports=_PORTS)
def second_style(p: Styles, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The inverter of `p.second`; `first`, declared beside it, is placed by
    nothing."""
    netlist.add("X1", styled(p.second, pdk), a="a", y="y", vdd="vdd", vss="vss")


def _sources(cells: ChildCells) -> dict[int, str]:
    """What drew each of `cells`, by the width, in nm, that it was drawn
    at."""
    found: dict[int, str] = {}
    for child in cells:
        assert isinstance(child.parameters, units_pb2.Length)
        found[units.length_nm(child.parameters)] = child.source
    return found


def _given(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> ChildCell:
    """The inverter's cells at `p` on `pdk`, as its layout action wrote
    them."""
    return ChildCell(
        inverter,
        p,
        inverter_layout(p, pdk).library(pdk.name),
        "//test:inverter's layout",
    )


class ChildCellsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_a_parent_places_the_cells_given_byte_for_byte(self) -> None:
        """The chain's cells, its inverters' given as data, are what it
        drew with them drawn in its process."""
        given = ChildCells(
            [_given(units.um(1), self.pdk), _given(units.um(2), self.pdk)]
        )
        placed = chain_layout.draw(units.um(2), self.pdk, given).cell
        drawn = child_cells.draw(chain_layout, units.um(2), self.pdk, [inverter_layout])
        self.assertEqual(
            placed.library(self.pdk.name).SerializeToString(deterministic=True),
            drawn.cell.library(self.pdk.name).SerializeToString(deterministic=True),
        )
        # A child's cells are made once, and its instances share them: at
        # 1 um, the chain's two inverters are one child.
        block = chain(units.um(1), self.pdk)
        self.assertIs(
            given.cell("X1", block.instance("X1"), self.pdk),
            given.cell("X2", block.instance("X2"), self.pdk),
        )

    def test_what_placing_refuses(self) -> None:
        block = chain(units.um(2), self.pdk)
        x2 = block.instance("X2")
        sky130 = pdk_lib.load("sky130A")
        cases = {
            "drawn on sky130A, not on gf180mcuD": ChildCells(
                [_given(units.um(2), sky130)]
            ),
            "at its parameters, from //test:inverter's layout, are of inverter_": (
                ChildCells(
                    [
                        ChildCell(
                            inverter,
                            units.um(2),
                            inverter_layout(units.um(3), self.pdk).library(
                                self.pdk.name
                            ),
                            "//test:inverter's layout",
                        )
                    ]
                )
            ),
            "its cells are given at other parameters, from //test:inverter's layout": (
                ChildCells([_given(units.um(3), self.pdk)])
            ),
        }
        for message, given in cases.items():
            with self.subTest(message), self.assertRaisesRegex(LayoutError, message):
                given.cell("X2", x2, self.pdk)

    def test_one_childs_cells_twice_differ(self) -> None:
        other = ChildCell(
            inverter,
            units.um(2),
            inverter_layout(units.um(3), self.pdk).library(self.pdk.name),
            "elsewhere",
        )
        with self.assertRaisesRegex(LayoutError, "come twice, different"):
            ChildCells([_given(units.um(2), self.pdk), other])
        # The same cells twice are one child's.
        self.assertEqual(len(ChildCells([_given(units.um(2), self.pdk)] * 2)), 1)

    def test_a_row_of_cells_finds_a_cell_by_its_module(self) -> None:
        """A row of cells finds an instance's cells by its module's name,
        their Library's top, whether they were given with what drew them
        or by their module alone, as a diagram parent's are; the one cell
        made of them is the one that `cell` places."""
        block = chain(units.um(2), self.pdk)
        module = block.instance("X2").name
        given = _given(units.um(2), self.pdk)
        alone = ChildCell.of_library(given.library, "//test:inverter's cells")
        self.assertIsNone(alone.key)
        for cells in ([given], [alone], [given, alone]):
            with self.subTest(cells=[c.source for c in cells]):
                children = ChildCells([_given(units.um(1), self.pdk), *cells])
                found = children.of_module("X2", module, self.pdk)
                self.assertEqual(found.library, given.library)
                self.assertIs(children.cell_of(found), children.cell_of(found))
        children = ChildCells([given])
        self.assertIs(
            children.cell_of(children.of_module("X2", module, self.pdk)),
            children.cell("X2", block.instance("X2"), self.pdk),
        )
        # Given by their module alone, `cell`, by which a Python layout
        # places a child, doesn't find them: it finds a block's cells by what
        # made it.
        with self.assertRaisesRegex(LayoutError, "no cells of it are given"):
            ChildCells([alone]).cell("X2", block.instance("X2"), self.pdk)
        self.assertEqual(len(ChildCells([alone, alone])), 1)

    def test_what_finding_a_cell_by_its_module_refuses(self) -> None:
        block = chain(units.um(2), self.pdk)
        module = block.instance("X2").name
        other = inverter_layout(units.um(3), self.pdk).library(self.pdk.name)
        other.top = module
        sky130 = pdk_lib.load("sky130A")
        elsewhere = inverter_layout(units.um(2), sky130).library(sky130.name)
        elsewhere.top = module
        cases = {
            f"X2: no cells of its module, {module}, are given": ChildCells(
                [_given(units.um(3), self.pdk)]
            ),
            "X2: the cells given of its module, .*, differ, from //test:inverter's "
            "layout and from elsewhere, and a layout holds one cell of a name: two "
            f"different cells are named {module}": ChildCells(
                [
                    _given(units.um(2), self.pdk),
                    ChildCell.of_library(other, "elsewhere"),
                ]
            ),
            "drawn on sky130A, not on gf180mcuD": ChildCells(
                [ChildCell.of_library(elsewhere, "sky130A's")]
            ),
        }
        for message, given in cases.items():
            with self.subTest(message), self.assertRaisesRegex(LayoutError, message):
                given.of_module("X2", module, self.pdk)

    def test_drawn_draws_every_level(self) -> None:
        """A tool draws a block of blocks of blocks with its children's
        children drawn first: the chain's inverters, then the chain."""
        drawn = child_cells.draw(
            chains_layout, units.um(2), self.pdk, [chain_layout, inverter_layout]
        )
        (chain_cell,) = [i.cell for i in drawn.cell.instances]
        self.assertEqual(len(chain_cell.instances), 2)
        self.assertEqual(len(drawn.cell.library(self.pdk.name).cells), 4)
        # Without the inverter's layout, the chain's inverters have no cells.
        with self.assertRaisesRegex(LayoutError, "no cells of it are given"):
            child_cells.draw(chains_layout, units.um(3), self.pdk, [chain_layout])

    def test_two_layouts_of_one_block_are_refused(self) -> None:
        """Layout generators, as a fixture gives them, draw a block by its
        schematic generator alone, so two of one are refused."""
        with self.assertRaisesRegex(ValueError, "both lay out inverter"):
            child_cells.drawn(
                chain(units.um(2), self.pdk),
                self.pdk,
                [inverter_layout, low_offset_layout],
            )

    def test_declared_children_draw_by_their_targets_layouts(self) -> None:
        """A parent's declared children draw each block by the layout of
        the child whose target lays it out, at any depth: a parent whose
        dependencies hold two layouts of one schematic generator, as a
        block's and its low-offset variant's, is drawn by the one that its
        child's target has (the review of !697 found a sweep refusing it)."""
        declared = (ChildLayout("x", low_offset_layout),)
        cells = child_cells.drawn(chain(units.um(2), self.pdk), self.pdk, declared)
        self.assertEqual(
            _sources(cells),
            {
                1000: "low_offset_layout, drawn in this process",
                2000: "low_offset_layout, drawn in this process",
            },
        )
        chain_layout.draw(units.um(2), self.pdk, cells)
        # A child's children by its target's, in turn; at a width that no
        # other test draws the chain at, as a layout generator caches its
        # cells.
        drawn = child_cells.draw(
            chains_layout,
            units.um(5),
            self.pdk,
            (ChildLayout("x", chain_layout, declared),),
        )
        self.assertEqual(len(drawn.cell.library(self.pdk.name).cells), 4)

    def test_two_children_of_one_generator_by_their_fields(self) -> None:
        """Where two children's targets lay out one generator differently,
        a block is drawn by the one whose field holds its parameters, also
        at parameters that no target declares, as a sweep's variant has
        them; where none does, or two do, it is refused."""
        declared = (
            ChildLayout("first", inverter_layout),
            ChildLayout("second", low_offset_layout),
        )
        p = Pair(first=units.um(1), second=units.um(3))
        cells = child_cells.drawn(pair(p, self.pdk), self.pdk, declared)
        self.assertEqual(
            _sources(cells),
            {
                1000: "inverter_layout, drawn in this process",
                3000: "low_offset_layout, drawn in this process",
            },
        )
        pair_layout.draw(p, self.pdk, cells)
        same = Pair(first=units.um(2), second=units.um(2))
        with self.assertRaisesRegex(
            ValueError, "more than one of those fields holds the parameters"
        ):
            child_cells.drawn(pair(same, self.pdk), self.pdk, declared)
        # The chain's parameters have no such fields.
        with self.assertRaisesRegex(
            ValueError,
            r"inverter\S*, a block of inverter's that chain\S* places, is laid out "
            r"by the targets of first \(inverter_layout\), second "
            r"\(low_offset_layout\), and none of those fields holds",
        ):
            child_cells.drawn(chain(units.um(2), self.pdk), self.pdk, declared)

    def test_a_declared_child_that_draws_a_placed_module_again(self) -> None:
        """A declared child that no instance is drawn from, but whose
        generator made a placed block, is drawn at its field's parameters
        and given by its module, as the build gives a parent every declared
        child's cells: where it draws a placed module's other cells, a row
        of cells refuses the module, as the build's does (the review of
        !928); where it draws another module, it isn't given."""
        declared = (
            ChildLayout("first", styled_layout),
            ChildLayout("second", styled_layout),
        )
        width = units.um(4)
        staged = Styles(
            first=Styled(width=width, stage=True), second=Styled(width=width)
        )
        block = second_style(staged, self.pdk)
        cells = child_cells.drawn(block, self.pdk, declared)
        self.assertEqual(
            sorted(c.source for c in cells),
            [
                "styled_layout, drawn in this process",
                "styled_layout, drawn in this process (first)",
            ],
        )
        with self.assertRaisesRegex(
            LayoutError, r"the cells given of its module, styled\S*, differ"
        ):
            cells.of_module("X1", block.instance("X1").name, self.pdk)
        # A field that draws another module, or the same cells, adds none.
        for first in (Styled(width=units.um(5), stage=True), Styled(width=width)):
            with self.subTest(first=str(first)):
                p = Styles(first=first, second=Styled(width=width))
                cells = child_cells.drawn(second_style(p, self.pdk), self.pdk, declared)
                self.assertEqual(
                    [c.source for c in cells],
                    ["styled_layout, drawn in this process"],
                )

    def test_child_layouts_read_the_builds_arguments(self) -> None:
        """Each child's layout as `--child-layout`, by the path of fields to
        it, a child's children's after its own."""
        reference = f"{__name__}:"
        declared = child_cells.child_layouts(
            [
                f"x|{reference}chain_layout",
                f"x.inner|{reference}inverter_layout",
                f"y|{reference}low_offset_layout",
            ]
        )
        self.assertEqual(
            declared,
            (
                ChildLayout(
                    "x", chain_layout, (ChildLayout("inner", inverter_layout),)
                ),
                ChildLayout("y", low_offset_layout),
            ),
        )
        refused = {
            "gives x's layout twice": [
                f"x|{reference}chain_layout",
                f"x|{reference}chain_layout",
            ],
            "gives the layout of x.inner, but not of x": [
                f"x.inner|{reference}inverter_layout"
            ],
        }
        for message, arguments in refused.items():
            with self.subTest(message), self.assertRaisesRegex(ValueError, message):
                child_cells.child_layouts(arguments)
        with self.assertRaisesRegex(TypeError, "is not a layout generator"):
            child_cells.child_layouts([f"x|{reference}chain"])

    def test_read_takes_the_builds_arguments(self) -> None:
        """Each child as `--child`, its cells as `--child-cells`, by its
        field, as the build gives them to a layout action."""
        with tempfile.TemporaryDirectory() as d:
            directory = Path(d)
            children, cells = [], []
            for field, um in (("first", 1), ("second", 2)):
                parameters = directory / f"{field}.txtpb"
                parameters.write_text(f"um: {um}")
                library = directory / f"{field}.binpb"
                library.write_bytes(
                    _given(units.um(um), self.pdk).library.SerializeToString(
                        deterministic=True
                    )
                )
                children.append(
                    f"{field}|//test:{field}|{__name__}:inverter|{parameters}"
                )
                cells.append(f"{field}|{library}")
            given = child_cells.read(children, cells)
            self.assertEqual(
                sorted(child.source for child in given),
                ["//test:first's layout", "//test:second's layout"],
            )
            chain_layout.draw(units.um(2), self.pdk, given)
            refused = {
                "--child-cells gives no cells of second": (children, cells[:1]),
                "--child-cells gives first's cells twice": (
                    children,
                    [cells[0], *cells],
                ),
                "--child-cells names no child's field: second": (
                    children[:1],
                    cells,
                ),
            }
            for message, (named, drawn) in refused.items():
                with self.subTest(message), self.assertRaisesRegex(ValueError, message):
                    child_cells.read(named, drawn)


if __name__ == "__main__":
    unittest.main()
