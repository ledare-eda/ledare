"""Tests the checks of the rows' techniques from the drawn cell
(`techniques`): where each pair of nets that cross the axis crosses, on
rows drawn with their crossings in each channel, and on plans and shapes
changed to break it; the dummies at the rows' ends, on rows drawn with
them and without; the columns kept off a clear group's span, on rows
drawn with them kept off and not, with one clear group and two, a
column over the span's diffusion beside the gates, and a column that a
block draws over the rows; and that `Layout.finish` runs them."""

from __future__ import annotations

import dataclasses
import unittest
from collections.abc import Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import techniques
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, crossing, group
from ic.ledare.layout.rows import drawing, generating, routing, testing, validating
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.drawing import DrawnRows
from ic.ledare.layout.rows.plan import (
    Columns,
    Group,
    Item,
    PartialRow,
    Plan,
    Stack,
    Taps,
    Transistors,
    grouped,
    stack,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout, supply


def _quad(tech: Tech, k: int) -> DrawnRows:
    """`testing.QUAD` drawn with its inputs crossing in channel `k`, and its
    outputs in channel 0."""
    picture, devices, ports = testing.pictures(tech.pdk)["quad"]
    rows = list(testing.rows_of(picture))
    items = [*rows[:k], crossing("i1"), *rows[k:]]
    plan = generating._complete_rows(tech, items, devices, ports)
    return drawing.draw(tech, Plan(placement=plan), devices, ports)


class CrossingsTest(unittest.TestCase):
    """Each pair crosses the axis in the channel that the plan states."""

    def test_crossing_styles_are_checked_from_shapes(self) -> None:
        for name in testing.PDKS:
            tech = testing.tech(name)
            picture, devices, ports = testing.pictures(tech.pdk)["quad"]
            for channel in (0, 3, 6):
                for style in ("four_tracks", "two_tracks"):
                    with self.subTest(name, channel=channel, style=style):
                        items: list[PartialRow] = list(testing.rows_of(picture))
                        items.insert(channel, crossing("i1", style=style))
                        plan = generating._complete_rows(tech, items, devices, ports)
                        drawn = drawing.draw(tech, Plan(placement=plan), devices, ports)
                        self.assertEqual(
                            techniques.misplaced(drawn.shapes, drawn.bbox, plan), []
                        )
                        wrong = plan.crossing(
                            "i1",
                            style="two_tracks"
                            if style == "four_tracks"
                            else "four_tracks",
                        )
                        problems = techniques.misplaced(drawn.shapes, drawn.bbox, wrong)
                        self.assertTrue(problems)
                        self.assertTrue(all("pattern" in p for p in problems), problems)

    def test_rows_cross_in_their_plans_channels(self) -> None:
        for name in testing.PDKS:
            tech = testing.tech(name)
            for k in range(7):
                with self.subTest(name, channel=k):
                    drawn = _quad(tech, k)
                    self.assertEqual(
                        [c.channel for c in drawn.plan.placement.crossings],
                        [k, 0] if k else [0, 0],
                    )
                    self.assertEqual(
                        len(techniques.bands(drawn.shapes, drawn.bbox)),
                        len(drawn.plan.placement.rows),
                    )
                    self.assertEqual(
                        techniques.misplaced(
                            drawn.shapes, drawn.bbox, drawn.plan.placement
                        ),
                        [],
                    )

    def test_a_crossing_elsewhere_than_its_plan_says(self) -> None:
        """The inputs drawn crossing above the rows, against a plan that
        says between the quad's rows; and a pair that doesn't cross."""
        crossing = 'Crossing("i1", "i2", style="four_tracks", pins="one", channel=3)'
        for name in testing.PDKS:
            tech = testing.tech(name)
            drawn = _quad(tech, 3)
            top = _quad(tech, 0)
            between = f"channels[3], from y = {_channel(top, 3)} um"
            self.assertEqual(
                techniques.misplaced(top.shapes, top.bbox, drawn.plan.placement),
                [
                    f"{net} has no m2 across the axis, at x = 0, in {between}, "
                    f"where {crossing} crosses it"
                    for net in ("i1", "i2")
                ],
            )
            kept = [
                s
                for s in drawn.shapes
                if not (s.net == "i2" and s.layer == "m2" and s.rect.x0 < 0 < s.rect.x1)
            ]
            self.assertEqual(
                techniques.misplaced(kept, drawn.bbox, drawn.plan.placement),
                [
                    f"i2 has no m2 across the axis, at x = 0, in channels[3], from "
                    f"y = {_channel(drawn, 3)} um, where {crossing} crosses it"
                ],
            )

    def test_rows_that_the_cell_doesnt_have(self) -> None:
        tech = testing.tech("sky130A")
        drawn = _quad(tech, 3)
        plan = dataclasses.replace(
            drawn.plan.placement,
            rows=(*drawn.plan.placement.rows, Taps("vss", source=None)),
        )
        box = drawn.bbox
        self.assertEqual(
            techniques.misplaced(drawn.shapes, box, plan),
            [
                f"the rows' diffusion and taps are in 6 bands from y = "
                f"{box.y0 / 1000:g} to {box.y1 / 1000:g} um, but their plan has 7 "
                "rows, so the channels where its pairs cross the axis can't be "
                "found"
            ],
        )
        # Rows without crossings have nothing to find.
        plain = dataclasses.replace(plan, crossings=())
        self.assertEqual(techniques.misplaced(drawn.shapes, box, plain), [])

    def test_finish_checks_the_crossings(self) -> None:
        pdk = testing.tech("gf180mcuD").pdk
        _, devices, _ = testing.pictures(pdk)["quad"]
        netlist = Netlist()
        core = pdk.device_class("core")
        l = core.min_length_nm
        pair = core.nmos(w=2000, l=2 * l, fingers=2, multiplier=4)
        for device, d, g in (("M1", "o1", "i1"), ("M2", "o2", "i2")):
            netlist.add(device, pair, d=d, g=g, s="t", b="vss")
        for device, d in (("M3", "o1"), ("M4", "o2")):
            netlist.add(device, core.pmos(w=1000, l=l), d=d, g="b", s="vdd", b="vdd")
        netlist.add(
            "M0", core.nmos(w=2000, l=l, fingers=2), d="t", g="bias", s="vss", b="vss"
        )
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
        netlist.add_intents(Symmetric(("M3", "M4")), ParasiticSymmetry())
        nets = ("i1", "i2", "o1", "o2", "b", "bias")
        block = netlist.build(
            "quad_crossing",
            [*(inout(n) for n in nets), supply("vdd"), ground("vss")],
        )
        self.assertEqual(set(testing.devices(netlist)), set(devices))
        picture = testing.pictures(pdk)["quad"][0]
        rows = testing.rows_of(picture)
        items: list[Item] = [*rows[:3], crossing("i1"), *rows[3:]]
        layout = Layout(block, pdk)
        drawn = layout.rows(stack("core", rows=(*items,)))
        self.assertEqual(drawn.plan.placement.crossings[0].channel, 3)
        layout.finish()
        # The rows drawn from a plan whose inputs cross above them, which
        # `finish` checks against one that says between the quad's rows.
        layout = Layout(block, pdk)
        top = layout.plan(stack("core", rows=(*rows,))).placement
        drawn = layout.rows(top)
        layout._rows = dataclasses.replace(
            drawn, plan=drawn.plan.with_placement(top.crossing("i1", channel=3))
        )
        with self.assertRaisesRegex(
            LayoutError, r"i1 has no m2 across the axis, at x = 0, in channels\[3\]"
        ):
            layout.finish()


def _quad_with_dummies(tech: Tech, count: int) -> DrawnRows:
    """`testing.QUAD` drawn with `count` dummies at each end of each of its
    rows of transistors: the loads' row ends on their drains, o1 and o2
    (each load's source, vdd, is at the axis), the pair's rows on t and
    the tail's on vss, its bulk."""
    picture, devices, ports = testing.pictures(tech.pdk)["quad"]
    rows = [
        dataclasses.replace(r, dummies=count) if isinstance(r, Transistors) else r
        for r in testing.rows_of(picture)
    ]
    plan = generating._complete_rows(tech, rows, devices, ports)
    return drawing.draw(tech, Plan(placement=plan), devices, ports)


class DummiesTest(unittest.TestCase):
    """Each row has the dummies that the plan states at its ends."""

    def test_rows_have_their_plans_dummies(self) -> None:
        for name in testing.PDKS:
            tech = testing.tech(name)
            devices = testing.pictures(tech.pdk)["quad"][1]
            for count in (1, 2):
                with self.subTest(name, dummies=count):
                    drawn = _quad_with_dummies(tech, count)
                    self.assertEqual(
                        techniques.undummied(
                            drawn.shapes, drawn.bbox, drawn.plan.placement, devices
                        ),
                        [],
                    )

    def test_rows_without_the_dummies_that_their_plan_states(self) -> None:
        """Rows drawn without dummies, and with one at each end, against
        their plans with two: the outermost finger is the pair's, whose
        gate isn't the bulk, or the dummy's next one in, which is the end
        finger, whose sources and drains aren't on one net; and a dummy
        whose diffusion a gap parts from the end finger's."""
        tech = testing.tech("sky130A")
        devices = testing.pictures(tech.pdk)["quad"][1]
        plain = _quad_with_dummies(tech, 0)
        two = _quad_with_dummies(tech, 2)
        found = techniques.undummied(
            plain.shapes, plain.bbox, two.plan.placement, devices
        )
        self.assertEqual(len(found), 8)
        self.assertRegex(
            found[2],
            r'^rows\[2\], row\("M1 M2 \| M1 M2", sd="\w+", dummies=2\): at its left '
            r"end, the finger at x = -?[\d.]+ um has its gate on i1, not the bulk, "
            r"vss$",
        )
        one = _quad_with_dummies(tech, 1)
        found = techniques.undummied(one.shapes, one.bbox, two.plan.placement, devices)
        self.assertEqual(len(found), 8)
        self.assertRegex(
            found[2],
            r"at its left end, the finger at x = -?[\d.]+ um has its gate on i1, "
            "not the bulk, vss$",
        )
        # The left dummy of the pair's upper row a gap apart from its end
        # finger: its diffusion, and the region it shared, moved left.
        row = techniques.bands(two.shapes, two.bbox)[2]
        channels = sorted(
            s.rect.x0
            for s in two.shapes
            if s.layer == "diff" and not s.net and row[0] <= s.rect.y0 < row[1]
        )
        cut = channels[2] - 1
        moved = [
            dataclasses.replace(s, rect=s.rect.moved(-2000, 0))
            if s.layer in ("diff", "poly")
            and s.rect.x1 <= cut
            and s.rect.y0 < row[1]
            and s.rect.y1 > row[0]
            else s
            for s in two.shapes
        ]
        self.assertIn(
            "shares no diffusion with the end finger",
            " ".join(
                techniques.undummied(moved, two.bbox, two.plan.placement, devices)
            ),
        )

    def test_rows_with_more_dummies_than_their_plan_states(self) -> None:
        """Rows drawn with two dummies at each end against their plans with
        one, and with one against their plans without any: the finger next
        in from the stated dummies, or the outer finger, is a dummy, whose
        gate is the bulk, not the end device's."""
        tech = testing.tech("sky130A")
        devices = testing.pictures(tech.pdk)["quad"][1]
        two = _quad_with_dummies(tech, 2)
        one = _quad_with_dummies(tech, 1)
        found = techniques.undummied(two.shapes, two.bbox, one.plan.placement, devices)
        self.assertEqual(len(found), 8)
        self.assertRegex(
            found[2],
            r"^rows\[2\], .*dummies=1\): at its left end, the finger next in from "
            r"its 1 dummy, at x = -?[\d.]+ um, has its gate on vss and diffusion of t "
            r"beside it, so it isn't the end finger, M1's, with its gate on i1 and "
            r"diffusion of o1 and t beside it: the row has other than 1 dummy at that "
            r"end$",
        )
        plain = _quad_with_dummies(tech, 0)
        found = techniques.undummied(
            one.shapes, one.bbox, plain.plan.placement, devices
        )
        self.assertEqual(len(found), 8)
        self.assertRegex(
            found[3],
            r"^rows\[2\], .*sd=\"\w+\"\): at its right end, its outer finger, at "
            r"x = -?[\d.]+ um, has its gate on vss and diffusion of t beside it, so it "
            r"isn't the end finger, M2's, with its gate on i2 and diffusion of o2 and "
            r"t beside it: the row has other than 0 dummies at that end$",
        )
        # Without dummies, drawn and stated: each row's outer fingers are
        # its end devices'.
        self.assertEqual(
            techniques.undummied(
                plain.shapes, plain.bbox, plain.plan.placement, devices
            ),
            [],
        )

    def test_finish_checks_the_dummies(self) -> None:
        """A layout whose rows' plan says two dummies at each end, where
        the rows drew one."""
        pdk = testing.tech("gf180mcuD").pdk
        devices = testing.pictures(pdk)["quad"][1]
        netlist = Netlist()
        for name, m in devices.items():
            netlist.add(name, _part(pdk, m), d=m.d, g=m.g, s=m.s, b=m.b)
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
        netlist.add_intents(Symmetric(("M3", "M4")), ParasiticSymmetry())
        nets = ("i1", "i2", "o1", "o2", "b", "bias")
        block = netlist.build(
            "quad_dummies", [*(inout(n) for n in nets), supply("vdd"), ground("vss")]
        )
        picture = testing.pictures(pdk)["quad"][0]
        rows: list[Item] = [
            dataclasses.replace(r, dummies=1) if isinstance(r, Transistors) else r
            for r in testing.rows_of(picture)
        ]
        layout = Layout(block, pdk)
        drawn = layout.rows(stack("core", rows=(*rows,)))
        cell = layout.finish()
        self.assertEqual(sum(d.mosfet.fingers for d in cell.dummies), 8)
        self.assertEqual(
            [d.name for d in cell.dummies], [f"dummy{k}" for k in range(1, 5)]
        )
        layout = Layout(block, pdk)
        drawn = layout.rows(stack("core", rows=(*rows,)))
        twice = drawn.plan.placement._with_row_index(2, dummies=2)
        layout._rows = dataclasses.replace(drawn, plan=drawn.plan.with_placement(twice))
        with self.assertRaisesRegex(
            LayoutError, r"rows\[2\], .*dummies=2\): at its left end, the finger"
        ):
            layout.finish()


def _quad_clear(
    tech: Tech, columns: Columns, dummies: int = 0, load: Columns | None = None
) -> DrawnRows:
    """`testing.QUAD` drawn with its quad's two rows, with `dummies` at
    each end of each, in a group, pair, whose columns are `columns`; and,
    if `load` is given, the loads' row in a group, load, whose columns are
    `load`."""
    picture, devices, ports = testing.pictures(tech.pdk)["quad"]
    rows = testing.rows_of(picture)
    quad = tuple(
        dataclasses.replace(r, dummies=dummies) if isinstance(r, Transistors) else r
        for r in rows[2:4]
    )
    pair = Group("pair", quad, extent="shared", columns=columns)
    loads = (rows[1],)
    if load is not None:
        loads = (Group("load", loads, extent="shared", columns=load),)
    items = (rows[0], *loads, pair, *rows[4:])
    plan = generating._complete_rows(tech, items, devices, ports)
    return drawing.draw(tech, Plan(placement=plan), devices, ports)


class ClearTest(unittest.TestCase):
    """No m3 of another net crosses the span of a group whose columns are
    clear: its rows, and the extent of their diffusion."""

    maxDiff = None

    def test_a_clear_groups_rows_have_only_their_own_columns(self) -> None:
        """The quad kept clear, with no dummies and with one at each end of
        each row: the loads' gates' (b), the bias's and the supply's
        columns stand beside it, and its own cross it: the inputs', and on
        gf180mcuD the outputs' too. The check's span is the library's
        (`routing.keep_outs`)."""
        for name in testing.PDKS:
            for dummies in (0, 1):
                with self.subTest(name, dummies=dummies):
                    tech = testing.tech(name)
                    devices = testing.pictures(tech.pdk)["quad"][1]
                    drawn = _quad_clear(tech, "clear", dummies)
                    self.assertEqual(
                        techniques.uncleared(
                            drawn.shapes, drawn.bbox, drawn.plan.placement, devices
                        ),
                        [],
                    )
                    span = _span(tech, drawn, "pair")
                    own = {
                        s.net
                        for s in drawn.shapes
                        if s.layer == "m3" and s.rect.overlaps(span)
                    }
                    self.assertTrue({"i1", "i2"} <= own, own)
                    self.assertTrue(own <= {"i1", "i2", "o1", "o2", "t", "vss"}, own)

    def test_columns_of_other_nets_over_a_clear_group_are_named(self) -> None:
        """The quad drawn with its columns any, held to a plan that states
        them clear: the check names the nets whose m3 crosses its span, and
        the span, the library's (`routing.keep_outs`)."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.pictures(tech.pdk)["quad"][1]
                drawn = _quad_clear(tech, "any")
                clear = drawn.plan.placement._with_group_name("pair", columns="clear")
                found = techniques.uncleared(drawn.shapes, drawn.bbox, clear, devices)
                self.assertEqual(len(found), 1)
                span = _span(tech, drawn, "pair", clear)
                self.assertRegex(
                    found[0],
                    r'^rows\[2\], group\(name="pair", columns="clear", \.\.\.\): m3 of '
                    r"(\w+ and )*b( and \w+)* crosses its span, its rows' diffusion "
                    f"from x = {span.x0 / 1000:g} to {span.x1 / 1000:g} um and its "
                    f"rows from y = {span.y0 / 1000:g} to {span.y1 / 1000:g} um, "
                    "where only its own nets' columns may$",
                )
                # Without a clear group, nothing to check.
                self.assertEqual(
                    techniques.uncleared(
                        drawn.shapes, drawn.bbox, drawn.plan.placement, devices
                    ),
                    [],
                )

    def test_a_column_beside_the_gates_over_the_diffusion_is_named(self) -> None:
        """The quad kept clear, with a dummy at each end of each row, and an
        m3 column of bias, a column wide, over its rows' right end: past
        its devices' outermost fingers, over the end drain region and the
        dummy, but within its rows' diffusion, which clear keeps clear."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.pictures(tech.pdk)["quad"][1]
                drawn = _quad_clear(tech, "clear", dummies=1)
                span = _span(tech, drawn, "pair")
                fingers = _fingers_box(drawn, devices, ("M1", "M2"))
                width = dimensions(tech).column
                column = Rect(span.x1 - width, span.y0, span.x1, span.y1)
                self.assertLessEqual(fingers.x1, column.x0, (fingers, column))
                shapes = [*drawn.shapes, Shape("m3", column, "bias")]
                self.assertEqual(
                    techniques.uncleared(
                        shapes, drawn.bbox, drawn.plan.placement, devices
                    ),
                    [
                        'rows[2], group(name="pair", columns="clear", ...): m3 of '
                        "bias crosses its span, its rows' diffusion from x = "
                        f"{span.x0 / 1000:g} to {span.x1 / 1000:g} um and its rows "
                        f"from y = {span.y0 / 1000:g} to {span.y1 / 1000:g} um, "
                        "where only its own nets' columns may"
                    ],
                )
                # Beside the diffusion, the column is clear of it.
                beside = Rect(span.x1, span.y0, span.x1 + width, span.y1)
                shapes = [*drawn.shapes, Shape("m3", beside, "bias")]
                self.assertEqual(
                    techniques.uncleared(
                        shapes, drawn.bbox, drawn.plan.placement, devices
                    ),
                    [],
                )

    def test_each_clear_group_is_checked(self) -> None:
        """The loads' row and the quad, each in a group of its own, drawn
        with the loads' kept clear and the quad's columns any, and held to
        a plan that states both clear: the second group, the quad, is
        named, and the first, kept clear, isn't."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.pictures(tech.pdk)["quad"][1]
                drawn = _quad_clear(tech, "any", load="clear")
                self.assertEqual(
                    techniques.uncleared(
                        drawn.shapes, drawn.bbox, drawn.plan.placement, devices
                    ),
                    [],
                )
                both = drawn.plan.placement._with_group_name("pair", columns="clear")
                found = techniques.uncleared(drawn.shapes, drawn.bbox, both, devices)
                self.assertEqual(len(found), 1, found)
                self.assertTrue(
                    found[0].startswith('rows[2], group(name="pair", '), found
                )
                kept = _quad_clear(tech, "clear", load="clear")
                self.assertEqual(
                    techniques.uncleared(
                        kept.shapes, kept.bbox, kept.plan.placement, devices
                    ),
                    [],
                )

    def test_finish_checks_the_clear_groups(self) -> None:
        """A block's own m3 column of another net across a clear group's
        rows, drawn beside the rows' engine, which `finish` refuses; and
        the rows alone, which it takes."""
        pdk = testing.tech("sky130A").pdk
        block = _quad_block(pdk)
        rows = testing.rows_of(testing.pictures(pdk)["quad"][0])
        items: list[Item] = [
            *rows[:2],
            group(name="pair", columns="clear", rows=tuple(rows[2:4])),
            *rows[4:],
        ]
        layout = Layout(block, pdk)
        layout.rows(stack("core", rows=(*items,)))
        layout.finish()
        layout = Layout(block, pdk)
        drawn = layout.rows(stack("core", rows=(*items,)))
        layout.column("bias", 0)
        with self.assertRaisesRegex(
            LayoutError,
            r'rows\[2\], group\(name="pair", columns="clear", \.\.\.\): m3 of bias '
            "crosses its span",
        ):
            layout.finish()
        self.assertEqual(drawn.plan.placement.group("pair").columns, "clear")


def _span(tech: Tech, drawn: DrawnRows, name: str, plan: Stack | None = None) -> Rect:
    """The span of group `name` of `plan` (`drawn`'s own, if not given),
    `drawn` from `testing.QUAD`, kept clear: in x the library's
    (`routing.keep_outs`, from the rows as built), in y its rows' bands in
    `drawn`'s shapes."""
    plan = plan or drawn.plan.placement
    _, devices, ports = testing.pictures(tech.pdk)["quad"]
    valid = validating.checked(tech, plan, devices, ports)
    groups = grouped(plan.rows)
    (keep,) = [
        k for k in routing.keep_outs(groups, valid.rows, valid.built) if k.group == name
    ]
    (g,) = [g for g in groups if g.group.name == name]
    found = techniques.bands(drawn.shapes, drawn.bbox)
    return Rect(keep.x0, found[g.last][0], keep.x1, found[g.first][1])


def _fingers_box(
    drawn: DrawnRows, devices: Mapping[str, circuit_pb2.Mosfet], names: Sequence[str]
) -> Rect:
    """The box around the fingers of `names` among `drawn`'s shapes: the
    channels under their gates, between their sources and drains."""
    polys = [s for s in drawn.shapes if s.layer == "poly" and s.net]
    regions = [s for s in drawn.shapes if s.layer == "diff" and s.net]
    found = []
    for s in drawn.shapes:
        if s.layer != "diff" or s.net:
            continue
        gates = {p.net for p in polys if p.rect.overlaps(s.rect)}
        beside = {r.net for r in regions if r.rect.touches(s.rect)}
        for name in names:
            m = devices[name]
            if gates == {m.g} and beside == {m.d, m.s}:
                found.append(s.rect)
    return Rect.bounding(found)


def _quad_block(pdk: Pdk) -> Block:
    """`testing.QUAD`'s block: its devices, their pairs and its ports."""
    _, devices, _ = testing.pictures(pdk)["quad"]
    netlist = Netlist()
    for name, m in devices.items():
        netlist.add(name, _part(pdk, m), d=m.d, g=m.g, s=m.s, b=m.b)
    netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    netlist.add_intents(Symmetric(("M3", "M4")), ParasiticSymmetry())
    nets = ("i1", "i2", "o1", "o2", "b", "bias")
    return netlist.build(
        "quad_clear", [*(inout(n) for n in nets), supply("vdd"), ground("vss")]
    )


def _part(pdk: Pdk, m: circuit_pb2.Mosfet) -> Part:
    """A part of `m`'s size."""
    make = pdk.device_class("core").nmos
    if m.polarity == circuit_pb2.PMOS:
        make = pdk.device_class("core").pmos
    return make(
        w=m.finger_width_nm * m.fingers,
        l=m.length_nm,
        fingers=m.fingers,
        multiplier=m.multiplier,
    )


class ColumnsTest(unittest.TestCase):
    """What a shield's check reads as a column: a vertical strip of a net's
    metal, taller than a via's pad sized to the layer's minimum area, or
    joining two vias however short."""

    def test_a_wire_between_two_vias_is_a_column_however_short(self) -> None:
        # On sky130A an m3 wire between two vias' pads, as short as m3's
        # minimum area lets it be with them, is shorter than one via3 pad
        # sized to that area alone (on gf180mcuD two cuts and their spacing
        # are taller than that).
        tech = testing.tech("sky130A")
        tallest = techniques._pad_height(tech, "m3")
        cut, width = tech.cut("via2").size_nm, tech.width("m3")
        margin = tech.enclosure("m3", "via2").sides
        top = tallest - tech.grid
        cuts = [
            Shape("via2", Rect(0, y, cut, y + cut), "a")
            for y in (margin, top - margin - cut)
        ]
        self.assertGreater(cuts[1].rect.y0, cuts[0].rect.y1)
        strip = Shape("m3", Rect(0, 0, width, top), "a")
        self.assertEqual(
            techniques._columns(tech, [strip, *cuts], "m3"), [("a", [strip.rect])]
        )
        # One via's: a pad, not a column.
        self.assertEqual(techniques._columns(tech, [strip, cuts[0]], "m3"), [])
        # Two cuts at one height, as of a stack, aren't one above the other,
        # though one reaches higher than the other.
        low = cuts[0].rect
        stacked = Shape("via3", Rect(low.x0, low.y0, low.x1 + 20, low.y1 + 20), "a")
        self.assertEqual(techniques._columns(tech, [strip, cuts[0], stacked], "m3"), [])
        # Another net's cuts don't make it one.
        other = [dataclasses.replace(c, net="b") for c in cuts]
        self.assertEqual(techniques._columns(tech, [strip, *other], "m3"), [])


def _channel(drawn: DrawnRows, k: int) -> str:
    """Channel `k`'s extent between the rows' bands, as `misplaced` gives
    it: "low to high"."""
    found = techniques.bands(drawn.shapes, drawn.bbox)
    return f"{found[k][1] / 1000:g} to {found[k - 1][0] / 1000:g}"


if __name__ == "__main__":
    unittest.main()
