# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A measurement type whose helper, in its `deps`, reads the environment:
the fixture of purity_sources_test.py, whose purity test fails."""

from __future__ import annotations

from ledare.spec.measurements import program
from ledare.spec.measurements.library.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
    AmplifierOffsetResult,
)
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Op,
    Results,
    Simulation,
    drive,
)
from ledare.spec.measurements.testdata.environment import level


class Impure:
    """Drives VIN at a level that the environment sets."""

    parameters = AmplifierOffsetParameters
    result = AmplifierOffsetResult

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
    ) -> Simulation:
        return Simulation((Op(),), drives=(drive("VIN", level()),))

    def extract(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> AmplifierOffsetResult:
        return AmplifierOffsetResult()


if __name__ == "__main__":
    program.serve(Impure())
