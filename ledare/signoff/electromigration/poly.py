"""The current in a cell's poly at its block's DC states (`measure_poly`),
which the poly checks hold (ledare/signoff/poly_currents/poly_currents.py): each
net's network built with its poly meshed as metal is, at poly's resistance
per square (`networks`' `poly`), joined to its metal by its contacts, a
gate's current entering it over its channel and a resistor's a head of poly
where its body meets it (`inlets_of`'s `poly`); split over it at every set
of resistances and every exit, as the electromigration check splits a net's
current (measure.py); and each straight run of poly, its cross-sections on
one axis with unbroken poly between them (`worst.wires`), that carries 1 pA
or more at a state (`FLOOR`), less being leakage: at its worst
cross-section, the most current per um of its width, with its narrowest
width, and its worst DC drop between its ends: the spread along it of the
potentials on either side of its cross-sections, each the mean of the
solved potentials of the cells on that side, the cells at its ends among
them, so that what varies across a cross-section, as where current turns
into a contact, adds nothing (`Run`).

The electromigration check's own network joins nothing through poly
(network.py), as no limit of its holds poly: this is the poly checks'
network alone, a library apart from the electromigration check's, whose
program doesn't contain it, so that an edit of it reruns the poly checks
alone."""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence
from dataclasses import dataclass

import numpy as np
from scipy import sparse

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.tech import RESISTANCES, Resistances, Tech
from ledare.signoff.electromigration import ties
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import (
    FLOOR,
    Entering,
    Measured,
    Waveforms,
)
from ledare.signoff.electromigration.inlets import inlets_of
from ledare.signoff.electromigration.measure import Units, rested, unbalanced
from ledare.signoff.electromigration.mesh import MESH_ASPECT, MESH_SIZE
from ledare.signoff.electromigration.network import Exit, Network, networks
from ledare.signoff.electromigration.shapes import Face, Flat
from ledare.signoff.electromigration.solving import Feeds, components, exits, factor
from ledare.signoff.electromigration.worst import Names, Worst, record, wires

# The layer that the poly checks mesh.
POLY = "poly"

# The figure that a DC state's current is, as the electromigration check
# names it (`figures.FIGURES`).
_STEADY = "average"


@dataclass(frozen=True)
class Run:
    """A straight run of a net's poly that carries 1 pA or more at a DC
    state, at its worst cross-section: its current per um of the
    cross-section's length, the run's width there, in mA per um and um,
    where its middle is, the state and the condition (`At`), the set of
    resistances and the exit that put the most through it, and the drawn
    shapes that it crosses; with the run's narrowest width, in um, and the
    instance one level down whose cell holds every shape that its worst
    cross-section crosses, with its net as that cell names it, as
    `Flat.held`; and its worst DC drop between its ends, in mV, with the
    state and condition, the set of resistances and the exit that gave it
    (`drop_at` None where nothing that it measured gave one)."""

    net: str
    ma_per_um: float
    width_um: float
    narrowest_um: float
    x_um: float
    y_um: float
    at: At
    resistances: str
    exit: str
    shapes: tuple[str, ...]
    instance: str
    instance_net: str
    drop_mv: float = 0.0
    drop_at: At | None = None
    drop_resistances: str = ""
    drop_exit: str = ""
    # The figures that the run's verdicts read, where they aren't its own
    # above: its worst cross-section's current per um and its worst drop,
    # as judged, where the run names a cross-section, a state, a set of
    # resistances or an exit among tied ones (ties.py's `tied`); None
    # where they are its own.
    judged_ma_per_um: float | None = None
    judged_drop_mv: float | None = None

    @property
    def judged(self) -> tuple[float, float]:
        """Its current per um and its drop as its verdicts read them."""
        return (
            self.ma_per_um if self.judged_ma_per_um is None else self.judged_ma_per_um,
            self.drop_mv if self.judged_drop_mv is None else self.judged_drop_mv,
        )

    @property
    def ma(self) -> float:
        """The current through its worst cross-section, in mA."""
        return self.ma_per_um * self.width_um


def measure_poly(
    flat: Flat,
    package: circuit_pb2.Package,
    tech: Tech,
    states: Mapping[At, Measured],
    poly: Mapping[Resistances, float],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
) -> tuple[list[Run], list[str]]:
    """Each run of poly of `flat`'s cell, the layout of `package`'s top
    module, measured flat, that carries 1 pA or more at any of `states`'
    DC states, a state at a condition whose devices draw the currents given
    (an activity's are left out), its poly's resistance per square `poly` at
    each set of resistances (`measure_poly_entering`)."""
    found = inlets_of(flat, package, tech, poly=True)
    return measure_poly_entering(
        flat.cell,
        tech,
        {
            at: found.entering(measured)
            for at, measured in states.items()
            if not isinstance(measured, Waveforms)
        },
        poly,
        found.faces,
        size,
        aspect,
        flat.held,
    )


