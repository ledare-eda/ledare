"""The divider's own rules for its layout, at the sizes that its targets
declare: the parameter files' chain of three units, and
`voltage_divider_units2_2`'s even chain, which turns the first unit over."""

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.voltage_divider.voltage_divider_layout import (
    draw_divider,
    voltage_divider_layout,
)
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.pdk import pdk as pdks

_PDKS = ("gf180mcuD", "sky130A")

# Each target's parameters, in the package, on a PDK.
_TARGETS = {
    "voltage_divider": "parameters/{pdk}.textproto",
    "voltage_divider_units2_2": "voltage_divider_units2_2_{pdk}_parameters.textproto",
}


def params(target: str, pdk: str) -> VoltageDividerParameters:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(
        "_main/ic/blocks/voltage_divider/" + _TARGETS[target].format(pdk=pdk)
    )
    assert path is not None
    return parameters.parse(Path(path).read_text(), VoltageDividerParameters)


class DividerLayoutTest(unittest.TestCase):
    def test_every_unit_drawn_with_m1_pins(self) -> None:
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    drawn = voltage_divider_layout.draw(p, pdk)
                    units = p.top_units + p.bottom_units
                    self.assertEqual(drawn.drawn, {f"R{i}": 1 for i in range(units)})
                    self.assertEqual(
                        {(pin.net, pin.layer) for pin in drawn.cell.pins},
                        {("vin", "m1"), ("out", "m1"), ("vss", "m1")},
                    )
                    self.assertNotIn("m3", {s.layer for s in drawn.cell.shapes})

    def test_pins_are_where_the_construction_puts_them(self) -> None:
        """The input on the first unit's free head, the output on the joint
        where the legs meet, ground on the wire to the rail, which the last
        unit's bottom end meets: the last unit is upright, and the first is
        turned over, its input at the bottom, if the chain is even."""
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    layout = Layout(voltage_divider_layout.schematic(p, pdk), pdk)
                    result = draw_divider(p, layout)
                    shapes = dict(result.drawn.shapes)
                    pins = {pin.net: pin.rect for pin in layout.cell.pins}
                    first = result.resistors.terminal("R0", "a").rect
                    self.assertEqual(pins["vin"], first)
                    self.assertEqual(pins["out"], shapes[f"join{p.top_units - 1}"].rect)
                    self.assertEqual(pins["vss"], shapes["body_return"].rect)
                    last = f"R{p.top_units + p.bottom_units - 1}"
                    end = result.resistors.terminal(last, "b").rect
                    head = result.resistors.terminal(last, "a").rect
                    rail = result.resistors.terminal(last, "body").rect
                    self.assertTrue(rail.cy < end.cy < head.cy)
                    other = result.resistors.terminal("R0", "b").rect
                    even = (p.top_units + p.bottom_units) % 2 == 0
                    self.assertEqual(first.cy < other.cy, even)

    def test_empty_leg_has_named_error(self) -> None:
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                for leg in ("top_units", "bottom_units"):
                    with self.subTest(pdk=pdk_name, target=target, leg=leg):
                        p = params(target, pdk_name)
                        setattr(p, leg, 0)
                        layout = Layout(voltage_divider_layout.schematic(p, pdk), pdk)
                        with self.assertRaisesRegex(
                            LayoutError, "at least one unit in each leg"
                        ):
                            draw_divider(p, layout)


if __name__ == "__main__":
    unittest.main()
