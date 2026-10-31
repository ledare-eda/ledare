"""The divider's authored construction (voltage_divider_authored_layout.py),
which the block keeps beside its pictures, at the sizes that its targets
declare: the parameter files' chain of three units, and
`voltage_divider_units2_2`'s even chain, which turns the first unit over,
and which of its m1 pins a parent's connect can join. Its DRC and LVS are
:voltage_divider_authored_check_test_<pdk>."""

import re
import unittest

from ic.blocks.voltage_divider import (
    voltage_divider_parameters,
    voltage_divider_units2_2_parameters,
)
from ic.blocks.voltage_divider.voltage_divider import voltage_divider
from ic.blocks.voltage_divider.voltage_divider_authored_layout import (
    draw_authored,
    voltage_divider_authored_layout,
)
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Netlist, generator, ground, inp, out

_PDKS = voltage_divider_parameters.PROCESSES

# The targets whose parameters the test reads, from their parameters
# libraries.
_TARGETS = {
    "voltage_divider": voltage_divider_parameters.parameters,
    "voltage_divider_units2_2": voltage_divider_units2_2_parameters.parameters,
}


def params(target: str, pdk: str) -> VoltageDividerParameters:
    return _TARGETS[target](pdk)


@generator(
    parameters=VoltageDividerParameters,
    ports=[inp("vin"), out("out"), ground("vss")],
)
def parent(p: VoltageDividerParameters, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """A block that places one divider, its ports the divider's."""
    child = voltage_divider(p, pdk)
    netlist.add("X", child, **{port: port for port in child.pins})


# The pins of the construction's that a parent's connect joins, by PDK: its
# via's pad on m1 must fit within a pin's height, which vss's wire down to
# the rail gives on both PDKs and vin's unit's head on both, 2.09 um tall
# on sky130A and 0.46 um on gf180mcuD, where the m1 that encloses a matched
# resistor's contacts by 0.12 um (step 8c) made it taller than the pad
# (0.23 um before), but not out's joint, an m1 wire of the least width (the
# pictures' pins are m3, which it joins). connect names a pin that it
# doesn't join, against its via's pad on m1, by PDK.
_JOINED = {"gf180mcuD": {"vin", "vss"}, "sky130A": {"vin", "vss"}}
_PADS = {"gf180mcuD": "0.38", "sky130A": "0.32"}


class DividerAuthoredLayoutTest(unittest.TestCase):
    def test_every_unit_drawn_with_m1_pins(self) -> None:
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                with self.subTest(pdk=pdk_name, target=target):
                    p = params(target, pdk_name)
                    drawn = voltage_divider_authored_layout.draw(p, pdk)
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
                    layout = Layout(
                        voltage_divider_authored_layout.schematic(p, pdk), pdk
                    )
                    result = draw_authored(p, layout)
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

    def test_which_pins_a_parent_joins(self) -> None:
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                for net in ("vin", "out", "vss"):
                    with self.subTest(pdk=pdk_name, target=target, net=net):
                        p = params(target, pdk_name)
                        enclosing = Layout(parent(p, pdk), pdk)
                        enclosing.instance("X", voltage_divider_authored_layout)
                        if net in _JOINED[pdk_name]:
                            enclosing.connect(net)
                        else:
                            with self.assertRaisesRegex(
                                LayoutError,
                                f"X's pin of {net} on m1, .* um tall, shorter than "
                                f"the {re.escape(_PADS[pdk_name])} um pad of the via",
                            ):
                                enclosing.connect(net)

    def test_empty_leg_has_named_error(self) -> None:
        for pdk_name in _PDKS:
            pdk = pdks.load(pdk_name)
            for target in _TARGETS:
                for leg in ("top_units", "bottom_units"):
                    with self.subTest(pdk=pdk_name, target=target, leg=leg):
                        p = params(target, pdk_name)
                        setattr(p, leg, 0)
                        layout = Layout(
                            voltage_divider_authored_layout.schematic(p, pdk), pdk
                        )
                        with self.assertRaisesRegex(
                            LayoutError, "at least one unit in each leg"
                        ):
                            draw_authored(p, layout)

    def test_a_variant_with_an_empty_leg_is_refused(self) -> None:
        # Before the schematic, which would read 0 units as one: a sweep's
        # variant, or a file, that empties a leg is refused by its field's
        # range (`(ledare.at_least) = 1`).
        for pdk_name in _PDKS:
            for leg in ("top_units", "bottom_units"):
                with self.subTest(pdk=pdk_name, leg=leg):
                    base = params("voltage_divider", pdk_name)
                    with self.assertRaisesRegex(
                        parameters.ParameterError,
                        re.escape(f"variant: {leg} is 0, but must be at least 1"),
                    ):
                        parameters.overridden(base, f"{leg}: 0", "variant")


if __name__ == "__main__":
    unittest.main()
