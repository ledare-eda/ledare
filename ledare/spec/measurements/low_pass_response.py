# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""LowPassResponse: a low-pass circuit's response from an AC analysis, its
gain in the passband and its bandwidth, where it has fallen 3 dB.

Its fixture drives the circuit from one AC source, and its response is the
output's voltage per volt of the source's AC magnitude, as
OpenLoopResponse's is (open_loop_response.py), whose analysis and response
it shares (gain.py); it reports other figures of it, a low-pass
response's (`gain.low_pass`): the gain at the analysis's lowest frequency,
which is in the passband, and the first frequency where the gain has fallen
3 dB below that, interpolated in decibels against the frequency's logarithm
(`analysis.cutoff_frequency`). It shows the response's magnitude in dB
against frequency, with its gain, the 3 dB drop below it, and its
bandwidth where it crosses (`gain.low_pass_figure`). A fixture driven and
read differentially is DifferentialLowPassResponse's
(differential_low_pass_response.py), which reports the same figures of its
response.
"""

from __future__ import annotations

from ledare.spec.conditions import Condition
from ledare.spec.measurements import gain, program
from ledare.spec.measurements.figure import Figure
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
        return gain.low_pass(frequency, response)

    def show(
        self,
        parameters: LowPassResponseParameters,
        fixture: Fixture,
        results: Results,
        result: LowPassResponseResult,
    ) -> Figure:
        frequency, response = gain.response(parameters, fixture, results)
        return gain.low_pass_figure(frequency, response, result)


if __name__ == "__main__":
    program.serve(LowPassResponse())
