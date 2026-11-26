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

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.tech import RESISTANCES, Resistances, Tech
from ledare.quantity import quantity
from ledare.signoff.electromigration import electromigration_report_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import (
    FLOOR,
    Amperes,
    Entering,
    Measured,
)
from ledare.signoff.electromigration.figures import (
    FIGURES,
    figure_limits,
    over_periods,
    period_carried,
)
from ledare.signoff.electromigration.inlets import inlets_of
from ledare.signoff.electromigration.mesh import MESH_ASPECT, MESH_SIZE
from ledare.signoff.electromigration.network import Exit, Network, networks
from ledare.signoff.electromigration.shapes import Flat
from ledare.signoff.electromigration.solving import (
    Factored,
    Feeds,
    components,
    exits,
    factor,
)
from ledare.signoff.electromigration.worst import Worst, layers, record

# How far the currents into a part of a net's metal that has no pin, or
# into diffusion that no contact joins to metal, may be from adding up to
# nothing, as a fraction of their sizes: a numerical check that the
# simulated currents balance, within the simulator's tolerance on
# Kirchhoff's current law, so that none is left where nothing carries it
# out; not a design limit (decisions/verification.md, "Each net's current
# is split over a mesh of its drawn metal ...").
KCL_TOLERANCE = 1e-3


def rested(
    states: Sequence[Mapping[int, Amperes]], regions: Sequence[int]
) -> npt.NDArray[np.float64]:
    """What enters each of `regions` at each DC state of `states`, by
    region, a row for each region and a column for each state."""
    found = np.zeros((len(regions), len(states)))
    for column, amperes in enumerate(states):
        for row, region in enumerate(regions):
            found[row, column] = float(amperes.get(region, 0.0))
    return found


