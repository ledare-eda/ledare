# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The fixtures of the conformance suite's checks that read simulations in
its process (conformance_test.py), whose layouts, a layout a hazard, are
hazard_fixtures.py's: the electromigration check's
(`electromigration_fixture`), an inverter of Ledare's own drawn on the PDK
and a DC state whose current from vdd to vss, at every column of the
limits, the PDK's and Ledare's estimates' of those that it leaves out, puts
a wire or a cut over its limit, and each layer whose figure an estimate
gives there. The fixtures of the checks whose programs report them, the
voltage check's, the resistor currents', the high-voltage wells' and the
poly checks', are conformance_fixtures.py's.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.pdk.pdk import Pdk
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Currents
from ledare.signoff.electromigration.testing import inverter_layout, through_inverter

# The electromigration fixture's current from vdd to vss: 20 mA, far beyond
# the limits of the wires and cuts that it crosses on either PDK, the
# coolest column's among them: gf180mcuD's 2.09 mA per um of m1 at 85 C, of
# rails a few microns wide at most, and 0.58 mA a contact, of which its
# MOSFETs have a few each.
THROUGH_A = 20e-3


@dataclass(frozen=True)
class ElectromigrationFixture:
    """The electromigration check's fixture on a PDK
    (`electromigration_fixture`): an inverter's cell, its circuit, and a DC
    state of its devices' currents, as the check's pool gives them."""

    cell: Cell
    package: circuit_pb2.Package
    states: Mapping[At, Currents]


def electromigration_fixture(pdk: Pdk) -> ElectromigrationFixture:
    """The electromigration check's inverter of Ledare's own
    (ledare/signoff/electromigration/testing.py), 2 um wide, drawn on
    `pdk` from its rules, as the other fixtures are, and a DC state that
    puts `THROUGH_A` from vdd through both MOSFETs to vss, so that at each
    column of the limits, the PDK's and Ledare's estimates', Ledare's check
    finds a wire or a cut over its limit, and each layer whose figure an
    estimate gives there, as a contact's, as the conformance test holds
    it."""
    drawn = inverter_layout.draw(units.um(2), pdk)
    return ElectromigrationFixture(
        drawn.cell,
        drawn.schematic.package,
        {At("on", pdk.name): through_inverter(THROUGH_A)},
    )
