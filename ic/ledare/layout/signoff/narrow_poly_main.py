"""The command line of the check of the runs of poly narrower than a width
whose DC drop is critical, a guideline (`Signoff.narrow_poly`), the main
module of a block's `:<block>_<pdk>_narrow_poly_report` action
(ic/ledare/ledare.bzl): the poly current check's program,
poly_currents_main.py, of the same arguments, its function given this
hazard and Ledare's estimates of its figures that the PDK leaves out, each
from its library (`check_estimates.load`), whose answer it reads from the
PDK's sign-off file. It writes a
PolyCurrentsReport, marked a guideline where the PDK's answer is. Its
test, `:<block>_<pdk>_narrow_poly`, is ic/ledare/layout/reading.py's
`narrow_poly`, with poly_currents_reading.py's verdict, which this program
doesn't contain.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence

from ic.ledare.layout.signoff import poly_currents_main, pool
from ic.ledare.layout.signoff.poly_currents import NARROW
from ic.ledare.pdk import check_estimates, estimates_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.narrow_poly_estimates_listing import ESTIMATES


def estimated(pdk: pdk_lib.Pdk) -> list[estimates_pb2.PdkEstimate]:
    """Ledare's estimates of the hazard's figures on `pdk`, each from its
    library."""
    return check_estimates.load(pdk, ESTIMATES, estimates_pb2.PdkEstimate)


# The check's function of what it measures from, which a sweep calls too.
measure = poly_currents_main.measuring(NARROW, estimated)


def main(argv: Sequence[str]) -> int:
    return pool.main(
        argv, poly_currents_main.description(NARROW), measure, reads_cells=True
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
