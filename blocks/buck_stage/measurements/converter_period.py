"""ConverterPeriod, the buck stage's own measurement type: a buck
converter's periodic state, its last period of a transient from both
switches off and the inductor without current, and what it does to the
stage. One user (proposals/done/measurements.md, "Custom types").

Its fixture is the converter around the stage, whose gates' sources drive
them apart with pulses of `period`, which its bench times, and whose
inductor a source of 0 V meters; the type plans `periods` periods and
reads the last: how far lx falls below ground and rises above the supply;
the energy that the period loses, what the supply and the gates' drivers
give the stage less what it passes on to the inductor, each by the
trapezoidal rule; and the inductor's average and least currents, and how
far its average moved from the period before's.

A gate's driver takes from the supply the charge that it drives into its
gate while it pulls the gate up, from the start of its rising edge to the
start of its falling one, at the supply's voltage; pulling it down, it
takes the charge to ground, which costs its supply nothing. The high side's
gate is up from its rise to the next period's fall, a window that wraps
around the period's start.
"""

from __future__ import annotations

import numpy as np

from blocks.buck_stage.measurements.converter_period_pb2 import (
    ConverterPeriodParameters,
    ConverterPeriodResult,
)
from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation


def _windows(
    parameters: ConverterPeriodParameters,
) -> tuple[float, float, float, float]:
    """The gates' edges in a period, from its start: the high side's fall
    and rise and the low side's rise and fall, in seconds."""
    return (
        value_in(parameters.high_gate_falls, "s"),
        value_in(parameters.high_gate_rises, "s"),
        value_in(parameters.low_gate_rises, "s"),
        value_in(parameters.low_gate_falls, "s"),
    )


class ConverterPeriod:
    """The last period of a buck converter's transient, and what it does to
    its stage."""

    parameters = ConverterPeriodParameters
    result = ConverterPeriodResult

    def plan(
        self,
        parameters: ConverterPeriodParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """`periods` periods of the transient, of `fixture`, whose roles it
        checks; raises ValueError for a transient that can't run, fewer
        periods than a last and one before it, or gates' edges outside a
        period or out of their order."""
        for source in (
            parameters.supply,
            parameters.high_gate,
            parameters.low_gate,
            parameters.meter,
        ):
            fixture.source(source)
        fixture.net(parameters.lx)
        period = value_in(parameters.period, "s")
        step = value_in(parameters.step, "s")
        max_step = value_in(parameters.max_step, "s")
        if not (0 < step and 0 < period and 0 < max_step):
            raise ValueError(
                f"a transient of steps of {step:g} s, at most {max_step:g} s, "
                f"of periods of {period:g} s"
            )
        if parameters.periods < 2:
            raise ValueError(
                f"{parameters.periods} periods, where the last is read beside "
                "the one before it"
            )
        high_falls, high_rises, low_rises, low_falls = _windows(parameters)
        if not 0 <= high_falls < high_rises <= low_rises < low_falls <= period:
            raise ValueError(
                f"gates' edges at {high_falls:g}, {high_rises:g}, {low_rises:g} "
                f"and {low_falls:g} s, of a period of {period:g} s"
            )
        return Simulation(
            analyses=(Tran(step, parameters.periods * period, max_step_s=max_step),)
        )

    def extract(
        self,
        parameters: ConverterPeriodParameters,
        fixture: Fixture,
        results: Results,
    ) -> ConverterPeriodResult:
        (result,) = results.sessions[0]
        supply = value_in(parameters.supply_voltage, "V")
        period = value_in(parameters.period, "s")
        start = (parameters.periods - 1) * period
        stop = parameters.periods * period
        x = np.asarray(result.x)
        last = (x >= start) & (x <= stop)
        lx = np.real(result.v(fixture.net(parameters.lx)))
        # ngspice's current of a source flows from p through it to n: what
        # the supply drives into the stage, and the gates' drivers into the
        # gates, are their negatives; the meter's is what lx gives the
        # inductor.
        supplied = -np.real(result.i(fixture.source(parameters.supply).name))
        inductor = np.real(result.i(fixture.source(parameters.meter).name))
        given = supply * analysis.integral(x, supplied, start, stop)
        passed_on = analysis.integral(x, lx * inductor, start, stop)
        high_falls, high_rises, low_rises, low_falls = _windows(parameters)
        high = -np.real(result.i(fixture.source(parameters.high_gate).name))
        low = -np.real(result.i(fixture.source(parameters.low_gate).name))
        drivers = supply * (
            analysis.integral(x, high, start, start + high_falls)
            + analysis.integral(x, high, start + high_rises, stop)
            + analysis.integral(x, low, start + low_rises, start + low_falls)
        )
        average = analysis.integral(x, inductor, start, stop) / period
        before = analysis.integral(x, inductor, start - period, start) / period
        return ConverterPeriodResult(
            undershoot=Quantity(value=-float(np.min(lx[last])), unit="V"),
            rise_above_supply=Quantity(
                value=float(np.max(lx[last])) - supply, unit="V"
            ),
            energy=Quantity(value=given + drivers - passed_on, unit="J"),
            inductor_current=Quantity(value=average, unit="A"),
            inductor_minimum=Quantity(value=float(np.min(inductor[last])), unit="A"),
            inductor_drift=Quantity(
                value=abs(average - before) / abs(average), unit="1"
            ),
        )


if __name__ == "__main__":
    program.serve(ConverterPeriod())
