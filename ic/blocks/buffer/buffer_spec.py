"""Specification of the buffer.

What a use requires, the load and the limits on the delays, the energy and
the area, are the requirements (`requirements/<pdk>.textproto`), whose
comments say where each comes from.
"""

from __future__ import annotations

from ic.blocks.buffer.buffer_bench import BufferBench
from ic.blocks.buffer.buffer_pb2 import BufferParameters, BufferRequirements
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
from ic.ledare.spec.spec import Spec, expect, spec


class BufferSpec(
    Spec[BufferParameters, BufferRequirements],
    no_operating_point="CMOS logic: no current at rest but leakage",
):
    def _bench(self, condition: Condition) -> BufferBench:
        return BufferBench(self.dut, condition)

    def _load_bench(self, condition: Condition) -> BenchUse[BufferBench]:
        """The bench driving the requirements' load: its delays, and the
        energy that a cycle of the input takes."""
        load = self.requirements.load.farads
        return use(
            self._bench(condition),
            BufferBench.delays.call(load),
            BufferBench.energy_per_cycle.call(load),
        )

    @spec(
        corners() * temperatures(-40, 125) * supplies(0.9, 1.1),
        benches=((_bench, BufferBench.transfer_curve.call()),),
    )
    def test_static_levels(self, condition: Condition, bench: BufferBench) -> None:
        curve = bench.transfer_curve()
        vdd = condition.vdd
        expect(curve.low, "output_low", "V").at_most(0.05 * vdd)
        expect(curve.high, "output_high", "V").at_least(0.95 * vdd)
        expect(curve.threshold, "switching_threshold", "V").between(
            0.35 * vdd, 0.65 * vdd
        )
        expect(curve.gain, "peak_gain").at_least(20)

    @spec(corners(), benches=(_load_bench,))
    def test_delay(self, condition: Condition, bench: BufferBench) -> None:
        """The delays driving the load, and the energy that a cycle of the
        input takes from the supply."""
        required = self.requirements
        load = required.load.farads
        delays = bench.delays(load)
        limit = required.max_delay.seconds
        expect(delays.rising, "rising_delay", "s").at_most(limit)
        expect(delays.falling, "falling_delay", "s").at_most(limit)
        load_cv2 = load * condition.vdd**2
        energy = bench.energy_per_cycle(load)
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
