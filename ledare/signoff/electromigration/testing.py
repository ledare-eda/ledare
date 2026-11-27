"""What the electromigration check's tests, in this package and
ledare/sweep, share: the inverter of Ledare's own, its specs and its chain,
their currents, a cell without a net's pins, two capacitors on one bottom
plate and estimates of Ledare's own of gf180mcuD's limits, a column above
its hottest and the MIM top plate's figures (inverters.py, a library of its
own that judges nothing, given here too); cells of wires and contacted
diffusion of their own, and the inverter's check."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

from ledare import units_pb2
from ledare.child import Child
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.signoff import pool_readings
from ledare.signoff.electromigration import electromigration_report_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.check import measure_target
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.electromigration.inverters import GF180 as GF180
from ledare.signoff.electromigration.inverters import LOAD_F as LOAD_F
from ledare.signoff.electromigration.inverters import PERIOD_S as PERIOD_S
from ledare.signoff.electromigration.inverters import BiasedSpec as BiasedSpec
from ledare.signoff.electromigration.inverters import Chain as Chain
from ledare.signoff.electromigration.inverters import IdleSpec as IdleSpec
from ledare.signoff.electromigration.inverters import LogicSpec as LogicSpec
from ledare.signoff.electromigration.inverters import chain as chain
from ledare.signoff.electromigration.inverters import (
    drawn_capacitors as drawn_capacitors,
)
from ledare.signoff.electromigration.inverters import drawn_chain as drawn_chain
from ledare.signoff.electromigration.inverters import drawn_inverter as drawn_inverter
from ledare.signoff.electromigration.inverters import (
    estimated_column as estimated_column,
)
from ledare.signoff.electromigration.inverters import (
    estimated_plate as estimated_plate,
)
from ledare.signoff.electromigration.inverters import inverter as inverter
from ledare.signoff.electromigration.inverters import inverter_layout as inverter_layout
from ledare.signoff.electromigration.inverters import inverter_spec as inverter_spec
from ledare.signoff.electromigration.inverters import lifetime as lifetime
from ledare.signoff.electromigration.inverters import midway_bench as midway_bench
from ledare.signoff.electromigration.inverters import (
    through_chain as through_chain,
)
from ledare.signoff.electromigration.inverters import (
    through_inverter as through_inverter,
)
from ledare.signoff.electromigration.inverters import toggling as toggling
from ledare.signoff.electromigration.inverters import (
    two_capacitors as two_capacitors,
)
from ledare.signoff.electromigration.inverters import without_pins as without_pins
from ledare.signoff.electromigration.report import Known, judge
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

# A milliampere, in amperes.
TECH = Tech(GF180)
MA = 1e-3

# The typical corner and the nominal supply at 125 °C, as a condition's
# description names them.
TT = "tt, 125 °C, vdd 3.3 V"


def contacted(cell: Cell, net: str, rect: Rect, implant: str = "nplus") -> None:
    """Diffusion of `net` over `rect`, in its implant, with one contact at
    its middle."""
    cell.add("diff", rect, net)
    cell.add(implant, rect.grown(200))
    cell.add("contact", Rect.centered(rect.cx, rect.cy, 220, 220), net)


def wired(cell: Cell, rects: list[Rect], pins: list[Rect], net: str = "a") -> None:
    """m1 shapes of `net` over `rects`, its pins over `pins`, and a contact
    on diffusion under the first rectangle's middle."""
    first = rects[0]
    contacted(cell, net, Rect.centered(first.cx, first.cy, 220, 220).grown(70))
    for rect in rects:
        cell.add("m1", rect, net)
    for rect in pins:
        cell.pin(net, "m1", rect)


def diffusion(cell: Cell, net: str, rect: Rect) -> int:
    """Diffusion of `net` over `rect`, contacted (`contacted`), by its
    region, its index among the cell's shapes."""
    region = len(cell.shapes)
    contacted(cell, net, rect)
    return region


