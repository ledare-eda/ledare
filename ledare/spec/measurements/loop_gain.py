# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""LoopGain: the loop gain of an amplifier in unity feedback from an AC
analysis, its DC value, its unity-gain frequency and its phase margin.

Its fixture is a follower whose `inn` is its output, as the OTA's
`in_use` is: the response T, the output's voltage per volt of the AC
source's magnitude, is the closed loop's, and the loop gain is
T / (1 - T), the gain that gives T in unity feedback. A fixture open at
the analysed frequencies is OpenLoopResponse's (open_loop_response.py),
which shares the rest (gain.py). It gives the OTA's `loop`
(blocks/ota/ota.bench).
"""

from __future__ import annotations

from ledare.spec.conditions import Condition
from ledare.spec.measurements import gain, program
from ledare.spec.measurements.figure import Figure
from ledare.spec.measurements.gain_pb2 import GainFigures
from ledare.spec.measurements.loop_gain_pb2 import LoopGainParameters
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation


class LoopGain:
    """The loop gain of a fixture in unity feedback, T / (1 - T) of its
    response T from its AC source to its output: at the lowest frequency,
    where it falls to 1, and the phase margin there."""

    parameters = LoopGainParameters
    result = GainFigures

    def plan(
        self,
        parameters: LoopGainParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        return gain.plan(parameters, fixture)

    def extract(
        self,
        parameters: LoopGainParameters,
        fixture: Fixture,
        results: Results,
    ) -> GainFigures:
        frequency, response = gain.response(parameters, fixture, results)
        return gain.figures(frequency, response / (1 - response))

    def show(
        self,
        parameters: LoopGainParameters,
        fixture: Fixture,
        results: Results,
        result: GainFigures,
    ) -> Figure:
        frequency, response = gain.response(parameters, fixture, results)
        return gain.loop_figure(frequency, response / (1 - response), result)


if __name__ == "__main__":
    program.serve(LoopGain())
