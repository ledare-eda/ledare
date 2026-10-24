"""Specification of the inverter."""

from __future__ import annotations

from ic.blocks.inverter.inverter_bench import InverterBench
from ic.blocks.inverter.inverter_pb2 import InverterParameters
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
from ic.ledare.spec.spec import Spec, expect, spec

# The load of the delay test, in farads.
_LOAD_FARADS = 10e-15

# Longest allowed delay driving the load, per PDK.
_MAX_DELAY_S = {"sky130A": 100e-12, "gf180mcuD": 400e-12}

# The energy that a cycle of the input, a rising and a falling edge, may
# take from the supply, in units of the load's C V^2: the load's, and as
# much again for the inverter's own, its drains' capacitance, the current
# through both transistors at each edge and its wiring. It is a budget,
# not a rule of fanout. Were its drains to have its input's capacitance,
# an inverter that drives at least that much (a fanout of at least 1)
# would have no more of its own than its load; but the current and the
# wiring come on top, and the PDKs' devices differ: with no load, a cycle
# takes 0.61 times the input's C V^2 on sky130A and 0.95 times on
# gf180mcuD before layout. By the README's sweep of widths ("What it
# costs"), the limit is reached after layout at about 2.5 times the
# parameters' widths on sky130A and 1.6 times on gf180mcuD: at a fanout
# of about 1.1 and 1.2, by the charge that the input's source drives in,
# where the parameters' are 2.7 and 1.9.
_MAX_ENERGY_PER_LOAD_CV2 = 2.0

# No use gives the inverter room: it is the reference block for checking
# Ledare, and the buffer's stages, which the buffer's limit bounds. The
# limit is its cell's area when the limit was set, 3.64 x 6.71 um on
# sky130A and 3.62 x 8.44 um on gf180mcuD, with a quarter more: a search
# pays for the area that it adds, and a change of the layout code that
# makes cells a little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 24.4e-12, "gf180mcuD": 1.25 * 30.6e-12}


class InverterSpec(Spec[InverterParameters]):
    def _bench(self, condition: Condition) -> InverterBench:
        return InverterBench(self.dut, condition)

    @spec(
        corners() * temperatures(-40, 125) * supplies(0.9, 1.1),
        benches=((_bench, InverterBench.transfer_curve.call()),),
    )
    def test_static_levels(self, condition: Condition, bench: InverterBench) -> None:
        curve = bench.transfer_curve()
        vdd = condition.vdd
        expect(curve.high, "output_high", "V").at_least(0.95 * vdd)
        expect(curve.low, "output_low", "V").at_most(0.05 * vdd)
        expect(curve.threshold, "switching_threshold", "V").between(
            0.35 * vdd, 0.65 * vdd
        )
        expect(curve.gain, "peak_gain").at_least(5)

    @spec(
        corners(),
        benches=(
            (
                _bench,
                InverterBench.propagation_delay.call(_LOAD_FARADS),
                InverterBench.energy_per_cycle.call(_LOAD_FARADS),
            ),
        ),
    )
    def test_delay(self, condition: Condition, bench: InverterBench) -> None:
        """The delay driving the load, and the energy that a cycle of the
        input takes from the supply."""
        delay = bench.propagation_delay(_LOAD_FARADS)
        expect(delay, "delay_10ff", "s").at_most(_MAX_DELAY_S[self.pdk.name])
        load_cv2 = _LOAD_FARADS * condition.vdd**2
        energy = bench.energy_per_cycle(_LOAD_FARADS)
        # When the input falls, the supply charges the load from ground to
        # its voltage, C V at V: so a cycle takes at least the load's C V^2,
        # a floor that checks the measurement (its sign, its window).
        expect(energy, "energy", "J").at_least(load_cv2)
        expect(energy, "energy_budget", "J").at_most(
            _MAX_ENERGY_PER_LOAD_CV2 * load_cv2
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            _MAX_AREA_M2[self.pdk.name]
        )
