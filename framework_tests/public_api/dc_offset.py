# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A minimal measurement type declared outside `//ledare:internal`.

Exercises the public measurement API (`//ledare/spec/measurements`,
`//ledare/quantity`, `//ledare/circuit:circuit_py_pb2`), a pure helper library
in the caller's own package, and the generated `<name>_purity` test.
"""

from __future__ import annotations

import numpy as np

from framework_tests.public_api import helper
from framework_tests.public_api.dc_offset_pb2 import (
    DcOffsetParameters,
    DcOffsetResult,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.figure import Figure
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Op,
    Results,
    Simulation,
    drive,
)


class DcOffset:
    """Measures `v(output) - target` at the midpoint drive level."""

    parameters = DcOffsetParameters
    result = DcOffsetResult

    def plan(
        self,
        parameters: DcOffsetParameters,
        fixture: Fixture,
    ) -> Simulation:
        fixture.net(parameters.output)
        source = fixture.source(parameters.input)
        level = helper.drive_level(source.value, parameters.target)
        return Simulation((Op(),), drives=(drive(parameters.input.name, level),))

    def extract(
        self,
        parameters: DcOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> DcOffsetResult:
        (op,) = results.sessions[0]
        output = fixture.net(parameters.output)
        measured = float(np.asarray(op.scalar_v(output)))
        offset = measured - value_in(parameters.target, "V")
        return DcOffsetResult(offset=Quantity(value=offset, unit="V"))

    def show(
        self,
        parameters: DcOffsetParameters,
        fixture: Fixture,
        results: Results,
        result: DcOffsetResult,
    ) -> Figure:
        (op,) = results.sessions[0]
        output = fixture.net(parameters.output)
        _ = op.scalar_v(output)
        offset = value_in(result.offset, "V")
        return shown.figure(
            panels=(
                shown.panel(
                    x=shown.axis("Point", "1"),
                    y=shown.axis("Offset", "V"),
                    curves=(shown.points(output, [0.0], [offset]),),
                    markers=(shown.marker(0.0, offset, "offset", field="offset"),),
                    references=(shown.reference("y", 0.0, "target"),),
                ),
            ),
            caption="DC output offset relative to the target level.",
            fields=(shown.place("offset", 0, "y"),),
        )


if __name__ == "__main__":
    program.serve(DcOffset())
