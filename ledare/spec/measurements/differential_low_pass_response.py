# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""DifferentialLowPassResponse: a fully differential low-pass circuit's
response from an AC analysis, its gain in the passband and its bandwidth,
where it has fallen 3 dB.

Its fixture drives the circuit from a pair of sources 180 degrees apart and
reads it from a pair of outputs: its response is the outputs' difference
per volt of the full differential excitation, the difference of the two
sources' phasors, which at phases 0 and 180 degrees is the sum of their AC
magnitudes, 1 V of two sources of 0.5 V. It reports a low-pass response's
figures of it (`gain.low_pass`), and shows its differential magnitude in dB
against frequency (`gain.low_pass_figure`), as LowPassResponse does of a
fixture driven and read at one source and one output
(low_pass_response.py), whose result it shares.
"""

from __future__ import annotations

import numpy as np
import numpy.typing as npt

from ledare.spec.conditions import Condition
from ledare.spec.measurements import gain, program
from ledare.spec.measurements.differential_low_pass_response_pb2 import (
    DifferentialLowPassResponseParameters,
)
from ledare.spec.measurements.figure import Figure
from ledare.spec.measurements.low_pass_response_pb2 import LowPassResponseResult
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    RoleError,
    Simulation,
)


def _excitation(
    parameters: DifferentialLowPassResponseParameters, fixture: Fixture
) -> float:
    """The full differential excitation, the difference of the sources'
    phasors, the sum of their AC magnitudes; raises RoleError where the
    positive source drives none or not at phase 0, or the negative none or
    not at 180 degrees."""
    positive = fixture.source(parameters.positive_source).voltage_source.value
    negative = fixture.source(parameters.negative_source).voltage_source.value
    if positive.ac_magnitude == 0 or positive.ac_phase_degrees != 0:
        raise RoleError(
            f"the role positive_source: the fixture's {parameters.positive_source.name} "
            "drives no AC analysis of phase 0"
        )
    if negative.ac_magnitude == 0 or negative.ac_phase_degrees != 180:
        raise RoleError(
            f"the role negative_source: the fixture's {parameters.negative_source.name} "
            "drives no AC analysis of phase 180 degrees"
        )
    return positive.ac_magnitude + negative.ac_magnitude


def _response(
    parameters: DifferentialLowPassResponseParameters,
    fixture: Fixture,
    results: Results,
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.complex128]]:
    """The analysis's frequencies, in hertz, and the outputs' difference at
    each per volt of the full differential excitation."""
    (ac,) = results.sessions[0]
    positive = np.asarray(ac.v(fixture.net(parameters.positive_output)))
    negative = np.asarray(ac.v(fixture.net(parameters.negative_output)))
    return ac.x, (positive - negative) / _excitation(parameters, fixture)


class DifferentialLowPassResponse:
    """The response from a fixture's pair of AC sources to its pair of
    outputs, flat at the lowest frequency and falling above it: its gain
    there, and its bandwidth, where it has fallen 3 dB."""

    parameters = DifferentialLowPassResponseParameters
    result = LowPassResponseResult

    def plan(
        self,
        parameters: DifferentialLowPassResponseParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        fixture.net(parameters.positive_output)
        fixture.net(parameters.negative_output)
        _excitation(parameters, fixture)
        return gain.sweep(parameters)

    def extract(
        self,
        parameters: DifferentialLowPassResponseParameters,
        fixture: Fixture,
        results: Results,
    ) -> LowPassResponseResult:
        frequency, response = _response(parameters, fixture, results)
        return gain.low_pass(frequency, response)

    def show(
        self,
        parameters: DifferentialLowPassResponseParameters,
        fixture: Fixture,
        results: Results,
        result: LowPassResponseResult,
    ) -> Figure:
        frequency, response = _response(parameters, fixture, results)
        return gain.low_pass_figure(frequency, response, result, "differential gain")


if __name__ == "__main__":
    program.serve(DifferentialLowPassResponse())
