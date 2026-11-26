"""The currents in a net's network: where what enters its regions enters
its nodes (`Feeds`); its connected pieces (`components`) and where the
current leaves each (`exits`); and a piece with an exit at 0 V, factored
once, by sign-off's sparse LU (the crate `sparse`, through
network.rs's `solve`), for every distinct current into it, the current
through each cut and cross-section read from its nodes' potentials
(`factor`, `Factored`).

The check solves at the descriptor's typical, high and low resistances,
with current leaving at each pin alone, at its middle and at either end
of its shape, and at every pin joined at its middle. A parent may join a
strap anywhere and needn't join every pin. Each exit is a point, the cells
that hold it joined, rather than every cell under the pin, which would
short a strap that a pin covers. A net without a pin draws what it is fed.

DC states and activities share a factorization for each piece, set of
resistances and exit. The network is linear: solving a unit current into
each region where current enters gives the weights for every activity's
currents over its period (`figures.over_periods`)."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Sequence
from dataclasses import dataclass

import numpy as np
import numpy.typing as npt
from scipy import sparse

from ledare.layout.indexing import Sets
from ledare.signoff.electromigration import _network
from ledare.signoff.electromigration.network import Exit, Network
from ledare.signoff.electromigration.shapes import ElectromigrationError


def components(network: Network) -> list[set[int]]:
    sets = Sets()
    for _ in range(network.nodes):
        sets.new()
    for a, b in zip(network.a.tolist(), network.b.tolist()):
        sets.union(a, b)
    found: dict[int, set[int]] = defaultdict(set)
    for node in range(network.nodes):
        found[sets.find(node)].add(node)
    return list(found.values())


def exits(network: Network, component: set[int]) -> list[Exit]:
    """Where the current leaves `component`: each pin on it alone, at its
    middle and at either end, and every pin on it joined at its middle."""
    pins = [p for p in network.pins if p[0].nodes[0] in component]
    found: list[Exit] = []
    if len(pins) > 1:
        found.append(
            Exit(
                tuple(sorted({p[0].nodes[0] for p in pins})),
                "every pin joined, at its middle",
            )
        )
    for pin in pins:
        for exit in pin:
            if exit.nodes[0] not in component:
                raise ElectromigrationError(
                    f"{network.net}: its {exit.name} isn't on the piece of its "
                    "metal that the pin's middle is on"
                )
            found.append(exit)
    return found


@dataclass(frozen=True)
class Feeds:
    """Where the currents into a net's regions enter its network: the nodes
    that any region's contacts or plates are on, ascending, and each one's
    share of an ampere into each of the regions, the network's own by key
    in their order, a column each, as `injection` shares what enters a
    region by its contacts' cuts or its plates' areas."""

    nodes: npt.NDArray[np.int64]
    regions: list[int]
    shares: npt.NDArray[np.float64]

    @staticmethod
    def of(network: Network) -> Feeds:
        regions = sorted(network.contacts)
        nodes = sorted({n for found in network.contacts.values() for n, _ in found})
        row = {node: k for k, node in enumerate(nodes)}
        shares = np.zeros((len(nodes), len(regions)))
        for column, region in enumerate(regions):
            found = network.contacts[region]
            total = sum(c for _, c in found)
            for node, c in found:
                shares[row[node], column] += c / total
        return Feeds(np.array(nodes, dtype=np.int64), regions, shares)


@dataclass(frozen=True)
class Factored:
    """A piece of a net's network with an exit's nodes at 0 V, at a set of
    resistances: the conductance matrix of its other nodes, the unknowns,
    factored once (a sparse LU) for every current that enters it, and the
    readout of its cuts' and cross-sections' currents from those nodes'
    potentials (`factor`)."""

    # Which of the network's nodes are unknown, and each one's row.
    unknown: npt.NDArray[np.bool_]
    index: npt.NDArray[np.int64]
    solver: _network.Solver | None
    # The current through each cut, from below, then each cross-section,
    # across its line, in amperes, a row each, for a volt at each unknown
    # node, a column each.
    readout: sparse.csr_matrix
    cuts: int

    def potentials(
        self, nodes: npt.NDArray[np.int64], entering: npt.NDArray[np.float64]
    ) -> tuple[npt.NDArray[np.float64], list[int], npt.NDArray[np.int64]]:
        """The potential of each unknown node, a row, for each distinct
        column of `entering`, what enters each of `nodes` (a row each, the
        nodes distinct, as each is assigned its row rather than added); the
        index of each column's first in `entering`, in their order; and for
        each column of `entering`, the column that holds its potentials.
        A column that an earlier one repeats into the unknown nodes isn't
        solved again: at the passive corners, a block whose currents no
        resistor carries draws the same at each. Columns are distinct by
        what enters the unknown nodes, so two that differ only on the nodes
        at 0 V share a column."""
        held = self.unknown[nodes]
        into = entering[held]
        first: dict[bytes, int] = {}
        keys = [
            np.ascontiguousarray(into[:, k]).tobytes() for k in range(into.shape[1])
        ]
        kept = [k for k, key in enumerate(keys) if first.setdefault(key, k) == k]
        column = {k: c for c, k in enumerate(kept)}
        inverse = np.array([column[first[key]] for key in keys], dtype=np.int64)
        size = self.readout.shape[1]
        right = np.zeros((size, len(kept)))
        right[self.index[nodes[held]]] = into[:, kept]
        if self.solver is None:
            return right, kept, inverse
        self.solver.solve(right)
        return right, kept, inverse

    def currents(
        self, nodes: npt.NDArray[np.int64], entering: npt.NDArray[np.float64]
    ) -> tuple[
        npt.NDArray[np.float64],
        npt.NDArray[np.float64],
        list[int],
        npt.NDArray[np.int64],
    ]:
        """The current through each cut, from below, and each cross-section,
        across its line, in amperes, a row each, for each distinct column of
        `entering` (`potentials`), read from the unknown nodes' potentials,
        rather than from every edge's current; with `potentials`' kept
        columns and their inverse."""
        found, kept, inverse = self.potentials(nodes, entering)
        read: npt.NDArray[np.float64] = self.readout @ found
        return read[: self.cuts], read[self.cuts :], kept, inverse


def factor(
    network: Network,
    component: set[int],
    grounded: Sequence[int],
    conductances: npt.NDArray[np.float64],
) -> Factored:
    """`component`, a piece of `network`, with the nodes of `grounded` at
    0 V, at `conductances` (`Factored`): its unknowns' conductance matrix,
    factored, and the readout of its cuts and cross-sections, each cut's
    row its edge's conductance at either end, and each cross-section's the
    sum of its faces', by their signs (`Network.crossing`)."""
    within = np.zeros(network.nodes, dtype=bool)
    within[list(component)] = True
    unknown = within.copy()
    unknown[list(grounded)] = False
    size = int(unknown.sum())
    index = np.full(network.nodes, -1, dtype=np.int64)
    index[unknown] = np.arange(size)
    inside = within[network.a]
    i, j, g = (
        index[network.a][inside],
        index[network.b][inside],
        conductances[inside],
    )
    edges = np.flatnonzero(inside)
    # Each edge's current, from a to b, for a volt at each unknown node.
    each = sparse.csr_matrix(
        (
            np.concatenate([g[i >= 0], -g[j >= 0]]),
            (
                np.concatenate([edges[i >= 0], edges[j >= 0]]),
                np.concatenate([i[i >= 0], j[j >= 0]]),
            ),
        ),
        shape=(len(network.a), size),
    )
    cuts = len(network.cuts)
    readout = sparse.csr_matrix(
        sparse.vstack([each[:cuts], network.crossing @ each[cuts:]])
    )
    if not size:
        return Factored(unknown, index, None, readout, cuts)
    # The network's arrays are read in place, a network's views of the
    # crate's memory among them.
    solver = _network.factor(
        np.require(network.a, dtype=np.int64, requirements=["C", "A"]),
        np.require(network.b, dtype=np.int64, requirements=["C", "A"]),
        network.nodes,
        list(component),
        list(grounded),
        np.require(conductances, dtype=np.float64, requirements=["C", "A"]),
    )
    return Factored(unknown, index, solver, readout, cuts)
