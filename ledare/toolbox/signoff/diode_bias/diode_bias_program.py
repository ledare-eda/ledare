# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The diode bias check's program as a sweep and a test measure a block
with it: `measure`, the check's report of what it measures from, which its
Rust program (diode_bias_report.rs), the program of a block's
`:<block>_<pdk>_diode_bias_report` action, writes, run as a process on the
files that its action reads (signoff/pool_program.py), with the estimates
that the check's generated listing gives where no answers file is given.
Its test, `:<block>_<pdk>_diode_bias`, is ledare/signoff/reading.py's
`diode_bias`, with diode_bias_reading.py's verdict, which the program
doesn't contain."""

from __future__ import annotations

from ledare import runfiles as ledare_runfiles
from ledare.pdk import signoff as signoff_lib
from ledare.signoff import pool, pool_measuring, pool_program
from ledare.signoff.diode_bias import diode_bias_report_pb2
from ledare.signoff.voltages import voltages_config_pb2

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path(
    "ledare/toolbox/signoff/diode_bias/diode_bias_report_program"
)

# The type of the report that the program writes, which its callers read it
# as, and a golden test of its fixtures' reports too (fixture_files.py's
# `Program.report`).
REPORT = diode_bias_report_pb2.DiodeBiasReport


def measure(given: pool.Given) -> diode_bias_report_pb2.DiodeBiasReport:
    """The check's report of the block's diodes, by the voltage check's
    figures, the PDK's and the PDK package's estimates of those that it leaves
    out, as the program writes it."""
    filled = pool.filled_descriptor(given, ("voltages",))
    records, unmade = pool_program.recorded(filled.fills)
    voltages_config = voltages_config_pb2.VoltagesConfig(
        own=given.pdk.descriptor.signoff.voltages,
        answers=filled.answers.voltages,
        fills=records,
    )
    diode_bias = signoff_lib.answers(given.pdk).diode_bias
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
            unrecorded=unmade,
            configs=(
                diode_bias.SerializeToString(),
                voltages_config.SerializeToString(),
            ),
            kind="diode_bias",
        )
    )
