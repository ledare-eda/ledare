"""The voltage check's program as a sweep and a test measure a block with
it: `measure`, the check's report of what it measures from, which its
Rust program (voltages_report.rs), the program of a block's
`:<block>_<pdk>_voltages_report` action, writes, run as a process on the
files that its action reads (signoff/pool_program.py), with the estimates
that the check's generated listing gives where no answers file is given.
Its test, `:<block>_<pdk>_voltages`, is ledare/signoff/reading.py's
`voltages`, with voltages_reading.py's verdict, which the program doesn't
contain."""

from __future__ import annotations

from ledare.pdk.voltages_estimates_listing import ESTIMATES
from ledare.signoff import pool, pool_measuring, pool_program
from ledare.signoff.voltages import voltages_report_pb2
from ledare.signoff.voltages.voltages import VoltagesError

# What reading the pool in process raises that the check's Python
# reported, its report's error (voltages.py's `measure_target`).
REPORTED = (*pool_measuring.ERRORS, VoltagesError)

# The program, in the runfiles, as its action builds it.
PROGRAM = "_main/ledare/signoff/voltages/voltages_report_program"


def measure(given: pool.Given) -> voltages_report_pb2.VoltagesReport:
    """The check's report of the block's voltages, by the PDK's figures and
    Ledare's estimates of those that it leaves out, as the program writes
    it."""
    return voltages_report_pb2.VoltagesReport.FromString(
        pool_program.run(
            PROGRAM,
            given,
            ESTIMATES,
            REPORTED,
            # Its fills' records made before its `try`, as the Python made
            # them: what making one raised raised, never reported.
            records_reported=(),
        )
    )
