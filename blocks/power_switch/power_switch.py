"""Schematic generator for a power switch: a PMOS header between a supply
and the domain that it powers."""

from __future__ import annotations

from blocks.power_switch.power_switch_pb2 import PowerSwitchParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import AgingCritical
from ledare.schematic.schematic import Netlist, generator, ground, inp, supply


@generator(
    parameters=PowerSwitchParameters,
    ports=[
        inp("sleep"),
        supply("vdd"),
        supply("vvdd"),
        # No pin is on vss: the switch's bulk is its n-well, on vdd, and the
        # layout ties the substrate around it to vss with a tap.
        ground("vss", no_connect=True),
    ],
)
def power_switch(p: PowerSwitchParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    # On while sleep is low: the domain's supply, vvdd, is then vdd, less
    # the drop across the switch and its wiring.
    netlist.add("MP", core.pmos_of(p.header), d="vvdd", g="sleep", s="vdd", b="vdd")
    # MP conducts the domain's current in its linear region, and its drop
    # is the spec's limit: "It is at most 1 % of the supply at every
    # condition" (README.md, "Spec"), so its use needs its linear-region
    # drive current to stay as it is over its life (GF180MCU's 14.1.4.1 b).
    # It is at its class's least length on gf180mcuD; on sky130A it is
    # longer, which the hot carrier check doesn't hold.
    netlist.add_intents(AgingCritical("MP"))
