"""Schematic generator for a power switch: a PMOS header between a supply
and the domain that it powers."""

from __future__ import annotations

from ic.blocks.power_switch.power_switch_pb2 import PowerSwitchParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, ground, inp, supply


@generator(
    parameters=PowerSwitchParameters,
    ports=[inp("sleep"), supply("vdd"), supply("vvdd"), ground("vss")],
)
def power_switch(p: PowerSwitchParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    # On while sleep is low: the domain's supply, vvdd, is then vdd, less
    # the drop across the switch and its wiring.
    netlist.add("MP", core.pmos_of(p.header), d="vvdd", g="sleep", s="vdd", b="vdd")
    # Only a port: the switch's bulk is its n-well, on vdd, and the layout
    # ties the substrate around it to vss with a tap.
    netlist.net("vss")
