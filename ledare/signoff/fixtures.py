"""The fixtures of the conformance suite's checks that read simulations in
its process (conformance_test.py), whose layouts, a layout a hazard, are
hazard_fixtures.py's: the electromigration check's
(`electromigration_fixture`), an inverter of Ledare's own drawn on the PDK
and a DC state whose current from vdd to vss, at every column of the
limits, the PDK's and Ledare's estimates' of those that it leaves out, puts
a wire or a cut over its limit, and each layer whose figure an estimate
gives there; and the poly checks' (`poly_fixture`), a run of poly at its
least width, the one link between two pieces of a net's metal, and a DC
state whose current through it is over the PDK's figure per um, and which
is narrower than Ledare's estimate of the width below which a run is
narrow. The fixtures of the checks whose programs report them, the voltage
check's, the resistor currents' and the high-voltage wells', are
conformance_fixtures.py's.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Currents, Entering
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


# What the poly checks' fixture puts through its run of poly, in amperes:
# far over every figure per um of a least width that a PDK gives.
THROUGH_POLY_A = 2e-3


@dataclass(frozen=True)
class PolyFixture:
    """The poly checks' fixture on a PDK (`poly_fixture`): a cell of net a
    alone, and a DC state of what enters its diffusion, as `Inlets` gives
    it."""

    cell: Cell
    states: Mapping[At, Entering]


def poly_fixture(pdk: Pdk) -> PolyFixture:
    """A run of net a's poly at the poly layer's least width, 40 times as
    long, with a contact up to m1 at each end: the left one's m1 joined to
    a contacted diffusion, where `THROUGH_POLY_A` enters at a DC state, and
    the right one's m1 a pin, so that the run carries it all, drawn on
    `pdk` from its rules."""
    tech = Tech(pdk)
    cell = Cell("poly_run")
    width = tech.layer("poly").min_width_nm
    length = 40 * width
    pads: list[Rect] = []
    for x in (0, length):
        stack = primitives.via(tech, "poly", "m1", x, 0, "a")
        cut = next(s for s in stack if tech.is_cut(s.layer))
        cell.add("poly", primitives.enclose(tech, "poly", [cut]), "a")
        for shape in stack:
            cell.add(shape.layer, shape.rect, shape.net)
        pads.append(next(s.rect for s in stack if s.layer == "m1"))
    cell.add("poly", Rect(0, -(width // 2), length, width - width // 2), "a")
    # The diffusion, left of the run, whose contact's m1 joins the left
    # end's.
    left = -10 * width
    stack = primitives.via(tech, "diff", "m1", left, 0, "a")
    cut = next(s for s in stack if tech.is_cut(s.layer))
    region = len(cell.shapes)
    diffusion = primitives.enclose(tech, "diff", [cut])
    cell.add("diff", diffusion, "a")
    cell.add("nplus", diffusion.grown(tech.enclosure("nplus", "diff").sides))
    for shape in stack:
        cell.add(shape.layer, shape.rect, shape.net)
    landing = next(s.rect for s in stack if s.layer == "m1")
    cell.add("m1", Rect.bounding([landing, pads[0]]), "a")
    cell.pin("a", "m1", pads[1])
    cell.freeze()
    amperes = THROUGH_POLY_A
    return PolyFixture(
        cell, {At("on", pdk.name): Entering({region: amperes}, {region: amperes})}
    )
