"""Specification of the inverter.

What a use requires, the load, the rate at which its input cycles, where
its chip runs for its lifetime, and the limits on the delay, the energy and
the area, are the requirements (`requirements/<pdk>.txtpb`), whose
comments say where each comes from.
"""

from __future__ import annotations

from ic.blocks.inverter.inverter_bench import InverterBench, TransferCurve
from ic.blocks.inverter.inverter_pb2 import InverterParameters, InverterRequirements
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
from ic.ledare.spec.spec import Activity, Spec, activity, expect, spec

# The periods of the input that the activity's transient runs: the first
# from the initial operating point, the input low and the output charged,
# as at each period's end, and the second, which the electromigration test
# measures.
_ACTIVITY_PERIODS = 2


class InverterSpec(
    Spec[InverterParameters, InverterRequirements],
    no_operating_point="CMOS logic: no current at rest but leakage",
):
    def _bench(self, condition: Condition) -> InverterBench:
        return InverterBench(self.dut, condition)

    @activity
    def cycling(self, condition: Condition) -> Activity:
        """The input cycling without pause at the use's rate, a rising and a
        falling edge a period, into the use's load: what its use sustains
        at most, each edge charging or discharging the load. Its input is a
        gate's, copies of itself driving it from the bench's ideal edges in
        place of the driver that no use states (the bench's `cycling`)."""
        period = 1 / self.requirements.rate.hertz
        bench = self._bench(condition)
        return Activity(
            bench.cycling(period, self.requirements.load.farads),
            bench.cycling_transient(period, _ACTIVITY_PERIODS),
            period,
        )

    def _delay_bench(self, condition: Condition) -> BenchUse[InverterBench]:
        """The bench driving the requirements' load: its delay."""
        return use(
            self._bench(condition),
            InverterBench.propagation_delay.call(self.requirements.load.farads),
        )

    def _energy_bench(self, condition: Condition) -> BenchUse[InverterBench]:
        """The bench driving the requirements' load: the energy that a cycle
        of the input takes."""
        return use(
            self._bench(condition),
            InverterBench.energy_per_cycle.call(self.requirements.load.farads),
        )

    @spec(
        corners() * temperatures(-40, 125) * supplies(0.9, 1.1),
        curve=(_bench, InverterBench.transfer_curve.call()),
    )
    def test_static_levels(self, condition: Condition, curve: TransferCurve) -> None:
        vdd = condition.vdd
        expect(curve.high, "output_high", "V").at_least(0.95 * vdd)
        expect(curve.low, "output_low", "V").at_most(0.05 * vdd)
        expect(curve.threshold, "switching_threshold", "V").between(
            0.35 * vdd, 0.65 * vdd
        )
        expect(curve.gain, "peak_gain").at_least(5)

    @spec(corners(), delay=_delay_bench, energy=_energy_bench)
    def test_delay(self, condition: Condition, delay: float, energy: float) -> None:
        """The delay driving the load, and the energy that a cycle of the
        input takes from the supply."""
        required = self.requirements
        load = required.load.farads
        expect(delay, "delay", "s").at_most(required.max_delay.seconds)
        load_cv2 = load * condition.vdd**2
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
