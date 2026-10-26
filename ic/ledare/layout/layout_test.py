"""Tests the API layout generators draw with, without DRC or LVS."""

from __future__ import annotations

import dataclasses
import inspect
import os
import re
import tempfile
import unittest
from pathlib import Path
from typing import Any, cast
from unittest import mock

from ic.ledare import units, units_pb2
from ic.ledare.layout import connectivity
from ic.ledare.layout import rows as rows_lib
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    LayoutGenerator,
    Pin,
    Plan,
    PlanError,
    Port,
    Rect,
    Shape,
    Stack,
    Taps,
    Transistors,
    beside,
    group,
    layout,
    row,
    segs,
    tap,
    tracks,
)
from ic.ledare.layout.rows import testing
from ic.ledare.layout.rows.plan import from_proto, stack, stacks, to_proto
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.intents import (
    Aggressor,
    Mirrored,
    ParasiticSymmetry,
    Sensitive,
    Symmetric,
    moderate_match,
    precise_match,
)
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    bias,
    clock,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)
from tools.python import phases

_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]

_INVERTER = """
    tap vdd
    MP
    MN
    tap vss
"""


def _line(offset: int = 0) -> int:
    """The line of the call, `offset` lines on."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return frame.f_back.f_lineno + offset


def _rows(picture: str) -> tuple[rows_lib.Row, ...]:
    """The rows of `picture`, each with its line as its source and its
    turning open: as `Layout.rows` checks their pairs, and items for it."""
    return rows_lib.picture_rows(rows_lib.parse(picture))


def _inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    w, l = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")


@generator(parameters=units_pb2.Length, ports=_PORTS)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter with an NMOS `p` wide and a PMOS twice as wide."""
    _inverter(p, pdk, netlist)


@layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    layout.rows(
        stack(
            "core",
            rows=(
                tap("vdd"),
                "MP",
                "MN",
                tap("vss"),
            ),
        )
    )


