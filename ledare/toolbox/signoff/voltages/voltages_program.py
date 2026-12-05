# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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

from ledare import runfiles as ledare_runfiles
from ledare.signoff import pool, pool_measuring, pool_program
from ledare.signoff.voltages import voltages_config_pb2, voltages_report_pb2

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path(
    "ledare/toolbox/signoff/voltages/voltages_report_program"
)

# The type of the report that the program writes, which its callers read it
# as, and a golden test of its fixtures' reports too (fixture_files.py's
# `Program.report`).
REPORT = voltages_report_pb2.VoltagesReport


def measure(given: pool.Given) -> voltages_report_pb2.VoltagesReport:
    """The check's report of the block's voltages, by the PDK's figures and
    the PDK package's estimates of those that it leaves out, as the program
    writes it."""
    filled = pool.filled_descriptor(given, ("voltages",))
    records, unmade = pool_program.recorded(filled.fills)
    config = voltages_config_pb2.VoltagesConfig(
        own=given.pdk.descriptor.signoff.voltages,
        answers=filled.answers.voltages,
        fills=records,
    )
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
            # Its fills' records made before its `try`, as the Python made
            # them: what making one raised raised, never reported.
            unrecorded=unmade,
            records_reported=(),
            configs=(config.SerializeToString(),),
            kind="voltages",
        )
    )
