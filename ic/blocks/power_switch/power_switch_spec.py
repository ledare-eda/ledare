"""Specification of the power switch.

What a use requires, the domain's current and the limits on the drop, the
current while off, the gate's energy and the area, are the requirements
(`requirements/<pdk>.txtpb`), whose comments say where each comes
from.
"""

from __future__ import annotations

from ic.blocks.power_switch.power_switch_bench import PowerSwitchBench
from ic.blocks.power_switch.power_switch_pb2 import (
    PowerSwitchParameters,
    PowerSwitchRequirements,
)
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, pvt, temperatures
from ic.ledare.spec.spec import SUPPLY_WIRING, Spec, expect, operating_point, spec


class PowerSwitchSpec(
    Spec[PowerSwitchParameters, PowerSwitchRequirements],
    no_activity=(
        "a switch whose wires carry its domain's DC current, which its DC "
        "state carries: a parent turns it on for conversions, and its gate's "
        "charge, at a cycle a conversion, averages about a hundredth of that "
        "current (13 uA at 10 MS/s on gf180mcuD)"
    ),
):
    def _bench(self, condition: Condition) -> PowerSwitchBench:
        return PowerSwitchBench(self.dut, condition)

    @operating_point(typical=True)
    def switched_on(self, condition: Condition) -> Block:
        """The switch on, the domain drawing the load current, as
        test_drop simulates it."""
        bench = self._bench(condition)
        return bench.on(self.requirements.load_current.amperes)

    def _drop_bench(self, condition: Condition) -> BenchUse[PowerSwitchBench]:
        return use(
            self._bench(condition),
            PowerSwitchBench.drop.call(self.requirements.load_current.amperes),
        )

    @spec(pvt, benches=(_drop_bench,))
    def test_drop(self, condition: Condition, bench: PowerSwitchBench) -> None:
        """How far the domain's supply stands below vdd at its current,
        pin to pin, the switch's resistance and its wiring's together."""
        required = self.requirements
        drop = bench.drop(required.load_current.amperes)
        # The switch passes the current from vdd to vvdd, so vvdd is below
        # vdd: a floor that checks the measurement (its sign).
        expect(drop, "drop", "V").at_least(0)
        # Its budget, which holds a PDK's guideline on a supply's wiring
        # too (`SUPPLY_WIRING`), as its wiring's extracted resistance adds
        # to it after layout.
        expect(drop, "drop_budget", "V", holds=SUPPLY_WIRING).at_most(
            required.max_drop_per_supply * condition.vdd
        )

    @spec(pvt, benches=((_bench, PowerSwitchBench.off_current.call()),))
    def test_off_current(self, condition: Condition, bench: PowerSwitchBench) -> None:
        """What the switch leaks into the domain while it is off, the domain
        at ground: its cost while the domain sleeps."""
        required = self.requirements
        current = bench.off_current()
        expect(current, "off_current", "A").at_least(0)
        expect(current, "supply_current_budget", "A").at_most(
            required.max_off_current_per_load * required.load_current.amperes
        )

    def _gate_bench(self, condition: Condition) -> BenchUse[PowerSwitchBench]:
        return use(
            self._bench(condition),
            PowerSwitchBench.gate_energy.call(self.requirements.load_current.amperes),
        )

    @spec(corners() * temperatures(-40, 125), benches=(_gate_bench,))
    def test_gate_energy(self, condition: Condition, bench: PowerSwitchBench) -> None:
        """The energy that a cycle of sleep, off and on again, takes from
        what drives the gate."""
        energy = bench.gate_energy(self.requirements.load_current.amperes)
        expect(energy, "energy", "J").at_least(0)
        expect(energy, "energy_budget", "J").at_most(
            self.requirements.max_gate_energy.joules
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )
