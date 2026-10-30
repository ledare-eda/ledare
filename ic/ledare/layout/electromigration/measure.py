"""The current in each wire and cut of a cell, at each of its block's
states and over each of its activities' periods (`measure`): what enters
its regions split over each net's network, at every set of resistances
and every exit, the worst kept wire by wire and figure by figure
(`measure_entering`); and what the network can't carry as drawn, current
into metal that no pin leads out of, or into diffusion that no contact
joins to metal, where it doesn't add up to nothing (`KCL_TOLERANCE`)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

import numpy as np
import numpy.typing as npt

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import electromigration_report_pb2
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.electromigration.entering import (
    FLOOR,
    Amperes,
    At,
    Entering,
    Measured,
    inlets_of,
)
from ic.ledare.layout.electromigration.figures import (
    FIGURES,
    figure_limits,
    over_period,
    period_carried,
)
from ic.ledare.layout.electromigration.mesh import MESH_ASPECT, MESH_SIZE
from ic.ledare.layout.electromigration.network import Exit, Network, networks
from ic.ledare.layout.electromigration.shapes import Flat
from ic.ledare.layout.electromigration.solving import (
    components,
    exits,
    injection,
    solve,
    through,
)
from ic.ledare.layout.electromigration.worst import Worst, layers, record
from ic.ledare.layout.tech import RESISTANCES, Tech

# How far the currents into a part of a net's metal that has no pin, or
# into diffusion that no contact joins to metal, may be from adding up to
# nothing, as a fraction of their sizes: a numerical check that the
# simulated currents balance, within the simulator's tolerance on
# Kirchhoff's current law, so that none is left where nothing carries it
# out; not a design limit (decisions/verification.md, "Each net's current
# is split over a mesh of its drawn metal ...").
KCL_TOLERANCE = 1e-3


def _at_rest(amperes: Mapping[int, Amperes]) -> dict[int, float]:
    """What enters each region at a DC state, a number each."""
    return {region: float(value) for region, value in amperes.items()}


def _unbalanced(left: Amperes, scale: Amperes) -> float | None:
    """`left`, what should add up to nothing, where it doesn't, by more than
    KCL_TOLERANCE of `scale`, the sum of the sizes of the currents that make
    it up, and by 1 pA or more (`FLOOR`), at its worst time; None where it
    does."""
    left_, scale_ = np.atleast_1d(left), np.atleast_1d(scale)
    over = (np.abs(left_) >= FLOOR) & (np.abs(left_) > KCL_TOLERANCE * scale_)
    if not np.any(over):
        return None
    return float(left_[np.argmax(np.where(over, np.abs(left_), -1.0))])


def _contactless(
    cell: Cell, at: At, found: Entering, built: Mapping[str, Network]
) -> list[str]:
    """What enters diffusion, a tap or poly that no contact joins to metal,
    at a state or an activity and a condition, `at`, and doesn't leave
    through it to other devices: the currents into such a region, as
    series devices share one, add up to nothing, within KCL_TOLERANCE of
    their sizes' sum, at each time of an activity's period."""
    contacted = {region for n in built.values() for region in n.contacts}
    problems = []
    shapes = list(cell.shapes)
    for region, amperes in found.amperes.items():
        if region in contacted:
            continue
        left = _unbalanced(amperes, found.gross[region])
        if left is not None:
            shape = shapes[region]
            problems.append(
                f"{at.describe()}: {left * 1e6:.4g} uA enters {shape.net}'s "
                f"{shape.layer} at {shape.rect}, which no contact joins to metal"
            )
    return problems


def measure(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    temperature_c: float,
    states: Mapping[At, Measured],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
) -> tuple[electromigration_report_pb2.ElectromigrationReport, list[str]]:
    """The current in each wire and cut of `cell`, the layout of `package`'s
    top module, and of the cells that it places, measured flat (`Flat`),
    at each of `states`, a DC state or an activity at a condition, whose
    devices, at every level, draw the currents given (`inlets`,
    `measure_entering`)."""
    flat = Flat.of(cell, package)
    found = inlets_of(flat, package, tech)
    return measure_entering(
        flat.cell,
        tech,
        temperature_c,
        {at: found.entering(measured) for at, measured in states.items()},
        size,
        aspect,
        flat.held,
    )


def measure_entering(
    cell: Cell,
    tech: Tech,
    temperature_c: float,
    states: Mapping[At, Entering],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
    held: Sequence[tuple[str, str]] = (),
) -> tuple[electromigration_report_pb2.ElectromigrationReport, list[str]]:
    """The current in each wire and cut of `cell`, which places no other
    (`Flat`), at each of `states`, a DC state or an activity at a
    condition, what enters its regions, against `tech`'s limits at a
    junction of `temperature_c`, its metal meshed within `size` and
    `aspect` (`networks`), the worst of them taken wire by wire and figure
    by figure (`FIGURES`), each with the placed cell that holds it, as
    `held` says (`Flat.held`); and what the network can't carry as drawn:
    current into metal that no pin leads out of, or into diffusion that no
    contact joins to metal. A net that carries less than 1 pA isn't
    reported."""
    column = tech.limit_column(temperature_c)
    dc = {at: found for at, found in states.items() if found.times is None}
    switching = {at: found for at, found in states.items() if found.times is not None}
    report = electromigration_report_pb2.ElectromigrationReport(
        cell=cell.name,
        pdk=tech.name,
        temperature_c=temperature_c,
        limits_c=column.temperature.celsius,
        states=list(dict.fromkeys(at.state for at in dc)),
        activities=list(dict.fromkeys(at.state for at in switching)),
    )
    built = networks(cell, tech, size, aspect, held)
    problems: list[str] = []
    for at, found in states.items():
        problems += _contactless(cell, at, found, built)
    limits: dict[tuple[str, str], tuple[float, float, float, float]] = {}

    def limit(layer: str, below: str = "") -> tuple[float, float, float, float]:
        key = (layer, below if tech.is_cut(layer) else "")
        if key not in limits:
            limits[key] = figure_limits(tech, temperature_c, layer, key[1])
        return limits[key]

    order = {
        layer: i
        for i, layer in enumerate((*tech.wires, *(c.name for c in tech.rules.cuts)))
    }
    for net, network in built.items():
        injected = {
            at: injection(network, _at_rest(found.amperes)) for at, found in dc.items()
        }
        sizes = {
            at: injection(network, _at_rest(found.gross)) for at, found in dc.items()
        }
        # The net's regions, where its devices' currents enter, and what
        # enters each at each time of an activity's period, a row each.
        regions = sorted(network.contacts)
        index = {r: i for i, r in enumerate(regions)}
        waves = {
            at: (
                found.times,
                _by_region(found.amperes, regions, found.times),
                _by_region(found.gross, regions, found.times),
            )
            for at, found in switching.items()
            if found.times is not None
        }
        # What the net carries: the larger of what its regions let in and
        # what they draw, at a DC state, and that at each time averaged over
        # an activity's period, with its most at any time; it counts what
        # flows between its regions, as a bulk's current back to its tap,
        # beside what its pins carry (`NetCurrent.amperes`).
        steady = [
            max(float(v[v > 0].sum()), float(-v[v < 0].sum()))
            for v in injected.values()
        ]
        carried = [(c, c) for c in steady] + [
            period_carried(times, w) for times, w, _ in waves.values()
        ]
        amperes = max((c[0] for c in carried), default=0.0)
        if not len(network.a) or max((c[1] for c in carried), default=0.0) < FLOOR:
            continue
        section_limits = np.array(
            [limit(s.layer) for s in network.sections], dtype=float
        ).reshape(len(network.sections), len(FIGURES))
        cut_limits = np.array(
            [limit(c.layer, c.below) for c in network.cuts], dtype=float
        ).reshape(len(network.cuts), len(FIGURES))
        worst = Worst.of(network)
        units = _Units.of(network)
        for component in components(network):
            nodes = sorted(component)
            vectors = {at: v for at, v in injected.items() if np.any(v[nodes])}
            units_here = {
                r: u
                for r in regions
                if np.any((u := injection(network, {r: 1.0}))[nodes])
            }
            share = {r: float(u[nodes].sum()) for r, u in units_here.items()}
            active = {
                at: (times, w, gross)
                for at, (times, w, gross) in waves.items()
                if any(np.any(w[index[r]]) for r in units_here)
            }
            if not vectors and not active:
                continue
            leaving = exits(network, component)
            if not leaving:
                for at, v in vectors.items():
                    left = _unbalanced(
                        float(v[nodes].sum()), float(sizes[at][nodes].sum())
                    )
                    if left is not None:
                        problems.append(
                            f"{at.describe()}: {left * 1e6:.4g} uA enters a piece of "
                            f"{net}'s metal that no pin leads out of"
                        )
                for at, (_, w, gross) in active.items():
                    left = _unbalanced(
                        sum(share[r] * w[index[r]] for r in units_here),
                        sum(share[r] * gross[index[r]] for r in units_here),
                    )
                    if left is not None:
                        problems.append(
                            f"{at.describe()}: {left * 1e6:.4g} uA enters a piece of "
                            f"{net}'s metal that no pin leads out of, at its worst "
                            "time"
                        )
                fed = [v for v in vectors.values()] + [
                    units_here[r]
                    for r in units_here
                    if any(np.any(w[index[r]]) for _, w, _ in active.values())
                ]
                first = next(node for node in nodes if any(v[node] for v in fed))
                leaving = [
                    Exit(
                        (first,),
                        "no pin, so what enters it leaves through its other terminals",
                    )
                ]
            dc_ats = list(vectors)
            here = list(units_here)
            for resistances in RESISTANCES:
                conductances = network.conductances(tech, resistances)
                for exit in leaving:
                    if dc_ats:
                        found, kept, _ = solve(
                            network,
                            component,
                            exit.nodes,
                            conductances,
                            [vectors[at] for at in dc_ats],
                        )
                        sections, cuts = units.signed(network, found)
                        # A state at a condition that repeats an earlier
                        # one's currents into the component puts nothing
                        # through it that the earlier one doesn't, which
                        # the report names.
                        record(
                            worst,
                            np.abs(sections),
                            np.abs(cuts),
                            section_limits[:, :1],
                            cut_limits[:, :1],
                            [
                                (dc_ats[k], resistances, exit.name, FIGURES[0])
                                for k in kept
                            ],
                        )
                    if active:
                        found, _, inverse = solve(
                            network,
                            component,
                            exit.nodes,
                            conductances,
                            [units_here[r] for r in here],
                        )
                        # A column for each region, as `rows` takes them,
                        # where two regions' units enter alike (none, where
                        # all of a region's contacts are on the exit).
                        sections, cuts = units.signed(network, found[:, inverse])
                        rows = [index[r] for r in here]
                        for at, (times, w, _) in active.items():
                            record(
                                worst,
                                over_period(sections, w[rows], times),
                                over_period(cuts, w[rows], times),
                                section_limits,
                                cut_limits,
                                [
                                    (at, resistances, exit.name, figure)
                                    for figure in FIGURES
                                ],
                            )
        entry = report.nets.add(net=net, amperes=amperes)
        for layer, measured in sorted(
            layers(network, worst).items(),
            key=lambda item: order.get(item[0], len(order)),
        ):
            entry.layers.append(measured)
    return report, problems


@dataclass(frozen=True)
class _Units:
    """What turns a net's edges' currents into what its cross-sections and
    cuts are held to their limits by: mA per um of a cross-section's
    length, and mA per cut."""

    per_section: npt.NDArray[np.float64]
    per_cut: npt.NDArray[np.float64]

    @staticmethod
    def of(network: Network) -> _Units:
        lengths = np.array([s.length_nm for s in network.sections], dtype=float)
        cuts = np.array([cut.cuts for cut in network.cuts], dtype=float)
        return _Units(1e6 / lengths, 1e3 / np.maximum(cuts, 1))

    def signed(
        self, network: Network, flows: npt.NDArray[np.float64]
    ) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
        """The currents through each cross-section, across its line, and
        each cut, from below, in their units, of the edges' currents
        `flows`, a column each."""
        sections = through(network, flows) * self.per_section[:, None]
        cuts = flows[: len(network.cuts)] * self.per_cut[:, None]
        return sections, cuts


def _by_region(
    amperes: Mapping[int, Amperes],
    regions: Sequence[int],
    times: npt.NDArray[np.float64],
) -> npt.NDArray[np.float64]:
    """What enters each of `regions` at each of `times`, a row each, of
    `amperes`, by region; none where it has none."""
    rows = [
        np.broadcast_to(np.asarray(amperes.get(r, 0.0), dtype=float), times.shape)
        for r in regions
    ]
    return np.stack(rows) if rows else np.zeros((0, len(times)))