@layout(schematic=inverter)
def other_inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    """Another layout of `inverter`, with the NMOS below its tap."""
    layout.rows(stack("core", rows=(*_rows(testing.INVERTER_BELOW_TAP),)))


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y1"), out("y2"), supply("vdd"), ground("vss")],
)
def two(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters on one input, one 1 um wide and one `p` wide."""
    for name, width in (("X1", units.um(1)), ("X2", p)):
        netlist.add(
            name, inverter(width, pdk), a="a", y=f"y{name[1]}", vdd="vdd", vss="vss"
        )


def _place_two(
    layout: Layout,
    second: LayoutGenerator[units_pb2.Length] = inverter_layout,
    beside: bool = True,
) -> None:
    """Places `two`'s inverters, X2 to the right of X1 or above it, and
    joins them by net."""
    x1 = layout.instance("X1", inverter_layout)
    x2 = layout.instance("X2", second)
    if beside:
        x2.place(left=x1.bbox.x1 + 2000, bottom=x1.bbox.y0)
    else:
        x2.place(left=x1.bbox.x0, bottom=x1.bbox.y1 + 2000)
    for net in ("a", "y1", "y2", "vdd", "vss"):
        layout.connect(net)


def _two_layout(
    second: LayoutGenerator[units_pb2.Length] = inverter_layout,
) -> LayoutGenerator[units_pb2.Length]:
    """A layout generator of `two`, with X2 laid out by `second`."""

    def two_layout(p: units_pb2.Length, layout: Layout) -> None:
        _place_two(layout, second)

    return layout(schematic=two)(two_layout)


@generator(parameters=NoParameters, ports=[inout("d"), inp("g"), ground("s")])
def nfet(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    netlist.add(
        "M1", core.nmos(w=1000, l=core.min_length_nm), d="d", g="g", s="s", b="s"
    )


def _resistors(pdk: pdk_lib.Pdk, *bodies: str) -> Block:
    """A resistor R<k> from a<k> to b<k> for each of `bodies`, its body net."""
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    ports = [ground("vss")]
    for k, body in enumerate(bodies):
        netlist.add(f"R{k}", resistor, a=f"a{k}", b=f"b{k}", body=body)
        ports += [inout(f"a{k}"), inout(f"b{k}")]
    ports += [inout(body) for body in sorted(set(bodies) - {"vss"})]
    return netlist.build("resistors", ports)


def _handmade_inverter(pdk: pdk_lib.Pdk) -> Block:
    """An inverter that no generator made."""
    netlist = Netlist()
    _inverter(units.um(1), pdk, netlist)
    return netlist.build("inverter", _PORTS)


class RowsTest(unittest.TestCase):
    def test_rows_make_a_finished_cell(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                cell = inverter_layout(units.um(1), pdk)
                self.assertEqual(cell.name, inverter(units.um(1), pdk).name)
                self.assertTrue(cell.frozen)
                self.assertEqual(
                    sorted({pin.net for pin in cell.pins}), ["a", "vdd", "vss", "y"]
                )
                self.assertEqual(cell.instances, [])

    def test_rows_return_their_bbox_and_describe_themselves(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        drawing = Layout(inverter(units.um(1), pdk), pdk)
        self.assertEqual(drawing.describe(), "")
        drawn = drawing.rows(stack("core", rows=(*_rows(_INVERTER),)))
        self.assertEqual(drawn.bbox, drawing.cell.bbox)
        self.assertIn("pmos MPx1 (sources and drains up)", drawing.describe())
        self.assertEqual(drawn.description, drawing.describe())

    def test_a_layout_keeps_the_plans_that_it_drew(self) -> None:
        """For the checks from the cell, which take what the plans state:
        none before the rows are drawn, then the plan drawn; and the layout
        that a generator draws carries it."""
        pdk = pdk_lib.load("gf180mcuD")
        drawing = Layout(inverter(units.um(1), pdk), pdk)
        self.assertEqual(drawing.plans, ())
        drawn = drawing.rows(stack("core", rows=(*_rows(_INVERTER),)))
        self.assertEqual(drawing.plans, (drawn.plan,))
        self.assertIs(drawing.plans[0], drawn.plan)
        drawn_by = inverter_layout.draw(units.um(1), pdk)
        self.assertEqual(len(drawn_by.plans), 1)
        self.assertEqual(drawn_by.plans[0].placement.cell_rows()[0], Taps("vdd"))

    def test_rows_errors_name_the_block(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        block = inverter(units.um(1), pdk)
        with self.assertRaisesRegex(
            LayoutError, f"{block.name}: M9 is not a MOSFET of the schematic"
        ):
            Layout(block, pdk).rows(stack("core", rows=(*_rows("MN M9\ntap vss"),)))


def _generated(layout: Layout, picture: str) -> Stack:
    """The rows engine's plan of `picture` for `layout`'s schematic, made
    without the check of the picture's pairs that `plan` makes."""
    devices = layout._mosfets()
    rows = rows_lib.picture_rows(rows_lib.parse(picture))
    ports = layout._rows_ports(rows, devices)
    return rows_lib.generate(layout.tech, picture, devices, ports)


class ColumnOrderTest(unittest.TestCase):
    @staticmethod
    def _layout(pdk_name: str, *, roles: bool = False) -> Layout:
        pdk = pdk_lib.load(pdk_name)
        netlist = Netlist()
        _inverter(units.um(1), pdk, netlist)
        if roles:
            ports = [clock("a"), bias("y"), supply("vdd"), ground("vss")]
        else:
            ports = _PORTS
            netlist.add_intents(Sensitive("y"), Aggressor("a"))
        return Layout(netlist.build("classified_inverter", ports), pdk)

    def test_explicit_and_role_classifications_complete_to_the_same_order(self) -> None:
        for name in testing.PDKS:
            for roles in (False, True):
                with self.subTest(pdk=name, roles=roles):
                    drawing = self._layout(name, roles=roles)
                    partial = stack("core", rows=(*_rows(_INVERTER),))
                    plan = drawing.plan(partial)
                    self.assertEqual(plan.placement.columns, segs("y vdd vss a"))
                    self.assertFalse(plan.placement.shields)
                    self.assertFalse(plan.placement.spacings)
                    self.assertEqual(to_proto(drawing.plan(partial)), to_proto(plan))
                    restored = from_proto(to_proto(plan))
                    self.assertEqual(drawing.plan(restored), restored)
                    drawing.rows(restored)
                    drawing.finish()

    def test_manual_order_survives_completion_storage_and_drawing(self) -> None:
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                drawing = self._layout(name)
                generated = drawing.plan(stack("core", rows=(*_rows(_INVERTER),)))
                manual = generated.with_placement(
                    generated.placement.with_columns("a vdd vss y")
                )
                restored = from_proto(to_proto(manual))
                self.assertEqual(drawing.plan(restored), restored)
                drawing.rows(restored)
                actual = drawing.finish()
                ordinary = Layout(inverter(units.um(1), drawing.pdk), drawing.pdk)
                ordinary.rows(stack("core", rows=(*_rows(_INVERTER),)))
                expected = ordinary.finish()
                self.assertEqual(actual.shapes, expected.shapes)
                self.assertEqual(actual.pins, expected.pins)
                self.assertEqual(actual.bbox, expected.bbox)

    def test_nested_composition_applies_module_classifications_to_each_stack(
        self,
    ) -> None:
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                core = pdk.device_class("core")
                netlist = Netlist()
                for i in range(3):
                    netlist.add(
                        f"MP{i}",
                        core.pmos(w=2000, l=core.min_length_nm),
                        d=f"y{i}",
                        g=f"a{i}",
                        s="vdd",
                        b="vdd",
                    )
                    netlist.add(
                        f"MN{i}",
                        core.nmos(w=1000, l=core.min_length_nm),
                        d=f"y{i}",
                        g=f"a{i}",
                        s="vss",
                        b="vss",
                    )
                ports = [supply("vdd"), ground("vss")]
                for i in range(3):
                    ports.extend((clock(f"a{i}"), bias(f"y{i}")))
                drawing = Layout(netlist.build("classified_stacks", ports), pdk)
                children = tuple(
                    stack(
                        f"stage{i}", rows=(tap("vdd"), f"MP{i}", f"MN{i}", tap("vss"))
                    )
                    for i in range(3)
                )
                plan = drawing.plan(
                    beside("stages", children[0], beside("nested", *children[1:]))
                )
                for i, local in enumerate(stacks(plan.placement)):
                    self.assertEqual(
                        local.columns,
                        segs(f"y{i} vdd vss a{i}"),
                    )
                self.assertEqual(drawing.plan(from_proto(to_proto(plan))), plan)


class PlansTest(unittest.TestCase):
    """Rows drawn from a plan: one that `plan` makes of a picture, which
    a block may edit, or one that a block writes."""

    def test_a_pictures_plan_draws_what_the_picture_draws(self) -> None:
        """The inverter's, and a differential pair's, on each PDK: the same
        finished cell, and the plan is what was drawn."""
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_lib.load(name)
            for block, picture in (
                (inverter(units.um(1), pdk), _INVERTER),
                (
                    _differential(pdk, load=False, pairs=True),
                    "M1 | M2\nM0 | M0\ntap vss",
                ),
            ):
                with self.subTest(name, picture=picture):
                    by_picture = Layout(block, pdk)
                    by_picture.rows(stack("core", rows=(*_rows(picture),)))
                    by_plan = Layout(block, pdk)
                    plan = by_plan.plan(
                        stack("core", rows=(*_rows(picture),))
                    ).placement
                    self.assertEqual(by_plan.describe(), "")
                    drawn = by_plan.rows(plan)
                    self.assertIs(drawn.plan.placement, plan)
                    self.assertEqual(by_plan.describe(), by_picture.describe())
                    self.assertEqual(
                        by_plan.finish().proto(), by_picture.finish().proto()
                    )

    def test_a_plan_written_by_hand_draws_what_its_picture_draws(self) -> None:
        """The inverter's, as layout.md writes it, with the names that
        block code imports from the layout module."""
        plan = Stack(
            rows=(
                Taps("vdd"),
                Transistors(("MP",), sd="up"),
                Transistors(("MN",), sd="down"),
                Taps("vss"),
            ),
            twins=(),
            crossings=(),
            ports=(
                Port("a", reach="full"),
                Port("y", reach="full"),
                Port("vdd", reach="full"),
                Port("vss", reach="full"),
            ),
            columns=segs("a vdd vss y"),
            channels=(
                tracks(),  # above vdd's taps
                tracks("y"),  # MP's drain
                tracks("a"),  # the gates
                tracks("y"),  # MN's drain
                tracks(),  # below vss's taps
            ),
        )
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block = inverter(units.um(1), pdk)
                by_picture = Layout(block, pdk)
                by_picture.rows(stack("core", rows=(*_rows(_INVERTER),)))
                by_plan = Layout(block, pdk)
                by_plan.rows(plan)
                self.assertEqual(by_plan.finish().proto(), by_picture.finish().proto())

    def test_plan_checks_the_pictures_pairs_first(self) -> None:
        pdk = pdk_lib.load("sky130A")
        layout = Layout(_differential(pdk, load=False, pairs=True), pdk)
        with self.assertRaisesRegex(
            LayoutError,
            "line 1: M1 is mirrored to M0, but the schematic pairs it with M2",
        ):
            layout.plan(stack("core", rows=(*_rows("M1 | M0\nM2\ntap vss"),))).placement

    def test_a_plans_pairs_are_checked_in_a_plans_words(self) -> None:
        """After its row's source, its statement; and "the plan mirrors".
        The plan is drawn, and so validated, first, but nothing is added to
        the cell."""
        pdk = pdk_lib.load("sky130A")
        block = _differential(pdk, load=False, pairs=True)
        layout = Layout(block, pdk)
        plan = _generated(layout, "M1 | M0\nM2\ntap vss")
        row = dataclasses.replace(plan.rows[0], source="differential_layout.py:12")
        plan = dataclasses.replace(plan, rows=(row, *plan.rows[1:]))
        message = (
            f"{block.name}: differential_layout.py:12: {row!r}: M1 is mirrored to "
            f"M0, but the schematic pairs it with M2; line 2: {plan.rows[1]!r}: the "
            "schematic pairs M2 with M1, but M2 is in no row with an axis"
        )
        with self.assertRaises(LayoutError) as raised:
            layout.rows(plan)
        self.assertEqual(str(raised.exception), message)
        self.assertEqual(layout.describe(), "")
        self.assertEqual(list(layout.cell.flat()), [])
        layout.rows(
            layout.plan(
                stack("core", rows=(*_rows("M1 | M2\nM0 | M0\ntap vss"),))
            ).placement
        )
        undeclared = Layout(_differential(pdk, load=False, pairs=False), pdk)
        picture = "M1 | M2\nM0 | M0\ntap vss"
        with self.assertRaisesRegex(
            LayoutError,
            r": the plan mirrors \(M1, M2\), which is a symmetry of the circuit: "
            "declare them as symmetric pairs in the schematic; add "
            "ParasiticSymmetry\\(\\) to require equal parasitics$",
        ):
            undeclared.rows(_generated(undeclared, picture))

    def test_a_plans_halves_of_different_lengths_fail_validation(self) -> None:
        """A mirrored row of one transistor on the left and two on the right
        is validation's problem, which names the row's statement, rather
        than the pair check's, which would name the picture's `|`."""
        pdk = pdk_lib.load("sky130A")
        layout = Layout(_differential(pdk, load=False, pairs=True), pdk)
        plan = layout.plan(
            stack("core", rows=(*_rows("M1 | M2\nM0 | M0\ntap vss"),))
        ).placement
        row = Transistors(("M1",), ("M2", "M0"), sd="up", source=None)
        plan = dataclasses.replace(plan, rows=(row, *plan.rows[1:]))
        with self.assertRaises(LayoutError) as raised:
            layout.rows(plan)
        self.assertIsInstance(raised.exception.__cause__, PlanError)
        self.assertTrue(
            str(raised.exception).startswith(
                f"{layout.schematic.name}: {row!r}: the row names 1 transistor left "
                "of the axis and 2 right of it; a mirrored row names as many on "
                "each side"
            ),
            str(raised.exception),
        )

    def test_an_edit_that_names_what_the_plan_lacks_fails_at_once(self) -> None:
        """With a PlanError from the edit, naming its line here."""
        pdk = pdk_lib.load("sky130A")
        plan = (
            Layout(inverter(units.um(1), pdk), pdk)
            .plan(stack("core", rows=(*_rows(_INVERTER),)))
            .placement
        )
        with self.assertRaisesRegex(
            PlanError,
            r'^layout_test\.py:\d+: crossings_from_bottom\("out"\): out crosses '
            "nothing; the plan has no crossings$",
        ):
            plan.crossings_from_bottom("out")

    def test_block_code_names_the_plans_vocabulary_from_the_layout_module(
        self,
    ) -> None:
        """Block code may import only the layout module of the layout
        packages, which re-exports what a block writes or reads of a plan."""
        from ic.ledare.layout import layout as layout_module
        from ic.ledare.layout.rows import plan as plan_module

        for name in (
            "CellRow",
            "Channel",
            "Columns",
            "Crossing",
            "Extent",
            "Group",
            "Item",
            "Part",
            "Pins",
            "Plan",
            "PlanError",
            "Terminal",
            "stack",
            "Row",
            "Stack",
            "Sd",
            "Seg",
            "Style",
            "Taps",
            "Transistors",
            "Twins",
            "group",
            "pins_from_proto",
            "row",
            "segs",
            "style_from_proto",
            "tap",
            "tracks",
        ):
            with self.subTest(name):
                self.assertIn(name, layout_module.__all__)
                self.assertIs(getattr(layout_module, name), getattr(plan_module, name))
        self.assertIs(layout_module.DrawnRows, rows_lib.DrawnRows)


class ItemsTest(unittest.TestCase):
    """Rows written as items, as blocks write them: drawn as the rows
    engine completes them, and their errors naming the line of code that
    wrote each row."""

    maxDiff = None

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.block = inverter(units.um(1), self.pdk)
        self.layout = Layout(self.block, self.pdk)

    def test_items_draw_what_their_picture_draws(self) -> None:
        """And the plan drawn has the items' rows, each row string's
        source its line here."""
        line = _line(1)
        drawn = self.layout.rows(
            tap("vdd"),
            "MP",
            "MN",
            tap("vss"),
        )
        by_picture = Layout(self.block, self.pdk)
        by_picture.rows(stack("core", rows=(*_rows(_INVERTER),)))
        self.assertEqual(self.layout.finish().proto(), by_picture.finish().proto())
        self.assertEqual(
            [r.source for r in drawn.plan.placement.rows],
            [f"layout_test.py:{line + k}" for k in range(1, 5)],
        )

    def test_helpers_match_explicit_plans_on_both_pdks(self) -> None:
        for pdk_name in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=pdk_name):
                pdk = pdk_lib.load(pdk_name)
                netlist = Netlist()
                _inverter(units.um(1), pdk, netlist)
                block = netlist.build(
                    "inverter",
                    [inp("a"), out("y", edge="top"), supply("vdd"), ground("vss")],
                )
                items = (
                    tap("vdd"),
                    group(name="devices", rows=(row("MP", name="pullup"), "MN")),
                    tap("vss"),
                )
                explicit = Layout(block, pdk)
                plan = explicit.plan(stack("core", rows=items))
                automatic = Layout(block, pdk)
                drawn = automatic.rows(*items)
                self.assertEqual(to_proto(drawn.plan), to_proto(plan))

                edited = Layout(block, pdk)
                core = edited.stack(*items)
                self.assertEqual(edited.plans, ())
                self.assertEqual(edited.drawn, {})
                self.assertEqual(core, plan.placement)
                pullup = core.row("pullup")
                core = core.port("y", reach="top")
                self.assertIs(core.row("pullup"), pullup)
                drawn = edited.rows(core)
                self.assertIs(drawn.plan.placement, core)
                explicit.rows(
                    plan.with_placement(plan.placement.port("y", reach="top"))
                )
                self.assertEqual(edited.finish().proto(), explicit.finish().proto())
                self.assertEqual(to_proto(drawn.plan), to_proto(explicit.plans[0]))

    def test_stack_helper_keeps_names_and_source_locations(self) -> None:
        line = _line(1)
        core = self.layout.stack(
            tap("vdd", name="supply"),
            row("MP", name="pullup"),
            "MN",
            tap("vss"),
            name="inverter",
        )
        self.assertEqual(core.name, "inverter")
        self.assertEqual(core.source, f"layout_test.py:{line}")
        self.assertEqual(core.tap("supply").net, "vdd")
        self.assertEqual(core.row("pullup").source, f"layout_test.py:{line + 2}")
        self.assertEqual(core.rows[2].source, f"layout_test.py:{line + 3}")
        self.layout.rows(core)
        self.layout.finish()

    def test_drawing_an_existing_plan_keeps_its_id_history(self) -> None:
        core = self.layout.stack(tap("vdd"), "MP", "MN", tap("vss"))
        plan = self.layout.plan(core)
        old_ids = [plan.id_of(r) for r in core.cell_rows()]
        replacement = tap("vss")
        core = dataclasses.replace(core, rows=(*core.rows[:-1], replacement))
        plan = plan.with_placement(core)
        self.assertGreater(plan.id_of(replacement), max(old_ids))
        drawn = self.layout.rows(plan)
        self.assertIs(drawn.plan, plan)
        self.layout.finish()

    def test_helpers_report_bad_items_at_the_callers_line(self) -> None:
        for helper in (self.layout.rows, self.layout.stack):
            line = _line(2)
            with self.assertRaises(LayoutError) as raised:
                helper(
                    tap("vdd"),
                    "MP | MN | MP",
                )
            self.assertIn(
                f'{self.block.name}: layout_test.py:{line + 2}: "MP | MN | MP"',
                str(raised.exception),
            )
            items = (tap("vdd"), "MP", "MN")
            line = _line(2)
            with self.assertRaises(LayoutError) as raised:
                helper(*items)
            self.assertIn(
                f'{self.block.name}: layout_test.py:{line}, item 2: no `tap("vss")`',
                str(raised.exception),
            )
            with self.assertRaisesRegex(LayoutError, "there are no rows"):
                helper()
        self.assertEqual(self.layout.describe(), "")

    def test_groups_draw_their_rows_as_the_rows_without_them(self) -> None:
        """Rows in a group that shares its extent draw what they draw
        without it; the description adds the group's line, and the plan
        drawn holds the group, its row strings' sources their lines here."""
        line = _line(1)
        drawn = self.layout.rows(
            stack(
                "core",
                rows=(
                    tap("vdd"),
                    group(
                        name="core",
                        rows=(
                            "MP",
                            "MN",
                        ),
                    ),
                    tap("vss"),
                ),
            )
        )
        plain = Layout(self.block, self.pdk)
        plain.rows(stack("core", rows=(*_rows(_INVERTER),)))
        self.assertEqual(self.layout.finish().proto(), plain.finish().proto())
        core = drawn.plan.placement.group("core")
        self.assertEqual(core.source, f"layout_test.py:{line + 5}")
        self.assertEqual(
            [r.source for r in core.rows],
            [f"layout_test.py:{line + 8}", f"layout_test.py:{line + 9}"],
        )
        self.assertEqual(
            self.layout.describe().splitlines()[:-1], plain.describe().splitlines()
        )
        self.assertRegex(
            self.layout.describe().splitlines()[-1],
            r"^group core at rows\[1\]: shared, columns any, the cell's rows 1 to 2 "
            r"from the top, y = -?[\d.]+ to -?[\d.]+ um$",
        )
        self.assertEqual(set(drawn.groups), {"core"})
        self.assertEqual(
            self.layout.plan(
                stack(
                    "core",
                    rows=(
                        tap("vdd"),
                        group(name="core", rows=("MP", "MN")),
                        tap("vss"),
                    ),
                )
            ).placement,
            drawn.plan.placement,
        )

    def test_a_stated_turning_is_kept(self) -> None:
        """The PMOS with its sources and drains down, away from its tap,
        where the rows engine turns them up: `plan` completes the rest
        for it, and `rows` draws the same as the plan."""
        items = (tap("vdd"), row("MP", sd="down"), "MN", tap("vss"))
        plan = self.layout.plan(stack("core", rows=(*items,))).placement
        self.assertEqual(plan.rows[1], Transistors(("MP",), sd="down"))
        self.assertEqual(plan.rows[1].source, items[1].source)
        drawn = self.layout.rows(stack("core", rows=(*items,)))
        self.assertEqual(drawn.plan.placement, plan)
        self.assertIn("pmos MPx1 (sources and drains down)", drawn.description)
        by_plan = Layout(self.block, self.pdk)
        by_plan.rows(plan)
        self.assertEqual(self.layout.finish().proto(), by_plan.finish().proto())

    def test_an_error_names_the_line_of_its_row(self) -> None:
        """Without a tap row for the NMOS, the error names "MN"'s line."""
        line = _line(2)
        with self.assertRaises(LayoutError) as raised:
            self.layout.rows(
                stack(
                    "core",
                    rows=(
                        tap("vdd"),
                        "MP",
                        "MN",
                    ),
                )
            )
        self.assertEqual(
            str(raised.exception),
            f'{self.block.name}: layout_test.py:{line + 6}: no `tap("vss")` row '
            "reaches these NMOS transistors' bulk without crossing a well",
        )

    def test_a_string_that_isnt_a_row_fails_at_once(self) -> None:
        """Naming its line, before anything is planned: a row string with
        two axes, a picture of several rows, and a row with options whose
        sides differ."""
        line = _line(2)
        with self.assertRaises(PlanError) as raised:
            self.layout.rows(
                stack(
                    "core",
                    rows=(
                        tap("vdd"),
                        "MP | MN | MP",
                    ),
                )
            )
        self.assertEqual(
            str(raised.exception),
            f'layout_test.py:{line + 5}: "MP | MN | MP": it has 2 '
            'axes; a row has at most one "|"',
        )
        line = _line(2)
        with self.assertRaises(PlanError) as raised:
            self.layout.rows(
                stack(
                    "core",
                    rows=(
                        """
                tap vdd
                MP
                """,
                    ),
                )
            )
        self.assertEqual(
            str(raised.exception),
            f"layout_test.py:{line + 4}: "
            '"\\n                tap vdd\\n                MP\\n                ": '
            "a row string is one row; give each row as an item of its own, from "
            'the top down, as tap("vdd"), "M3 | M4", "M1 | M2", tap("vss")',
        )
        line = _line(1)
        with self.assertRaises(PlanError) as raised_plan:
            row("MP |", sd="up")
        self.assertEqual(
            str(raised_plan.exception),
            f'layout_test.py:{line + 1}: row("MP |", sd="up"): it names 1 device left '
            "of the axis and 0 right of it; a mirrored row names as many on each "
            "side, each the mirror image of the one at the mirrored place",
        )

    def test_the_pairs_of_items_name_their_lines(self) -> None:
        """The rows mirror M1 to M0 where the schematic pairs it with M2."""
        pdk = pdk_lib.load("sky130A")
        block = _differential(pdk, load=False, pairs=True)
        line = _line(2)
        with self.assertRaises(LayoutError) as raised:
            Layout(block, pdk).plan(
                stack(
                    "core",
                    rows=(
                        "M1 | M0",
                        "M2",
                        tap("vss"),
                    ),
                )
            ).placement
        self.assertEqual(
            str(raised.exception),
            f"{block.name}: layout_test.py:{line + 4}: M1 is mirrored to M0, but the "
            f"schematic pairs it with M2; layout_test.py:{line + 5}: the schematic "
            "pairs M2 with M1, but M2 is in no row with an axis",
        )

    def test_a_plan_with_a_turning_open_isnt_drawn(self) -> None:
        """Validation names the row's statement and the line that wrote
        it; `plan` completes such a plan."""
        line = _line(1)
        plan = self.layout.plan(
            stack(
                "core",
                rows=(
                    tap("vdd"),
                    "MP",
                    "MN",
                    tap("vss"),
                ),
            )
        ).placement
        rows = (
            plan.rows[0],
            dataclasses.replace(plan.rows[1], sd=None),
            *plan.rows[2:],
        )
        with self.assertRaises(LayoutError) as raised:
            self.layout.rows(dataclasses.replace(plan, rows=rows))
        self.assertTrue(
            str(raised.exception).startswith(
                f"{self.block.name}: layout_test.py:{line + 5}: "
                'row("MP"): its turning is open; a plan to draw '
                "states every turning: layout.plan completes a partial plan, "
                "and layout.rows(plan) draws a complete one\n\nPlan:\n"
            ),
            str(raised.exception),
        )
        self.assertEqual(self.layout.describe(), "")

    def test_a_stack_cannot_be_used_as_a_row(self) -> None:
        core = stack("core", rows=(tap("vdd"), "MP", "MN", tap("vss")))
        with self.assertRaisesRegex(PlanError, "item 0 is a Stack"):
            stack("other", rows=(cast(Any, core), tap("vdd")))
        with self.assertRaisesRegex(PlanError, "there are no rows"):
            stack("empty", rows=())
        for value in (core, Plan(placement=core)):
            with self.assertRaisesRegex(LayoutError, "draw a stack or plan alone"):
                self.layout.rows(cast(Any, value), tap("vss"))
            with self.assertRaisesRegex(LayoutError, "draw a stack or plan alone"):
                self.layout.stack(cast(Any, value), tap("vss"))
        self.assertEqual(self.layout.describe(), "")


