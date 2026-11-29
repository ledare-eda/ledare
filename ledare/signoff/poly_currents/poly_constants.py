# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes `ledare/sim/tolerances.py`'s `STATIC_RELTOL` as a `PythonConstants`
protobuf to the path given on the command line, for
`poly_currents_reading_rust_test` to hold `poly_currents_reading::STATIC_RELTOL`
to it standalone. It holds no judging code."""

from __future__ import annotations

import sys
from pathlib import Path

from ledare.signoff.voltages.python_constants_pb2 import PythonConstants
from ledare.sim import tolerances


def constants() -> PythonConstants:
    """Python's `STATIC_RELTOL`, as `poly_currents_reading` copies it."""
    return PythonConstants(static_reltol=tolerances.STATIC_RELTOL)


if __name__ == "__main__":
    Path(sys.argv[1]).write_bytes(constants().SerializeToString())
