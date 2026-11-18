"""Specification of the power switch.

What a use requires, the domain's current and the limits on the drop, the
current while off, the gate's energy and the area, are the requirements
(`requirements/<pdk>.txtpb`), whose comments say where each comes
from.
"""

from __future__ import annotations

from blocks.power_switch.power_switch_bench import PowerSwitchBench
from blocks.power_switch.power_switch_pb2 import (
    PowerSwitchParameters,
    PowerSwitchRequirements,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, pvt, temperatures
from ledare.spec.spec import SUPPLY_WIRING, Spec, expect, operating_point, spec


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
        return bench.on(value_in(self.requirements.load_current, "A"))

    def _drop_bench(self, condition: Condition) -> BenchUse[PowerSwitchBench]:
        return use(
            self._bench(condition),
            PowerSwitchBench.drop.call(value_in(self.requirements.load_current, "A")),
        )

    @spec(pvt, drop=_drop_bench)
    def test_drop(self, condition: Condition, drop: float) -> None:
        """How far the domain's supply stands below vdd at its current,
        pin to pin, the switch's resistance and its wiring's together."""
        required = self.requirements
        measured = Quantity(value=drop, unit="V")
        # The switch passes the current from vdd to vvdd, so vvdd is below
        # vdd: a floor that checks the measurement (its sign).
        expect(measured, "drop").at_least(Quantity(value=0, unit="V"))
        # Its budget, which holds a PDK's guideline on a supply's wiring
        # too (`SUPPLY_WIRING`), as its wiring's extracted resistance adds
        # to it after layout.
        budget = value_in(required.max_drop_per_supply, "1") * condition.vdd
        expect(measured, "drop_budget", holds=SUPPLY_WIRING).at_most(
            Quantity(value=budget, unit="V")
        )

    @spec(pvt, current=(_bench, PowerSwitchBench.off_current.call()))
    def test_off_current(self, condition: Condition, current: float) -> None:
        """What the switch leaks into the domain while it is off, the domain
        at ground: its cost while the domain sleeps."""
        required = self.requirements
        leaked = Quantity(value=current, unit="A")
        expect(leaked, "off_current").at_least(Quantity(value=0, unit="A"))
        budget = value_in(required.max_off_current_per_load, "1") * value_in(
            required.load_current, "A"
        )
        expect(leaked, "supply_current_budget").at_most(
            Quantity(value=budget, unit="A")
        )

    def _gate_bench(self, condition: Condition) -> BenchUse[PowerSwitchBench]:
        return use(
            self._bench(condition),
            PowerSwitchBench.gate_energy.call(
                value_in(self.requirements.load_current, "A")
            ),
        )

    @spec(corners() * temperatures(-40, 125), energy=_gate_bench)
    def test_gate_energy(self, condition: Condition, energy: float) -> None:
        """The energy that a cycle of sleep, off and on again, takes from
        what drives the gate."""
        taken = Quantity(value=energy, unit="J")
        expect(taken, "energy").at_least(Quantity(value=0, unit="J"))
        expect(taken, "energy_budget").at_most(self.requirements.max_gate_energy)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        area = Quantity(value=self.layout_size().area, unit="m^2")
        expect(area, "area").at_most(self.requirements.max_area)
