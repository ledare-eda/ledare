"""LogicTransfer: a logic gate's static levels, switching threshold and gain,
from a DC sweep of its input from ground to the supply.

Its fixture drives the gate's input through the voltage source that it
sweeps, in `points` steps of the supply over them, so that the sweep's
value is the input's voltage. The output's levels are its values at the
sweep's ends, the high one at ground's end for an inverting gate and at
the supply's for a non-inverting one. The threshold is where the output
first crosses, in its direction, falling for an inverting gate and rising
for a non-inverting one, `level`, half the supply, or, without one, the
input itself, interpolated linearly between the sweep's points either
side, unset where the output doesn't cross within the sweep, so that the
levels and the gain stand. The gain is the steepest slope of the output in
its direction, of numpy's `gradient` over the points.
"""

from __future__ import annotations

import numpy as np

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Dc
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.logic_transfer_pb2 import (
    LogicTransferParameters,
    LogicTransferResult,
)
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation


class LogicTransfer:
    """A logic gate's transfer curve, its input swept from ground to the
    supply: its levels, its threshold and its steepest gain."""

    parameters = LogicTransferParameters
    result = LogicTransferResult

    def plan(
        self,
        parameters: LogicTransferParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """The sweep, of `fixture`, whose roles it checks; raises
        ValueError for a supply or a count of points that can't make one."""
        fixture.net(parameters.output)
        source = fixture.source(parameters.source).name
        supply = value_in(parameters.supply, "V")
        points = parameters.points
        if not (0 < supply and 0 < points):
            raise ValueError(f"a sweep to {supply:g} V in {points} steps")
        return Simulation(analyses=(Dc(source, 0, supply, supply / points),))

    def extract(
        self,
        parameters: LogicTransferParameters,
        fixture: Fixture,
        results: Results,
    ) -> LogicTransferResult:
        (dc,) = results.sessions[0]
        vin = dc.x
        vout = np.real(dc.v(fixture.net(parameters.output)))
        inverting = parameters.inverting
        slopes = np.gradient(vout, vin)
        high, low = (vout[0], vout[-1]) if inverting else (vout[-1], vout[0])
        found = LogicTransferResult(
            high=Quantity(value=float(high), unit="V"),
            low=Quantity(value=float(low), unit="V"),
            gain=Quantity(
                value=float(np.max(-slopes if inverting else slopes)), unit="V/V"
            ),
        )
        direction = "falling" if inverting else "rising"
        crossed, level = (
            (vout, value_in(parameters.level, "V"))
            if parameters.HasField("level")
            else (vout - vin, 0)
        )
        try:
            threshold = analysis.crossing(vin, crossed, level, direction)
        except ValueError:
            # The output doesn't cross within the sweep: an expectation
            # that reads the threshold records its absence as its error,
            # and the levels and the gain stand.
            return found
        found.threshold.CopyFrom(Quantity(value=threshold, unit="V"))
        return found


if __name__ == "__main__":
    program.serve(LogicTransfer())
