"""The currents in a net's network: what enters its nodes, of what enters
its regions (`injection`); its connected pieces (`components`) and where
the current leaves each (`exits`); each edge's current with the exit at
0 V, from one sparse LU factorization for every distinct injection
(`solve`, `flows`); and the current through each cross-section
(`through`)."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Mapping, Sequence

import numpy as np
import numpy.typing as npt
from scipy import sparse
from scipy.sparse import linalg as sparse_linalg

from ic.ledare.layout.electromigration.network import Exit, Network
from ic.ledare.layout.electromigration.shapes import ElectromigrationError, Sets
from ic.ledare.layout.tech import Resistances, Tech


def injection(
    network: Network, entering: Mapping[int, float]
) -> npt.NDArray[np.float64]:
    """The current into each node of `network`, shared by the contacts of
    each region from what enters it."""
    vector = np.zeros(network.nodes)
    for region, amperes in entering.items():
        contacts = network.contacts.get(region)
        if not contacts:
            continue
        cuts = sum(c for _, c in contacts)
        for node, c in contacts:
            vector[node] += amperes * c / cuts
    return vector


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


def solve(
    network: Network,
    component: set[int],
    grounded: Sequence[int],
    conductances: npt.NDArray[np.float64],
    injected: Sequence[npt.NDArray[np.float64]],
) -> tuple[npt.NDArray[np.float64], list[int], npt.NDArray[np.int64]]:
    """Each edge's current, from a to b, in amperes, a row, for each
    distinct vector of `injected`, a column, with the nodes of `grounded`
    at 0 V: of the edges of `component`; 0 for the others; the index in
    `injected` of each column's vector, its first, in their order; and for
    each vector of `injected`, the column that holds its currents. One
    factorization solves them all, and a vector that another before it
    repeats into the component isn't solved again: at the passive corners,
    a block whose currents no resistor carries draws the same at each.
    Vectors are distinct by what enters the component's unknown nodes, so
    two that differ only on the grounded nodes share a column."""
    within = np.zeros(network.nodes, dtype=bool)
    within[list(component)] = True
    unknown = within.copy()
    unknown[list(grounded)] = False
    index = np.full(network.nodes, -1, dtype=np.int64)
    index[unknown] = np.arange(int(unknown.sum()))
    inside = within[network.a]
    # What enters the unknown nodes alone decides the potentials, a row
    # for each vector; each distinct row is solved once.
    entering = np.stack([vector[unknown] for vector in injected])
    first: dict[bytes, int] = {}
    kept = [
        k for k, row in enumerate(entering) if first.setdefault(row.tobytes(), k) == k
    ]
    column = {k: c for c, k in enumerate(kept)}
    inverse = np.array(
        [column[first[row.tobytes()]] for row in entering], dtype=np.int64
    )
    distinct = entering[kept]
    columns = len(distinct)
    potentials = np.zeros((network.nodes, columns))
    size = int(unknown.sum())
    if size:
        i, j, g = (
            index[network.a][inside],
            index[network.b][inside],
            conductances[inside],
        )
        both = (i >= 0) & (j >= 0)
        rows = np.concatenate([i[i >= 0], j[j >= 0], i[both], j[both]])
        ends = np.concatenate([i[i >= 0], j[j >= 0], j[both], i[both]])
        values = np.concatenate([g[i >= 0], g[j >= 0], -g[both], -g[both]])
        laplacian = sparse.csc_matrix((values, (rows, ends)), shape=(size, size))
        solver = sparse_linalg.splu(laplacian)
        right = np.ascontiguousarray(distinct.T)
        potentials[unknown] = solver.solve(right).reshape(size, columns)
    flows: npt.NDArray[np.float64] = np.where(
        inside[:, None],
        conductances[:, None] * (potentials[network.a] - potentials[network.b]),
        0.0,
    )
    return flows, kept, inverse


def flows(
    network: Network,
    tech: Tech,
    corner: Resistances,
    into: Mapping[int, float],
    exit: Exit,
) -> npt.NDArray[np.float64]:
    """Each edge's current, from a to b, in amperes, the cuts first, with
    `into` entering the net's diffusion, tap and poly regions (`entering`)
    and leaving at `exit`, at `corner`'s resistances."""
    component = next(c for c in components(network) if exit.nodes[0] in c)
    found, _, inverse = solve(
        network,
        component,
        exit.nodes,
        network.conductances(tech, corner),
        [injection(network, into)],
    )
    return found[:, inverse[0]]


def through(network: Network, flow: npt.NDArray[np.float64]) -> npt.NDArray[np.float64]:
    """The current through each cross-section of `network` (`sections`),
    in amperes, across its line, of the edges' currents `flow`, a vector,
    or a matrix of them, a column each."""
    result: npt.NDArray[np.float64] = network.crossing @ flow[len(network.cuts) :]
    return result