def split(cell: Cell) -> int:
    """Net a's diffusion, 20 um long and 0.4 um wide at y 2 um, with a
    contact at each end, each under a piece of m1 of its own: the left
    one, 0.4 um wide from y 0 to the diffusion's top, which no pin leads
    out of, takes half of what enters the diffusion, and the right one,
    over its contact alone, carries the other half out of its pin. Its
    region."""
    region = len(cell.shapes)
    rect = Rect(0, 2000, 20000, 2400)
    cell.add("diff", rect, "a")
    cell.add("nplus", rect.grown(200))
    for x in (200, 19800):
        cell.add("contact", Rect.centered(x, 2200, 220, 220), "a")
    cell.add("m1", Rect(0, 0, 400, 2400), "a")
    cell.add("m1", Rect(19600, 2000, 20000, 2400), "a")
    cell.pin("a", "m1", Rect(19600, 2000, 20000, 2400))
    return region


def loop(cell: Cell, narrow: int, wide: int, wide_layer: str = "m1") -> int:
    """A loop of net a: two m1 pads 20 um apart, the current entering at a
    contact in the left one's middle and leaving at a pin over the right
    one, joined by a path `narrow` wide on m1 along their top and one
    `wide` wide along their bottom, on `wide_layer`, where a via1 joins it
    to each pad, if that isn't m1. Its contact's region."""
    height = wide + 800 + narrow
    region = diffusion(cell, "a", Rect.centered(1000, height // 2, 360, 360))
    cell.add("m1", Rect(0, 0, 2000, height), "a")
    cell.add("m1", Rect(22000, 0, 24000, height), "a")
    cell.add("m1", Rect(2000, height - narrow, 22000, height), "a")
    if wide_layer == "m1":
        cell.add("m1", Rect(2000, 0, 22000, wide), "a")
    else:
        cell.add(wide_layer, Rect(0, 0, 24000, wide), "a")
        for x in (1000, 23000):
            cell.add("via1", Rect.centered(x, wide // 2, 260, 260), "a")
    cell.pin("a", "m1", Rect(22000, 0, 24000, height))
    return region


def layer_of(
    report: electromigration_report_pb2.ElectromigrationReport, net: str, layer: str
) -> electromigration_report_pb2.LayerCurrent:
    """What `report` gives of `net`'s `layer`."""
    found = next(n for n in report.nets if n.net == net)
    return next(m for m in found.layers if m.layer == layer)


def _alike(
    spec: Spec[units_pb2.Length, Use], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    """0.1 mA through the inverter at every condition."""
    return {
        At("midway", condition.describe()): through_inverter(0.1 * MA)
        for condition in conditions
    }


@dataclass(frozen=True)
class Placed:
    """A child that a parent places, as the parent's check reads it: the
    child (ledare/child.py), and what its own target's
    `known_violations` lists for the check on the process, by the net as
    the child names it and the layer."""

    child: Child
    known: Mapping[tuple[str, str], Known]


def check(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    spec: Spec[Any, Any] | None,
    target: str,
    no_check: str,
    known: Mapping[tuple[str, str], Known],
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
    children: Sequence[Placed] = (),
) -> tuple[electromigration_report_pb2.ElectromigrationReport, list[str]]:
    """The electromigration check of `cell`, the layout of `package`, by
    `target`, whose block's spec is `spec` (None for a block without one),
    on `tech`'s PDK, as its action measures it, its readings built in
    process (signoff/pool_readings.py's `of_spec`)
    (`measure_target`) and its test judges it (`judge`), in one process: its
    report and what fails it. `simulate` gives each DC state's currents and
    each activity's at each condition; `children` are the children with
    what their own targets list."""
    readings = pool_readings.of_spec(
        spec,
        target,
        tech.name,
        "electromigration",
        currents=simulate,
        children=[p.child for p in children],
    )
    report = measure_target(cell, package, tech, readings, target)
    problems = judge(
        report, target, no_check, known, {p.child.target: p.known for p in children}
    )
    return report, problems


def check_inverter(
    spec: Spec[units_pb2.Length, Use] | None,
    no_check: str = "",
    known: Mapping[tuple[str, str], Known] | None = None,
    tech: Tech = TECH,
    simulate: Callable[
        [Spec[units_pb2.Length, Use], Sequence[Condition]],
        Mapping[At, Measured],
    ] = _alike,
    without: str = "",
) -> tuple[electromigration_report_pb2.ElectromigrationReport, list[str]]:
    """The check of the inverter's layout, its currents at each condition
    those that `simulate` gives; without the pins of the net `without`, if
    any."""
    cell, package = drawn_inverter()
    if without:
        cell = without_pins(cell, without)
    return check(
        cell,
        package,
        tech,
        spec,
        "//t:inverter",
        no_check,
        known or {},
        simulate,
    )
