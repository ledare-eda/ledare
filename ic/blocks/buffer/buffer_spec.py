"""Specification of the buffer.

What a use requires, the load, the rate at which its input cycles, where
its chip runs for its lifetime, and the limits on the delays, the energy and
the area, are the requirements (`requirements/<pdk>.txtpb`), whose
comments say where each comes from.
"""

from __future__ import annotations

from ic.blocks.buffer.buffer_bench import BufferBench, Delays, TransferCurve
from ic.blocks.buffer.buffer_pb2 import BufferParameters, BufferRequirements
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
from ic.ledare.spec.spec import Activity, Spec, activity, expect, spec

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
        period = 1 / self.requirements.rate.hertz
        bench = self._bench(condition)
        return Activity(
            bench.cycling(period, self.requirements.load.farads),
            bench.cycling_transient(period, _ACTIVITY_PERIODS),
            period,
        )

    def _delays_bench(self, condition: Condition) -> BenchUse[BufferBench]:
        """The bench driving the requirements' load: its delays."""
        return use(
            self._bench(condition),
            BufferBench.delays.call(self.requirements.load.farads),
        )

    def _energy_bench(self, condition: Condition) -> BenchUse[BufferBench]:
        """The bench driving the requirements' load: the energy that a cycle
        of the input takes."""
        return use(
            self._bench(condition),
            BufferBench.energy_per_cycle.call(self.requirements.load.farads),
        )

    @spec(
        corners() * temperatures(-40, 125) * supplies(0.9, 1.1),
        curve=(_bench, BufferBench.transfer_curve.call()),
    )
    def test_static_levels(self, condition: Condition, curve: TransferCurve) -> None:
        vdd = condition.vdd
        expect(curve.low, "output_low", "V").at_most(0.05 * vdd)
        expect(curve.high, "output_high", "V").at_least(0.95 * vdd)
        expect(curve.threshold, "switching_threshold", "V").between(
            0.35 * vdd, 0.65 * vdd
        )
        expect(curve.gain, "peak_gain").at_least(20)

    @spec(corners(), delays=_delays_bench, energy=_energy_bench)
    def test_delay(self, condition: Condition, delays: Delays, energy: float) -> None:
        """The delays driving the load, and the energy that a cycle of the
        input takes from the supply."""
        required = self.requirements
        load = required.load.farads
        limit = required.max_delay.seconds
        expect(delays.rising, "rising_delay", "s").at_most(limit)
        expect(delays.falling, "falling_delay", "s").at_most(limit)
        load_cv2 = load * condition.vdd**2
        # When the input rises, the supply charges the load from ground to
        # its voltage, C V at V: so a cycle takes at least the load's C V^2,
        # a floor that checks the measurement (its sign, its window).
        expect(energy, "energy", "J").at_least(load_cv2)
        expect(energy, "energy_budget", "J").at_most(
            required.max_energy_per_load_cv2 * load_cv2
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws: the two
        inverters' cells side by side, and the wires between them."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )
