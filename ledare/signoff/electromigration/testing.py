"""What the electromigration check's tests, in this package and
ledare/sweep, share: the inverter of Ledare's own, its specs and its chain
(inverters.py, a library of its own that judges nothing, given here too);
cells of wires and contacted diffusion of their own, two capacitors on one
bottom plate, the inverter's currents, and its check; estimates of
Ledare's own of gf180mcuD's limits, a column above its hottest and the MIM
top plate's figures (`estimated_column`, `estimated_plate`); and the
references that the check's own computations are tested against, what
enters each node (`injection`), each edge's current (`flows`) and each
cross-section's of those (`through`)."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np
import numpy.typing as npt

from ledare import units, units_pb2
from ledare.child import Child
from ledare.circuit import circuit_pb2
from ledare.layout import names
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.tech import Resistances, Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import estimate_part_pb2, pdk_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import Netlist, generator, inout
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
from ledare.signoff.electromigration.inverters import drawn_chain as drawn_chain
from ledare.signoff.electromigration.inverters import drawn_inverter as drawn_inverter
from ledare.signoff.electromigration.inverters import inverter as inverter
from ledare.signoff.electromigration.inverters import inverter_layout as inverter_layout
from ledare.signoff.electromigration.inverters import inverter_spec as inverter_spec
from ledare.signoff.electromigration.inverters import lifetime as lifetime
from ledare.signoff.electromigration.inverters import midway_bench as midway_bench
from ledare.signoff.electromigration.inverters import toggling as toggling
from ledare.signoff.electromigration.network import Exit, Network
from ledare.signoff.electromigration.report import Known, judge
from ledare.signoff.electromigration.solving import components, factor
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec


def without_pins(cell: Cell, net: str) -> Cell:
    """A copy of `cell` without `net`'s pins, so that what enters the net's
    metal has no way out."""
    copy = Cell(cell.name)
    for shape in cell.shapes:
        copy.add(shape.layer, shape.rect, shape.net)
    for pin in cell.pins:
        if pin.net != net:
            copy.pin(pin.net, pin.layer, pin.rect)
    copy.dummies = list(cell.dummies)
    return copy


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


def injection(
    network: Network, entering: Mapping[int, float]
) -> npt.NDArray[np.float64]:
    """The current into each node of `network`, shared by the contacts of
    each region from what enters it: a reference for `Feeds`."""
    vector = np.zeros(network.nodes)
    for region, amperes in entering.items():
        contacts = network.contacts.get(region)
        if not contacts:
            continue
        cuts = sum(c for _, c in contacts)
        for node, c in contacts:
            vector[node] += amperes * c / cuts
    return vector


def flows(
    network: Network,
    tech: Tech,
    corner: Resistances,
    into: Mapping[int, float],
    exit: Exit,
) -> npt.NDArray[np.float64]:
    """Each edge's current, from a to b, in amperes, the cuts first, with
    `into` entering the net's diffusion, tap and poly regions (`entering`)
    and leaving at `exit`, at `corner`'s resistances: of each edge's
    conductance and its ends' potentials, a reference for the cuts' and
    cross-sections' currents that the check reads (`Factored.currents`)."""
    component = next(c for c in components(network) if exit.nodes[0] in c)
    conductances = network.conductances(tech, corner)
    factored = factor(network, component, exit.nodes, conductances)
    vector = injection(network, into)
    every = np.arange(network.nodes, dtype=np.int64)
    found, _, _ = factored.potentials(every, vector[:, None])
    potentials = np.zeros(network.nodes)
    potentials[factored.unknown] = found[:, 0]
    inside = np.isin(network.a, list(component))
    return np.where(
        inside,
        conductances * (potentials[network.a] - potentials[network.b]),
        0.0,
    )


def through(network: Network, flow: npt.NDArray[np.float64]) -> npt.NDArray[np.float64]:
    """The current through each cross-section of `network` (`sections`),
    in amperes, across its line, of the edges' currents `flow`, a vector,
    or a matrix of them, a column each: a reference for
    `Factored.currents`."""
    result: npt.NDArray[np.float64] = network.crossing @ flow[len(network.cuts) :]
    return result


def pin_exit(network: Network, which: str = "middle") -> Exit:
    """Pin 1's exit at its middle or one of its ends."""
    (pin,) = network.pins
    return next(exit for exit in pin if which in exit.name)


def cut_currents(network: Network, flow: np.ndarray, layer: str) -> list[float]:
    """The currents of `layer`'s cuts, in mA, largest first."""
    return sorted(
        (
            abs(float(i)) / MA
            for cut, i in zip(network.cuts, flow)
            if cut.layer == layer
        ),
        reverse=True,
    )


