# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The poly current check's program as a sweep and a test measure a block
with it: `measure`, the check's report of what it measures from, which its
Rust program (poly_currents_report.rs), the program of a block's
`:<block>_<pdk>_poly_currents_report` action, writes, run as a process on
the files that its action reads (signoff/pool_program.py): the cells and
the circuit that the layout drew, its readings, and the PDK's answers of
the check filled from Ledare's estimates, as the action's answers file
keeps them (ledare/pdk/signoff_answers.py), or, where a sweep or a test
gives none, filled here, each fill's record made where the check asks for
it. The guideline's program, narrow_poly_program.py, is this one of its own
hazard and estimates (`measuring`). Its test, `:<block>_<pdk>_poly_currents`,
is ledare/signoff/reading.py's `poly_currents`, with
poly_currents_reading.py's verdict, which the program doesn't contain."""

from __future__ import annotations

from collections.abc import Callable

from ledare import runfiles as ledare_runfiles
from ledare.pdk import check_estimates, estimates_pb2, signoff_answers_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.poly_currents_estimates_listing import ESTIMATES
from ledare.signoff import pool, pool_measuring, pool_program
from ledare.signoff.poly_currents import poly_currents_report_pb2
from ledare.signoff.poly_currents.poly_currents import CURRENTS, NARROW

# Each hazard's program, in the runfiles, as its action builds it.
PROGRAMS = {
    CURRENTS: ledare_runfiles.own_path(
        "ledare/signoff/poly_currents/poly_currents_report_program"
    ),
    NARROW: ledare_runfiles.own_path(
        "ledare/signoff/poly_currents/narrow_poly_report_program"
    ),
}

# This hazard's program, as a sweep's test runs it as its action does.
PROGRAM = PROGRAMS[CURRENTS]

# Ledare's estimates of a check's figures that a program loads, of a PDK.
Estimated = Callable[[pdk_lib.Pdk], list[estimates_pb2.PdkEstimate]]


def estimated(pdk: pdk_lib.Pdk) -> list[estimates_pb2.PdkEstimate]:
    """Ledare's estimates of `poly_currents`' figure on `pdk`, each from its
    library."""
    return check_estimates.load(pdk, ESTIMATES, estimates_pb2.PdkEstimate)


def _recorded(
    filled: check_estimates.Filled[signoff_pb2.Signoff],
) -> tuple[bytes, dict[int, Exception]]:
    """`filled` as its answers file keeps it, each fill's record made, and
    each that couldn't be with what making it raised, which the program
    raises where its check asks for that record, as the Python made each
    only there (pool_program.py's `recorded`)."""
    records, unmade = pool_program.recorded(filled.fills)
    found = signoff_answers_pb2.SignoffAnswers(answers=filled.answers, fills=records)
    return found.SerializeToString(), unmade


def measuring(
    hazard: str, estimated: Estimated = estimated
) -> Callable[[pool.Given], poly_currents_report_pb2.PolyCurrentsReport]:
    """The check's function of what it measures from, of `hazard`, a field
    of `Signoff` of a `PolyCurrents` answer: the report of the block's runs
    of poly against the PDK's answer, as its program writes it, the answer
    filled from Ledare's estimates: as the PDK's answers file of the check
    keeps the catalogue (`given.answers`), as its action reads it, read
    first, or, where a sweep or a test gives none, from `estimated`'s of
    the PDK (`check_estimates.filled`)."""

    def measure(given: pool.Given) -> poly_currents_report_pb2.PolyCurrentsReport:
        answers = given.answers.read_bytes() if given.answers is not None else None
        unrecorded: dict[int, Exception] = {}
        if answers is not None:
            # Its errors first, as signoff_answers.py's `read` raised them.
            signoff_answers_pb2.SignoffAnswers.FromString(answers)
        else:
            filled = check_estimates.filled(
                signoff_lib.load(given.pdk), estimated(given.pdk)
            )
            answers, unrecorded = _recorded(filled)
        return poly_currents_report_pb2.PolyCurrentsReport.FromString(
            pool_program.run(
                PROGRAMS[hazard],
                given,
                None,
                # What reading the pool in process raises that the check
                # reports, its report's error: pool_measuring.py's, as the
                # check's own refusals are the program's, which reading the
                # pool never raises.
                pool_measuring.ERRORS,
                cells=True,
                answers=answers,
                unrecorded=unrecorded,
            )
        )

    return measure


measure = measuring(CURRENTS)
