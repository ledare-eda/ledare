# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""OpenLoopResponse: an amplifier's open-loop gain from an AC analysis, its
DC gain, its unity-gain frequency and its phase margin.

Its fixture's loop is open at the analysed frequencies, as the OTA's
follower is, closed at DC by an inductor and its `inn` held by a
capacitor, so that the gain is the output's voltage per volt of the AC
source's magnitude. A fixture in unity feedback is LoopGain's
(loop_gain.py), which shares the rest (gain.py). It gives the OTA's
`dc_gain` (blocks/ota/ota.bench): the folded cascode's and the Miller
OTA's `open_loop` find the same figures by the same lines, and are its
next users (proposals/done/measurements.md, "Inventory").
"""

from __future__ import annotations

from ledare.spec.conditions import Condition
from ledare.spec.measurements import gain, program
from ledare.spec.measurements.figure import Figure
from ledare.spec.measurements.gain_pb2 import GainFigures
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation
from ledare.spec.measurements.open_loop_response_pb2 import (
    OpenLoopResponseParameters,
)


class OpenLoopResponse:
    """The gain from a fixture's AC source to its output, the fixture's
    loop open at the analysed frequencies: at the lowest frequency, where
    it falls to 1, and the phase margin there."""

    parameters = OpenLoopResponseParameters
    result = GainFigures

    def plan(
        self,
        parameters: OpenLoopResponseParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        return gain.plan(parameters, fixture)

    def extract(
        self,
        parameters: OpenLoopResponseParameters,
        fixture: Fixture,
        results: Results,
    ) -> GainFigures:
        frequency, response = gain.response(parameters, fixture, results)
        return gain.figures(frequency, response)

    def show(
        self,
        parameters: OpenLoopResponseParameters,
        fixture: Fixture,
        results: Results,
        result: GainFigures,
    ) -> Figure:
        frequency, response = gain.response(parameters, fixture, results)
        return gain.open_loop_figure(frequency, response, result)


if __name__ == "__main__":
    program.serve(OpenLoopResponse())