def _resistor_loaded(pdk: pdk_lib.Pdk, mirrored_bias: bool) -> Block:
    """A differential pair M1, M2 with resistor loads R1, R2, which a rows
    picture doesn't draw, and no symmetric pairs declared; its tail is M0,
    or, if `mirrored_bias`, M6 of a current mirror with its diode M5, a
    mirrored pair."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    if mirrored_bias:
        netlist.add("M5", nmos, d="bias", g="bias", s="vss", b="vss")
        netlist.add("M6", nmos, d="t", g="bias", s="vss", b="vss")
    else:
        netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="x", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="y", g="inn", s="t", b="vss")
    netlist.add("R1", resistor, a="vdd", b="x", body="vss")
    netlist.add("R2", resistor, a="vdd", b="y", body="vss")
    if mirrored_bias:
        netlist.add_intents(Mirrored(("M5", "M6")), ParasiticSymmetry())
    ports = [inp("inp"), inp("inn"), inp("bias"), out("x"), out("y")]
    return netlist.build("loaded", [*ports, supply("vdd"), ground("vss")])


def _cascoded(pdk: pdk_lib.Pdk, mirrored: bool) -> Block:
    """A differential pair M1, M2 on tail M0, with cascodes M3, M4 and
    resistor loads R1, R2, and no symmetric pairs declared; M1 and M2 a
    mirrored pair if `mirrored`."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="a", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="b", g="inn", s="t", b="vss")
    netlist.add("M3", nmos, d="x", g="bias", s="a", b="vss")
    netlist.add("M4", nmos, d="y", g="bias", s="b", b="vss")
    netlist.add("R1", resistor, a="vdd", b="x", body="vss")
    netlist.add("R2", resistor, a="vdd", b="y", body="vss")
    if mirrored:
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
    ports = [inp("inp"), inp("inn"), inp("bias"), out("x"), out("y")]
    return netlist.build("cascoded", [*ports, supply("vdd"), ground("vss")])


