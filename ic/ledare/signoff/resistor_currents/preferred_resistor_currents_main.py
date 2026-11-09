"""The command line of the check of the current per um of a resistor's
width that the PDK prefers, a guideline (`Signoff.preferred_resistor_currents`,
SKY130's "preferred use" of res_high_po), the main module of a block's
`:<block>_<pdk>_preferred_resistor_currents_report` action
(ic/ledare/ledare.bzl): the resistor current check's program,
resistor_currents_main.py, of the same arguments, its function given this
hazard (`measure`), whose answer it reads from the PDK's sign-off file. It
writes a ResistorCurrentsReport, marked a guideline where the PDK's answer
is. Its test, `:<block>_<pdk>_preferred_resistor_currents`, is
ic/ledare/signoff/reading.py's `preferred_resistor_currents`, with
resistor_currents_reading.py's verdict, which this program doesn't contain.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence

from ic.ledare.signoff import pool
from ic.ledare.signoff.resistor_currents import resistor_currents_main

# The hazard, its field of `Signoff`, which names the check in
# `known_violations` and `unchecked` too.
HAZARD = "preferred_resistor_currents"

# The check's function of what it measures from, which a sweep calls too.
measure = resistor_currents_main.measuring(HAZARD)


def main(argv: Sequence[str]) -> int:
    return pool.main(argv, resistor_currents_main.description(HAZARD), measure)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
