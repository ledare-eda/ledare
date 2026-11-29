# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""EnergyPerCycle: the energy that a cycle of a fixture's transient takes
from a supply, the charge that a voltage source drives into the circuit
over a window of it, times the supply's voltage.

The source is a supply, whose own voltage gives the charge, as a logic
gate's supply over a cycle of its input; or the source that stands for a
driver, whose supply gives the charge that it drives, as a gate's driver
draws from its supply the charge of the gate that it raises, and takes it
back to ground after, which costs its supply nothing: so the window is the
cycle, or the part of it in which the source draws on its supply. The
fixture's sources drive the cycle, as a pulse does; the type plans the
transient and reads the window. It shows the source's current into the
circuit over the transient above the running energy integrated from
`start` to `end` (`EnergyPerCycle.show`).
"""

from __future__ import annotations

import math

import numpy as np
import numpy.typing as npt

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.energy_per_cycle_pb2 import (
    EnergyPerCycleParameters,
    EnergyPerCycleResult,
)
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    Simulation,
)

# Fraction of the transient's span within which `start` or `end` counts as
# standing on the frame edge rather than inside the transient.
_END_MARGIN = 1e-3


def _current(
    parameters: EnergyPerCycleParameters, fixture: Fixture, results: Results
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The transient's time, in seconds, and the current that the source
    drives into the circuit (the negative of ngspice's source current), in
    amperes."""
    (transient,) = results.sessions[0]
    source = fixture.source(parameters.source).name
    # ngspice's current flows from p through the source to n: what it
    # drives into the circuit is its negative.
    return transient.x, -np.real(transient.i(source))


def _running_integral(
    x: npt.NDArray[np.float64],
    y: npt.NDArray[np.float64],
    start: float,
    stop: float,
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The abscissae from `start` to `stop` (with the samples strictly
    between them) and the running trapezoidal integral of `y` from `start`
    up to each, by the same trapezoids and interpolated endpoints as
    `analysis.integral`."""
    xs = np.asarray(x, dtype=float)
    ys = np.real(np.asarray(y)).astype(float)
    inside = (xs > start) & (xs < stop)
    points = np.concatenate([[start], xs[inside], [stop]])
    values = np.concatenate(
        [[np.interp(start, xs, ys)], ys[inside], [np.interp(stop, xs, ys)]]
    )
    trapezoids = np.diff(points) * (values[1:] + values[:-1]) / 2
    cumulative = np.concatenate([[0.0], np.cumsum(trapezoids)])
    return points, cumulative


class EnergyPerCycle:
    """The energy that a window of a fixture's transient takes from a
    supply: the charge that the source drives into the circuit over it,
    integrated by the trapezoidal rule, times the supply's voltage."""

    parameters = EnergyPerCycleParameters
    result = EnergyPerCycleResult

    def plan(
        self,
        parameters: EnergyPerCycleParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """The transient that `parameters` state, of `fixture`, whose role
        it checks; raises ValueError for a transient that can't run, or a
        window that isn't within it."""
        fixture.source(parameters.source)
        step = value_in(parameters.step, "s")
        stop = value_in(parameters.stop, "s")
        max_step = value_in(parameters.max_step, "s")
        if not (0 < step and 0 < stop and 0 < max_step):
            raise ValueError(
                f"a transient of steps of {step:g} s, at most {max_step:g} s, "
                f"to {stop:g} s"
            )
        start = value_in(parameters.start, "s")
        end = value_in(parameters.end, "s")
        if not 0 <= start < end <= stop:
            raise ValueError(
                f"a window from {start:g} s to {end:g} s, of a transient from "
                f"0 to {stop:g} s"
            )
        return Simulation(analyses=(Tran(step, stop, max_step_s=max_step),))

    def extract(
        self,
        parameters: EnergyPerCycleParameters,
        fixture: Fixture,
        results: Results,
    ) -> EnergyPerCycleResult:
        time, current = _current(parameters, fixture, results)
        charge = analysis.integral(
            time,
            current,
            value_in(parameters.start, "s"),
            value_in(parameters.end, "s"),
        )
        supply = value_in(parameters.supply, "V")
        return EnergyPerCycleResult(energy=Quantity(value=supply * charge, unit="J"))

    def show(
        self,
        parameters: EnergyPerCycleParameters,
        fixture: Fixture,
        results: Results,
        result: EnergyPerCycleResult,
    ) -> shown.Figure:
        """The source's current into the circuit over the transient above
        the running energy integrated from `start` to `end`, ending at the
        result's `energy` where it is finite."""
        time, current = _current(parameters, fixture, results)
        start = value_in(parameters.start, "s")
        end = value_in(parameters.end, "s")
        supply = value_in(parameters.supply, "V")
        energy = value_in(result.energy, "J")
        window_time, charge = _running_integral(time, current, start, end)
        running_energy = supply * charge
        # Pin the final plotted point to `extract`'s own energy so the curve
        # ends at its marker even when `np.cumsum` and `analysis.integral`
        # differ in summation order, while keeping earlier values as they are.
        running_energy[-1] = energy
        finite = math.isfinite(energy)
        t0, t1 = float(time[0]), float(time[-1])
        margin = _END_MARGIN * (t1 - t0)
        references: list[shown.Reference] = []
        if t0 + margin < start < t1 - margin:
            references.append(shown.reference("x", start, "start"))
        if t0 + margin < end < t1 - margin:
            references.append(shown.reference("x", end, "end"))
        markers = [shown.marker(end, energy, "energy", "energy")] if finite else []
        fields = [shown.place("energy", 1, "y")] if finite else []
        caption = (
            "energy is the supply voltage times the charge the source drives "
            "into the circuit over the window from start to end. The charge is "
            "integrated by the trapezoidal rule over every sample of the "
            "simulation within the window, with its ends interpolated."
        )
        if not finite:
            caption += " The energy is not a finite number."
        x = shown.axis("time", "s")
        return shown.figure(
            [
                shown.panel(
                    x,
                    shown.axis("current into circuit", "A"),
                    [shown.curve("current", time, current)],
                    references=references,
                ),
                shown.panel(
                    x,
                    shown.axis("energy taken from supply", "J"),
                    [shown.curve("energy", window_time, running_energy)],
                    markers=markers,
                ),
            ],
            caption,
            fields,
            shared_x=True,
        )


if __name__ == "__main__":
    program.serve(EnergyPerCycle())
