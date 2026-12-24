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

import copy
import dataclasses
import functools
import hashlib
import sys
import tempfile
import unittest
from pathlib import Path

from ledare import block as block_lib
from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, child_cells, physical_interface_pb2, references
from ledare.layout.cell import from_library
from ledare.layout.child_cells import ChildCell, ChildCells, ChildLayout
from ledare.layout.child_cells_test_pb2 import Styled, Styles
from ledare.layout.drawers.diagram_drawer import (
    DiagramLayout,
    children_digest,
    validate_child_bindings,
)
from ledare.layout.errors import LayoutError
from ledare.layout.model import _physical_interface
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Generator, Netlist, ground, inp, out
from ledare.tests.chain_fixture import testing
from ledare.tests.chain_fixture.chain_fixture_pb2 import (
    ChainParameters,
    StageParameters,
)

chain = block_lib.load("//ledare/tests/chain_fixture:chain").generator
stage = block_lib.load("//ledare/tests/chain_fixture:stage").generator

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
    instance("X1", child("chain"), a = net("a"), y = net("y"), vss = net("vss"))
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
    instance("X1", child("stage"), a = net("a"), y = net("y"), vss = net("vss"))
    """,
    parameters=StageParameters,
    children={"stage": stage},
    module=__name__,
)


@functools.cache
def chains_layout() -> DiagramLayout:
    """The chain placed alone in a row of cells, its pins forwarded as
    the parent's own (testdata/placed_child_chain.stk): one object, as a
    layout's children are told apart by their identity."""
    return case_drawing.layout(chains, "placed_child_chain.stk")