def _averaging(
    network: Network, ks: Sequence[int]
) -> tuple[sparse.csr_matrix, sparse.csr_matrix]:
    """For each of `ks`, cross-sections of `network`, a row that averages
    the potentials of the cells on one side of the faces that it crosses,
    and one of those on the other (each face's `a` and `b`, as every face
    of a cross-section crosses it the same way, `Network.crossing`): of a
    run, the spread along it of each side's potential, the cells at its ends
    among them, is its drop between its ends."""
    rows: list[int] = []
    columns: tuple[list[int], list[int]] = ([], [])
    values: list[float] = []
    for row, k in enumerate(ks):
        edges = len(network.cuts) + network.crossing[k].indices
        rows += [row] * len(edges)
        columns[0].extend(network.a[edges].tolist())
        columns[1].extend(network.b[edges].tolist())
        values += [1 / len(edges)] * len(edges)
    shape = (len(ks), network.nodes)
    low, high = (
        sparse.csr_matrix((values, (rows, side)), shape=shape) for side in columns
    )
    return low, high


def measure_poly_entering(
    cell: Cell,
    tech: Tech,
    states: Mapping[At, Entering],
    poly: Mapping[Resistances, float],
    faces: Sequence[Face] = (),
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
    held: Sequence[tuple[str, str]] = (),
) -> tuple[list[Run], list[str]]:
    """Each run of poly of `cell`, which places no other (`Flat`), that
    carries 1 pA or more at any of `states`, DC states at conditions, what
    enters its regions and its poly's `faces` (`Inlets.faces`), its poly's
    resistance per square `poly` at each set of resistances, its metal and
    poly meshed within `size` and `aspect`, each with the placed cell that
    holds it, as `held` says (`Flat.held`); by net, and in each net's order
    of its cross-sections, each with its worst DC drop between its ends;
    and what its network can't carry as drawn, current into a piece of its
    metal and poly that no pin leads out of where it doesn't add up to
    nothing, as the electromigration check reports it."""
    ats = list(states)
    on_poly = {s.net for s in cell.shapes if s.layer == POLY and s.net}
    built = networks(
        cell, tech, size, aspect, held, poly=poly, entries=faces, nets=on_poly
    )
    runs: list[Run] = []
    problems: list[str] = []
    for net, network in built.items():
        ks = [k for k, s in enumerate(network.sections) if s.layer == POLY]
        if not ks or not ats:
            continue
        feeds = Feeds.of(network)
        into = feeds.shares @ rested([states[at].amperes for at in ats], feeds.regions)
        if not np.any(np.abs(into).sum(axis=0) >= FLOOR):
            # Nothing enters the net at a DC state: its poly carries none.
            continue
        sizes = feeds.shares @ rested([states[at].gross for at in ats], feeds.regions)
        # The net's runs of poly, by their cross-sections, whatever they
        # carry; the potential on either side of each cross-section, the
        # mean of its cells' there; and each run's rows of those, and its
        # cells.
        groups = wires(network, ks)
        low, high = _averaging(network, ks)
        row_of = {k: row for row, k in enumerate(ks)}
        rows = [np.array([row_of[k] for k in group]) for group in groups]
        between = [
            np.unique(np.concatenate([low[r].indices, high[r].indices])) for r in rows
        ]
        drops = np.full(len(groups), -1.0)
        drop_by: list[tuple[At, str, str] | None] = [None] * len(groups)
        # What may name each run's drop, apart from what is judged
        # (`Names`), and the state, set and exit of each of its columns.
        drop_names = Names(len(groups))
        drop_namings: list[tuple[At, str, str]] = []
        # Each poly cross-section's value is compared, as a layer's that no
        # source limits is (`record`); nothing else of the network's is.
        section_limits = np.full((len(network.sections), 1), math.nan)
        section_limits[ks] = 0.0
        cut_limits = np.full((len(network.cuts), 1), math.nan)
        worst = Worst.of(network)
        units = Units.of(network)
        for component in components(network):
            member = np.zeros(network.nodes, dtype=bool)
            member[list(component)] = True
            on = member[feeds.nodes]
            here = [j for j in range(len(ats)) if np.abs(into[on, j]).sum() >= FLOOR]
            if not here:
                continue
            inside = [i for i, nodes in enumerate(between) if member[nodes].all()]
            leaving = exits(network, component)
            if not leaving:
                # What the floor left out of the piece at each DC state,
                # which the balance tolerates.
                out = feeds.shares[on] @ rested(
                    [states[ats[j]].left_out for j in here], feeds.regions
                )
                for column, j in enumerate(here):
                    left = unbalanced(
                        float(into[on, j].sum()),
                        float(sizes[on, j].sum()),
                        float(out[:, column].sum()),
                    )
                    if left is not None:
                        problems.append(
                            f"{ats[j].describe()}: {left * 1e6:.4g} uA enters a "
                            f"piece of {net}'s metal and poly that no pin leads out of"
                        )
                fed = into[:, here]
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
                    factored = factor(network, component, exit.nodes, conductances)
                    solved, kept, _ = factored.potentials(feeds.nodes, into[:, here])
                    read = factored.readout @ solved
                    sections, cuts = units.scaled(
                        read[factored.cuts :], read[: factored.cuts]
                    )
                    record(
                        worst,
                        np.abs(sections),
                        np.abs(cuts),
                        section_limits,
                        cut_limits,
                        [(ats[here[k]], resistances, exit.name, _STEADY) for k in kept],
                    )
                    # Each run's drop, in mV, the spread along it of its
                    # cross-sections' potentials, the exit's at 0 V; the
                    # earliest where several are as large, as `record` names
                    # them.
                    potentials = np.zeros((network.nodes, len(kept)))
                    potentials[factored.unknown] = solved
                    sides = np.vstack([low @ potentials, high @ potentials])
                    spreads = np.zeros((len(inside), len(kept)))
                    for row, i in enumerate(inside):
                        each = sides[np.concatenate([rows[i], rows[i] + len(ks)])]
                        spread = (each.max(axis=0) - each.min(axis=0)) * 1e3
                        spreads[row] = spread
                        column = int(np.argmax(spread))
                        if spread[column] > drops[i]:
                            drops[i] = float(spread[column])
                            drop_by[i] = (
                                ats[here[kept[column]]],
                                resistances,
                                exit.name,
                            )
                    drop_names.add(
                        np.array(inside, dtype=np.int64),
                        spreads,
                        spreads,
                        np.zeros_like(spreads),
                        len(drop_namings),
                    )
                    drop_namings.extend(
                        (ats[here[kept[c]]], resistances, exit.name)
                        for c in range(len(kept))
                    )
        for i, group in enumerate(groups):
            carrying = [
                k
                for k in group
                if worst.section_key[k] >= 0
                and worst.section_value[k] * network.sections[k].length_nm / 1e6
                >= FLOOR
            ]
            if not carrying:
                continue
            judged = max(carrying, key=lambda k: (worst.section_value[k], -k))
            k, ma_per_um, by = _named(worst, carrying, judged)
            section = network.sections[k]
            at, resistances, exit_name, _ = worst.by[by]
            x, y = section.middle
            instance, instance_net = network.holder(section)
            drop_mv = max(float(drops[i]), 0.0)
            dropped = drop_by[i]
            # A drop has no limit: no figure of it is over one.
            named_drop = drop_names.named(i, drop_names.zero(), False)
            shown_drop = drop_mv
            if named_drop is not None and drops[i] >= 0:
                shown_drop = max(named_drop.value, 0.0)
                dropped = drop_namings[named_drop.by]
            judged_ma = float(worst.section_value[judged])
            runs.append(
                Run(
                    net=net,
                    ma_per_um=ma_per_um,
                    width_um=section.length_nm / 1000,
                    narrowest_um=min(network.sections[j].length_nm for j in group)
                    / 1000,
                    x_um=x / 1000,
                    y_um=y / 1000,
                    at=at,
                    resistances=resistances,
                    exit=exit_name,
                    shapes=tuple(str(r) for r in network.crossed(section)),
                    instance=instance,
                    instance_net=instance_net,
                    drop_mv=shown_drop,
                    drop_at=dropped[0] if dropped else None,
                    drop_resistances=dropped[1] if dropped else "",
                    drop_exit=dropped[2] if dropped else "",
                    judged_ma_per_um=judged_ma if judged_ma != ma_per_um else None,
                    judged_drop_mv=drop_mv if drop_mv != shown_drop else None,
                )
            )
    return runs, problems


def _named(
    worst: Worst, carrying: Sequence[int], judged: int
) -> tuple[int, float, int]:
    """The cross-section that names a run of `carrying`, those that carry
    current, whose worst was judged at `judged`: the first tied with it by
    its current per um (worst.py's `tied`), with the figure and which of
    `worst.by` names it, of its judged verdict (`Names`); the judged where
    none names it."""
    value = worst.section_value
    zero = worst.section_names.zero()
    k = min(
        k for k in carrying if ties.tied(float(value[k]), float(value[judged]), zero)
    )
    over = bool(worst.section_limit[k] > 0 and worst.section_key[k] > 1)
    named = worst.section_names.named(k, zero, over)
    if named is None or not math.isfinite(named.key) or not math.isfinite(value[k]):
        return k, float(value[k]), int(worst.section_by[k])
    return k, named.value, named.by
