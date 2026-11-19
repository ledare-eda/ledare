"""Specification of a buck converter's power stage.

What a use requires, the converter around the stage (its load's current,
its controller's timing, its inductor and output capacitor) and the
limits on the switches' drops, lx's undershoot, the energy per period and
the area, are the requirements (`requirements/<pdk>.txtpb`), whose
comments say where each comes from.
"""

from __future__ import annotations

from blocks.buck_stage.buck_stage_bench import BuckStageBench, converter_of, period_s
from blocks.buck_stage.buck_stage_pb2 import (
    BuckStageParameters,
    BuckStageRequirements,
    Switching,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, pvt, supplies, temperatures
from ledare.spec.spec import (
    SUPPLY_WIRING,
    Activity,
    Spec,
    activity,
    expect,
    spec,
)

# How far the inductor's average current over the last period may move
# from the period before: a thousandth, the transient's reltol, within
# which ngspice gives each time point, so that the period that the
# electromigration and voltage checks read is periodic to the
# simulation's own accuracy (README.md, "Bench").
_DRIFT = 1e-3


class BuckStageSpec(
    Spec[BuckStageParameters, BuckStageRequirements],
    no_operating_point=(
        "a converter's stage switches without pause: its use, a supply of "
        "0.9 to 1.1 of nominal into an output at half of it, never holds "
        "either switch on, as a converter in dropout holds its high side"
    ),
):
    def _bench(self, condition: Condition) -> BuckStageBench:
        """The stage in the converter that its use's requirements state."""
        return BuckStageBench(self.dut, condition, converter_of(self.requirements))

    @activity
    def switching(self, condition: Condition) -> Activity:
        """The converter switching at its use's rate, duty cycle and dead
        time, into its inductor and its load at the load's current: what
        its use sustains, lx falling below vss in each dead time. Its gates'
        edges are ideal, as no use states what drives them."""
        bench = self._bench(condition)
        return Activity(
            bench.converter_testbench(),
            bench.converter_transient(),
            period_s(bench.converter),
        )

    def _drop_budget(self, condition: Condition) -> Quantity:
        """The most that each switch may drop at the load current, the
        requirements' fraction of the condition's supply."""
        fraction = value_in(self.requirements.max_drop_per_supply, "1")
        return Quantity(value=fraction * condition.vdd, unit="V")

    def _high_side_drop(self, condition: Condition) -> BenchUse[BuckStageBench]:
        """MP's drop, from the condition's supply, which the bench binds."""
        bench = self._bench(condition)
        return use(bench, bench.drop(high_side=True))

    def _low_side_drop(self, condition: Condition) -> BenchUse[BuckStageBench]:
        """MN's drop, from vss to lx."""
        bench = self._bench(condition)
        return use(bench, bench.drop(high_side=False))

    def _switching(self, condition: Condition) -> BenchUse[BuckStageBench]:
        """The converter's last period, from the condition's supply and of
        the bench's converter, which the bench binds."""
        bench = self._bench(condition)
        return use(bench, bench.switching())

    @spec(pvt, drop=_high_side_drop)
    def test_high_side_drop(self, condition: Condition, drop: Quantity) -> None:
        """How far MP drops the load's current, from vdd's pin to lx's: the
        switch's resistance and its wiring's together."""
        # MP passes the current from vdd to lx, so lx is below vdd: a floor
        # that checks the measurement (its sign).
        expect(drop, "drop").at_least(Quantity(value=0, unit="V"))
        # Its budget, which holds a PDK's guideline on a supply's wiring
        # too (`SUPPLY_WIRING`), as its wiring's extracted resistance adds
        # to it after layout.
        expect(drop, "drop_budget", holds=SUPPLY_WIRING).at_most(
            self._drop_budget(condition)
        )

    @spec(pvt, drop=_low_side_drop)
    def test_low_side_drop(self, condition: Condition, drop: Quantity) -> None:
        """How far MN drops the load's current, from vss's pin to lx's."""
        expect(drop, "drop").at_least(Quantity(value=0, unit="V"))
        # Its budget, which holds a PDK's guideline on a supply's wiring
        # too (`SUPPLY_WIRING`), as its wiring's extracted resistance adds
        # to it after layout.
        expect(drop, "drop_budget", holds=SUPPLY_WIRING).at_most(
            self._drop_budget(condition)
        )

    @spec(
        corners() * temperatures(-40, 125) * supplies(0.9, 1.1),
        switching=_switching,
    )
    def test_switching(self, condition: Condition, switching: Switching) -> None:
        """The converter's last period: lx's undershoot in the dead times,
        which MN's body diode clamps, and the energy that the stage and its
        gates' drivers lose."""
        required = self.requirements
        # lx falls below vss in each dead time, as the stage's statement of
        # MN's drain junction says: a floor that checks it.
        # The floor in the requirement's unit, as a range's bounds are in one.
        expect(switching.undershoot, "undershoot").between(
            Quantity(value=0, unit=required.max_undershoot.unit),
            required.max_undershoot,
        )
        # The bench's premises: the inductor carries the load's current,
        # within a tenth, as the stage's drops and the diode's lower the
        # output; it conducts continuously, its current never reversing; and
        # the period is periodic, its average current as the period
        # before's.
        expect(switching.inductor_current, "inductor_current").within_relative(
            required.load_current, 0.1
        )
        expect(switching.inductor_minimum, "inductor_minimum").at_least(
            Quantity(value=0, unit="A")
        )
        expect(switching.inductor_drift, "inductor_drift").at_most(
            Quantity(value=_DRIFT, unit="1")
        )
        expect(switching.energy, "energy").at_least(Quantity(value=0, unit="J"))
        expect(switching.energy, "energy_budget").at_most(required.max_energy_per_cycle)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        area = self.layout_size().area
        expect(area, "area").at_most(self.requirements.max_area)
