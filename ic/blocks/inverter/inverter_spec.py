"""Specification of the inverter.

What a use requires, the load and the limits on the delay, the energy and
the area, are the requirements (`requirements/<pdk>.textproto`), whose
comments say where each comes from.
"""

from __future__ import annotations

from ic.blocks.inverter.inverter_bench import InverterBench
from ic.blocks.inverter.inverter_pb2 import InverterParameters, InverterRequirements
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
from ic.ledare.spec.spec import Spec, expect, spec


class InverterSpec(
    Spec[InverterParameters, InverterRequirements],
    no_operating_point="CMOS logic: no current at rest but leakage",
):
    def _bench(self, condition: Condition) -> InverterBench:
        return InverterBench(self.dut, condition)

    def _load_bench(self, condition: Condition) -> BenchUse[InverterBench]:
        """The bench driving the requirements' load: its delay, and the
        energy that a cycle of the input takes."""
        load = self.requirements.load.farads
        return use(
            self._bench(condition),
            InverterBench.propagation_delay.call(load),
            InverterBench.energy_per_cycle.call(load),
        )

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

    @spec(corners(), benches=(_load_bench,))
    def test_delay(self, condition: Condition, bench: InverterBench) -> None:
        """The delay driving the load, and the energy that a cycle of the
        input takes from the supply."""
        required = self.requirements
        load = required.load.farads
        delay = bench.propagation_delay(load)
        expect(delay, "delay", "s").at_most(required.max_delay.seconds)
        load_cv2 = load * condition.vdd**2
        energy = bench.energy_per_cycle(load)
        # When the input falls, the supply charges the load from ground to
        # its voltage, C V at V: so a cycle takes at least the load's C V^2,
        # a floor that checks the measurement (its sign, its window).
        expect(energy, "energy", "J").at_least(load_cv2)
        expect(energy, "energy_budget", "J").at_most(
            required.max_energy_per_load_cv2 * load_cv2
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )
