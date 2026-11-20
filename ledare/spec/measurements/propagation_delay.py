"""PropagationDelay: a logic gate's delays, from each edge of its input to
the output's edge that it drives, in a transient.

Its fixture drives the input through a rising and a falling edge, as a
pulse does; the type plans the transient that its parameters state, so
that an instance beside another of the same transient, as an
EnergyPerCycle of the same cycle, shares its simulation. Each edge is
timed where it first crosses `level`, half the supply, interpolated
linearly between the transient's points either side. The output's rising
edge follows the input's falling one for an inverting gate, and its rising
one for a non-inverting gate; and its falling edge the other.
"""

from __future__ import annotations

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation
from ledare.spec.measurements.propagation_delay_pb2 import (
    PropagationDelayParameters,
    PropagationDelayResult,
)


class PropagationDelay:
    """A logic gate's delays, from its input's edges to its output's, each
    timed at a level, half the supply."""

    parameters = PropagationDelayParameters
    result = PropagationDelayResult

    def plan(
        self,
        parameters: PropagationDelayParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """The transient that `parameters` state, of `fixture`, whose roles
        it checks; raises ValueError for a transient that can't run."""
        fixture.net(parameters.input)
        fixture.net(parameters.output)
        step = value_in(parameters.step, "s")
        stop = value_in(parameters.stop, "s")
        max_step = value_in(parameters.max_step, "s")
        if not (0 < step and 0 < stop and 0 < max_step):
            raise ValueError(
                f"a transient of steps of {step:g} s, at most {max_step:g} s, "
                f"to {stop:g} s"
            )
        return Simulation(analyses=(Tran(step, stop, max_step_s=max_step),))

    def extract(
        self,
        parameters: PropagationDelayParameters,
        fixture: Fixture,
        results: Results,
    ) -> PropagationDelayResult:
        (transient,) = results.sessions[0]
        t = transient.x
        level = value_in(parameters.level, "V")
        vin = transient.v(fixture.net(parameters.input))
        vout = transient.v(fixture.net(parameters.output))
        input_rise = analysis.crossing(t, vin, level, "rising")
        input_fall = analysis.crossing(t, vin, level, "falling")
        output_rise = analysis.crossing(t, vout, level, "rising")
        output_fall = analysis.crossing(t, vout, level, "falling")
        # The input's edges that drive the output's rise and its fall.
        drives_rise, drives_fall = (
            (input_fall, input_rise)
            if parameters.inverting
            else (input_rise, input_fall)
        )
        return PropagationDelayResult(
            rising=Quantity(value=output_rise - drives_rise, unit="s"),
            falling=Quantity(value=output_fall - drives_fall, unit="s"),
        )


if __name__ == "__main__":
    program.serve(PropagationDelay())
