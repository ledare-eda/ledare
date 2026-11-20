"""A small block for exercising shared populations, CPU budgets and
whole-target condition sharding: a resistor on gf180mcuD, whose models draw
no mismatch of its poly resistor, so that its spec's Monte Carlo samples
spread by Ledare's estimate (ledare/pdk/gf180mcuD_estimates.txtpb). Its
spec is scheduled.spec."""

from ledare import units
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout


@generator(parameters=NoParameters, ports=[inout("a"), ground("b")])
def scheduled(params: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """A poly resistor 10 um long, of its class's least width, from a to b,
    its body on b."""
    netlist.add(
        "R1",
        pdk.resistor_class("poly_high").resistor(l=units.um(10)),
        a="a",
        b="b",
        body="b",
    )