def layer_of(
    report: electromigration_report_pb2.ElectromigrationReport, net: str, layer: str
) -> electromigration_report_pb2.LayerCurrent:
    """What `report` gives of `net`'s `layer`."""
    found = next(n for n in report.nets if n.net == net)
    return next(m for m in found.layers if m.layer == layer)


@generator(parameters=NoParameters, ports=[inout("a1"), inout("a2"), inout("b")])
def two_capacitors(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two MIM capacitors 10 um square, from a1 and from a2 to b."""
    mim = pdk.capacitor_class("mim")
    for name, a in (("C1", "a1"), ("C2", "a2")):
        netlist.add(name, mim.capacitor(w=units.um(10), l=units.um(10)), a=a, b="b")


def drawn_capacitors() -> tuple[Cell, circuit_pb2.Package]:
    """`two_capacitors` drawn on gf180mcuD, and its circuit: a bottom plate
    of b on m4, 30 by 14 um, which no pin leads out of, and C1's top plate,
    of a1, and C2's, of a2, each 10 um square over it, on capm, a pin over
    each."""
    block = two_capacitors(NoParameters(), GF180)
    cell = Cell(block.name)
    cell.add("m4", Rect(0, 0, 30000, 14000), "b")
    for net, x in (("a1", 2000), ("a2", 16000)):
        top = Rect(x, 2000, x + 10000, 12000)
        cell.add("capm", top, net)
        cell.pin(net, "capm", top)
    return cell, block.package


def through_inverter(amperes: float) -> dict[str, dict[str, float]]:
    """`amperes` from vdd through MP and MN to vss, into each terminal."""
    return {
        "MP": {"s": amperes, "d": -amperes, "g": 0.0, "b": 0.0},
        "MN": {"d": amperes, "s": -amperes, "g": 0.0, "b": 0.0},
    }


def through_chain(first: float, second: float) -> dict[str, dict[str, float]]:
    """`first` through X1's MOSFETs and `second` through X2's, from vdd to
    vss, named as the chain's flat netlist names them."""
    return {
        names.inside(instance, device): terminals
        for instance, amperes in (("X1", first), ("X2", second))
        for device, terminals in through_inverter(amperes).items()
    }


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


def _estimate(
    name: str, columns: Sequence[pdk_pb2.CurrentLimits]
) -> estimate_part_pb2.EstimatePart:
    """An estimate of Ledare's own of gf180mcuD's electromigration limits,
    by `columns`."""
    found = estimate_part_pb2.EstimatePart(
        name=name,
        phrase="a test's limits",
        missing="the PDK gives none",
        basis=estimate_part_pb2.OTHER_PDK_FORMULA,
        firmness=estimate_part_pb2.ROUGH,
        source="a formula",
    )
    found.signoff.electromigration.limits.columns.extend(columns)
    return found


def estimated_column(
    celsius: float = 150, share: float = 0.5
) -> estimate_part_pb2.EstimatePart:
    """A column at `celsius`, above gf180mcuD's hottest, 125 °C, of every
    figure of the hottest, `share` of it, "estimated_column", as the pool's
    planning reads one."""
    hottest = max(
        GF180.descriptor.signoff.electromigration.limits.columns,
        key=lambda column: quantity.value_in(column.temperature, "degC"),
    )
    column = pdk_pb2.CurrentLimits(temperature=_celsius(celsius))
    for limit in hottest.limits:
        added = column.limits.add(layer=limit.layer, below=limit.below)
        for figure in ("unidirectional", "bidirectional"):
            if limit.HasField(figure):
                given = getattr(limit, figure)
                getattr(added, figure).CopyFrom(
                    Quantity(
                        value=share * quantity.value_in(given, given.unit),
                        unit=given.unit,
                    )
                )
    return _estimate("estimated_column", [column])


def _celsius(celsius: float) -> Quantity:
    return Quantity(value=celsius, unit="degC")


def estimated_plate() -> estimate_part_pb2.EstimatePart:
    """The MIM top plate's figures, which gf180mcuD names unlimited, at its
    three columns and at 150 °C, "estimated_plate", as a check's figure."""
    return _estimate(
        "estimated_plate",
        [
            pdk_pb2.CurrentLimits(
                temperature=_celsius(celsius),
                limits=[
                    pdk_pb2.CurrentLimit(
                        layer="capm", unidirectional=Quantity(value=ma, unit="mA/um")
                    )
                ],
            )
            for celsius, ma in ((85, 1.0), (110, 0.8), (125, 0.6), (150, 0.4))
        ],
    )
