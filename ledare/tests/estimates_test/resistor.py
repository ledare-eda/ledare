"""A statistic of resistors alone, on gf180mcuD, whose models draw no
mismatch of its poly resistor: its samples spread by Ledare's estimate
(ledare/pdk/gf180mcuD_estimates.txtpb), which its report names, where
without the estimate they wouldn't spread, and the statistic would be
refused (decisions/specs.md, "A statistic of samples that don't spread is
refused"). Its spec, resistor.spec, holds the resistance's spread."""

from __future__ import annotations

from ledare import units
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout

# The resistor's length, of its class's least width, as the conformance
# test's (ledare/pdk/conformance_test.py).
LENGTH = units.um(10)

# How many samples its spec's Monte Carlo test draws, which
# resistor_report_test reads its report by.
SAMPLES = 64


@generator(parameters=NoParameters, ports=[inout("a"), ground("b")])
def resistor(params: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add(
        "R1", pdk.resistor_class("poly_high").resistor(l=LENGTH), a="a", b="b", body="b"
    )
