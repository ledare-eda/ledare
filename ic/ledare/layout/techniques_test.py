"""Tests the checks of the rows' techniques from the drawn cell
(`techniques`): where each pair of nets that cross the axis crosses, on
rows drawn with their crossings in each channel, and on plans and shapes
changed to break it; the dummies at the rows' ends, on rows drawn with
them and without; and that `Layout.finish` runs them."""

from __future__ import annotations

import dataclasses
import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import techniques
from ic.ledare.layout.layout import Layout, LayoutError, crossing
from ic.ledare.layout.rows import drawing, generating, testing
from ic.ledare.layout.rows.drawing import DrawnRows
from ic.ledare.layout.rows.plan import Item, Taps, Transistors
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import Netlist, ground, inout, supply


def _quad(tech: Tech, k: int) -> DrawnRows:
    """`testing.QUAD` drawn with its inputs crossing in channel `k`, and its
    outputs in channel 0."""
    picture, devices, ports = testing.pictures(tech.pdk)["quad"]
    rows = list(testing.rows_of(picture))
    items = [*rows[:k], crossing("i1"), *rows[k:]]
    plan = generating.complete(tech, items, devices, ports)
    return drawing.draw(tech, plan, devices, ports)


class CrossingsTest(unittest.TestCase):
    """Each pair crosses the axis in the channel that the plan states."""

    def test_rows_cross_in_their_plans_channels(self) -> None:
        for name in testing.PDKS:
            tech = testing.tech(name)
            for k in range(7):
                with self.subTest(name, channel=k):
                    drawn = _quad(tech, k)
                    self.assertEqual(
                        [c.channel for c in drawn.plan.crossings],
                        [k, 0] if k else [0, 0],
                    )
                    self.assertEqual(
                        len(techniques.bands(drawn.shapes, drawn.bbox)),
                        len(drawn.plan.rows),
                    )
                    self.assertEqual(
                        techniques.misplaced(drawn.shapes, drawn.bbox, drawn.plan), []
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
                techniques.misplaced(top.shapes, top.bbox, drawn.plan),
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
                techniques.misplaced(kept, drawn.bbox, drawn.plan),
                [
                    f"i2 has no m2 across the axis, at x = 0, in channels[3], from "
                    f"y = {_channel(drawn, 3)} um, where {crossing} crosses it"
                ],
            )

    def test_rows_that_the_cell_doesnt_have(self) -> None:
        tech = testing.tech("sky130A")
        drawn = _quad(tech, 3)
        plan = dataclasses.replace(
            drawn.plan, rows=(*drawn.plan.rows, Taps("vss", source=None))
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
        netlist.symmetric("M1", "M2")
        netlist.symmetric("M3", "M4")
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
        drawn = layout.rows(*items)
        self.assertEqual(drawn.plan.crossings[0].channel, 3)
        layout.finish()
        # The rows drawn from a plan whose inputs cross above them, which
        # `finish` checks against one that says between the quad's rows.
        layout = Layout(block, pdk)
        top = layout.plan_rows(*rows)
        drawn = layout.rows(top)
        layout._rows = dataclasses.replace(drawn, plan=top.crossing("i1", channel=3))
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
    plan = generating.complete(tech, rows, devices, ports)
    return drawing.draw(tech, plan, devices, ports)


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
                            drawn.shapes, drawn.bbox, drawn.plan, devices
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
        found = techniques.undummied(plain.shapes, plain.bbox, two.plan, devices)
        self.assertEqual(len(found), 8)
        self.assertRegex(
            found[2],
            r'^rows\[2\], Transistors\(\("M1", "M2"\), \("M1", "M2"\), sd="\w+", '
            r"dummies=2\): at its left end, the finger at x = -?[\d.]+ um has its "
            r"gate on i1, not the bulk, vss$",
        )
        one = _quad_with_dummies(tech, 1)
        found = techniques.undummied(one.shapes, one.bbox, two.plan, devices)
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
            " ".join(techniques.undummied(moved, two.bbox, two.plan, devices)),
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
        found = techniques.undummied(two.shapes, two.bbox, one.plan, devices)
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
        found = techniques.undummied(one.shapes, one.bbox, plain.plan, devices)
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
            techniques.undummied(plain.shapes, plain.bbox, plain.plan, devices), []
        )

    def test_finish_checks_the_dummies(self) -> None:
        """A layout whose rows' plan says two dummies at each end, where
        the rows drew one."""
        pdk = testing.tech("gf180mcuD").pdk
        devices = testing.pictures(pdk)["quad"][1]
        netlist = Netlist()
        for name, m in devices.items():
            netlist.add(name, _part(pdk, m), d=m.d, g=m.g, s=m.s, b=m.b)
        netlist.symmetric("M1", "M2")
        netlist.symmetric("M3", "M4")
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
        drawn = layout.rows(*rows)
        cell = layout.finish()
        self.assertEqual(sum(d.mosfet.fingers for d in cell.dummies), 8)
        self.assertEqual(
            [d.name for d in cell.dummies], [f"dummy{k}" for k in range(1, 5)]
        )
        layout = Layout(block, pdk)
        drawn = layout.rows(*rows)
        twice = drawn.plan.with_row(2, dummies=2)
        layout._rows = dataclasses.replace(drawn, plan=twice)
        with self.assertRaisesRegex(
            LayoutError, r"rows\[2\], .*dummies=2\): at its left end, the finger"
        ):
            layout.finish()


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


def _channel(drawn: DrawnRows, k: int) -> str:
    """Channel `k`'s extent between the rows' bands, as `misplaced` gives
    it: "low to high"."""
    found = techniques.bands(drawn.shapes, drawn.bbox)
    return f"{found[k][1] / 1000:g} to {found[k - 1][0] / 1000:g}"


if __name__ == "__main__":
    unittest.main()
