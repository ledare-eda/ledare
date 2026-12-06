# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The program of the check of the current per um of a resistor's width
that the PDK prefers, a guideline (`preferred_resistor_currents`,
SKY130's "preferred use" of res_high_po), as a sweep and a test measure a
block with it: the resistor current check's program
(resistor_currents_program.py) built of this hazard
(resistor_currents_report.rs), the program of a block's
`:<block>_<pdk>_preferred_resistor_currents_report` action. It writes a
ResistorCurrentsReport, marked a guideline where the PDK's answer is. Its
test, `:<block>_<pdk>_preferred_resistor_currents`, is
ledare/signoff/reading.py's `preferred_resistor_currents`, with
resistor_currents_reading.py's verdict, which the program doesn't contain."""

from __future__ import annotations

from ledare import runfiles as ledare_runfiles
from ledare.toolbox.signoff.resistor_currents import resistor_currents_program

# The hazard, its field of `HazardAnswers`, which names the check in
# `known_violations` and `unchecked` too.
HAZARD = "preferred_resistor_currents"

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path(
    "ledare/toolbox/signoff/resistor_currents/preferred_resistor_currents_report_program"
)

# The type of the report that the program writes, the resistor current
# check's (fixture_files.py's `Program.report`).
REPORT = resistor_currents_program.REPORT

# The check's function of what it measures from, which a sweep calls too.
measure = resistor_currents_program.measuring(PROGRAM, HAZARD)