@schematic_script(parameters=Styled)
def styled(p: Styled, pdk: pdk_lib.Pdk) -> str:
    """The inverter, `p.width` wide; `p.stage` is its layout's alone."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = 2 * p().width, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = p().width, l = {length})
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
    instance("X1", child("second"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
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
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_a_parent_places_the_cells_given_byte_for_byte(self) -> None:
        """The chain's cells, its stages' given as data, by their module
        alone, as its build gives its draw step the cells that their layout
        actions wrote, are what it drew with them drawn in its process,
        and what its build drew."""
        p = testing.parameters(self.pdk.name)
        given = ChildCells(
            ChildCell.of_library(
                stage_layout(getattr(p, field_name), self.pdk).library(self.pdk.name),
                f"the stage's, {field_name}",
                field=field_name,
            )
            for field_name in ("first", "second")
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
        sky130 = pdk_testing.load("sky130A")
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

    def test_cells_given_by_their_module_alone_are_kept_without_a_key(self) -> None:
        """Cells given by their module alone, as a diagram parent's are, have
        no key of what drew them, and are kept once. Finding them by their
        module's name, their Library's top, is the crate `child_cells`'
        (`a_child_given_twice_is_kept_once_and_found_by_its_module` and
        `the_child_found_by_its_module_holds_the_library_given`)."""
        block = chain(_chain(1, 2, self.pdk), self.pdk)
        given = _given(2, self.pdk)
        alone = ChildCell.of_library(given.library, "//test:stage's cells")
        self.assertIsNone(alone.key)
        # Given by their module alone, `cell`, by which a layout drawn on
        # `Layout` places a child, doesn't find them: it finds a block's
        # cells by what made it.
        with self.assertRaisesRegex(LayoutError, "no cells of it are given"):
            ChildCells([alone]).cell("X2", block.instance("X2"), self.pdk)
        self.assertEqual(len(ChildCells([alone, alone])), 1)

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
        child's target has (commit 887171fec found a sweep refusing it)."""
        declared = (
            ChildLayout("first", low_offset_layout),
            ChildLayout("second", low_offset_layout),
        )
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
            (ChildLayout("chain", chain_layout, declared),),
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
        # With Block.child_fields populated, equal parameters across `first` and
        # `second` resolve unambiguously to their respective declared layouts.
        equal_cells = child_cells.drawn(
            chain(_chain(2, 2, self.pdk), self.pdk), self.pdk, declared
        )
        self.assertEqual(
            equal_cells.binding_for_field("first").source,
            f"{stage_layout.name}, drawn in this process",
        )
        self.assertEqual(
            equal_cells.binding_for_field("second").source,
            f"{low_offset_layout.name}, drawn in this process",
        )
        # Fallback for hand-crafted Blocks without child_fields still refuses
        # ambiguous parameter-equality matches.
        bare_equal = dataclasses.replace(
            chain(_chain(2, 2, self.pdk), self.pdk), _child_fields={}
        )
        with self.assertRaisesRegex(
            ValueError, "more than one of those fields holds the parameters"
        ):
            child_cells.drawn(bare_equal, self.pdk, declared)
        # The parameters of a stage placed alone have no such fields (when
        # Block.child_fields is absent on a hand-crafted block).
        bare_alone = dataclasses.replace(
            alone(_w(2, self.pdk), self.pdk), _child_fields={}
        )
        with self.assertRaisesRegex(
            ValueError,
            r"stage\S*, a block of stage's that alone\S* places, is laid out "
            r"by the targets of first \(\S+:stage's stage\.stk\), second "
            r"\(//test:low_offset's stage\.stk\), and none of those fields holds",
        ):
            child_cells.drawn(bare_alone, self.pdk, declared)

    def test_a_declared_child_that_draws_a_placed_module_again(self) -> None:
        """A declared child that no instance is drawn from, but whose
        generator made a placed block, is drawn at its field's parameters
        and given by its module, as the build gives a parent every declared
        child's cells: where it draws a placed module's other cells, both
        are given, which a row of cells refuses, as the build's does (the
        Commit 28684ea7c; the crate `child_cells`'
        `a_module_of_no_cells_two_different_or_of_another_pdk_is_refused_in_the_pythons_words`);
        where it draws another module, it isn't given."""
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
        # Both of X1's module, and different, as protobuf compares them: the
        # cells that a row of cells refuses to find by the module, which the
        # crate's test refuses in the Python's words (F-2a's review).
        libraries = [c.library for c in cells]
        self.assertEqual(
            [library.top for library in libraries], [block.instance("X1").name] * 2
        )
        self.assertNotEqual(libraries[0], libraries[1])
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
                        field="second",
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

    def _checked_interface(
        self,
        library: cell_pb2.Library,
        target_label: str,
        form: physical_interface_pb2.ConnectForm,
        *,
        split_region: bool = False,
        pdk_rules_digest: str | None = None,
    ) -> tuple[
        physical_interface_pb2.PhysicalInterface,
        physical_interface_pb2.ExpectedInterfaceIdentity,
    ]:
        cell = from_library(library)
        fp = cell.fingerprint()
        bbox = cell.bbox
        rules_digest = (
            pdk_rules_digest
            if pdk_rules_digest is not None
            else hashlib.sha256(
                self.pdk.descriptor.SerializeToString(deterministic=True)
            ).hexdigest()
        )

        def _rect_region(
            x0: int, y0: int, x1: int, y1: int, *, split: bool
        ) -> physical_interface_pb2.CanonicalRegion:
            if split and x1 - x0 >= 2:
                mid = (x0 + x1) // 2
                return physical_interface_pb2.CanonicalRegion(
                    slabs=[
                        physical_interface_pb2.RegionSlab(
                            x0=x0,
                            x1=mid,
                            y_intervals=[
                                physical_interface_pb2.YInterval(y0=y0, y1=y1)
                            ],
                        ),
                        physical_interface_pb2.RegionSlab(
                            x0=mid,
                            x1=x1,
                            y_intervals=[
                                physical_interface_pb2.YInterval(y0=y0, y1=y1)
                            ],
                        ),
                    ]
                )
            return physical_interface_pb2.CanonicalRegion(
                slabs=[
                    physical_interface_pb2.RegionSlab(
                        x0=x0,
                        x1=x1,
                        y_intervals=[physical_interface_pb2.YInterval(y0=y0, y1=y1)],
                    )
                ]
            )

        top_cell = next(
            (c for c in library.cells if c.name == library.top),
            None,
        )
        pins_by_net: dict[str, list[cell_pb2.Pin]] = {}
        if top_cell is not None:
            for pin in top_cell.geometry.pins:
                pins_by_net.setdefault(pin.net, []).append(pin)

        ports: list[physical_interface_pb2.InterfacePort] = []
        guarantees: list[physical_interface_pb2.Guarantee] = []
        requirements: list[physical_interface_pb2.Requirement] = []
        if pins_by_net:
            for port_idx, port_name in enumerate(sorted(pins_by_net)):
                pins = pins_by_net[port_name]
                interface_pins: list[physical_interface_pb2.InterfacePin] = []
                for pin_idx, pin in enumerate(pins):
                    r = pin.rect
                    key = "main" if len(pins) == 1 else f"pin_{pin_idx}"
                    designated = None
                    if pin.layer == "m1" and r.x0 == bbox.x0 and r.x1 == bbox.x1:
                        designated = physical_interface_pb2.DesignatedConductor(
                            orientation=physical_interface_pb2.AXIS_HORIZONTAL,
                            x0=r.x0,
                            y0=r.y0,
                            x1=r.x1,
                            y1=r.y1,
                            mating_ends=[
                                physical_interface_pb2.MatingEnd(
                                    side=circuit_pb2.Port.LEFT,
                                    continuable=True,
                                ),
                                physical_interface_pb2.MatingEnd(
                                    side=circuit_pb2.Port.RIGHT,
                                    continuable=True,
                                ),
                            ],
                        )
                        guarantees.extend(
                            [
                                physical_interface_pb2.Guarantee(
                                    mating_offer=physical_interface_pb2.MatingOfferGuarantee(
                                        port=port_name,
                                        pin_key=key,
                                        side=circuit_pb2.Port.LEFT,
                                        continuable=True,
                                    )
                                ),
                                physical_interface_pb2.Guarantee(
                                    mating_offer=physical_interface_pb2.MatingOfferGuarantee(
                                        port=port_name,
                                        pin_key=key,
                                        side=circuit_pb2.Port.RIGHT,
                                        continuable=True,
                                    )
                                ),
                            ]
                        )
                    interface_pins.append(
                        physical_interface_pb2.InterfacePin(
                            key=key,
                            layer=pin.layer,
                            region=_rect_region(
                                r.x0,
                                r.y0,
                                r.x1,
                                r.y1,
                                split=split_region and port_idx == 0 and pin_idx == 0,
                            ),
                            designated=designated,
                        )
                    )
                ports.append(
                    physical_interface_pb2.InterfacePort(
                        name=port_name,
                        single_unnamed_pin=False,
                        pins=interface_pins,
                    )
                )
                requirements.append(
                    physical_interface_pb2.Requirement(
                        port=port_name,
                        origin=physical_interface_pb2.RequirementOrigin(
                            own=physical_interface_pb2.OwnRequirementOrigin()
                        ),
                        connect=physical_interface_pb2.ConnectRequirement(
                            form=form,
                            pin_keys=[p.key for p in interface_pins],
                        ),
                    )
                )
        else:
            ports.append(
                physical_interface_pb2.InterfacePort(
                    name="y",
                    single_unnamed_pin=False,
                    pins=[
                        physical_interface_pb2.InterfacePin(
                            key="main",
                            layer="m1",
                            region=_rect_region(
                                bbox.x0, bbox.y0, bbox.x1, bbox.y1, split=split_region
                            ),
                        )
                    ],
                )
            )
            requirements.append(
                physical_interface_pb2.Requirement(
                    port="y",
                    origin=physical_interface_pb2.RequirementOrigin(
                        own=physical_interface_pb2.OwnRequirementOrigin()
                    ),
                    connect=physical_interface_pb2.ConnectRequirement(
                        form=form,
                        pin_keys=["main"],
                    ),
                )
            )
        iface = physical_interface_pb2.PhysicalInterface(
            format_version=1,
            semantics_version=1,
            identity=physical_interface_pb2.InterfaceIdentity(
                target_label=target_label,
                pdk=library.pdk,
                pdk_rules_digest=rules_digest,
                circuit_digest="ckt_digest_v1",
                top_cell=library.top,
                cell_fingerprint=fp,
                declarations_digest=f"decls_{form}",
                unchecked=False,
            ),
            outline=cell_pb2.Rect(x0=bbox.x0, y0=bbox.y0, x1=bbox.x1, y1=bbox.y1),
            ports=ports,
            guarantees=guarantees,
            requirements=requirements,
        )
        digest = _physical_interface.interface_digest(
            iface.SerializeToString(deterministic=True)
        )
        expected = physical_interface_pb2.ExpectedInterfaceIdentity(
            target_label=target_label,
            pdk=library.pdk,
            interface_digest=digest,
            top_cell=library.top,
            cell_fingerprint=fp,
        )
        return iface, expected

    def test_distinct_policies_on_identical_geometry_require_field_binding(
        self,
    ) -> None:
        """Two candidates with identical cells and different resolved public
        interfaces are detected via Rust canonical public comparison before
        deduplicating: unqualified lookup fails naming competing target labels,
        while explicit field bindings succeed and share one parsed Cell."""
        lib = _library(1, self.pdk)
        params = _w(1, self.pdk)
        block = chain(_chain(1, 1, self.pdk), self.pdk)
        iface_all, exp_all = self._checked_interface(
            lib,
            "@@//pkg:stage_strict",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        iface_one, exp_one = self._checked_interface(
            lib,
            "@@//pkg:stage_relaxed",
            physical_interface_pb2.CONNECT_FORM_ANY_OF,
        )

        # Without distinct fields, constructing ChildCells rejects immediately
        # naming both competing target labels.
        with self.assertRaisesRegex(
            LayoutError, r"@@//pkg:stage_strict.*@@//pkg:stage_relaxed"
        ):
            ChildCells(
                [
                    ChildCell(
                        stage,
                        params,
                        lib,
                        "@@//pkg:stage_strict's layout",
                        target_label="@@//pkg:stage_strict",
                        physical_interface=iface_all,
                        expected_identity=exp_all,
                    ),
                    ChildCell(
                        stage,
                        params,
                        lib,
                        "@@//pkg:stage_relaxed's layout",
                        target_label="@@//pkg:stage_relaxed",
                        physical_interface=iface_one,
                        expected_identity=exp_one,
                    ),
                ]
            )

        # With distinct fields, both bindings are retained and share parsed Cell.
        bound = ChildCells(
            [
                ChildCell(
                    stage,
                    params,
                    lib,
                    "@@//pkg:stage_strict's layout",
                    field="first",
                    target_label="@@//pkg:stage_strict",
                    physical_interface=iface_all,
                    expected_identity=exp_all,
                ),
                ChildCell(
                    stage,
                    params,
                    lib,
                    "@@//pkg:stage_relaxed's layout",
                    field="second",
                    target_label="@@//pkg:stage_relaxed",
                    physical_interface=iface_one,
                    expected_identity=exp_one,
                ),
            ]
        )
        self.assertEqual(len(bound), 2)
        c1 = bound.cell("X1", block.instance("X1"), self.pdk, field="first")
        c2 = bound.cell("X2", block.instance("X2"), self.pdk, field="second")
        self.assertIs(c1, c2)
        self.assertEqual(
            bound.binding_for_field("first").target_label, "@@//pkg:stage_strict"
        )
        self.assertEqual(
            bound.binding_for_field("second").target_label, "@@//pkg:stage_relaxed"
        )

        # Unqualified cell() and of_module() refuse ambiguity naming both targets.
        with self.assertRaisesRegex(
            LayoutError, r"@@//pkg:stage_strict.*@@//pkg:stage_relaxed"
        ):
            bound.cell("X1", block.instance("X1"), self.pdk)
        with self.assertRaisesRegex(
            LayoutError, r"@@//pkg:stage_strict.*@@//pkg:stage_relaxed"
        ):
            bound.of_module("X1", lib.top, self.pdk.name)

        # Explicit field-scoped of_module succeeds.
        self.assertEqual(
            bound.of_module("X2", lib.top, self.pdk.name, field="second").target_label,
            "@@//pkg:stage_relaxed",
        )

    def test_equivalent_subdivided_regions_across_target_aliases_match(self) -> None:
        """Two targets with identical geometry and equivalent region
        subdivisions (differing only in target_label) match under canonical
        public comparison so unqualified lookup succeeds."""
        lib = _library(1, self.pdk)
        iface_a, exp_a = self._checked_interface(
            lib,
            "@@//repo_a:stage",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
            split_region=False,
        )
        iface_b, exp_b = self._checked_interface(
            lib,
            "@@repo_b//pkg:stage_alias",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
            split_region=True,
        )
        given = ChildCells(
            [
                ChildCell.of_library(
                    lib,
                    "@@//repo_a:stage's layout",
                    field="a",
                    target_label="@@//repo_a:stage",
                    physical_interface=iface_a,
                    expected_identity=exp_a,
                ),
                ChildCell.of_library(
                    lib,
                    "@@repo_b//pkg:stage_alias's layout",
                    field="b",
                    target_label="@@repo_b//pkg:stage_alias",
                    physical_interface=iface_b,
                    expected_identity=exp_b,
                ),
            ]
        )
        found = given.of_module("X1", lib.top, self.pdk.name)
        self.assertEqual(found.target_label, "@@//repo_a:stage")

    def test_swapped_policy_and_unchecked_external_gds_are_rejected(self) -> None:
        """Swapped policy on identical geometry and unchecked ExternalGds
        projections are rejected via Rust validation."""
        lib = _library(1, self.pdk)
        params = _w(1, self.pdk)
        _, exp_all = self._checked_interface(
            lib,
            "@@//pkg:stage",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        iface_one, _ = self._checked_interface(
            lib,
            "@@//pkg:stage",
            physical_interface_pb2.CONNECT_FORM_ANY_OF,
        )
        with self.assertRaisesRegex(LayoutError, "interface_digest"):
            ChildCells(
                [
                    ChildCell(
                        stage,
                        params,
                        lib,
                        "@@//pkg:stage's layout",
                        field="first",
                        target_label="@@//pkg:stage",
                        physical_interface=iface_one,
                        expected_identity=exp_all,
                    )
                ]
            )

        # Unchecked ExternalGds projection is rejected.
        ext_lib = cell_pb2.Library(
            top="ext_macro",
            pdk=self.pdk.name,
            cells=[
                cell_pb2.Cell(
                    name="ext_macro",
                    external_gds=cell_pb2.ExternalGds(
                        gds=b"FAKE_GDS",
                        cell="ext_macro",
                        pins=[
                            cell_pb2.Pin(
                                net="y",
                                layer="m2",
                                rect=cell_pb2.Rect(x0=0, y0=0, x1=100, y1=100),
                            )
                        ],
                    ),
                )
            ],
        )
        ext_iface_bytes, _ = _physical_interface.project_external_gds(
            ext_lib.SerializeToString(deterministic=True),
            "@@//ext:macro",
            self.pdk.name,
        )
        with self.assertRaisesRegex(ValueError, "sky130A"):
            _physical_interface.project_external_gds(
                ext_lib.SerializeToString(deterministic=True),
                "@@//ext:macro",
                "sky130A",
            )
        ext_iface = physical_interface_pb2.PhysicalInterface.FromString(ext_iface_bytes)
        ext_expected = physical_interface_pb2.ExpectedInterfaceIdentity(
            target_label="@@//ext:macro",
            pdk=self.pdk.name,
            interface_digest=_physical_interface.interface_digest(ext_iface_bytes),
            top_cell="ext_macro",
            cell_fingerprint=ext_iface.identity.cell_fingerprint,
        )
        with self.assertRaisesRegex(LayoutError, "unchecked"):
            ChildCells(
                [
                    ChildCell.of_library(
                        ext_lib,
                        "@@//ext:macro's layout",
                        field="ext",
                        target_label="@@//ext:macro",
                        physical_interface=ext_iface,
                        expected_identity=ext_expected,
                    )
                ]
            )

        # Tampering `unchecked = False` on an ExternalGds projection (with a
        # matching recomputed expectation) MUST STILL be rejected by both the
        # PyO3 binding and ChildCells.
        tampered_ext = physical_interface_pb2.PhysicalInterface()
        tampered_ext.CopyFrom(ext_iface)
        tampered_ext.identity.unchecked = False
        tampered_ext_bytes = tampered_ext.SerializeToString(deterministic=True)
        tampered_ext_expected = physical_interface_pb2.ExpectedInterfaceIdentity(
            target_label="@@//ext:macro",
            pdk=self.pdk.name,
            interface_digest=_physical_interface.interface_digest(tampered_ext_bytes),
            top_cell="ext_macro",
            cell_fingerprint=tampered_ext.identity.cell_fingerprint,
        )
        with self.assertRaisesRegex(ValueError, "external GDS"):
            _physical_interface.validate_child_interface(
                tampered_ext_bytes,
                ext_lib.SerializeToString(deterministic=True),
                tampered_ext_expected.SerializeToString(deterministic=True),
            )
        with self.assertRaisesRegex(LayoutError, "external GDS"):
            ChildCells(
                [
                    ChildCell.of_library(
                        ext_lib,
                        "@@//ext:macro's layout",
                        field="ext",
                        target_label="@@//ext:macro",
                        physical_interface=tampered_ext,
                        expected_identity=tampered_ext_expected,
                    )
                ]
            )

        # Swapping an entire self-consistent (interface, expected_identity) pair
        # belonging to another target onto a binding with a different selected
        # target_label is rejected.
        iface_b, expected_b = self._checked_interface(
            lib,
            "@@//pkg:stage_other",
            physical_interface_pb2.CONNECT_FORM_ANY_OF,
        )
        with self.assertRaisesRegex(LayoutError, "target_label"):
            ChildCells(
                [
                    ChildCell.of_library(
                        lib,
                        "@@//pkg:stage_selected's layout",
                        field="first",
                        target_label="@@//pkg:stage_selected",
                        physical_interface=iface_b,
                        expected_identity=expected_b,
                    )
                ]
            )

    def test_drawn_rejects_competing_policies_on_identical_layout_and_params(
        self,
    ) -> None:
        """Two ChildLayouts with the same Drawer and parameters but different
        policies fail naming competing target labels when Block.child_fields is
        absent (legacy hand-crafted Block fallback)."""
        lib = _library(2, self.pdk)
        iface_all, exp_all = self._checked_interface(
            lib,
            "@@//pkg:stage_strict",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        iface_one, exp_one = self._checked_interface(
            lib,
            "@@//pkg:stage_relaxed",
            physical_interface_pb2.CONNECT_FORM_ANY_OF,
        )
        declared = (
            ChildLayout(
                "first",
                stage_layout,
                target_label="@@//pkg:stage_strict",
                physical_interface=iface_all,
                expected_identity=exp_all,
            ),
            ChildLayout(
                "second",
                stage_layout,
                target_label="@@//pkg:stage_relaxed",
                physical_interface=iface_one,
                expected_identity=exp_one,
            ),
        )
        # Hand-crafted Block without child_fields falls back to parameter
        # matching and refuses ambiguity.
        bare_block = dataclasses.replace(
            chain(_chain(2, 2, self.pdk), self.pdk), _child_fields={}
        )
        with self.assertRaisesRegex(
            ValueError, r"@@//pkg:stage_strict.*@@//pkg:stage_relaxed"
        ):
            child_cells.drawn(bare_block, self.pdk, declared)

    def test_drawn_uses_block_child_fields_before_deduplication(self) -> None:
        """When Block.child_fields is populated, two child fields sharing
        identical parameter values with distinct ChildLayouts resolve
        unambiguously to their exact declared fields without colliding."""
        lib = _library(2, self.pdk)
        iface_strict, expected_strict = self._checked_interface(
            lib,
            "@@//pkg:stage_strict",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        iface_relaxed, expected_relaxed = self._checked_interface(
            lib,
            "@@//pkg:stage_relaxed",
            physical_interface_pb2.CONNECT_FORM_ANY_OF,
        )
        declared = (
            ChildLayout(
                "first",
                stage_layout,
                target_label="@@//pkg:stage_strict",
                physical_interface=iface_strict,
                expected_identity=expected_strict,
            ),
            ChildLayout(
                "second",
                stage_layout,
                target_label="@@//pkg:stage_relaxed",
                physical_interface=iface_relaxed,
                expected_identity=expected_relaxed,
            ),
        )
        # `chain` is built with schematic_script and binds X1 -> "first",
        # X2 -> "second", even when both fields carry identical parameters (2, 2).
        block = chain(_chain(2, 2, self.pdk), self.pdk)
        self.assertEqual(dict(block.child_fields), {"X1": "first", "X2": "second"})
        drawn_cells = child_cells.drawn(block, self.pdk, declared)
        self.assertEqual(
            drawn_cells.binding_for_field("first").target_label,
            "@@//pkg:stage_strict",
        )
        self.assertEqual(
            drawn_cells.binding_for_field("second").target_label,
            "@@//pkg:stage_relaxed",
        )
        self.assertEqual(
            drawn_cells.binding_for_field("first").expected_identity,
            expected_strict,
        )
        self.assertEqual(
            drawn_cells.binding_for_field("second").expected_identity,
            expected_relaxed,
        )

    def test_diagram_variant_files_populates_complete_schematic_bindings(self) -> None:
        """diagram.variant_files writes SchematicBindings with instances,
        child_fields, open_ports, no_connect ports, and port_group_order."""
        import tempfile
        from pathlib import Path

        from ledare.layout.stick import diagram
        from ledare.schematic.procedural import declarations_pb2
        from ledare.schematic.procedural.testing import build_script

        leaf = build_script(
            "leaf",
            """
            ports([inp("a"), out("y"), out("aux"), ground("vss")])
            nmos("M1", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 280)
            nmos("M2", "core", d = net("aux"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 280)
            """,
            self.pdk,
        )
        parent = build_script(
            "parent",
            """
            ports([
                port_group("sig", [inp("a"), out("y")]),
                out("unused_port", no_connect = True),
                port_group("pwr", [ground("vss")]),
            ])
            instance("U1", child("primary"), a = net("a"), y = net("y"), aux = no_connect(), vss = net("vss"))
            """,
            self.pdk,
            children={"primary": leaf},
        )
        with tempfile.TemporaryDirectory() as tmp:
            variant = diagram.variant_files(
                parent, self.pdk, _chain(1, 2, self.pdk), Path(tmp), "parent"
            )
            assert variant.bindings is not None
            bindings = declarations_pb2.SchematicBindings.FromString(
                variant.bindings.read_bytes()
            )
        self.assertEqual(bindings.module, parent.module.name)
        self.assertEqual(list(bindings.port_group_order), ["sig", "pwr"])
        ports_by_name = {pb.name: pb for pb in bindings.ports}
        self.assertFalse(ports_by_name["a"].no_connect)
        self.assertEqual(ports_by_name["a"].group, "sig")
        self.assertTrue(ports_by_name["unused_port"].no_connect)
        self.assertEqual(ports_by_name["vss"].group, "pwr")
        self.assertEqual(len(bindings.instances), 1)
        inst = bindings.instances[0]
        self.assertEqual(inst.name, "U1")
        self.assertEqual(inst.child_field, "primary")
        self.assertEqual(len(inst.open_ports), 1)
        self.assertEqual(inst.open_ports[0].port, "aux")
        self.assertEqual(inst.open_ports[0].net, "U1.aux")

    def test_interface_without_expected_identity_is_rejected_on_all_lookups(
        self,
    ) -> None:
        """Supplying a PhysicalInterface without a producer-supplied
        ExpectedInterfaceIdentity is rejected across of_field, unqualified
        cell(), qualified of_module(..., field=...), and unqualified
        of_module() — never silently self-deriving expectations."""
        lib = _library(1, self.pdk)
        params = _w(1, self.pdk)
        block = chain(_chain(1, 1, self.pdk), self.pdk)
        mutated_iface, expected = self._checked_interface(
            lib,
            "@@//pkg:stage_checked",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        # Mutate `can_leave_open` on the checked leaf so any self-deriving
        # fallback would have silently accepted the tampered policy.
        mutated_iface.ports[0].can_leave_open = True

        without_expected = ChildCells(
            [
                ChildCell(
                    stage,
                    params,
                    lib,
                    "@@//pkg:stage_checked's layout",
                    field="first",
                    target_label="@@//pkg:stage_checked",
                    physical_interface=mutated_iface,
                    expected_identity=None,
                )
            ]
        )
        with self.assertRaisesRegex(LayoutError, "expected_identity"):
            without_expected.of_field("X1", "first", block.instance("X1"), self.pdk)
        with self.assertRaisesRegex(LayoutError, "expected_identity"):
            without_expected.cell("X1", block.instance("X1"), self.pdk)
        with self.assertRaisesRegex(LayoutError, "expected_identity"):
            without_expected.of_module("X1", lib.top, self.pdk.name, field="first")
        with self.assertRaisesRegex(LayoutError, "expected_identity"):
            without_expected.of_module("X1", lib.top, self.pdk.name)

        # Also verify the symmetric case: expected_identity without
        # physical_interface is rejected.
        with self.assertRaisesRegex(LayoutError, "PhysicalInterface"):
            ChildCells(
                [
                    ChildCell.of_library(
                        lib,
                        "@@//pkg:stage_checked's layout",
                        field="first",
                        target_label="@@//pkg:stage_checked",
                        physical_interface=None,
                        expected_identity=expected,
                    )
                ]
            )

    def test_drawn_never_substitutes_missing_declared_field(self) -> None:
        """When Block.child_fields binds X2 -> `second` and only `first` is
        supplied to drawn(), drawn() must NOT substitute `first` under field
        `second`, and of_field('X2', 'second', ...) must raise LayoutError."""
        for second_um in (1, 2):
            with self.subTest(second_um=second_um):
                block = chain(_chain(1, second_um, self.pdk), self.pdk)
                self.assertEqual(
                    dict(block.child_fields), {"X1": "first", "X2": "second"}
                )
                only_first = (
                    ChildLayout(
                        "first",
                        stage_layout,
                        target_label="@@//pkg:stage_first",
                    ),
                )
                drawn_cells = child_cells.drawn(block, self.pdk, only_first)
                self.assertEqual(
                    drawn_cells.binding_for_field("first").target_label,
                    "@@//pkg:stage_first",
                )
                with self.assertRaisesRegex(LayoutError, "no child binding.*second"):
                    drawn_cells.binding_for_field("second")
                with self.assertRaisesRegex(LayoutError, "no child binding.*second"):
                    drawn_cells.of_field("X2", "second", block.instance("X2"), self.pdk)

    def test_stale_pdk_rules_digest_is_rejected_on_all_lookups(self) -> None:
        """A checked child interface published under a modified PDK descriptor
        is rejected under the original PDK across of_field, cell, qualified
        of_module, and unqualified of_module."""
        lib = _library(1, self.pdk)
        params = _w(1, self.pdk)
        block = chain(_chain(1, 1, self.pdk), self.pdk)

        modified_desc = copy.deepcopy(self.pdk.descriptor)
        modified_desc.grid_nm += 5
        stale_digest = hashlib.sha256(
            modified_desc.SerializeToString(deterministic=True)
        ).hexdigest()
        current_digest = hashlib.sha256(
            self.pdk.descriptor.SerializeToString(deterministic=True)
        ).hexdigest()
        self.assertNotEqual(stale_digest, current_digest)

        stale_iface, stale_expected = self._checked_interface(
            lib,
            "@@//pkg:stage_stale",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
            pdk_rules_digest=stale_digest,
        )
        stale_children = ChildCells(
            [
                ChildCell(
                    stage,
                    params,
                    lib,
                    "@@//pkg:stage_stale's layout",
                    field="first",
                    target_label="@@//pkg:stage_stale",
                    physical_interface=stale_iface,
                    expected_identity=stale_expected,
                )
            ]
        )
        with self.assertRaisesRegex(LayoutError, "pdk_rules_digest"):
            stale_children.of_field("X1", "first", block.instance("X1"), self.pdk)
        with self.assertRaisesRegex(LayoutError, "pdk_rules_digest"):
            stale_children.cell("X1", block.instance("X1"), self.pdk)
        with self.assertRaisesRegex(LayoutError, "pdk_rules_digest"):
            stale_children.of_module(
                "X1",
                lib.top,
                self.pdk.name,
                field="first",
                pdk_rules_digest=current_digest,
            )
        with self.assertRaisesRegex(LayoutError, "pdk_rules_digest"):
            stale_children.of_module(
                "X1",
                lib.top,
                self.pdk.name,
                pdk_rules_digest=current_digest,
            )

    def test_warm_diagram_drawer_cache_rejects_binding_and_contract_mutations(
        self,
    ) -> None:
        """Warming DiagramLayout's cache on valid bound children must not
        mask subsequent field renames, missing expected_identity, or stale
        pdk_rules_digest on cached calls."""
        parent = DiagramLayout(
            chain_layout.schematic,
            chain_layout.diagram,
            chain_layout.programs,
            chain_layout.subcell_depth,
        )
        parent_params = _chain(1, 1, self.pdk)
        stage_params = _w(1, self.pdk)
        lib = _library(1, self.pdk)

        iface_a, exp_a = self._checked_interface(
            lib,
            "@@//pkg:stage_first",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        iface_b, exp_b = self._checked_interface(
            lib,
            "@@//pkg:stage_second",
            physical_interface_pb2.CONNECT_FORM_ANY_OF,
        )
        first_valid = ChildCell(
            stage,
            stage_params,
            lib,
            "@@//pkg:stage_first's layout",
            field="first",
            target_label="@@//pkg:stage_first",
            physical_interface=iface_a,
            expected_identity=exp_a,
        )
        second_valid = ChildCell(
            stage,
            stage_params,
            lib,
            "@@//pkg:stage_second's layout",
            field="second",
            target_label="@@//pkg:stage_second",
            physical_interface=iface_b,
            expected_identity=exp_b,
        )
        valid_children = ChildCells([first_valid, second_valid])

        # Warm the cache and verify repeated valid call hits it.
        cached_cell = parent(parent_params, self.pdk, valid_children)
        self.assertIs(parent(parent_params, self.pdk, valid_children), cached_cell)

        # 1. Renaming a bound child field (`second` -> `typo`) must raise LayoutError.
        renamed_children = ChildCells(
            [first_valid, dataclasses.replace(second_valid, field="typo")]
        )
        with self.assertRaisesRegex(LayoutError, "second"):
            parent(parent_params, self.pdk, renamed_children)

        # 2. Attaching a PhysicalInterface without expected_identity must raise LayoutError.
        missing_expected_children = ChildCells(
            [first_valid, dataclasses.replace(second_valid, expected_identity=None)]
        )
        with self.assertRaisesRegex(LayoutError, "expected_identity"):
            parent(parent_params, self.pdk, missing_expected_children)

        # 3. Attaching a PhysicalInterface with mismatched pdk_rules_digest must raise LayoutError.
        modified_desc = copy.deepcopy(self.pdk.descriptor)
        modified_desc.grid_nm += 5
        stale_digest = hashlib.sha256(
            modified_desc.SerializeToString(deterministic=True)
        ).hexdigest()
        stale_iface, stale_exp = self._checked_interface(
            lib,
            "@@//pkg:stage_second",
            physical_interface_pb2.CONNECT_FORM_ANY_OF,
            pdk_rules_digest=stale_digest,
        )
        stale_pdk_children = ChildCells(
            [
                first_valid,
                dataclasses.replace(
                    second_valid,
                    physical_interface=stale_iface,
                    expected_identity=stale_exp,
                ),
            ]
        )
        with self.assertRaisesRegex(LayoutError, "pdk_rules_digest"):
            parent(parent_params, self.pdk, stale_pdk_children)

    def test_duplicate_keyed_child_missing_expected_identity_fails_regardless_of_order(
        self,
    ) -> None:
        """Supplying a duplicate keyed ChildCell missing expected_identity
        alongside a valid one MUST fail both cell() and of_module() regardless
        of whether the invalid duplicate is supplied first or second; and
        competing same-field bindings differing in expected_identity fail at
        construction in both orders."""
        lib = _library(1, self.pdk)
        params = _w(1, self.pdk)
        block = chain(_chain(1, 1, self.pdk), self.pdk)
        iface, expected = self._checked_interface(
            lib,
            "@@//pkg:stage_checked",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        valid_unqual = ChildCell(
            stage,
            params,
            lib,
            "@@//pkg:stage_checked's layout",
            target_label="@@//pkg:stage_checked",
            physical_interface=iface,
            expected_identity=expected,
        )
        missing_unqual = dataclasses.replace(valid_unqual, expected_identity=None)

        for missing_first in (True, False):
            with self.subTest(missing_first=missing_first):
                pair = (
                    [missing_unqual, valid_unqual]
                    if missing_first
                    else [valid_unqual, missing_unqual]
                )
                given = ChildCells(pair)
                with self.assertRaisesRegex(LayoutError, "expected_identity"):
                    given.cell("X1", block.instance("X1"), self.pdk)
                with self.assertRaisesRegex(LayoutError, "expected_identity"):
                    given.of_module("X1", lib.top, self.pdk.name)

                # Same-field duplicates differing in expected_identity fail immediately.
                valid_bound = dataclasses.replace(valid_unqual, field="first")
                missing_bound = dataclasses.replace(missing_unqual, field="first")
                field_pair = (
                    [missing_bound, valid_bound]
                    if missing_first
                    else [valid_bound, missing_bound]
                )
                with self.assertRaisesRegex(LayoutError, "competing bindings"):
                    ChildCells(field_pair)

    def test_empty_target_label_uses_source_consistently_across_validation_and_cache(
        self,
    ) -> None:
        """When target_label is empty on a checked child, effective_target_label
        falls back to source (stripping `'s layout`) consistently across
        validation, cache hashing (`children_digest`), and drawing: changing
        ONLY `source` produces a different digest and rejects the mismatch on
        both cached and fresh draws, while pure legacy children still share a
        digest across diagnostic source names."""
        parent = DiagramLayout(
            chain_layout.schematic,
            chain_layout.diagram,
            chain_layout.programs,
            chain_layout.subcell_depth,
        )
        parent_params = _chain(1, 1, self.pdk)
        stage_params = _w(1, self.pdk)
        lib = _library(1, self.pdk)

        iface_a, exp_a = self._checked_interface(
            lib,
            "@@//pkg:stage_first",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        iface_b, exp_b = self._checked_interface(
            lib,
            "@@//pkg:stage_second",
            physical_interface_pb2.CONNECT_FORM_ANY_OF,
        )
        first_valid = ChildCell(
            stage,
            stage_params,
            lib,
            "@@//pkg:stage_first's layout",
            field="first",
            target_label="@@//pkg:stage_first",
            physical_interface=iface_a,
            expected_identity=exp_a,
        )
        second_matching = ChildCell(
            stage,
            stage_params,
            lib,
            "@@//pkg:stage_second's layout",
            field="second",
            target_label="",
            physical_interface=iface_b,
            expected_identity=exp_b,
        )
        valid_children = ChildCells([first_valid, second_matching])
        cached_cell = parent(parent_params, self.pdk, valid_children)
        self.assertIs(parent(parent_params, self.pdk, valid_children), cached_cell)

        # Changing ONLY `source` so it disagrees with iface_b.identity.target_label
        # produces a different children_digest and fails both cached and fresh draws.
        second_mismatched = dataclasses.replace(
            second_matching, source="@@//pkg:wrong_target's layout"
        )
        self.assertNotEqual(
            children_digest([first_valid, second_matching]),
            children_digest([first_valid, second_mismatched]),
        )
        with self.assertRaisesRegex(LayoutError, "target_label"):
            parent(
                parent_params, self.pdk, ChildCells([first_valid, second_mismatched])
            )
        with self.assertRaisesRegex(LayoutError, "target_label"):
            parent.draw(
                parent_params, self.pdk, ChildCells([first_valid, second_mismatched])
            )

        # Pure legacy unbound children without target_label still share cache digest
        # across differing diagnostic source labels.
        legacy_a = ChildCell.of_library(lib, "source_a's layout", target_label="")
        legacy_b = ChildCell.of_library(lib, "source_b's layout", target_label="")
        self.assertEqual(children_digest([legacy_a]), children_digest([legacy_b]))

    def test_unqualified_distinct_modules_succeed_with_schematic_bindings(self) -> None:
        """Drawing the two-stage chain (whose variant writes SchematicBindings)
        with unqualified libraries of its two distinct modules and no field map
        succeeds cleanly through place_rows and draw."""
        p = testing.parameters(self.pdk.name)
        unqualified = ChildCells(
            ChildCell.of_library(
                stage_layout(getattr(p, field_name), self.pdk).library(self.pdk.name),
                f"unqualified stage {field_name}",
            )
            for field_name in ("first", "second")
        )
        placed = chain_layout.draw(p, self.pdk, unqualified).cell
        drawn = testing.draw(self.pdk)
        self.assertEqual(
            placed.library(self.pdk.name).SerializeToString(deterministic=True),
            drawn.cell.library(self.pdk.name).SerializeToString(deterministic=True),
        )

    def test_drawn_validates_all_equivalent_candidates_regardless_of_order(
        self,
    ) -> None:
        """`drawn()` with equal parameters, absent `child_fields`, and two
        equivalent `ChildLayout` candidates validates EVERY candidate regardless
        of order (rejecting missing expected_identity, stale top_cell, and
        mismatched target_label), and rejects duplicate declared field names."""
        parent_params = _chain(1, 1, self.pdk)
        parent_block = dataclasses.replace(
            chain(parent_params, self.pdk), _child_fields={}
        )
        lib = _library(1, self.pdk)
        iface, expected = self._checked_interface(
            lib,
            "@@//pkg:stage_a",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        valid = ChildLayout(
            "first",
            stage_layout,
            target_label="@@//pkg:stage_a",
            physical_interface=iface,
            expected_identity=expected,
        )

        # Duplicate declared fields raise ValueError immediately.
        with self.assertRaisesRegex(ValueError, "duplicate child field"):
            child_cells.drawn(
                parent_block,
                self.pdk,
                (valid, dataclasses.replace(valid, field="first")),
            )

        # 1. Missing expected_identity on the second candidate fails in BOTH orders.
        missing_exp = ChildLayout(
            "second",
            stage_layout,
            target_label="@@//pkg:stage_a",
            physical_interface=iface,
            expected_identity=None,
        )
        for valid_first in (True, False):
            with self.subTest(case="missing_expected", valid_first=valid_first):
                pair = (valid, missing_exp) if valid_first else (missing_exp, valid)
                cells = child_cells.drawn(parent_block, self.pdk, pair)
                with self.assertRaisesRegex(LayoutError, "expected_identity"):
                    cells.of_module("X1", lib.top, self.pdk.name)
                with self.assertRaisesRegex(LayoutError, "expected_identity"):
                    chain_layout(parent_params, self.pdk, cells)

        # 2. Stale expected.top_cell fails in BOTH orders.
        stale_top = copy.deepcopy(expected)
        stale_top.top_cell = "wrong_module"
        bad_top = ChildLayout(
            "second",
            stage_layout,
            target_label="@@//pkg:stage_a",
            physical_interface=iface,
            expected_identity=stale_top,
        )
        for valid_first in (True, False):
            with self.subTest(case="stale_top_cell", valid_first=valid_first):
                pair = (valid, bad_top) if valid_first else (bad_top, valid)
                with self.assertRaisesRegex(LayoutError, "top_cell|wrong_module"):
                    child_cells.drawn(parent_block, self.pdk, pair)

        # 3. Mismatched target_label fails in BOTH orders.
        bad_target = ChildLayout(
            "second",
            stage_layout,
            target_label="@@//pkg:wrong_label",
            physical_interface=iface,
            expected_identity=expected,
        )
        for valid_first in (True, False):
            with self.subTest(case="mismatched_target", valid_first=valid_first):
                pair = (valid, bad_target) if valid_first else (bad_target, valid)
                with self.assertRaisesRegex(LayoutError, "target_label"):
                    child_cells.drawn(parent_block, self.pdk, pair)

    def test_hand_built_parent_without_child_fields_succeeds_with_inferred_fields(
        self,
    ) -> None:
        """A hand-built parent block lacking `child_fields` whose two stages
        have distinct unambiguous modules succeeds when `drawn()` infers child
        fields via parameter matching while `SchematicBindings` retains empty
        `child_field` entries."""
        p = _chain(1, 2, self.pdk)
        bare_schematic = Generator(
            "bare_chain",
            chain.parameters_type,
            lambda params, pdk: dataclasses.replace(
                chain(params, pdk), _child_fields={}
            ),
        )
        bare_parent = DiagramLayout(
            bare_schematic,
            chain_layout.diagram,
            chain_layout.programs,
            chain_layout.subcell_depth,
        )
        block = bare_schematic(p, self.pdk)
        self.assertEqual(block.child_fields, {})
        children = child_cells.drawn(
            block,
            self.pdk,
            (
                ChildLayout("first", stage_layout),
                ChildLayout("second", low_offset_layout),
            ),
        )
        # Inferred fields are populated on the ChildCells entries.
        self.assertEqual(
            {c.field for c in children},
            {"first", "second"},
        )
        placed = bare_parent.draw(p, self.pdk, children).cell
        expected_cell = chain_layout.draw(p, self.pdk, children).cell
        self.assertEqual(
            placed.library(self.pdk.name).SerializeToString(deterministic=True),
            expected_cell.library(self.pdk.name).SerializeToString(deterministic=True),
        )

    def test_legacy_field_bound_source_with_pipe_matches_cached_and_fresh_draw(
        self,
    ) -> None:
        """A field-bound legacy child whose diagnostic `source` label contains
        `|` succeeds identically on both cached and fresh draws and keeps the
        same cache digest as another diagnostic source label."""
        parent = DiagramLayout(
            chain_layout.schematic,
            chain_layout.diagram,
            chain_layout.programs,
            chain_layout.subcell_depth,
        )
        p = _chain(1, 2, self.pdk)
        lib1 = _library(1, self.pdk)
        lib2 = _library(2, self.pdk)
        plain = ChildCells(
            [
                ChildCell(
                    stage,
                    _w(1, self.pdk),
                    lib1,
                    "//a:first's layout",
                    field="first",
                ),
                ChildCell(
                    stage,
                    _w(2, self.pdk),
                    lib2,
                    "//a:second's layout",
                    field="second",
                ),
            ]
        )
        piped = ChildCells(
            [
                ChildCell(
                    stage,
                    _w(1, self.pdk),
                    lib1,
                    "//a:b|c's layout",
                    field="first",
                ),
                ChildCell(
                    stage,
                    _w(2, self.pdk),
                    lib2,
                    "//a:d|e|f's layout",
                    field="second",
                ),
            ]
        )
        self.assertEqual(children_digest(plain), children_digest(piped))
        warmed = parent(p, self.pdk, plain)
        self.assertIs(parent(p, self.pdk, piped), warmed)
        fresh = parent.draw(p, self.pdk, piped).cell
        self.assertEqual(
            fresh.library(self.pdk.name).SerializeToString(deterministic=True),
            warmed.library(self.pdk.name).SerializeToString(deterministic=True),
        )

        # Even when keyed and module-only legacy entries for `first` coexist
        # with differing diagnostic `source` labels (including `|`), cached and
        # fresh draws agree without falsely flagging competing bindings.
        mixed_plain = ChildCells(
            [
                ChildCell(
                    stage,
                    _w(1, self.pdk),
                    lib1,
                    "//a:first's layout",
                    field="first",
                ),
                ChildCell.of_library(
                    lib1,
                    "//a:first_dup's layout",
                    field="first",
                ),
                ChildCell(
                    stage,
                    _w(2, self.pdk),
                    lib2,
                    "//a:second's layout",
                    field="second",
                ),
            ]
        )
        mixed_piped = ChildCells(
            [
                ChildCell(
                    stage,
                    _w(1, self.pdk),
                    lib1,
                    "//a:first's layout",
                    field="first",
                ),
                ChildCell.of_library(
                    lib1,
                    "//a:b|c's layout",
                    field="first",
                ),
                ChildCell(
                    stage,
                    _w(2, self.pdk),
                    lib2,
                    "//a:second's layout",
                    field="second",
                ),
            ]
        )
        self.assertEqual(children_digest(mixed_plain), children_digest(mixed_piped))
        warmed_mixed = parent(p, self.pdk, mixed_plain)
        self.assertIs(parent(p, self.pdk, mixed_piped), warmed_mixed)
        fresh_mixed = parent.draw(p, self.pdk, mixed_piped).cell
        self.assertEqual(
            fresh_mixed.library(self.pdk.name).SerializeToString(deterministic=True),
            warmed_mixed.library(self.pdk.name).SerializeToString(deterministic=True),
        )

    def test_drawn_validates_nested_grandchild_alternatives_regardless_of_order(
        self,
    ) -> None:
        """With two equivalent checked `chain_layout` candidates on a 2-level
        hierarchy where one candidate's nested grandchild is missing its
        `expected_identity`, `drawn()` fails consistently in BOTH candidate
        orders (never skipping nested bindings on alternatives)."""
        p = _chain(1, 1, self.pdk)
        outer_block = dataclasses.replace(chains(p, self.pdk), _child_fields={})
        stage_lib = _library(1, self.pdk)
        stage_iface, stage_exp = self._checked_interface(
            stage_lib,
            "@@//pkg:stage_nested",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        chain_cell = chain_layout(
            p,
            self.pdk,
            ChildCells(
                [
                    ChildCell(
                        stage,
                        _w(1, self.pdk),
                        stage_lib,
                        "@@//pkg:stage_nested's layout",
                        field="first",
                        target_label="@@//pkg:stage_nested",
                        physical_interface=stage_iface,
                        expected_identity=stage_exp,
                    ),
                    ChildCell(
                        stage,
                        _w(1, self.pdk),
                        stage_lib,
                        "@@//pkg:stage_nested's layout",
                        field="second",
                        target_label="@@//pkg:stage_nested",
                        physical_interface=stage_iface,
                        expected_identity=stage_exp,
                    ),
                ]
            ),
        )
        chain_lib = chain_cell.library(self.pdk.name)
        chain_iface, _ = self._checked_interface(
            chain_lib,
            "@@//pkg:chain_checked",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        chain_iface.identity.child_interfaces.extend(
            [
                physical_interface_pb2.ChildInterfaceDigest(
                    field="first",
                    target_label="@@//pkg:stage_nested",
                    interface_digest=stage_exp.interface_digest,
                ),
                physical_interface_pb2.ChildInterfaceDigest(
                    field="second",
                    target_label="@@//pkg:stage_nested",
                    interface_digest=stage_exp.interface_digest,
                ),
            ]
        )
        chain_exp = physical_interface_pb2.ExpectedInterfaceIdentity(
            target_label="@@//pkg:chain_checked",
            pdk=self.pdk.name,
            interface_digest=_physical_interface.interface_digest(
                chain_iface.SerializeToString(deterministic=True)
            ),
            top_cell=chain_iface.identity.top_cell,
            cell_fingerprint=chain_iface.identity.cell_fingerprint,
        )
        valid_stage_first = ChildLayout(
            "first",
            stage_layout,
            target_label="@@//pkg:stage_nested",
            physical_interface=stage_iface,
            expected_identity=stage_exp,
        )
        valid_stage_second = ChildLayout(
            "second",
            stage_layout,
            target_label="@@//pkg:stage_nested",
            physical_interface=stage_iface,
            expected_identity=stage_exp,
        )
        missing_stage_second = dataclasses.replace(
            valid_stage_second, expected_identity=None
        )
        valid_chain = ChildLayout(
            "chain_a",
            chain_layout,
            children=(valid_stage_first, valid_stage_second),
            target_label="@@//pkg:chain_checked",
            physical_interface=chain_iface,
            expected_identity=chain_exp,
        )
        invalid_chain = ChildLayout(
            "chain_b",
            chain_layout,
            children=(valid_stage_first, missing_stage_second),
            target_label="@@//pkg:chain_checked",
            physical_interface=chain_iface,
            expected_identity=chain_exp,
        )
        for valid_first in (True, False):
            with self.subTest(valid_first=valid_first):
                pair = (
                    (valid_chain, invalid_chain)
                    if valid_first
                    else (invalid_chain, valid_chain)
                )
                with self.assertRaisesRegex(LayoutError, "expected_identity"):
                    child_cells.drawn(outer_block, self.pdk, pair)

    def test_duplicate_checked_bindings_with_equivalent_region_subdivisions_draw_fresh(
        self,
    ) -> None:
        """Two same-field, same-target checked entries with equivalent region
        subdivisions and identical expectations deduplicate consistently across
        Python `ChildCells` and Rust placement/drawing on a fresh draw."""
        lib = _library(1, self.pdk)
        p = _chain(1, 1, self.pdk)
        whole_iface, expected = self._checked_interface(
            lib,
            "@@//pkg:stage_subdiv",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        split_iface = physical_interface_pb2.PhysicalInterface()
        split_iface.CopyFrom(whole_iface)
        slab = split_iface.ports[0].pins[0].region.slabs[0]
        mid_x = (slab.x0 + slab.x1) // 2
        y0, y1 = slab.y_intervals[0].y0, slab.y_intervals[0].y1
        del split_iface.ports[0].pins[0].region.slabs[:]
        split_iface.ports[0].pins[0].region.slabs.extend(
            [
                physical_interface_pb2.RegionSlab(
                    x0=slab.x0,
                    x1=mid_x,
                    y_intervals=[physical_interface_pb2.YInterval(y0=y0, y1=y1)],
                ),
                physical_interface_pb2.RegionSlab(
                    x0=mid_x,
                    x1=slab.x1,
                    y_intervals=[physical_interface_pb2.YInterval(y0=y0, y1=y1)],
                ),
            ]
        )

        # Supply both keyed (`first`) and modular (`first`) entries carrying
        # equivalent region subdivisions so both reach the Rust drawing CLI.
        dup_children = ChildCells(
            [
                ChildCell(
                    stage,
                    _w(1, self.pdk),
                    lib,
                    "@@//pkg:stage_subdiv's layout",
                    field="first",
                    target_label="@@//pkg:stage_subdiv",
                    physical_interface=whole_iface,
                    expected_identity=expected,
                ),
                ChildCell(
                    None,
                    None,
                    lib,
                    "@@//pkg:stage_subdiv's layout",
                    field="first",
                    target_label="@@//pkg:stage_subdiv",
                    physical_interface=split_iface,
                    expected_identity=expected,
                ),
                ChildCell(
                    stage,
                    _w(1, self.pdk),
                    lib,
                    "@@//pkg:stage_subdiv's layout",
                    field="second",
                    target_label="@@//pkg:stage_subdiv",
                    physical_interface=whole_iface,
                    expected_identity=expected,
                ),
            ]
        )
        fresh_drawn = chain_layout.draw(p, self.pdk, dup_children).cell
        cached_drawn = chain_layout(p, self.pdk, dup_children)
        self.assertEqual(fresh_drawn.name, chain(p, self.pdk).name)
        self.assertEqual(
            fresh_drawn.library(self.pdk.name).SerializeToString(deterministic=True),
            cached_drawn.library(self.pdk.name).SerializeToString(deterministic=True),
        )

    def test_child_layouts_loads_targets_and_per_pdk_checked_contracts(self) -> None:
        """`child_layouts` carries `--child-target` and `--child-contract` onto
        direct and nested `ChildLayout` entries and validates contracts end to end."""
        stage_lib = stage_layout(_w(1, self.pdk), self.pdk).library(self.pdk.name)
        iface, expected = self._checked_interface(
            stage_lib,
            "@@//pkg:stage|v1",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        with tempfile.TemporaryDirectory() as tmp:
            iface_file = Path(tmp) / "stage_iface.binpb"
            ident_file = Path(tmp) / "stage_ident.binpb"
            iface_file.write_bytes(iface.SerializeToString(deterministic=True))
            ident_file.write_bytes(expected.SerializeToString(deterministic=True))

            drawers = {
                "chain_ref": chain_layout,
                "stage_ref": stage_layout,
            }
            resolve = drawers.__getitem__

            loaded = child_cells.child_layouts(
                [
                    "first|stage_ref",
                    "second|stage_ref",
                    "outer|chain_ref",
                    "outer.inner|stage_ref",
                ],
                resolve,
                targets=[
                    "first|@@//pkg:stage|v1",
                    "second|@@//pkg:stage|v1",
                    "outer|@@//pkg:chain",
                    "outer.inner|@@//pkg:stage|v1",
                ],
                contracts=[
                    f"first|{self.pdk.name}|{iface_file}|{ident_file}",
                    f"second|{self.pdk.name}|{iface_file}|{ident_file}",
                    f"outer.inner|{self.pdk.name}|{iface_file}|{ident_file}",
                ],
                pdk=self.pdk.name,
                locate=Path,
            )
            self.assertEqual(loaded[0].target_label, "@@//pkg:stage|v1")
            self.assertEqual(loaded[0].physical_interface, iface)
            self.assertEqual(loaded[0].expected_identity, expected)
            self.assertEqual(loaded[2].target_label, "@@//pkg:chain")
            self.assertIsNone(loaded[2].physical_interface)
            self.assertEqual(loaded[2].children[0].target_label, "@@//pkg:stage|v1")
            self.assertEqual(loaded[2].children[0].physical_interface, iface)
            self.assertEqual(loaded[2].children[0].expected_identity, expected)

            # Drawing `chain` with loaded checked contracts succeeds.
            p = _chain(1, 1, self.pdk)
            cells = child_cells.drawn(chain(p, self.pdk), self.pdk, loaded[:2])
            drawn = chain_layout.draw(p, self.pdk, cells).cell
            self.assertEqual(drawn.name, chain(p, self.pdk).name)

            # Tampering with the loaded contract's policy without updating the
            # producer expectation fails validation inside `drawn`.
            tampered_iface = physical_interface_pb2.PhysicalInterface()
            tampered_iface.CopyFrom(iface)
            tampered_iface.ports[0].can_leave_open = True
            tampered_file = Path(tmp) / "tampered_iface.binpb"
            tampered_file.write_bytes(
                tampered_iface.SerializeToString(deterministic=True)
            )
            bad_loaded = child_cells.child_layouts(
                ["first|stage_ref", "second|stage_ref"],
                resolve,
                targets=["first|@@//pkg:stage|v1", "second|@@//pkg:stage|v1"],
                contracts=[
                    f"first|{self.pdk.name}|{tampered_file}|{ident_file}",
                    f"second|{self.pdk.name}|{iface_file}|{ident_file}",
                ],
                pdk=self.pdk.name,
                locate=Path,
            )
            with self.assertRaisesRegex(LayoutError, "digest"):
                child_cells.drawn(chain(p, self.pdk), self.pdk, bad_loaded)

            # Argument validation errors.
            with self.assertRaisesRegex(ValueError, "does not name ghost"):
                child_cells.child_layouts(
                    ["first|stage_ref"],
                    resolve,
                    targets=["ghost|@@//pkg:ghost"],
                )
            with self.assertRaisesRegex(ValueError, "twice"):
                child_cells.child_layouts(
                    ["first|stage_ref"],
                    resolve,
                    targets=["first|@@//pkg:a", "first|@@//pkg:b"],
                )
            with self.assertRaisesRegex(ValueError, "must be <path>"):
                child_cells.child_layouts(
                    ["first|stage_ref"],
                    resolve,
                    contracts=["first|only_two"],
                )
            with self.assertRaisesRegex(ValueError, "requires a `locate` callback"):
                child_cells.child_layouts(
                    ["first|stage_ref"],
                    resolve,
                    contracts=[f"first|{self.pdk.name}|{iface_file}|{ident_file}"],
                    pdk=self.pdk.name,
                )

    def test_nested_drawn_rejects_stale_checked_parent_contract_on_grandchild_policy_change(
        self,
    ) -> None:
        """Drawing a checked child whose nested grandchild changed policy (with
        identical geometry) must fail against the child's stale
        `identity.child_interfaces` in both direct and alternative branches."""
        p_chain = _chain(1, 1, self.pdk)
        stage_lib = stage_layout(_w(1, self.pdk), self.pdk).library(self.pdk.name)
        leaf_a_iface, leaf_a_exp = self._checked_interface(
            stage_lib,
            "@@//pkg:stage_a",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        leaf_b_iface = physical_interface_pb2.PhysicalInterface()
        leaf_b_iface.CopyFrom(leaf_a_iface)
        leaf_b_iface.identity.target_label = "@@//pkg:stage_b"
        leaf_b_iface.ports[0].can_leave_open = True
        leaf_b_digest = _physical_interface.interface_digest(
            leaf_b_iface.SerializeToString(deterministic=True)
        )
        leaf_b_exp = physical_interface_pb2.ExpectedInterfaceIdentity(
            target_label="@@//pkg:stage_b",
            pdk=self.pdk.name,
            interface_digest=leaf_b_digest,
            top_cell=leaf_b_iface.identity.top_cell,
            cell_fingerprint=leaf_b_iface.identity.cell_fingerprint,
        )

        # Draw `chain` with `leaf_a` on both `first` and `second`, then build a
        # checked interface for `chain` whose `identity.child_interfaces` records
        # `leaf_a` for both fields.
        valid_stage_children = (
            ChildLayout(
                "first",
                stage_layout,
                target_label="@@//pkg:stage_a",
                physical_interface=leaf_a_iface,
                expected_identity=leaf_a_exp,
            ),
            ChildLayout(
                "second",
                stage_layout,
                target_label="@@//pkg:stage_a",
                physical_interface=leaf_a_iface,
                expected_identity=leaf_a_exp,
            ),
        )
        chain_block = chain(p_chain, self.pdk)
        chain_lib = chain_layout.draw(
            p_chain,
            self.pdk,
            child_cells.drawn(chain_block, self.pdk, valid_stage_children),
        ).cell.library(self.pdk.name)
        chain_iface, _ = self._checked_interface(
            chain_lib,
            "@@//pkg:chain",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        chain_iface.identity.child_interfaces.extend(
            [
                physical_interface_pb2.ChildInterfaceDigest(
                    field="first",
                    target_label="@@//pkg:stage_a",
                    interface_digest=leaf_a_exp.interface_digest,
                ),
                physical_interface_pb2.ChildInterfaceDigest(
                    field="second",
                    target_label="@@//pkg:stage_a",
                    interface_digest=leaf_a_exp.interface_digest,
                ),
            ]
        )
        chain_exp = physical_interface_pb2.ExpectedInterfaceIdentity(
            target_label="@@//pkg:chain",
            pdk=self.pdk.name,
            interface_digest=_physical_interface.interface_digest(
                chain_iface.SerializeToString(deterministic=True)
            ),
            top_cell=chain_iface.identity.top_cell,
            cell_fingerprint=chain_iface.identity.cell_fingerprint,
        )

        # Wrap `chain` in a synthetic parent block placing `chain` under `sub`.
        nl = Netlist()
        nl.add("XC", chain_block, a="a", y="y", vss="vss")
        wrapper_block = dataclasses.replace(
            nl.build("wrapper", [inp("a"), out("y"), ground("vss")]),
            _child_fields={"XC": "sub"},
        )

        # Matching grandchildren (`leaf_a`, `leaf_a`) succeed.
        ok_nested = (
            ChildLayout(
                "sub",
                chain_layout,
                valid_stage_children,
                target_label="@@//pkg:chain",
                physical_interface=chain_iface,
                expected_identity=chain_exp,
            ),
        )
        drawn_ok = child_cells.drawn(wrapper_block, self.pdk, ok_nested)
        self.assertEqual(len(drawn_ok), 1)

        # Swapping grandchild `first` to `leaf_b` (identical geometry, different
        # `can_leave_open`) while retaining `chain_iface` must raise LayoutError!
        swapped_stage_children = (
            ChildLayout(
                "first",
                stage_layout,
                target_label="@@//pkg:stage_b",
                physical_interface=leaf_b_iface,
                expected_identity=leaf_b_exp,
            ),
            ChildLayout(
                "second",
                stage_layout,
                target_label="@@//pkg:stage_a",
                physical_interface=leaf_a_iface,
                expected_identity=leaf_a_exp,
            ),
        )
        stale_nested = (
            ChildLayout(
                "sub",
                chain_layout,
                swapped_stage_children,
                target_label="@@//pkg:chain",
                physical_interface=chain_iface,
                expected_identity=chain_exp,
            ),
        )
        with self.assertRaisesRegex(LayoutError, "child_interfaces"):
            child_cells.drawn(wrapper_block, self.pdk, stale_nested)

        # Same check applies to an alternative candidate when `child_fields` is absent.
        nl_unqual = Netlist()
        nl_unqual.add("XC", chain_block, a="a", y="y", vss="vss")
        unqual_wrapper = nl_unqual.build(
            "wrapper_unqual", [inp("a"), out("y"), ground("vss")]
        )
        with self.assertRaisesRegex(LayoutError, "child_interfaces"):
            child_cells.drawn(
                unqual_wrapper,
                self.pdk,
                (
                    ChildLayout(
                        "sub_ok",
                        chain_layout,
                        valid_stage_children,
                        target_label="@@//pkg:chain",
                        physical_interface=chain_iface,
                        expected_identity=chain_exp,
                    ),
                    ChildLayout(
                        "sub_stale",
                        chain_layout,
                        swapped_stage_children,
                        target_label="@@//pkg:chain",
                        physical_interface=chain_iface,
                        expected_identity=chain_exp,
                    ),
                ),
            )

    def test_nested_redraw_and_of_field_reject_reversed_occurrence_bindings(
        self,
    ) -> None:
        """Reversing occurrence-to-field assignments (`X1 -> second`, `X2 -> first`)
        with distinct policies on identical stage geometry keeps geometry and
        `child_interfaces` identical, but MUST be rejected via `bindings_digest`
        by both `child_cells.drawn()` and `ChildCells.of_field()`."""
        p_chain = _chain(1, 1, self.pdk)
        stage_lib = stage_layout(_w(1, self.pdk), self.pdk).library(self.pdk.name)
        leaf_first_iface, leaf_first_exp = self._checked_interface(
            stage_lib,
            "@@//pkg:stage_first",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        leaf_second_iface = physical_interface_pb2.PhysicalInterface()
        leaf_second_iface.CopyFrom(leaf_first_iface)
        leaf_second_iface.identity.target_label = "@@//pkg:stage_second"
        leaf_second_iface.ports[0].can_leave_open = True
        leaf_second_exp = physical_interface_pb2.ExpectedInterfaceIdentity(
            target_label="@@//pkg:stage_second",
            pdk=self.pdk.name,
            interface_digest=_physical_interface.interface_digest(
                leaf_second_iface.SerializeToString(deterministic=True)
            ),
            top_cell=leaf_second_iface.identity.top_cell,
            cell_fingerprint=leaf_second_iface.identity.cell_fingerprint,
        )
        stage_children = (
            ChildLayout(
                "first",
                stage_layout,
                target_label="@@//pkg:stage_first",
                physical_interface=leaf_first_iface,
                expected_identity=leaf_first_exp,
            ),
            ChildLayout(
                "second",
                stage_layout,
                target_label="@@//pkg:stage_second",
                physical_interface=leaf_second_iface,
                expected_identity=leaf_second_exp,
            ),
        )

        # Original assignment: X1 -> first, X2 -> second.
        orig_chain = chain(p_chain, self.pdk)
        self.assertEqual(dict(orig_chain.child_fields), {"X1": "first", "X2": "second"})
        chain_lib = chain_layout.draw(
            p_chain,
            self.pdk,
            child_cells.drawn(orig_chain, self.pdk, stage_children),
        ).cell.library(self.pdk.name)
        chain_iface, _ = self._checked_interface(
            chain_lib,
            "@@//pkg:chain_bound",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
        )
        chain_iface.identity.bindings_digest = child_cells.schematic_bindings_digest(
            orig_chain
        )
        chain_iface.identity.child_interfaces.extend(
            [
                physical_interface_pb2.ChildInterfaceDigest(
                    field="first",
                    target_label="@@//pkg:stage_first",
                    interface_digest=leaf_first_exp.interface_digest,
                ),
                physical_interface_pb2.ChildInterfaceDigest(
                    field="second",
                    target_label="@@//pkg:stage_second",
                    interface_digest=leaf_second_exp.interface_digest,
                ),
            ]
        )
        chain_exp = physical_interface_pb2.ExpectedInterfaceIdentity(
            target_label="@@//pkg:chain_bound",
            pdk=self.pdk.name,
            interface_digest=_physical_interface.interface_digest(
                chain_iface.SerializeToString(deterministic=True)
            ),
            top_cell=chain_iface.identity.top_cell,
            cell_fingerprint=chain_iface.identity.cell_fingerprint,
        )

        # Reversed assignment: X1 -> second, X2 -> first (same geometry, same fields!).
        reversed_chain = dataclasses.replace(
            orig_chain, _child_fields={"X1": "second", "X2": "first"}
        )

        # 1. Direct `ChildCells.of_field`: original succeeds, reversed fails!
        cells = ChildCells(
            [
                ChildCell(
                    chain,
                    p_chain,
                    chain_lib,
                    "@@//pkg:chain_bound's layout",
                    field="sub",
                    target_label="@@//pkg:chain_bound",
                    physical_interface=chain_iface,
                    expected_identity=chain_exp,
                )
            ]
        )
        cells.of_field("XC", "sub", orig_chain, self.pdk)
        with self.assertRaisesRegex(LayoutError, "bindings_digest"):
            cells.of_field("XC", "sub", reversed_chain, self.pdk)

        # 2. Nested `child_cells.drawn()`: original succeeds, reversed fails!
        nl_orig = Netlist()
        nl_orig.add("XC", orig_chain, a="a", y="y", vss="vss")
        wrap_orig = dataclasses.replace(
            nl_orig.build("wrap_orig", [inp("a"), out("y"), ground("vss")]),
            _child_fields={"XC": "sub"},
        )
        nl_rev = Netlist()
        nl_rev.add("XC", reversed_chain, a="a", y="y", vss="vss")
        wrap_rev = dataclasses.replace(
            nl_rev.build("wrap_rev", [inp("a"), out("y"), ground("vss")]),
            _child_fields={"XC": "sub"},
        )
        nested_layout = (
            ChildLayout(
                "sub",
                chain_layout,
                stage_children,
                target_label="@@//pkg:chain_bound",
                physical_interface=chain_iface,
                expected_identity=chain_exp,
            ),
        )
        drawn_orig = child_cells.drawn(wrap_orig, self.pdk, nested_layout)
        self.assertEqual(len(drawn_orig), 1)
        with self.assertRaisesRegex(LayoutError, "bindings_digest"):
            child_cells.drawn(wrap_rev, self.pdk, nested_layout)

        # 3. Direct drawer validation (`validate_child_bindings`, shared by both
        # DiagramLayout and ScriptLayout): original succeeds, reversed fails!
        validate_child_bindings(wrap_orig, self.pdk, cells)
        with self.assertRaisesRegex(LayoutError, "bindings_digest"):
            validate_child_bindings(wrap_rev, self.pdk, cells)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
