"""Specification of the buffer."""

from __future__ import annotations

from ic.blocks.buffer.buffer_bench import BufferBench
from ic.blocks.buffer.buffer_pb2 import BufferParameters
from ic.ledare.spec.conditions import Condition, corners, supplies, temperatures
from ic.ledare.spec.spec import Spec, expect, spec

_LOAD_F = 100e-15
# Longest allowed delay driving the load, rising or falling, per PDK.
_MAX_DELAY_S = {"sky130A": 400e-12, "gf180mcuD": 500e-12}

# The energy that a cycle of the input, a rising and a falling edge, may
# take from the supply, in units of the load's C V^2: the load's, and as
# much again for the buffer's own, the second inverter's gates, both
# inverters' drains, the current through each inverter's transistors at
# each edge and the wiring. A budget, as for the inverter
# (inverter_spec.py), and a chain has more capacitance of its own than a
# gate: were each inverter's drains to have its input's capacitance, the
# second inverter's gates and both inverters' drains would be
# C (2/f2 + 1/(f1 f2)) for a load C and stages of fanouts f1 and f2,
# within C only where each stage has a fanout of at least 1 + sqrt(2),
# about 2.4, if the two are alike. The buffer's first stage has a fanout
# of 3.0, and its second 9.2 on sky130A and 6.3 on gf180mcuD (README.md,
# "What it costs").
_MAX_ENERGY_PER_LOAD_CV2 = 2.0

# No use gives the buffer room: its README describes none. The limit is
# its cell's area when the limit was set, 8.55 x 12.59 um on sky130A and
# 8.64 x 15.46 um on gf180mcuD, with a quarter more: a search pays for the
# area that it adds, and a change of the rows engine that makes cells a
# little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 108e-12, "gf180mcuD": 1.25 * 134e-12}


class BufferSpec(Spec[BufferParameters]):
    def _bench(self, condition: Condition) -> BufferBench:
        return BufferBench(self.dut, condition)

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

    @spec(
        corners(),
        benches=(
            (
                _bench,
                BufferBench.delays.call(_LOAD_F),
                BufferBench.energy_per_cycle.call(_LOAD_F),
            ),
        ),
    )
    def test_delay(self, condition: Condition, bench: BufferBench) -> None:
        """The delays driving the load, and the energy that a cycle of the
        input takes from the supply."""
        delays = bench.delays(_LOAD_F)
        limit = _MAX_DELAY_S[self.pdk.name]
        expect(delays.rising, "rising_delay_100ff", "s").at_most(limit)
        expect(delays.falling, "falling_delay_100ff", "s").at_most(limit)
        load_cv2 = _LOAD_F * condition.vdd**2
        energy = bench.energy_per_cycle(_LOAD_F)
        # When the input rises, the supply charges the load from ground to
        # its voltage, C V at V: so a cycle takes at least the load's C V^2,
        # a floor that checks the measurement (its sign, its window).
        expect(energy, "energy", "J").at_least(load_cv2)
        expect(energy, "energy_budget", "J").at_most(
            _MAX_ENERGY_PER_LOAD_CV2 * load_cv2
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws: the two
        inverters' cells side by side, and the wires between them."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            _MAX_AREA_M2[self.pdk.name]
        )
