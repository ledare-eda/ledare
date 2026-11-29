# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests child_cells.py: the cells of the blocks that a layout places, given
to it as data, as the build reads them from the children's layout actions
(`read`) and as a tool draws them in its process (`drawn`), by the layouts
of the children that the parent's target declares (`child_layouts`), and
what placing them refuses: cells of another PDK, of another module, or at
other parameters; a cell found by its module's name, as a row of cells
finds it, whether given with what drew it or by its module alone; and a
declared child that draws a placed module's other cells, which a row of
cells refuses, as the build's does. The parent is Ledare's shared chain of
two stages, drawn from its stick diagram, its stages' cells as their
builds wrote them, or drawn here from their diagram at other widths."""

from __future__ import annotations

import dataclasses
import functools
import sys
import tempfile
import unittest
from pathlib import Path

from ledare import units
from ledare.layout import cell_pb2, child_cells, references
from ledare.layout.child_cells import ChildCell, ChildCells, ChildLayout
from ledare.layout.child_cells_test_pb2 import Styled, Styles
from ledare.layout.drawers.diagram_drawer import DiagramLayout
from ledare.layout.errors import LayoutError
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.procedural.testing import schematic_script
from ledare.tests.chain_fixture import testing
from ledare.tests.chain_fixture.chain import chain
from ledare.tests.chain_fixture.chain_fixture_pb2 import (
    ChainParameters,
    StageParameters,
)
from ledare.tests.chain_fixture.stage import stage

# The shared chain's diagram and its stage's.
chain_layout = testing.chain_layout()
stage_layout = testing.stage_layout()

# Another layout of the stage, as a block's low-offset variant has one
# of its block's schematic generator: the stage's diagram again, under
# another target's label, which names it, so that the chain's tracks reach
# its pins as they reach the stage's.
low_offset_layout = DiagramLayout(
    stage,
    dataclasses.replace(stage_layout.diagram, block="//test:low_offset"),
    stage_layout.programs,
)


def _w(um: float, pdk: pdk_lib.Pdk) -> StageParameters:
    """The stage's parameters, `um` wide on `pdk`."""
    return StageParameters(
        w=units.um(um), l=units.nm(pdk.device_class("core").min_length_nm)
    )


def _chain(first: float, second: float, pdk: pdk_lib.Pdk) -> ChainParameters:
    """The chain's parameters, its stages `first` and `second` um
    wide on `pdk`."""
    return ChainParameters(first=_w(first, pdk), second=_w(second, pdk))


# The chain at `p`: a block of blocks of blocks.
chains = schematic_script(
    "chains",
    """
    ports([inp("a"), out("y"), ground("vss")])
    instance("X1", child("chain"), a = "a", y = "y", vss = "vss")
    """,
    parameters=ChainParameters,
    children={"chain": chain},
    module=__name__,
)

# The stage at `p`, placed alone: no field of its parameters holds a child's.
alone = schematic_script(
    "alone",
    """
    ports([inp("a"), out("y"), ground("vss")])
    instance("X1", child("stage"), a = "a", y = "y", vss = "vss")
    """,
    parameters=StageParameters,
    children={"stage": stage},
    module=__name__,
)


@functools.cache
def chains_layout() -> DiagramLayout:
    """The chain placed alone in a row of cells, its pins passed through as
    the parent's own (testdata/placed_child.stk): one object, as a
    layout's children are told apart by their identity."""
    return case_drawing.layout(chains, "placed_child.stk")


@schematic_script(parameters=Styled)
def styled(p: Styled, pdk: pdk_lib.Pdk) -> str:
    """The inverter, `p.width` wide; `p.stage` is its layout's alone."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = 2 * p().width, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = p().width, l = {length})
    """


@functools.cache
def styled_layout() -> DiagramLayout:
    """The inverter's cells, or, with `stage`, its input's pin at its bottom
    edge rather than its top, other cells of the same module
    (testdata/child_cells_styled.stk)."""
    return case_drawing.layout(styled, "child_cells_styled.stk")