def unbalanced(left: Amperes, scale: Amperes, left_out: Amperes = 0.0) -> float | None:
    """`left`, what should add up to nothing, where it doesn't, at its worst
    time; None where it does. It doesn't where its size, less (1 +
    KCL_TOLERANCE) times `left_out`, is 1 pA or more (`FLOOR`) and more
    than KCL_TOLERANCE of `scale`, the sum of the sizes of the currents
    that make it up. `left_out` is the sum of the sizes of the currents
    that the floor left out of it (`Entering.left_out`), so that what
    balances with them balances without them too: with them, what is left
    is at least |left| - left_out, and the scale is scale + left_out, so
    each time that fails here fails with them, in exact arithmetic (at the
    boundary, rounding can tip one either way). The price: what is left
    may then exceed the cutoff without them by up to 1.001 left_out, and
    the cutoff with them by up to 2.001 left_out, unseen."""
    left_, scale_, out_ = np.broadcast_arrays(
        np.atleast_1d(left), np.atleast_1d(scale), np.atleast_1d(left_out)
    )
    excess = np.abs(left_) - (1 + KCL_TOLERANCE) * out_
    over = (excess >= FLOOR) & (excess > KCL_TOLERANCE * scale_)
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
    their sizes' sum, at each time of an activity's period, tolerating
    what the floor left out (`unbalanced`)."""
    contacted = {region for n in built.values() for region in n.contacts}
    problems = []
    shapes = list(cell.shapes)
    for region, amperes in found.amperes.items():
        if region in contacted:
            continue
        left = unbalanced(amperes, found.gross[region], found.left_out.get(region, 0.0))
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
        limits_c=quantity.value_in(column.temperature, "degC"),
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
        # Where the currents into the net's regions enter its nodes, a
        # column for each region (`Feeds`), and what enters those nodes at
        # each DC state, a column each: its devices' currents, and the sizes
        # of the currents that make them up.
        feeds = Feeds.of(network)
        regions = feeds.regions
        dc_ats = list(dc)
        into = feeds.shares @ rested([dc[at].amperes for at in dc_ats], regions)
        sizes = feeds.shares @ rested([dc[at].gross for at in dc_ats], regions)
        # What enters each of the net's regions at each time of an
        # activity's period, a row each.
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
        steady = [max(float(v[v > 0].sum()), float(-v[v < 0].sum())) for v in into.T]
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
        units = Units.of(network)
        for component in components(network):
            # The nodes where current enters, of those on the piece; the DC
            # states that let current into it, and its regions, by their
            # columns.
            member = np.zeros(network.nodes, dtype=bool)
            member[list(component)] = True
            on = member[feeds.nodes]
            dc_here = [j for j in range(len(dc_ats)) if np.any(into[on, j])]
            here = [k for k in range(len(regions)) if np.any(feeds.shares[on, k])]
            share = {k: float(feeds.shares[on, k].sum()) for k in here}
            active = {
                at: (times, w, gross)
                for at, (times, w, gross) in waves.items()
                if any(np.any(w[k]) for k in here)
            }
            if not dc_here and not active:
                continue
            leaving = exits(network, component)
            if not leaving:
                # What the floor left out of the piece at each DC state,
                # which the balance tolerates.
                out = feeds.shares[on] @ rested(
                    [dc[dc_ats[j]].left_out for j in dc_here], regions
                )
                for column, j in enumerate(dc_here):
                    left = unbalanced(
                        float(into[on, j].sum()),
                        float(sizes[on, j].sum()),
                        float(out[:, column].sum()),
                    )
                    if left is not None:
                        problems.append(
                            f"{dc_ats[j].describe()}: {left * 1e6:.4g} uA enters a "
                            f"piece of {net}'s metal that no pin leads out of"
                        )
                for at, (_, w, gross) in active.items():
                    left_out = switching[at].left_out
                    left = unbalanced(
                        sum(share[k] * w[k] for k in here),
                        sum(share[k] * gross[k] for k in here),
                        sum(
                            share[k] * np.asarray(left_out.get(regions[k], 0.0))
                            for k in here
                        ),
                    )
                    if left is not None:
                        problems.append(
                            f"{at.describe()}: {left * 1e6:.4g} uA enters a piece of "
                            f"{net}'s metal that no pin leads out of, at its worst "
                            "time"
                        )
                switched = [
                    k for k in here if any(np.any(w[k]) for _, w, _ in active.values())
                ]
                fed = np.hstack([into[:, dc_here], feeds.shares[:, switched]])
                first = int(feeds.nodes[on & np.any(fed != 0, axis=1)][0])
                leaving = [
                    Exit(
                        (first,),
                        "no pin, so what enters it leaves through its other terminals",
                    )
                ]
            for resistances in RESISTANCES:
                conductances = network.conductances(tech, resistances)
                for exit in leaving:
                    # One factorization solves the DC states and the
                    # activities alike.
                    factored = factor(network, component, exit.nodes, conductances)
                    solved = _Solved(
                        factored,
                        feeds.nodes,
                        units,
                        section_limits,
                        cut_limits,
                        resistances,
                        exit.name,
                    )
                    if dc_here:
                        _record_states(
                            worst,
                            solved,
                            [dc_ats[j] for j in dc_here],
                            into[:, dc_here],
                        )
                    if active:
                        _record_activities(
                            worst,
                            solved,
                            feeds.shares[:, here],
                            {
                                at: (times, w[here])
                                for at, (times, w, _) in active.items()
                            },
                        )
        entry = report.nets.add(net=net, amperes=amperes)
        for layer, measured in sorted(
            layers(network, worst).items(),
            key=lambda item: order.get(item[0], len(order)),
        ):
            entry.layers.append(measured)
    return report, problems


@dataclass(frozen=True)
class _Solved:
    """A piece of a net's network solved with an exit's nodes at 0 V, at a
    set of resistances (`Factored`), for every current that enters it at
    `nodes`, the nodes where the net's regions let theirs in (`Feeds`);
    with what turns its currents into their units, the limits of its
    cross-sections and cuts, a row each and a column for each of
    `FIGURES`, and the resistances' and the exit's names, which a figure
    that it keeps names."""

    factored: Factored
    nodes: npt.NDArray[np.int64]
    units: Units
    section_limits: npt.NDArray[np.float64]
    cut_limits: npt.NDArray[np.float64]
    resistances: Resistances
    exit: str


def _record_states(
    worst: Worst,
    solved: _Solved,
    states: Sequence[At],
    into: npt.NDArray[np.float64],
) -> None:
    """Keeps in `worst` the DC states' figures, `FIGURES`' first, of the
    piece that `solved` solves: what enters its nodes at each of `states`,
    a DC state at a condition, is a column of `into`."""
    cuts, sections, kept, _ = solved.factored.currents(solved.nodes, into)
    sections, cuts = solved.units.scaled(sections, cuts)
    # A state at a condition that repeats an earlier one's currents into the
    # component puts nothing through it that the earlier one doesn't, which
    # the report names.
    record(
        worst,
        np.abs(sections),
        np.abs(cuts),
        solved.section_limits[:, :1],
        solved.cut_limits[:, :1],
        [(states[k], solved.resistances, solved.exit, FIGURES[0]) for k in kept],
    )


def _record_activities(
    worst: Worst,
    solved: _Solved,
    shares: npt.NDArray[np.float64],
    activities: Mapping[At, tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]],
) -> None:
    """Keeps in `worst` the activities' figures, each of `FIGURES`, of the
    piece that `solved` solves: `shares` gives each node's share of an
    ampere into each of the piece's regions, a column each, and
    `activities`, by an activity at a condition, the times of its period
    and what enters each of those regions at each of them, a row each."""
    cuts, sections, _, inverse = solved.factored.currents(solved.nodes, shares)
    # A column for each region, as `shares` takes them, where two regions'
    # units enter alike (none, where all of a region's contacts are on the
    # exit).
    sections, cuts = solved.units.scaled(sections[:, inverse], cuts[:, inverse])
    found = over_periods(
        np.vstack([sections, cuts]),
        [(waves, times) for times, waves in activities.values()],
    )
    for at, figures in zip(activities, found):
        record(
            worst,
            figures[: len(sections)],
            figures[len(sections) :],
            solved.section_limits,
            solved.cut_limits,
            [(at, solved.resistances, solved.exit, figure) for figure in FIGURES],
        )


@dataclass(frozen=True)
class Units:
    """What turns the currents through a net's cross-sections and cuts into
    what they are held to their limits by: mA per um of a cross-section's
    length, and mA per cut."""

    per_section: npt.NDArray[np.float64]
    per_cut: npt.NDArray[np.float64]

    @staticmethod
    def of(network: Network) -> Units:
        lengths = np.array([s.length_nm for s in network.sections], dtype=float)
        cuts = np.array([cut.cuts for cut in network.cuts], dtype=float)
        return Units(1e6 / lengths, 1e3 / np.maximum(cuts, 1))

    def scaled(
        self, sections: npt.NDArray[np.float64], cuts: npt.NDArray[np.float64]
    ) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
        """The currents through each cross-section, across its line, and
        each cut, from below, in their units, of those in amperes, a row
        each and a column for each state or region."""
        return sections * self.per_section[:, None], cuts * self.per_cut[:, None]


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
