# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The diodes' schematics, rows of a diode among native rows
(diodes_alone.stk, diodes_both.stk, diodes_among.stk), each diode drawn
with its own tap, whose rail is its terminal in the substrate or the
n-well (decisions/routing.md, "A row of a diode is drawn as
`passives::diode` draws one, ..."):

- `diode_alone` (the case `alone`): an N+ diode from vss, the substrate,
  to g, as Ledare's passives fixture's `diode` draws one (diode.stk), its
  cathode a column's pin and its tap's rail a pin;
- `diodes_both` (`both`): an N+ diode from vss to g below a P+ diode from
  g to w, its n-well, a column joining the two terminals on g;
- `diode_among` (`among`): an NMOS whose gate a diode below its tap row
  ties to the substrate, as an antenna's repair does, the diode's tap's
  rail joined to the tap row's by a column.

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks."""

from __future__ import annotations

from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script

diode_alone = schematic_script(
    "diode_alone",
    """
    ports([inout("g"), ground("vss")])
    diode("D1", "ndiode", a = net("vss"), c = net("g"), w = 1000, l = 1000)
    """,
    parameters=CaseParameters,
    module=__name__,
)

diodes_both = schematic_script(
    "diodes_both",
    """
    ports([inout("g"), inout("w"), ground("vss")])
    diode("D1", "ndiode", a = net("vss"), c = net("g"), w = 1000, l = 1000)
    diode("D2", "pdiode", a = net("g"), c = net("w"), w = 1000, l = 1000)
    """,
    parameters=CaseParameters,
    module=__name__,
)


@schematic_script(parameters=CaseParameters)
def diode_among(p: CaseParameters, pdk: Pdk) -> str:
    """An NMOS of two fingers, 2 um wide, from out to vss, its gate g,
    which an N+ diode 1 um square ties to vss."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inp("g"), out("out"), ground("vss")])
    nmos("M1", "core", d = net("out"), g = net("g"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    diode("D1", "ndiode", a = net("vss"), c = net("g"), w = 1000, l = 1000)
    """
