# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The high-voltage wells' check's program as a sweep and a test measure a
block with it: `measure`, the check's report of what it measures from,
which its Rust program (high_voltage_wells_report.rs), the program of a
block's `:<block>_<pdk>_high_voltage_wells_report` action, writes, run as
a process on the files that its action reads (signoff/pool_program.py),
given the cells that the layout drew and the check's `HighVoltageWells`
configuration. Its test, `:<block>_<pdk>_high_voltage_wells`, is
ledare/signoff/reading.py's `high_voltage_wells`, with
high_voltage_wells_reading.py's verdict, which the program doesn't contain."""

from __future__ import annotations

from ledare import runfiles as ledare_runfiles
from ledare.pdk import signoff as signoff_lib
from ledare.signoff import pool, pool_measuring, pool_program
from ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2

# The hazard, its field of `Signoff`, which names the check in
# `known_violations` and `unchecked` too.
HAZARD = "high_voltage_wells"

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path(
    "ledare/toolbox/signoff/high_voltage_wells/high_voltage_wells_report_program"
)

# The type of the report that the program writes, which its callers read it
# as, and a golden test of its fixtures' reports too (fixture_files.py's
# `Program.report`).
REPORT = high_voltage_wells_report_pb2.HighVoltageWellsReport


def measure(given: pool.Given) -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """The check's report of the block's wells' nets, as the program writes
    it, the sign-off file loaded first, as the Python's `measure` loaded
    its answer before it asked for the cells."""
    signoff_lib.load(given.pdk)
    answer = signoff_lib.file_of(given.pdk).high_voltage_wells
    return REPORT.FromString(
        pool_program.run(
            PROGRAM,
            given,
            None,
            # What reading the pool in process raises that the check
            # reports, its report's error: pool_measuring.py's, as the
            # check's own refusals are the program's, which reading the pool
            # never raises.
            pool_measuring.ERRORS,
            cells=True,
            configs=(answer.SerializeToString(),),
            kind=HAZARD,
        )
    )
