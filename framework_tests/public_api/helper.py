# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Pure helper library for `//framework_tests/public_api:dc_offset`."""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.measurements import analysis


def drive_level(source_value: circuit_pb2.SourceValue, target: Quantity) -> float:
    """Midpoint of the fixture's nominal DC level and `target`."""
    return analysis.value_at([0.0, 1.0], [source_value.dc, value_in(target, "V")], 0.5)
