"""A statistic of resistors alone, on gf180mcuD, whose models draw no
mismatch of its poly resistor: its samples spread by Ledare's estimate
(ledare/pdk/gf180mcuD_estimates.txtpb), which its report names, where
without the estimate they wouldn't spread, and the statistic would be
refused (decisions/specs.md, "A statistic of samples that don't spread is
refused")."""

from __future__ import annotations

import statistics

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inout,
)
from ledare.sim.simulator import Op
from ledare.spec.bench import Bench, MeasurementData, Simulation, dimension, measurement
from ledare.spec.conditions import Condition
from ledare.spec.spec import MonteCarlo, Samples, Spec, expect, sigma, spec

# The resistor's length, of its class's least width, as the conformance
# test's (ledare/pdk/conformance_test.py).
LENGTH = units.um(10)

# How many samples: eight of gf180mcuD's sessions, whose spread's interval
# at 99.9 % (ledare/spec/sampling_error.py) holds it within about a
# third of the estimate's.
SAMPLES = 64


@generator(parameters=NoParameters, ports=[inout("a"), ground("b")])
def resistor(params: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add(
        "R1", pdk.resistor_class("poly_high").resistor(l=LENGTH), a="a", b="b", body="b"
    )


class ResistorBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def _prepare_resistance(self) -> Simulation:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, a="a", b=GROUND)
        netlist.add("VA", parts.vsource(1.0), p="a", n=GROUND)
        return Simulation(
            netlist.build("resistance", [ground(GROUND)]), self.condition, (Op(),)
        )

    @measurement(prepare=_prepare_resistance, result=dimension("ohm"))
    def resistance(self, data: MeasurementData) -> Quantity:
        """At 1 V, in ohms."""
        return Quantity(value=1.0 / abs(data.sessions[0][0].scalar_i("VA")), unit="ohm")


class ResistorSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of Ledare's estimates, a resistor alone",
    no_activity="a fixture of Ledare's estimates, a resistor alone",
):
    def _bench(self, condition: Condition) -> ResistorBench:
        return ResistorBench(self.dut, condition)

    @spec(resistances=MonteCarlo((_bench, ResistorBench.resistance.call()), SAMPLES))
    def test_spread(self, condition: Condition, resistances: Samples[Quantity]) -> None:
        """The resistance's 3-sigma spread, relative to its mean, from
        mismatch alone."""
        ohms = [value_in(r, "ohm") for r in resistances]
        average = Quantity(value=statistics.fmean(ohms), unit="ohm")
        spread = (3 * sigma(resistances) / average).stated("1")
        expect(spread, "spread_3sigma").at_most(Quantity(value=0.1, unit="1"))
