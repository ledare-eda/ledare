"""Specification of the buffer.

What a use requires, the load, the rate at which its input cycles, where
its chip runs for its lifetime, and the limits on the delays, the energy and
the area, are the requirements (`requirements/<pdk>.txtpb`), whose
comments say where each comes from.
"""

from __future__ import annotations

from blocks.buffer.buffer_bench import BufferBench, Delays, TransferCurve
from blocks.buffer.buffer_pb2 import BufferParameters, BufferRequirements
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, supplies, temperatures
from ledare.spec.spec import Activity, Spec, activity, expect, spec

# The periods of the input that the activity's transient runs: the first
# from the initial operating point, the input low, as at each period's
# end, and the second, which the electromigration test measures.
_ACTIVITY_PERIODS = 2


class BufferSpec(
    Spec[BufferParameters, BufferRequirements],
    no_operating_point="CMOS logic: no current at rest but leakage",
):
    def _bench(self, condition: Condition) -> BufferBench:
        return BufferBench(self.dut, condition)

    @activity
    def cycling(self, condition: Condition) -> Activity:
        """The input cycling without pause at the use's rate, a rising and a
        falling edge a period, into the use's load: what its use sustains
        at most, each edge charging or discharging the load. Its input is a
        gate's, copies of its first stage driving it from the bench's ideal
        edges in place of the driver that no use states (the bench's
        `cycling`)."""
        period = 1 / value_in(self.requirements.rate, "Hz")
        bench = self._bench(condition)
        return Activity(
            bench.cycling(period, value_in(self.requirements.load, "F")),
            bench.cycling_transient(period, _ACTIVITY_PERIODS),
            period,
        )

    def _delays_bench(self, condition: Condition) -> BenchUse[BufferBench]:
        """The bench driving the requirements' load: its delays."""
        return use(
            self._bench(condition),
            BufferBench.delays.call(value_in(self.requirements.load, "F")),
        )

    def _energy_bench(self, condition: Condition) -> BenchUse[BufferBench]:
        """The bench driving the requirements' load: the energy that a cycle
        of the input takes."""
        return use(
            self._bench(condition),
            BufferBench.energy_per_cycle.call(value_in(self.requirements.load, "F")),
        )

    @spec(
        corners() * temperatures(-40, 125) * supplies(0.9, 1.1),
        curve=(_bench, BufferBench.transfer_curve.call()),
    )
    def test_static_levels(self, condition: Condition, curve: TransferCurve) -> None:
        vdd = condition.vdd
        expect(Quantity(value=curve.low, unit="V"), "output_low").at_most(
            Quantity(value=0.05 * vdd, unit="V")
        )
        expect(Quantity(value=curve.high, unit="V"), "output_high").at_least(
            Quantity(value=0.95 * vdd, unit="V")
        )
        expect(
            Quantity(value=curve.threshold, unit="V"), "switching_threshold"
        ).between(
            Quantity(value=0.35 * vdd, unit="V"), Quantity(value=0.65 * vdd, unit="V")
        )
        expect(Quantity(value=curve.gain, unit="V/V"), "peak_gain").at_least(
            Quantity(value=20, unit="V/V")
        )

    @spec(corners(), delays=_delays_bench, energy=_energy_bench)
    def test_delay(self, condition: Condition, delays: Delays, energy: float) -> None:
        """The delays driving the load, and the energy that a cycle of the
        input takes from the supply."""
        required = self.requirements
        load = value_in(required.load, "F")
        limit = required.max_delay
        expect(Quantity(value=delays.rising, unit="s"), "rising_delay").at_most(limit)
        expect(Quantity(value=delays.falling, unit="s"), "falling_delay").at_most(limit)
        load_cv2 = load * condition.vdd**2
        # When the input rises, the supply charges the load from ground to
        # its voltage, C V at V: so a cycle takes at least the load's C V^2,
        # a floor that checks the measurement (its sign, its window).
        cycle = Quantity(value=energy, unit="J")
        expect(cycle, "energy").at_least(Quantity(value=load_cv2, unit="J"))
        budget = value_in(required.max_energy_per_load_cv2, "1") * load_cv2
        expect(cycle, "energy_budget").at_most(Quantity(value=budget, unit="J"))

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws: the two
        inverters' cells side by side, and the wires between them."""
        area = Quantity(value=self.layout_size().area, unit="m^2")
        expect(area, "area").at_most(self.requirements.max_area)
