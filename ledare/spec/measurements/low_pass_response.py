"""LowPassResponse: a low-pass circuit's response from an AC analysis, its
gain in the passband and its bandwidth, where it has fallen 3 dB.

Its fixture drives the circuit from one AC source, and its response is the
output's voltage per volt of the source's AC magnitude, as
OpenLoopResponse's is (open_loop_response.py), whose analysis and response
it shares (gain.py); it reports other figures of it: the gain at the
analysis's lowest frequency, which is in the passband, and the first
frequency where the gain has fallen 3 dB below that, interpolated in
decibels against the frequency's logarithm (`analysis.cutoff_frequency`).
"""

from __future__ import annotations

import numpy as np

from ledare import analysis
from ledare.quantity.quantity import Quantity
from ledare.spec.conditions import Condition
from ledare.spec.measurements import gain, program
from ledare.spec.measurements.low_pass_response_pb2 import (
    LowPassResponseParameters,
    LowPassResponseResult,
)
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation


class LowPassResponse:
    """The response from a fixture's AC source to its output, flat at the
    lowest frequency and falling above it: its gain there, and its
    bandwidth, where it has fallen 3 dB."""

    parameters = LowPassResponseParameters
    result = LowPassResponseResult

    def plan(
        self,
        parameters: LowPassResponseParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        return gain.plan(parameters, fixture)

    def extract(
        self,
        parameters: LowPassResponseParameters,
        fixture: Fixture,
        results: Results,
    ) -> LowPassResponseResult:
        frequency, response = gain.response(parameters, fixture, results)
        found = LowPassResponseResult(
            gain=Quantity(value=float(np.abs(response)[0]), unit="V/V")
        )
        try:
            bandwidth_hz = analysis.cutoff_frequency(frequency, response)
        except ValueError:
            # It doesn't fall 3 dB within the analysis: an expectation that
            # reads the bandwidth records its absence as its error.
            return found
        found.bandwidth.CopyFrom(Quantity(value=bandwidth_hz, unit="Hz"))
        return found


if __name__ == "__main__":
    program.serve(LowPassResponse())
