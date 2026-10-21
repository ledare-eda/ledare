"""Complete authored routing across chain parity, leg sizes and unit length."""

import unittest
from contextlib import ExitStack
from unittest.mock import patch

from ic.blocks.voltage_divider.layout_cases import CASES, params
from ic.blocks.voltage_divider.voltage_divider_layout import (
    column_voltage_divider_layout,
    draw_divider,
    voltage_divider_layout,
)
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.pdk import pdk as pdks

# The imperative helpers that the previous construction drew its ports with.
_IMPERATIVE = ("column", "route", "via", "wire", "pin")


class DividerLayoutTest(unittest.TestCase):
    def test_variants_use_authored_routing_with_m1_pins(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            for name, top, bottom, length in CASES:
                with self.subTest(pdk=pdk_name, variant=name):
                    p = params(top, bottom, length)
                    with ExitStack() as stack:
                        for method in _IMPERATIVE:
                            stack.enter_context(
                                patch(
                                    f"ic.ledare.layout.layout.Layout.{method}",
                                    side_effect=AssertionError(f"{method} called"),
                                )
                            )
                        drawn = voltage_divider_layout.draw(p, pdk)
                    self.assertEqual(
                        drawn.drawn, {f"R{i}": 1 for i in range(top + bottom)}
                    )
                    self.assertEqual(
                        {(pin.net, pin.layer) for pin in drawn.cell.pins},
                        {("vin", "m1"), ("out", "m1"), ("vss", "m1")},
                    )
                    self.assertNotIn("m3", {s.layer for s in drawn.cell.shapes})

    def test_pins_are_where_the_construction_puts_them(self) -> None:
        """The input on the first unit's free head, the output on the joint
        where the legs meet, ground on the wire to the rail, which the last
        unit's bottom end meets."""
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            for name, top, bottom, length in CASES:
                with self.subTest(pdk=pdk_name, variant=name):
                    p = params(top, bottom, length)
                    layout = Layout(voltage_divider_layout.schematic(p, pdk), pdk)
                    result = draw_divider(p, layout)
                    shapes = dict(result.drawn.shapes)
                    pins = {pin.net: pin.rect for pin in layout.cell.pins}
                    first = result.resistors.terminal("R0", "a")
                    self.assertEqual(pins["vin"], first.rect)
                    self.assertEqual(pins["out"], shapes[f"join{top - 1}"].rect)
                    self.assertEqual(pins["vss"], shapes["body_return"].rect)
                    last = f"R{top + bottom - 1}"
                    end = result.resistors.terminal(last, "b").rect
                    head = result.resistors.terminal(last, "a").rect
                    rail = result.resistors.terminal(last, "body").rect
                    self.assertTrue(rail.cy < end.cy < head.cy)

    def test_column_construction_still_draws(self) -> None:
        """The retained comparison layout, which the qualification sweeps run."""
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            for name, top, bottom, length in CASES:
                with self.subTest(pdk=pdk_name, variant=name):
                    cell = column_voltage_divider_layout(
                        params(top, bottom, length), pdk
                    )
                    self.assertEqual(
                        {(pin.net, pin.layer) for pin in cell.pins},
                        {("vin", "m3"), ("out", "m3"), ("vss", "m3")},
                    )

    def test_empty_leg_has_named_error(self) -> None:
        pdk = pdks.load("sky130A")
        p = params(2, 0, 5000)
        with self.assertRaisesRegex(LayoutError, "at least one unit in each leg"):
            draw_divider(p, Layout(voltage_divider_layout.schematic(p, pdk), pdk))


if __name__ == "__main__":
    unittest.main()
