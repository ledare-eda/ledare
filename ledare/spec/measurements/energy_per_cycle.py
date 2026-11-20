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
transient and reads the window.
"""

from __future__ import annotations

import numpy as np

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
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
        (transient,) = results.sessions[0]
        source = fixture.source(parameters.source).name
        # ngspice's current flows from p through the source to n: what it
        # drives into the circuit is its negative.
        charge = analysis.integral(
            transient.x,
            -np.real(transient.i(source)),
            value_in(parameters.start, "s"),
            value_in(parameters.end, "s"),
        )
        supply = value_in(parameters.supply, "V")
        return EnergyPerCycleResult(energy=Quantity(value=supply * charge, unit="J"))


if __name__ == "__main__":
    program.serve(EnergyPerCycle())
