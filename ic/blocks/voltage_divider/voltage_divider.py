"""Schematic generator for a resistive voltage divider.

Both legs are chains of identical unit resistors, so the division ratio does
not depend on the sheet resistance or on the resistors' end effects. The chains
follow from the parameters, so this generator is code, not a drawing.
"""

from __future__ import annotations

from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import moderate_match
from ic.ledare.schematic.schematic import Netlist, generator, ground, inp, out


def chain_nets(p: VoltageDividerParameters) -> list[str]:
    """The chain's nets, from vin to vss: each joins two units, or a unit and
    a port, and carries the divider's current."""
    return (
        ["vin"]
        + [f"top{i}" for i in range(1, p.top_units)]
        + ["out"]
        + [f"bottom{i}" for i in range(1, p.bottom_units)]
        + ["vss"]
    )


@generator(
    parameters=VoltageDividerParameters, ports=[inp("vin"), out("out"), ground("vss")]
)
def voltage_divider(p: VoltageDividerParameters, pdk: Pdk, netlist: Netlist) -> None:
    unit = pdk.resistor_class("poly_high").resistor(l=p.unit_length)
    chain = chain_nets(p)
    for index, (a, b) in enumerate(zip(chain, chain[1:])):
        netlist.add(f"R{index}", unit, a=a, b=b, body="vss")
    # Moderate: the units set the ratio, which the spec holds within 0.1 %.
    netlist.add_intents(
        *moderate_match([f"R{index}" for index in range(len(chain) - 1)])
    )
