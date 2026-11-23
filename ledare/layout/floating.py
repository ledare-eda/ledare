"""Floating conductors taken out of an extracted netlist exactly, as the
couplings that they add between the nets around them
(decisions/verification.md, "A block's fill is extracted as floating
metal, ...").

A conductor that joins no net, as each square of a block's own fill, is a
node of the extracted netlist that only capacitors touch. It carries no
charge of its own, so its potential is the capacitively weighted mean of
its neighbours', and taking it out leaves between each two of them, i and j,
C_if·C_jf/ΣC_f besides what they had, ΣC_f its capacitance to all of them,
the substrate's net among them: the Schur complement of the capacitance
matrix, which the simulator then sees whole. Grounding the node instead
would turn its couplings into capacitance to ground and hide the coupling
that it adds; keeping it would leave the simulator a node with no DC path.
Nodes are taken out one at a time, the one with fewest neighbours first, so
that what they add between their neighbours stays few; each step is exact,
and so is the whole, as Gaussian elimination is in any order. No coupling
is dropped for being small: one under 1e-21 F is written as 0, as Magic's
writer writes it (`_LEAST_FARADS`), its card kept, so that every node that
it joins stays joined, as the extraction's check of the pins reads it. A
chain of floating nodes divides a coupling at each, so the reduction can
make one past any exponent that Magic writes and the grammar reads, as a
chain of 125 nodes makes 8.5e-252 fF.
"""

from __future__ import annotations

import heapq
from collections.abc import Collection
from dataclasses import dataclass, replace

from ledare.circuit import external_spice
from ledare.circuit.external_spice import Card, Spice


@dataclass(frozen=True)
class Taken:
    """What `eliminate` took out: the floating nodes, and the pairs of the
    other nodes whose capacitance it added to or added."""

    nodes: int
    pairs: int


# The least capacitance that the reduction writes as itself, in farads:
# Magic's, as Ledare patches its writer, which writes a value under it as 0
# (tools/magic/ext2spice_small_values.patch), "too small to tell from it",
# so that the reduction writes nothing that Magic wouldn't. In femtofarads,
# its exponent is two digits at most, as the grammar reads one
# (ledare/circuit/external_spice.py), where the chain of a cell's floating
# nodes may divide a coupling past any exponent. A value under it is
# written 0, its card kept, never dropped: a card that joins a pin to the
# rest, however small, is what the extraction's check of the pins reads.
_LEAST_FARADS = 1e-21


def _written(farads: float) -> str:
    """`farads` as the reduction writes it: in femtofarads, to nine
    digits, or 0 under `_LEAST_FARADS`, as Magic writes it."""
    if farads < _LEAST_FARADS:
        return "0"
    return f"{farads * 1e15:.9g}f"


def _used(spice: Spice) -> set[str]:
    """The nodes of `spice` that anything but a capacitor uses: the
    subcircuit's pins and every other card's nodes."""
    used = set(spice.pins)
    for card in spice.cards:
        if card.kind != "C":
            used.update(card.nodes)
    return used


def eliminate(spice: Spice, kept: Collection[str] = ()) -> tuple[Spice, Taken]:
    """`spice`, an extracted netlist, parsed (ledare/circuit/external_spice.py),
    with every node that only capacitors touch taken out exactly (see the
    module's docstring), but those named in `kept` (the substrate's, where
    no pin is), and what was taken. A capacitor between two kept nodes
    keeps its card, with what the floating nodes added; a pair that had
    none gets a card after the last capacitor, `Cf` and a number its name,
    the pairs by name. A capacitance under the least that it writes as
    itself (`_LEAST_FARADS`) is written 0, as Magic writes it, its card
    kept."""
    used = _used(spice) | set(kept)
    caps: dict[str, dict[str, float]] = {}
    for card in spice.cards:
        if card.kind != "C":
            continue
        (a, b), value = card.nodes, external_spice.number(card.value)
        if a == b:
            continue
        caps.setdefault(a, {})
        caps.setdefault(b, {})
        caps[a][b] = caps[a].get(b, 0.0) + value
        caps[b][a] = caps[b].get(a, 0.0) + value
    floating = {node for node in caps if node not in used}
    if not floating:
        return spice, Taken(0, 0)
    added: dict[tuple[str, str], float] = {}
    heap = [(len(caps[node]), node) for node in sorted(floating)]
    heapq.heapify(heap)
    gone: set[str] = set()
    while heap:
        degree, node = heapq.heappop(heap)
        if node in gone or degree != len(caps[node]):
            continue
        gone.add(node)
        neighbours = caps.pop(node)
        for other in neighbours:
            del caps[other][node]
        total = sum(neighbours.values())
        names = sorted(neighbours)
        if total > 0:
            for k, i in enumerate(names):
                for j in names[k + 1 :]:
                    c = neighbours[i] * neighbours[j] / total
                    caps[i][j] = caps[i].get(j, 0.0) + c
                    caps[j][i] = caps[j].get(i, 0.0) + c
                    if i not in floating and j not in floating:
                        key = (i, j) if i < j else (j, i)
                        added[key] = added.get(key, 0.0) + c
        for other in names:
            if other in floating and other not in gone:
                heapq.heappush(heap, (len(caps[other]), other))
    body: list[Card | str] = []
    written: set[tuple[str, str]] = set()
    last = -1
    for item in spice.body:
        if isinstance(item, str) or item.kind != "C":
            body.append(item)
            continue
        a, b = item.nodes
        if a in floating or b in floating:
            continue
        key = (a, b) if a < b else (b, a)
        extra = 0.0 if key in written else added.get(key, 0.0)
        written.add(key)
        if extra:
            value = _written(external_spice.number(item.value) + extra)
            item = replace(item, words=(*item.words[:3], value))
        body.append(item)
        last = len(body) - 1
    new: list[Card | str] = [
        Card((f"Cf{k}", a, b, _written(c)), 0)
        for k, ((a, b), c) in enumerate(
            sorted((key, c) for key, c in added.items() if key not in written)
        )
    ]
    if last < 0:
        last = len(body) - 1
    body[last + 1 : last + 1] = new
    return replace(spice, body=tuple(body)), Taken(len(gone), len(added))
