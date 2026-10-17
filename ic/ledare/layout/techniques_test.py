"""Tests the checks of the rows' techniques from the drawn cell
(`techniques`): where each pair of nets that cross the axis crosses, on
rows drawn with their crossings in each channel, and on plans and shapes
changed to break it; and that `Layout.finish` runs it."""

from __future__ import annotations

import dataclasses
import unittest

from ic.ledare.layout import techniques
from ic.ledare.layout.layout import Layout, LayoutError, crossing
from ic.ledare.layout.rows import drawing, generating, testing
from ic.ledare.layout.rows.drawing import DrawnRows
from ic.ledare.layout.rows.plan import Item, Taps
from ic.ledare.layout.tech import Tech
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


def _channel(drawn: DrawnRows, k: int) -> str:
    """Channel `k`'s extent between the rows' bands, as `misplaced` gives
    it: "low to high"."""
    found = techniques.bands(drawn.shapes, drawn.bbox)
    return f"{found[k][1] / 1000:g} to {found[k - 1][0] / 1000:g}"


if __name__ == "__main__":
    unittest.main()