def _differential(
    pdk: pdk_lib.Pdk,
    load: bool,
    pairs: bool,
    mirrored: bool = False,
    grouped: bool = False,
) -> Block:
    """A differential pair M1, M2 on tail M0, declared a symmetric pair if
    `pairs`; with a current mirror load M3, M4 if `load`, which makes the
    circuit asymmetric (M3 is its diode), and with the pair and the load
    declared mirrored pairs if `mirrored`, or match groups of two if
    `grouped`."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="x", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="y", g="inn", s="t", b="vss")
    if load:
        netlist.add("M3", nmos, d="x", g="x", s="vss", b="vss")
        netlist.add("M4", nmos, d="y", g="x", s="vss", b="vss")
    if pairs:
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    if mirrored:
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
        netlist.add_intents(Mirrored(("M3", "M4")), ParasiticSymmetry())
    if grouped:
        netlist.add_intents(
            *precise_match(
                (
                    "M1",
                    "M2",
                )
            )
        )
        netlist.add_intents(
            *moderate_match(
                (
                    "M3",
                    "M4",
                )
            )
        )
    ports = [inp("inp"), inp("inn"), inp("bias"), out("y"), ground("vss")]
    return netlist.build("differential", ports + ([] if load else [out("x")]))


class PairsTest(unittest.TestCase):
    """A picture with an axis mirrors the schematic's symmetric and mirrored
    pairs, and the schematic declares the pairs that it mirrors."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def _rows(
        self,
        picture: str,
        load: bool = False,
        pairs: bool = True,
        mirrored: bool = False,
    ) -> None:
        block = _differential(self.pdk, load, pairs, mirrored)
        Layout(block, self.pdk).rows(stack("core", rows=(*_rows(picture),)))

    def test_pairs_mirrored(self) -> None:
        self._rows("M1 | M2\nM0 | M0\ntap vss")

    def test_pictures_without_an_axis_are_not_checked(self) -> None:
        """Such as a common centroid row."""
        self._rows("M1 M2 M2 M1\nM0\ntap vss")

    def test_a_pair_must_be_mirrored(self) -> None:
        with self.assertRaisesRegex(
            LayoutError,
            "line 1: the schematic pairs M1 with M2, but M1 is in no row with an axis",
        ):
            self._rows("M1 M2\nM0 | M0\ntap vss")

    def test_a_paired_device_is_not_on_the_axis(self) -> None:
        with self.assertRaisesRegex(
            LayoutError, "line 1: M1 is on the axis, but the schematic pairs it with M2"
        ):
            self._rows("M1 M2 | M2 M1\nM0 | M0\ntap vss")

    def test_a_paired_device_is_mirrored_to_its_pair(self) -> None:
        with self.assertRaisesRegex(
            LayoutError,
            "line 1: M1 is mirrored to M0, but the schematic pairs it with M2",
        ):
            self._rows("M1 | M0\nM2\ntap vss")

    def test_rows_in_groups_are_checked_as_the_cells_rows(self) -> None:
        """A pair mirrored in a group passes; one that a group draws in a
        row without an axis is named by that row's line."""
        block = _differential(self.pdk, False, True, False)
        Layout(block, self.pdk).rows(
            stack(
                "core",
                rows=(
                    group(name="pair", rows=("M1 | M2",)),
                    "M0 | M0",
                    tap("vss"),
                ),
            )
        )
        line = _line(3)
        with self.assertRaises(LayoutError) as raised:
            Layout(block, self.pdk).rows(
                stack(
                    "core",
                    rows=(
                        group(name="pair", rows=("M1 M2",)),
                        "M0 | M0",
                        tap("vss"),
                    ),
                )
            )
        self.assertIn(
            f"layout_test.py:{line + 3}: the schematic pairs M1 with M2, but M1 is in "
            "no row with an axis",
            str(raised.exception),
        )

    def test_a_problem_names_the_line_of_its_row(self) -> None:
        """Of the row that the device is first in, which a blank line or a
        comment above puts on a line other than its index among the rows
        plus one, and which isn't the first row."""
        cases = {
            "tap vss\n\nM1 M2\nM0 | M0": (
                "line 3: the schematic pairs M1 with M2, but M1 is in no row "
                "with an axis; line 3: the schematic pairs M2 with M1, but M2 "
                "is in no row with an axis"
            ),
            "# the tail\nM0 | M0\n\nM1 M2 | M2 M1\ntap vss": (
                "line 4: M1 is on the axis, but the schematic pairs it with M2; "
                "line 4: M2 is on the axis, but the schematic pairs it with M1"
            ),
            "tap vss\n# M1 mirrored to the tail\nM1 | M0\nM2": (
                "line 3: M1 is mirrored to M0, but the schematic pairs it with "
                "M2; line 4: the schematic pairs M2 with M1, but M2 is in no row "
                "with an axis"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(picture=picture):
                with self.assertRaisesRegex(LayoutError, f": {re.escape(message)}$"):
                    self._rows(picture)

    def test_a_symmetry_must_be_declared(self) -> None:
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), which is a symmetry of the "
            "circuit: declare them as symmetric pairs in the schematic",
        ):
            self._rows("M1 | M2\nM0 | M0\ntap vss", pairs=False)

    def test_a_symmetry_with_parts_drawn_elsewhere(self) -> None:
        """The loads aren't in the picture, but the pair's mirror image needs
        them paired too."""
        block = _resistor_loaded(self.pdk, mirrored_bias=False)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), which with \(R1, R2\) is a "
            "symmetry of the circuit: declare them",
        ):
            Layout(block, self.pdk).rows(
                stack("core", rows=(*_rows("M1 | M2\nM0 | M0\ntap vss"),))
            )

    def test_a_symmetry_beside_a_pair_mirrored_for_matching(self) -> None:
        """The bias's current mirror is mirrored only to match it, which
        doesn't make the differential pair any less a symmetry."""
        block = _resistor_loaded(self.pdk, mirrored_bias=True)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), which with \(R1, R2\) is a "
            r"symmetry of the circuit: declare them as symmetric pairs in the "
            r"schematic; add ParasiticSymmetry\(\) to require equal parasitics$",
        ):
            Layout(block, self.pdk).rows(
                stack("core", rows=(*_rows("M1 | M2\nM5 | M6\ntap vss"),))
            )

    def test_a_mirrored_pair_that_is_a_symmetry(self) -> None:
        """A pair declared mirrored, but which is a symmetry with the
        cascodes that the rows mirror and the loads drawn elsewhere,
        must be declared symmetric, so that validation checks it. (With the
        cascodes their own mirror images, validation finds no symmetry.)"""
        layout = Layout(_cascoded(self.pdk, mirrored=True), self.pdk)
        with self.assertRaisesRegex(
            rows_lib.RowsError,
            r"^the rows mirror \(M1, M2\), \(M3, M4\), which with \(R1, R2\) "
            "is a symmetry of the circuit: declare them as symmetric pairs in "
            "the schematic, not as mirrored ones",
        ):
            layout._check_pairs(_rows("M3 | M4\nM1 | M2\nM0 | M0\ntap vss"))

    def test_rows_without_an_axis_are_their_own_mirror_images(self) -> None:
        """The cascodes' common centroid row isn't mirrored, so they are no
        pairs, and neither, then, are M1 and M2 a symmetric pair: the
        picture mirrors them only to match them."""
        picture = _rows("M3 M4 M4 M3\nM1 | M2\nM0 | M0\ntap vss")
        Layout(_cascoded(self.pdk, mirrored=True), self.pdk)._check_pairs(picture)
        layout = Layout(_cascoded(self.pdk, mirrored=False), self.pdk)
        with self.assertRaisesRegex(
            rows_lib.RowsError,
            r"^the rows mirror \(M1, M2\), which the schematic neither "
            "pairs nor mirrors",
        ):
            layout._check_pairs(picture)

    def test_mirrored_for_matching_only(self) -> None:
        """A current mirror load makes the circuit asymmetric, so it can't
        declare symmetric pairs, but its layout still mirrors the load and
        the pair, to match them: they are mirrored pairs."""
        picture = "M3 | M4\nM1 | M2\nM0 | M0\ntap vss"
        self._rows(picture, load=True, pairs=False, mirrored=True)

    def test_mirrored_pairs_are_declared(self) -> None:
        """Pairs that a picture mirrors but that are no symmetry must be
        declared mirrored, so that what can be checked of them is."""
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), \(M3, M4\), which the schematic "
            "neither pairs nor mirrors, and which are no symmetry of the "
            "circuit: declare them as mirrored pairs",
        ):
            self._rows("M3 | M4\nM1 | M2\nM0 | M0\ntap vss", load=True, pairs=False)

    def test_match_groups_are_no_mirrored_pairs(self) -> None:
        """A match group of two says only that its parts must be matched,
        however the layout arranges them, so a picture that mirrors them
        must still have them declared as mirrored pairs."""
        block = _differential(self.pdk, load=True, pairs=False, grouped=True)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), \(M3, M4\), which the schematic "
            "neither pairs nor mirrors, and which are no symmetry of the "
            "circuit: declare them as mirrored pairs",
        ):
            Layout(block, self.pdk).rows(
                stack("core", rows=(*_rows("M3 | M4\nM1 | M2\nM0 | M0\ntap vss"),))
            )

    def test_a_mirrored_pair_must_be_mirrored(self) -> None:
        cases = {
            "M3 M4\nM1 | M2\nM0 | M0\ntap vss": (
                "line 1: the schematic mirrors M3 with M4, but M3 is in no row "
                "with an axis"
            ),
            "M3 M4 | M4 M3\nM1 | M2\nM0 | M0\ntap vss": (
                "line 1: M3 is on the axis, but the schematic mirrors it with M4"
            ),
            "M3 | M1\nM4 | M2\nM0 | M0\ntap vss": (
                "line 1: M1 is mirrored to M3, but the schematic mirrors it with M2"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(picture=picture):
                with self.assertRaisesRegex(LayoutError, message):
                    self._rows(picture, load=True, pairs=False, mirrored=True)


class FinishTest(unittest.TestCase):
    """What `finish` checks, each on a layout that is wrong in one way."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = Layout(inverter(units.um(1), self.pdk), self.pdk)

    def _fails(self, *messages: str) -> str:
        with self.assertRaises(LayoutError) as caught:
            self.layout.finish()
        text = str(caught.exception)
        for message in messages:
            self.assertRegex(text, message)
        self.assertFalse(self.layout.cell.frozen)
        return text

    def test_every_device_and_port(self) -> None:
        self.layout.rows(stack("core", rows=(*_rows("MN\ntap vss"),)))
        text = self._fails(
            "port vdd has no pin",
            "MP has 1 fingers in the schematic but 0 in the layout",
        )
        # The block's name first, and the rows' description last.
        self.assertTrue(text.startswith(f"{self.layout.schematic.name}:\n  "), text)
        self.assertTrue(text.endswith(f"\n\nRows:\n{self.layout.describe()}"), text)

    def test_one_set_of_rows(self) -> None:
        """From items or a plan, once: a plan that `plan` makes draws
        nothing."""
        plan = self.layout.plan(
            stack(
                "core",
                rows=(
                    tap("vdd"),
                    "MP",
                ),
            )
        ).placement
        self.layout.rows(
            stack(
                "core",
                rows=(
                    "MN",
                    tap("vss"),
                ),
            )
        )
        for again in (stack("again", rows=(tap("vdd"), "MP")), plan):
            with self.subTest(again=again):
                with self.assertRaisesRegex(
                    LayoutError,
                    f"^{self.layout.schematic.name}: rows draws one set of rows per "
                    "cell, at the origin; put every row in one plan$",
                ):
                    self.layout.rows(again)

    def test_dummies_are_reported_in_the_cell(self) -> None:
        """The rows' dummies, as `dummies` gives them, each named in the
        cell by a number that the module's devices and instances don't
        have as a name; a block without them reports none. The inverter's
        rows end on their bulks (MP's source, vdd) and on y."""
        layout = Layout(inverter(units.um(1), self.pdk), self.pdk)
        layout.rows(
            stack(
                "core",
                rows=(
                    tap("vdd"),
                    row("MP", dummies=1),
                    "MN",
                    tap("vss"),
                ),
            )
        )
        self.assertEqual(
            sorted((m.d, m.g, m.fingers) for m in layout.dummies),
            [("vdd", "vdd", 1), ("y", "vdd", 1)],
        )
        cell = layout.finish()
        self.assertEqual([d.name for d in cell.dummies], ["dummy1", "dummy2"])
        self.assertEqual([d.mosfet for d in cell.dummies], layout.dummies)
        netlist = Netlist()
        core = self.pdk.device_class("core")
        nmos = core.nmos(w=1000, l=core.min_length_nm)
        netlist.add("dummy1", nmos, d="y", g="a", s="vss", b="vss")
        netlist.add("dummy3", nmos, d="y", g="a", s="vss", b="vss")
        named = netlist.build("named", [inp("a"), out("y"), ground("vss")])
        layout = Layout(named, self.pdk)
        layout.rows(
            stack(
                "core",
                rows=(
                    row("dummy1 dummy3", dummies=1),
                    tap("vss"),
                ),
            )
        )
        # The row ends on y at both ends, so its two dummies are one entry.
        self.assertEqual([d.name for d in layout.finish().dummies], ["dummy2"])
        self.layout.rows(stack("core", rows=(*_rows(_INVERTER),)))
        self.assertFalse(self.layout.finish().dummies)

    def test_short(self) -> None:
        self.layout.rows(stack("core", rows=(*_rows(_INVERTER),)))
        self.layout.add("m2", Rect(100_000, 0, 101_000, 1000), "a")
        self.layout.add("m2", Rect(101_000, 0, 102_000, 1000), "y")
        self._fails(
            re.escape(
                "a and y are shorted: m2 (100, 0)-(101, 1) um (a) touches "
                "m2 (101, 0)-(102, 1) um (y)"
            ),
        )

    def test_open(self) -> None:
        self.layout.rows(stack("core", rows=(*_rows(_INVERTER),)))
        self.layout.add("m1", Rect(100_000, 0, 101_000, 1000), "a")
        self._fails(
            re.escape("a is in 2 unconnected pieces, e.g. at "),
            re.escape("m1 (100, 0)-(101, 1) um"),
        )

    def test_pins_are_on_shapes_of_their_net(self) -> None:
        self.layout.rows(stack("core", rows=(*_rows(_INVERTER),)))
        (y,) = [pin for pin in self.layout.cell.pins if pin.net == "y"]
        self.layout.pin("a", "m3", y.rect)
        self._fails(re.escape(f"pin a at m3 {y.rect} is not on a shape of its net"))

    def test_shapes_are_on_the_grid(self) -> None:
        self.layout.rows(stack("core", rows=(*_rows(_INVERTER),)))
        self.layout.add("m2", Rect(100_000, 0, 101_002, 1000), "a")
        self._fails(re.escape("off the 5 nm grid: m2 (100, 0)-(101.002, 1) um (a)"))

    def test_blocks_are_placed_on_the_grid(self) -> None:
        layout = Layout(two(units.um(2), self.pdk), self.pdk)
        x1 = layout.instance("X1", inverter_layout)
        x2 = layout.instance("X2", inverter_layout)
        x2.place(left=x1.bbox.x1 + 2003, bottom=x1.bbox.y0)
        with self.assertRaisesRegex(
            LayoutError, rf"off the 5 nm grid: X2 at \({x2.transform.x / 1000:g}, "
        ):
            layout.finish()

    def test_nets_of_blocks_are_named_as_in_the_parent(self) -> None:
        layout = Layout(two(units.um(2), self.pdk), self.pdk)
        _place_two(layout)
        x1 = layout.cell.instances[0]
        layout.add("m3", x1.pin("a").rect, "vdd")
        with self.assertRaisesRegex(LayoutError, "a and vdd are shorted: m3"):
            layout.finish()


class ShapesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = Layout(inverter(units.um(1), self.pdk), self.pdk)

    def test_add_checks_layers_and_nets(self) -> None:
        with self.assertRaisesRegex(LayoutError, "gf180mcuD has no layer 'li'"):
            self.layout.add("li", Rect(0, 0, 100, 100), "a")
        with self.assertRaisesRegex(LayoutError, r"inverter_\w+ has no net 'b'"):
            self.layout.add("m1", Rect(0, 0, 100, 100), "b")
        self.layout.add("nwell", Rect(0, 0, 1000, 1000))
        self.assertEqual(len(self.layout.cell.shapes), 1)

    def test_via_draws_a_stack(self) -> None:
        self.layout.via("a", 1000, 2000, "m1", "m3")
        layers = sorted((s.layer, s.net) for s in self.layout.cell.shapes)
        self.assertEqual(
            layers,
            [("m1", "a"), ("m2", "a"), ("m3", "a"), ("via1", "a"), ("via2", "a")],
        )
        for shape in self.layout.cell.shapes:
            self.assertEqual((shape.rect.cx, shape.rect.cy), (1000, 2000), shape)
        with self.assertRaisesRegex(
            LayoutError, "gf180mcuD has no way from m3 up to m1"
        ):
            self.layout.via("a", 0, 0, "m3", "m1")
        with self.assertRaisesRegex(LayoutError, "has no net 'b'"):
            self.layout.via("b", 0, 0, "m1", "m2")

    def test_via_pads_landed_on_wires_and_turned(self) -> None:
        """Pads on wires needn't have the metal's minimum area, and can be
        turned to run along the wires."""
        self.layout.via(
            "a", 0, 0, "m1", "m2", horizontal={"m2": False}, landed=("m1", "m2")
        )
        pads = {s.layer: s.rect for s in self.layout.cell.shapes}
        tech = self.layout.tech
        for layer in ("m1", "m2"):
            self.assertLess(pads[layer].area, tech.area(layer), layer)
        self.assertGreater(pads["m2"].height, pads["m2"].width)

    def test_substrate_tap(self) -> None:
        rail = self.layout.substrate_tap("vss", 0, 2000, 500)
        shapes = self.layout.cell.shapes
        self.assertEqual(min(s.rect.y0 for s in shapes), 500)
        self.assertLessEqual(
            {"tap", "pplus", "contact", "m1"}, {s.layer for s in shapes}
        )
        self.assertEqual((rail.layer, rail.net), ("m1", "vss"))
        self.assertTrue(
            any(s.layer == "m1" and s.rect.contains(rail.rect) for s in shapes)
        )
        self.assertEqual(connectivity.check(shapes, self.layout.tech), [])
        with self.assertRaisesRegex(LayoutError, "has no net 'sub'"):
            self.layout.substrate_tap("sub", 0, 2000, 0)

    def test_fill_exclusion(self) -> None:
        """GF180MCU's fill exclusion is NDMY; SKY130 has none."""
        self.layout.exclude_fill(Rect(0, 0, 50000, 50000))
        self.assertEqual(
            [(s.layer, s.rect) for s in self.layout.cell.shapes],
            [("ndmy", Rect(0, 0, 50000, 50000))],
        )
        sky130 = pdk_lib.load("sky130A")
        other = Layout(inverter(units.um(1), sky130), sky130)
        other.exclude_fill(Rect(0, 0, 50000, 50000))
        self.assertEqual(other.cell.shapes, [])

    def test_pins_are_ports_on_metal(self) -> None:
        with self.assertRaisesRegex(LayoutError, r"inverter_\w+ has no port 'x'"):
            self.layout.pin("x", "m1", Rect(0, 0, 100, 100))
        with self.assertRaisesRegex(
            LayoutError, "gf180mcuD has no pin layer for 'poly'"
        ):
            self.layout.pin("a", "poly", Rect(0, 0, 100, 100))
        self.layout.pin("a", "m2", Rect(0, 0, 100, 100))
        self.assertEqual(self.layout.cell.pins, [Pin("a", "m2", Rect(0, 0, 100, 100))])


class PassivesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_resistors_are_named_once(self) -> None:
        layout = Layout(_resistors(self.pdk, "vss", "vss"), self.pdk)
        with self.assertRaisesRegex(
            LayoutError, "^R1 named more than once; resistors draws each multiplier"
        ):
            layout.resistors("R0", "R1", "R1")

    def test_the_substrate_is_one_net(self) -> None:
        """Each row of resistors has a substrate tap for their body, so
        resistors with different body nets short them."""
        layout = Layout(_resistors(self.pdk, "vdd", "vss"), self.pdk)
        r0 = layout.resistors("R0")
        r1 = layout.resistors("R1")
        r1.place(left=r0.bbox.x1 + 10_000, bottom=r0.bbox.y0)
        for k, r in enumerate((r0, r1)):
            for terminal in ("a", "b", "body"):
                shape = r.terminal(f"R{k}", terminal)
                layout.pin(shape.net, shape.layer, shape.rect)
        with self.assertRaisesRegex(
            LayoutError, "vdd and vss are shorted through the substrate"
        ):
            layout.finish()


class HierarchyTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_blocks_are_placed_cells(self) -> None:
        cell = _two_layout()(units.um(2), self.pdk)
        self.assertEqual(cell.name, two(units.um(2), self.pdk).name)
        self.assertEqual(
            sorted(instance.cell.name for instance in cell.instances),
            sorted(inverter(units.um(w), self.pdk).name for w in (1, 2)),
        )
        for instance in cell.instances:
            self.assertEqual(instance.cell.instances, [])
            self.assertEqual(
                sorted({pin.net for pin in instance.cell.pins}),
                ["a", "vdd", "vss", "y"],
            )
        self.assertEqual(
            sorted({pin.net for pin in cell.pins}), ["a", "vdd", "vss", "y1", "y2"]
        )
        self.assertEqual(len(cell.library(self.pdk.name).cells), 3)

    def test_connect_joins_blocks_side_by_side(self) -> None:
        cell = _two_layout()(units.um(2), self.pdk)
        box = cell.bbox
        trunks = {}
        for net in ("a", "y1", "y2", "vdd", "vss"):
            # A port's wire spans the cell, and is its pin.
            (trunk,) = [p.rect for p in cell.pins if p.net == net and p.layer == "m4"]
            trunks[net] = trunk
            with self.subTest(net):
                self.assertEqual((trunk.x0, trunk.x1), (box.x0, box.x1))
                self.assertIn(Shape("m4", trunk, net), cell.shapes)
        # A via down to each block's pin of the net.
        vias = sorted(
            (s.rect.cx, s.rect.cy)
            for s in cell.shapes
            if s.layer == "via3" and s.net == "a"
        )
        pins = sorted((i.pin("a").rect.cx, trunks["a"].cy) for i in cell.instances)
        self.assertEqual(vias, pins)
        # The wires are apart.
        ys = sorted(trunk.cy for trunk in trunks.values())
        width = trunks["a"].height
        for low, high in zip(ys, ys[1:]):
            self.assertGreaterEqual(high - low, width + 280)

    def test_connect_needs_pins_that_overlap_vertically(self) -> None:
        layout = Layout(two(units.um(2), self.pdk), self.pdk)
        with self.assertRaisesRegex(LayoutError, "no placed block has a pin on a"):
            layout.connect("a")
        with self.assertRaisesRegex(
            LayoutError, "the pins of a don't overlap vertically"
        ):
            _place_two(layout, beside=False)

    def test_a_module_has_one_cell(self) -> None:
        # Parameters that differ only in how they are written make the same
        # module, so both instances place one cell.
        cell = _two_layout()(units_pb2.Length(nm=1000), self.pdk)
        first, second = cell.instances
        self.assertIs(first.cell, second.cell)

    def test_a_module_has_one_layout(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                parent = Layout(two(units.um(1), pdk), pdk)
                _place_two(parent, other_inverter_layout)
                with self.assertRaisesRegex(
                    LayoutError, "two different cells are named inverter_"
                ):
                    parent.finish()

    def test_independent_hierarchies_may_choose_different_layouts(self) -> None:
        first_layout = _two_layout()
        second_layout = _two_layout(other_inverter_layout)
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                params = units.um(2)
                first = first_layout(params, pdk)
                first_library = first.library(name)
                second = second_layout(params, pdk)
                self.assertEqual(first.name, second.name)
                self.assertNotEqual(first.fingerprint(), second.fingerprint())
                self.assertIs(first_layout(params, pdk), first)
                self.assertIs(second_layout(params, pdk), second)
                self.assertIs(first.instances[1].cell, inverter_layout(params, pdk))
                self.assertIs(
                    second.instances[1].cell, other_inverter_layout(params, pdk)
                )
                self.assertEqual(first.library(name), first_library)
                self.assertEqual(len(second.library(name).cells), 3)

    def test_layout_conflicts_across_hierarchy_levels_fail_at_finish(self) -> None:
        @generator(parameters=units_pb2.Length, ports=_PORTS)
        def nested(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
            netlist.add("X1", two(p, pdk), a="a", y1="y", y2="y", vdd="vdd", vss="vss")
            netlist.add("X2", inverter(p, pdk), a="a", y="y", vdd="vdd", vss="vss")

        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                parent = Layout(nested(units.um(2), pdk), pdk)
                parent.instance("X1", _two_layout())
                parent.instance("X2", other_inverter_layout)
                with self.assertRaisesRegex(
                    LayoutError, "two different cells are named inverter_"
                ):
                    parent.finish()

    def test_a_failed_hierarchy_does_not_restrict_later_layouts(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                with self.assertRaisesRegex(
                    LayoutError, "two different cells are named inverter_"
                ):
                    _two_layout(other_inverter_layout)(units.um(1), pdk)
                cell = _two_layout(other_inverter_layout)(units.um(2), pdk)
                self.assertEqual(len(cell.library(name).cells), 3)

    def test_blocks_need_their_layout_generator(self) -> None:
        @layout(schematic=nfet)
        def nfet_layout(p: NoParameters, layout: Layout) -> None:
            raise AssertionError("not called")

        def wrong_layout(p: units_pb2.Length, layout: Layout) -> None:
            layout.instance("X1", nfet_layout)

        with self.assertRaisesRegex(
            LayoutError, "X1 is made by inverter, but nfet_layout lays out nfet"
        ):
            layout(schematic=two)(wrong_layout)(units.um(3), self.pdk)

    def test_every_instance_is_placed_once(self) -> None:
        partial = Layout(two(units.um(4), self.pdk), self.pdk)
        partial.instance("X1", inverter_layout)
        with self.assertRaisesRegex(LayoutError, "X1 is placed more than once"):
            partial.instance("X1", inverter_layout)
        with self.assertRaisesRegex(
            LayoutError, r"instance X2 is not placed \(with Layout.instance\)"
        ):
            partial.finish()

    def test_instances_are_blocks_made_by_generators(self) -> None:
        with self.assertRaisesRegex(LayoutError, "has no instance 'M1'"):
            Layout(inverter(units.um(1), self.pdk), self.pdk).instance(
                "M1", inverter_layout
            )
        netlist = Netlist()
        netlist.add(
            "X1", _handmade_inverter(self.pdk), a="a", y="y", vdd="vdd", vss="vss"
        )
        handmade = netlist.build("handmade", _PORTS)
        with self.assertRaisesRegex(LayoutError, "not made by a schematic generator"):
            Layout(handmade, self.pdk).instance("X1", inverter_layout)


class GeneratorTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_layouts_are_cached(self) -> None:
        cell = inverter_layout(units.um(1), self.pdk)
        self.assertIs(inverter_layout(units.um(1), self.pdk), cell)
        self.assertIsNot(inverter_layout(units.um(1), pdk_lib.load("sky130A")), cell)
        self.assertIsNot(inverter_layout(units.um(2), self.pdk), cell)
        # The same circuit from parameters written differently: a cell of
        # its own, with the same shapes.
        same = inverter_layout(units_pb2.Length(nm=1000), self.pdk)
        self.assertIsNot(same, cell)
        self.assertEqual(same.fingerprint(), cell.fingerprint())

    def test_drawing_is_a_phase_of_an_action(self) -> None:
        # Where a timeout's file of phases is given (tools/python/phases.py),
        # drawing a layout records its start and end there, once: a cached
        # cell draws nothing.
        with tempfile.TemporaryDirectory() as directory:
            recorded = Path(directory) / "phases"
            with mock.patch.dict(os.environ, {phases.ENVIRONMENT: str(recorded)}):
                inverter_layout(units.um(3), self.pdk)
                inverter_layout(units.um(3), self.pdk)
            lines = recorded.read_text().splitlines()
        name = f"drawing the layout of {inverter_layout.name} on gf180mcuD"
        self.assertEqual([line.split(" ", 1)[1] for line in lines], [name, name])
        self.assertEqual([line[0] for line in lines], ["+", "-"])

    def test_errors_of_cells_name_the_generator(self) -> None:
        def missing_pin_layout(p: units_pb2.Length, layout: Layout) -> None:
            layout.instance("X1", inverter_layout).pin("z")

        with self.assertRaisesRegex(
            LayoutError, r"missing_pin_layout: X1 \(inverter_\w+\) has 0 pins of 'z'"
        ):
            layout(schematic=two)(missing_pin_layout)(units.um(1), self.pdk)


class NativeRowsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        self.rows = (row("M1", name="device", sd="up"), tap("s", name="ground"))

    def test_native_rows_register_fingers_but_export_no_ports(self) -> None:
        native = self.layout.place_rows(*self.rows)
        self.assertEqual(self.layout.drawn, {"M1": 1})
        self.assertEqual(self.layout.plans, ())
        self.assertFalse(self.layout.cell.pins)
        self.assertEqual(tuple(self.layout.cell.shapes), native.shapes)
        with self.assertRaisesRegex(LayoutError, "port d, g, s has no pin"):
            self.layout.finish()
        self.assertIn("Native rows", self.layout.describe())

    def test_native_geometry_errors_use_the_layout_error_contract(self) -> None:
        core = self.pdk.device_class("core")
        netlist = Netlist()
        netlist.add(
            "M1", core.nmos(w=220, l=core.min_length_nm), d="d", g="g", s="s", b="s"
        )
        block = netlist.build("narrow", [inout("d"), inp("g"), ground("s")])
        for method in ("rows", "place_rows"):
            target = Layout(block, self.pdk)
            with self.assertRaisesRegex(
                LayoutError, "^narrow.*: fingers 220 nm wide are too narrow"
            ):
                getattr(target, method)(*self.rows)
            self.assertFalse(target.cell.shapes)
            self.assertFalse(target.drawn)

    def test_failed_placement_can_be_corrected(self) -> None:
        with self.assertRaisesRegex(LayoutError, "requires sd"):
            self.layout.place_rows(
                dataclasses.replace(self.rows[0], sd=None), self.rows[1]
            )
        self.assertFalse(self.layout.cell.shapes)
        self.assertFalse(self.layout.drawn)
        self.layout.place_rows(*self.rows)

    def test_one_rows_placement_per_cell_in_either_api(self) -> None:
        for first in ("rows", "place_rows"):
            for second in ("rows", "place_rows"):
                with self.subTest(first=first, second=second):
                    target = Layout(nfet(NoParameters(), self.pdk), self.pdk)
                    getattr(target, first)(*self.rows)
                    with self.assertRaisesRegex(LayoutError, "one set of rows"):
                        getattr(target, second)(*self.rows)

    def test_plan_and_group_cannot_silently_lose_routing_directives(self) -> None:
        for item in (stack("core", rows=self.rows), group(name="core", rows=self.rows)):
            with self.assertRaisesRegex(LayoutError, "only named row"):
                self.layout.place_rows(cast(Any, item))

    def test_native_rows_keep_schematic_pair_checks(self) -> None:
        picture = (
            row("M1 | M2", name="pair", sd="up"),
            row("M0 | M0", name="tail", sd="down"),
            tap("vss", name="ground"),
        )
        undeclared = Layout(_differential(self.pdk, load=False, pairs=False), self.pdk)
        with self.assertRaisesRegex(LayoutError, "schematic"):
            undeclared.place_rows(*picture)
        self.assertFalse(undeclared.cell.shapes)
        declared = Layout(_differential(self.pdk, load=False, pairs=True), self.pdk)
        declared.place_rows(*picture)
        self.assertEqual(declared.drawn, {"M0": 2, "M1": 2, "M2": 2})

    def test_native_dummy_check_survives_authored_routing(self) -> None:
        native = self.layout.place_rows(
            dataclasses.replace(self.rows[0], dummies=1), self.rows[1]
        )
        for net in ("d", "g", "s"):
            shape = next(s for s in native.shapes if s.layer == "m1" and s.net == net)
            self.layout.cell.pin(net, shape.layer, shape.rect)
        # A geometry edit loses one of the promised end fingers. Finish must
        # still check the declaration even though there is no routed Plan.
        channels = sorted(
            (s for s in self.layout.cell.shapes if s.layer == "diff" and not s.net),
            key=lambda s: s.rect.x0,
        )
        self.layout.cell.shapes.remove(channels[0])
        with self.assertRaisesRegex(LayoutError, "dummy|dummies"):
            self.layout.finish()


if __name__ == "__main__":
    unittest.main()
