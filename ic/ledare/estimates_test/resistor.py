"""A statistic of resistors alone, on gf180mcuD, whose models draw no
mismatch of its poly resistor: its samples spread by Ledare's estimate
(ic/ledare/pdk/gf180mcuD_estimates.txtpb), which its report names, where
without the estimate they wouldn't spread, and the statistic would be
refused (decisions/specs.md, "A statistic of samples that don't spread is
refused")."""

from __future__ import annotations

import statistics

from ic.ledare import units
from ic.ledare.circuit import circuit_pb2
from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inout,
)
from ic.ledare.sim.simulator import Op
from ic.ledare.spec.bench import Bench, MeasurementData, Simulation, measurement
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import BenchSamples, MonteCarlo, Spec, expect, sigma, spec

# The resistor's length, of its class's least width, as the conformance
# test's (ic/ledare/pdk/conformance_test.py).
LENGTH = units.um(10)

# How many samples: eight of gf180mcuD's sessions, whose spread's interval
# at 99.9 % (ic/ledare/spec/sampling_error.py) holds it within about a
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

    @measurement(prepare=_prepare_resistance)
    def resistance(self, data: MeasurementData) -> float:
        """At 1 V, in ohms."""
        return 1.0 / abs(data.sessions[0][0].scalar_i("VA"))


class ResistorSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of Ledare's estimates, a resistor alone",
    no_activity="a fixture of Ledare's estimates, a resistor alone",
):
    def _bench(self, condition: Condition) -> ResistorBench:
        return ResistorBench(self.dut, condition)

    @spec(benches=(MonteCarlo((_bench, ResistorBench.resistance.call()), SAMPLES),))
    def test_spread(
        self, condition: Condition, samples: BenchSamples[ResistorBench]
    ) -> None:
        """The resistance's 3-sigma spread, relative to its mean, from
        mismatch alone."""
        resistances = [bench.resistance() for bench in samples]
        spread = 3 * sigma(resistances) / statistics.fmean(resistances)
        expect(spread, "spread_3sigma").at_most(0.1)
