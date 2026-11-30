# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The resistor current check's program as a sweep and a test measure a
block with it: `measure`, the check's report of what it measures from,
which its Rust program (resistor_currents_report.rs), the program of a
block's `:<block>_<pdk>_resistor_currents_report` action, writes, run as a
process on the files that its action reads (signoff/pool_program.py),
given the PDK's sign-off file, whose answer to the hazard it holds the
resistors by. The guideline's program, preferred_resistor_currents_program.py,
is this one of its own hazard (`measuring`). Its test,
`:<block>_<pdk>_resistor_currents`, is ledare/signoff/reading.py's
`resistor_currents`, with resistor_currents_reading.py's verdict, which the
program doesn't contain."""

from __future__ import annotations

from collections.abc import Callable

from ledare import runfiles as ledare_runfiles
from ledare.pdk import signoff as signoff_lib
from ledare.signoff import pool, pool_measuring, pool_program
from ledare.signoff.resistor_currents import resistor_currents_report_pb2

# The hazard, its field of `Signoff`, which names the check in
# `known_violations` and `unchecked` too.
HAZARD = "resistor_currents"

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path(
    "ledare/signoff/resistor_currents/resistor_currents_report_program"
)

# The type of the report that the program writes, and the preferred
# resistor current's, which their callers read them as, and a golden test
# of their fixtures' reports too (fixture_files.py's `Program.report`).
REPORT = resistor_currents_report_pb2.ResistorCurrentsReport


def measuring(
    program: str,
) -> Callable[[pool.Given], resistor_currents_report_pb2.ResistorCurrentsReport]:
    """The check's function of what it measures from, of `program`, the
    program of a hazard of a `ResistorCurrents` answer, in the runfiles:
    the report of the block's resistors' currents against the PDK's answer
    to it, as the program writes it."""

    def measure(
        given: pool.Given,
    ) -> resistor_currents_report_pb2.ResistorCurrentsReport:
        return REPORT.FromString(
            pool_program.run(
                program,
                given,
                None,
                # What reading the pool in process raises that the check
                # reports, its report's error: pool_measuring.py's, as the
                # check's own refusals are the program's, which reading the
                # pool never raises.
                pool_measuring.ERRORS,
                signoff=signoff_lib.file_of(given.pdk).SerializeToString(),
            )
        )

    return measure


measure = measuring(PROGRAM)