# The inverter of `p.second`; `first`, declared beside it, is placed by
# nothing.
second_style = schematic_script(
    "second_style",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("second"), a = "a", y = "y", vdd = "vdd", vss = "vss")
    """,
    parameters=Styles,
    children={"second": styled},
    module=__name__,
)


def _sources(cells: ChildCells) -> dict[int, str]:
    """What drew each of `cells`, by the width, in nm, that it was drawn
    at."""
    found: dict[int, str] = {}
    for child in cells:
        assert isinstance(child.parameters, StageParameters)
        found[units.length_nm(child.parameters.w)] = child.source
    return found


def _library(um: float, pdk: pdk_lib.Pdk) -> cell_pb2.Library:
    """The stage's cells `um` wide on `pdk`: as its build wrote them at
    1 and 2 um, its targets' widths, and drawn here from its diagram at
    other widths."""
    built = {1: "stage", 2: "stage_x2"}.get(um)
    if built is None:
        return stage_layout(_w(um, pdk), pdk).library(pdk.name)
    return cell_pb2.Library.FromString(
        testing.built(built, pdk.name).cells.read_bytes()
    )


def _given(um: float, pdk: pdk_lib.Pdk) -> ChildCell:
    """The stage's cells `um` wide on `pdk`, as its layout action wrote
    them, given with what drew them."""
    return ChildCell(stage, _w(um, pdk), _library(um, pdk), "//test:stage's layout")


class ChildCellsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_a_parent_places_the_cells_given_byte_for_byte(self) -> None:
        """The chain's cells, its stages' given as data, by their module
        alone, as its build gives its draw step the cells that their layout
        actions wrote, are what it drew with them drawn in its process,
        and what its build drew."""
        p = testing.parameters(self.pdk.name)
        given = ChildCells(
            ChildCell.of_library(_library(um, self.pdk), f"the stage's, {um} um")
            for um in (1, 2)
        )
        placed = chain_layout.draw(p, self.pdk, given).cell
        drawn = testing.draw(self.pdk)
        self.assertEqual(
            placed.library(self.pdk.name).SerializeToString(deterministic=True),
            drawn.cell.library(self.pdk.name).SerializeToString(deterministic=True),
        )
        self.assertEqual(
            placed.library(self.pdk.name),
            cell_pb2.Library.FromString(
                testing.built("chain", self.pdk.name).cells.read_bytes()
            ),
        )
        # A child's cells are made once, and its instances share them: with
        # its stages alike, the chain's two stages are one child.
        block = chain(_chain(1, 1, self.pdk), self.pdk)
        given = ChildCells([_given(1, self.pdk)])
        self.assertIs(
            given.cell("X1", block.instance("X1"), self.pdk),
            given.cell("X2", block.instance("X2"), self.pdk),
        )

    def test_what_placing_refuses(self) -> None:
        block = chain(_chain(1, 2, self.pdk), self.pdk)
        x2 = block.instance("X2")
        sky130 = pdk_lib.load("sky130A")
        cases = {
            "drawn on sky130A, not on gf180mcuD": ChildCells(
                [
                    ChildCell(
                        stage,
                        _w(2, self.pdk),
                        _library(2, sky130),
                        "//test:stage's layout",
                    )
                ]
            ),
            "at its parameters, from //test:stage's layout, are of stage_": (
                ChildCells(
                    [
                        ChildCell(
                            stage,
                            _w(2, self.pdk),
                            _library(3, self.pdk),
                            "//test:stage's layout",
                        )
                    ]
                )
            ),
            "its cells are given at other parameters, from //test:stage's layout": (
                ChildCells([_given(3, self.pdk)])
            ),
        }
        for message, given in cases.items():
            with self.subTest(message), self.assertRaisesRegex(LayoutError, message):
                given.cell("X2", x2, self.pdk)

    def test_one_childs_cells_twice_differ(self) -> None:
        other = ChildCell(stage, _w(2, self.pdk), _library(3, self.pdk), "elsewhere")
        with self.assertRaisesRegex(LayoutError, "come twice, different"):
            ChildCells([_given(2, self.pdk), other])
        # The same cells twice are one child's.
        self.assertEqual(len(ChildCells([_given(2, self.pdk)] * 2)), 1)

    def test_a_row_of_cells_finds_a_cell_by_its_module(self) -> None:
        """A row of cells finds an instance's cells by its module's name,
        their Library's top, whether they were given with what drew them
        or by their module alone, as a diagram parent's are; the one cell
        made of them is the one that `cell` places."""
        block = chain(_chain(1, 2, self.pdk), self.pdk)
        module = block.instance("X2").name
        given = _given(2, self.pdk)
        alone = ChildCell.of_library(given.library, "//test:stage's cells")
        self.assertIsNone(alone.key)
        for cells in ([given], [alone], [given, alone]):
            with self.subTest(cells=[c.source for c in cells]):
                children = ChildCells([_given(1, self.pdk), *cells])
                found = children.of_module("X2", module, self.pdk)
                self.assertEqual(found.library, given.library)
                self.assertIs(children.cell_of(found), children.cell_of(found))
        children = ChildCells([given])
        self.assertIs(
            children.cell_of(children.of_module("X2", module, self.pdk)),
            children.cell("X2", block.instance("X2"), self.pdk),
        )
        # Given by their module alone, `cell`, by which a layout drawn on
        # `Layout` places a child, doesn't find them: it finds a block's
        # cells by what made it.
        with self.assertRaisesRegex(LayoutError, "no cells of it are given"):
            ChildCells([alone]).cell("X2", block.instance("X2"), self.pdk)
        self.assertEqual(len(ChildCells([alone, alone])), 1)

    def test_what_finding_a_cell_by_its_module_refuses(self) -> None:
        block = chain(_chain(1, 2, self.pdk), self.pdk)
        module = block.instance("X2").name
        other = _library(3, self.pdk)
        other.top = module
        sky130 = pdk_lib.load("sky130A")
        elsewhere = _library(2, sky130)
        elsewhere.top = module
        cases = {
            f"X2: no cells of its module, {module}, are given": ChildCells(
                [_given(3, self.pdk)]
            ),
            "X2: the cells given of its module, .*, differ, from //test:stage's "
            "layout and from elsewhere, and a layout holds one cell of a name: two "
            f"different cells are named {module}": ChildCells(
                [
                    _given(2, self.pdk),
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
        children drawn first: the chain's stages, then the chain, from
        their diagrams, and then a parent drawn from a diagram of its own
        (testdata/placed_child.stk) that places the chain's cell."""
        drawn = child_cells.draw(
            chains_layout(),
            _chain(1, 2, self.pdk),
            self.pdk,
            [chain_layout, stage_layout],
        )
        (chain_cell,) = [i.cell for i in drawn.cell.instances]
        self.assertEqual(len(chain_cell.instances), 2)
        self.assertEqual(len(drawn.cell.library(self.pdk.name).cells), 4)
        # Without the stage's layout, the chain's stages have no cells,
        # which its diagram is refused without.
        with self.assertRaisesRegex(
            LayoutError, r"chain_\w+ places stage_\w+, stage_\w+, whose cells"
        ):
            child_cells.draw(
                chains_layout(), _chain(1, 3, self.pdk), self.pdk, [chain_layout]
            )

    def test_two_layouts_of_one_block_are_refused(self) -> None:
        """Layouts, as a fixture gives them, draw a block by its schematic
        generator alone, so two of one are refused."""
        with self.assertRaisesRegex(ValueError, "both lay out stage"):
            child_cells.drawn(
                chain(_chain(1, 2, self.pdk), self.pdk),
                self.pdk,
                [stage_layout, low_offset_layout],
            )

    def test_declared_children_draw_by_their_targets_layouts(self) -> None:
        """A parent's declared children draw each block by the layout of
        the child whose target lays it out, at any depth: a parent whose
        dependencies hold two layouts of one schematic generator, as a
        block's and its low-offset variant's, is drawn by the one that its
        child's target has (the review of !697 found a sweep refusing it)."""
        declared = (ChildLayout("x", low_offset_layout),)
        p = _chain(1, 2, self.pdk)
        cells = child_cells.drawn(chain(p, self.pdk), self.pdk, declared)
        self.assertEqual(
            _sources(cells),
            {
                1000: f"{low_offset_layout.name}, drawn in this process",
                2000: f"{low_offset_layout.name}, drawn in this process",
            },
        )
        chain_layout.draw(p, self.pdk, cells)
        # A child's children by its target's, in turn; at a width that no
        # other test draws the chain at, as a layout caches its cells.
        drawn = child_cells.draw(
            chains_layout(),
            _chain(1, 5, self.pdk),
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
            ChildLayout("first", stage_layout),
            ChildLayout("second", low_offset_layout),
        )
        p = _chain(1, 3, self.pdk)
        cells = child_cells.drawn(chain(p, self.pdk), self.pdk, declared)
        self.assertEqual(
            _sources(cells),
            {
                1000: f"{stage_layout.name}, drawn in this process",
                3000: f"{low_offset_layout.name}, drawn in this process",
            },
        )
        chain_layout.draw(p, self.pdk, cells)
        with self.assertRaisesRegex(
            ValueError, "more than one of those fields holds the parameters"
        ):
            child_cells.drawn(
                chain(_chain(2, 2, self.pdk), self.pdk), self.pdk, declared
            )
        # The parameters of a stage placed alone have no such fields.
        with self.assertRaisesRegex(
            ValueError,
            r"stage\S*, a block of stage's that alone\S* places, is laid out "
            r"by the targets of first \(\S+:stage's stage\.stk\), second "
            r"\(//test:low_offset's stage\.stk\), and none of those fields holds",
        ):
            child_cells.drawn(alone(_w(2, self.pdk), self.pdk), self.pdk, declared)

    def test_a_declared_child_that_draws_a_placed_module_again(self) -> None:
        """A declared child that no instance is drawn from, but whose
        generator made a placed block, is drawn at its field's parameters
        and given by its module, as the build gives a parent every declared
        child's cells: where it draws a placed module's other cells, a row
        of cells refuses the module, as the build's does (the review of
        !928); where it draws another module, it isn't given."""
        declared = (
            ChildLayout("first", styled_layout()),
            ChildLayout("second", styled_layout()),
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
                f"{styled_layout().name}, drawn in this process",
                f"{styled_layout().name}, drawn in this process (first)",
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
                    [f"{styled_layout().name}, drawn in this process"],
                )

    def test_a_parent_given_other_cells_of_its_child_draws_another_cell(
        self,
    ) -> None:
        """Hierarchies may choose different layouts of one module: a
        parent's layout given other cells of its child's module, the styled
        inverter with its input's pin at its bottom edge rather than its
        top, draws another cell of the same name, never the one that it
        cached given the first, as its cache keys a cell by the children's
        cells too; and it caches each."""
        parent = case_drawing.layout(second_style, "placed_child.stk")
        width = units.um(4)
        p = Styles(second=Styled(width=width))
        given = [
            ChildCells(
                [
                    ChildCell.of_library(
                        styled_layout()(
                            Styled(width=width, stage=stage), self.pdk
                        ).library(self.pdk.name),
                        f"the styled inverter, stage={stage}",
                    )
                ]
            )
            for stage in (False, True)
        ]
        top, bottom = (parent(p, self.pdk, children) for children in given)
        self.assertEqual(top.name, bottom.name)
        self.assertNotEqual(top.fingerprint(), bottom.fingerprint())
        self.assertIs(parent(p, self.pdk, given[0]), top)
        self.assertIs(parent(p, self.pdk, given[1]), bottom)

    def test_child_layouts_read_the_builds_arguments(self) -> None:
        """Each child's layout as `--child-layout`, by the path of fields to
        it, a child's children's after its own."""
        reference = f"{__name__}:"
        # Each layout's reference as the build writes a diagram's.
        chained = case_drawing.reference(chains_layout(), f"{reference}chains")
        style = case_drawing.reference(styled_layout(), f"{reference}styled")
        # As a tool reads them, a diagram's reference among them
        # (`references.resolver`).
        resolve = references.resolver()
        declared = child_cells.child_layouts(
            [f"x|{chained}", f"x.inner|{style}", f"y|{style}"], resolve
        )
        self.assertEqual(
            declared,
            (
                ChildLayout(
                    "x", chains_layout(), (ChildLayout("inner", styled_layout()),)
                ),
                ChildLayout("y", styled_layout()),
            ),
        )
        # One reference given twice is one layout, not two equal ones: a
        # parent's children are told apart by their layouts' identity, and
        # two would draw one block ambiguously.
        self.assertIs(declared[0].children[0].layout, declared[1].layout)
        refused = {
            "gives x's layout twice": [f"x|{chained}", f"x|{chained}"],
            "gives the layout of x.inner, but not of x": [f"x.inner|{style}"],
        }
        for message, arguments in refused.items():
            with self.subTest(message), self.assertRaisesRegex(ValueError, message):
                child_cells.child_layouts(arguments, resolve)
        with self.assertRaisesRegex(ValueError, "is no layout's reference"):
            child_cells.child_layouts([f"x|{reference}chains"], resolve)

    def test_read_takes_the_builds_arguments(self) -> None:
        """Each child as `--child`, its cells as `--child-cells`, by its
        field, as the build gives them to a layout action."""
        with tempfile.TemporaryDirectory() as d:
            directory = Path(d)
            children, cells = [], []
            l_nm = self.pdk.device_class("core").min_length_nm
            for field, um in (("first", 2), ("second", 1)):
                parameters = directory / f"{field}.txtpb"
                parameters.write_text(f"w {{ um: {um} }} l {{ nm: {l_nm} }}")
                children.append(
                    f"{field}|//test:{field}|ledare.tests.chain_fixture.stage:"
                    f"stage|{parameters}"
                )
                cells.append(
                    f"{field}|{testing.built(('stage', 'stage_x2')[um - 1], self.pdk.name).cells}"
                )
            given = child_cells.read(children, cells)
            self.assertEqual(
                sorted(child.source for child in given),
                ["//test:first's layout", "//test:second's layout"],
            )
            chain_layout.draw(testing.parameters(self.pdk.name), self.pdk, given)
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
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
