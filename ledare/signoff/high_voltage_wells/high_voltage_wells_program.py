"""The high-voltage wells' check's program as a sweep and a test measure a
block with it: `measure`, the check's report of what it measures from,
which its Rust program (high_voltage_wells_report.rs), the program of a
block's `:<block>_<pdk>_high_voltage_wells_report` action, writes, run as
a process on the files that its action reads (signoff/pool_program.py),
given the cells that the layout drew and the PDK's sign-off file, whose
answer to the hazard it holds the wells by. Its test,
`:<block>_<pdk>_high_voltage_wells`, is ledare/signoff/reading.py's
`high_voltage_wells`, with high_voltage_wells_reading.py's verdict, which
the program doesn't contain."""

from __future__ import annotations

from ledare.pdk import signoff as signoff_lib
from ledare.signoff import pool, pool_measuring, pool_program
from ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2
from ledare.signoff.high_voltage_wells.high_voltage_wells import HighVoltageWellsError

# The hazard, its field of `Signoff`, which names the check in
# `known_violations` and `unchecked` too.
HAZARD = "high_voltage_wells"

# What reading the pool in process raises that the check's Python
# reported, its report's error (high_voltage_wells.py's `measure_target`).
REPORTED = (*pool_measuring.ERRORS, HighVoltageWellsError)

# The program, in the runfiles, as its action builds it.
PROGRAM = "_main/ledare/signoff/high_voltage_wells/high_voltage_wells_report_program"


def measure(
    given: pool.Given,
) -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """The check's report of the block's wells' nets, as the program writes
    it, the sign-off file loaded first, as the Python's `measure` loaded
    its answer before it asked for the cells."""
    signoff_lib.load(given.pdk)
    return high_voltage_wells_report_pb2.HighVoltageWellsReport.FromString(
        pool_program.run(
            PROGRAM,
            given,
            None,
            REPORTED,
            signoff=signoff_lib.file_of(given.pdk).SerializeToString(),
            cells=True,
        )
    )
