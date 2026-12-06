# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Reading: a search of two stages that gives what it reads of its last
stage's first analysis, to the bit, the fixture of plots_test.py, which
holds what a type's program reads of the plot that an analysis result names
to the values that the tests' own reader of raw plots gives of it."""

from __future__ import annotations

import numpy as np

from ledare.quantity.quantity import Quantity
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Done,
    Fixture,
    Op,
    Results,
    Simulation,
    Step,
)
from ledare.spec.measurements.testdata.reading_pb2 import (
    ReadingParameters,
    ReadingResult,
    ReadingState,
)


class Reading:
    """Its advance ends the search with the sweep and `inp`'s voltage as
    its state; its extraction gives `inp`'s last voltage less `held`'s."""

    parameters = ReadingParameters
    result = ReadingResult
    max_stages = 2

    def plan(self, parameters: ReadingParameters, fixture: Fixture) -> Step:
        return Step((Simulation(analyses=(Op(),)),), ReadingState())

    def advance(
        self, parameters: ReadingParameters, fixture: Fixture, results: Results
    ) -> Done:
        first = results.sessions[0][0]
        voltage = first.v(fixture.net(parameters.inp))
        values = np.concatenate([first.x, np.real(voltage), np.imag(voltage)])
        return Done(ReadingState(values=values.tolist()))

    def extract(
        self, parameters: ReadingParameters, fixture: Fixture, results: Results
    ) -> ReadingResult:
        first = results.sessions[0][0]
        inp = np.real(first.v(fixture.net(parameters.inp)))
        held = np.real(first.v(fixture.net(parameters.held)))
        return ReadingResult(offset=Quantity(value=float(inp[-1] - held[-1]), unit="V"))


if __name__ == "__main__":
    program.serve(Reading())
