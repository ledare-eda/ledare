# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The program of the check of the runs of poly narrower than a width whose
DC drop is critical, a guideline (`HazardAnswers.narrow_poly`), as a sweep and a
test measure a block with it: the poly current check's program,
poly_currents_program.py, of this hazard and of Ledare's estimates of its
figures, whose Rust program (poly_currents_report.rs, built of this hazard)
is the program of a block's `:<block>_<pdk>_narrow_poly_report` action. Its
test, `:<block>_<pdk>_narrow_poly`, is ledare/signoff/reading.py's
`narrow_poly`, with poly_currents_reading.rs's verdict, which the program
doesn't contain."""

from __future__ import annotations

from ledare.pdk import check_estimates, estimates_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.toolbox.signoff.poly_currents import poly_currents_program
from ledare.toolbox.signoff.poly_currents.poly_currents import NARROW
from ledare.toolbox.signoff.poly_currents.poly_currents_program import (
    PROGRAMS,
    REPORT,
)

# This hazard's program, as a sweep's test runs it as its action does.
PROGRAM = PROGRAMS[NARROW]

__all__ = ["PROGRAM", "REPORT", "estimated", "measure"]


def estimated(pdk: pdk_lib.Pdk) -> list[estimates_pb2.PdkEstimate]:
    """The PDK package's estimates of the hazard's figures on `pdk`, each from
    its library."""
    return check_estimates.load(pdk, ("narrow_poly",), estimates_pb2.PdkEstimate)


# The check's function of what it measures from, which a sweep calls too.
measure = poly_currents_program.measuring(NARROW, estimated)
