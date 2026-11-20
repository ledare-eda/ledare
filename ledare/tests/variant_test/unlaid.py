"""A block without a layout, of which a variant that doesn't say so
(`has_layout = False`) fails to build, and which a parent with a layout
can't name as a child."""

from __future__ import annotations

from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, inp, out


@generator(
    parameters=NoParameters,
    ports=[inp("a", no_connect=True), out("y", no_connect=True)],
)
def unlaid(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """No devices: two ports, which nothing in the module connects."""
