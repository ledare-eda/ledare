"""Capacitances for the resistor networks of Magic's parasitic extraction.

With `extract do resistance`, Magic turns each net into a network of
resistors, but gets the net's capacitance wrong. It spreads only the net's
coupling capacitance over the network's nodes, as capacitance to the
substrate, and leaves out the net's own capacitance to the substrate
(`ResReadNode` in Magic's resis/ResReadExt.c doesn't read it). A net whose
network replaces it (`killnode`, which happens to nets without a label) then
loses its capacitance to the substrate and its coupling to other nets
(`efFlatSingleCap` in extflat/EFflat.c drops the capacitances of killed
nodes). A net that keeps its node, such as a labelled one, keeps both, and
gets its coupling capacitance a second time, spread over its network.

`spread` replaces the capacitors of such a netlist with the capacitances that
Magic extracted for the nets (in the cell's .ext file, the same as without
resistance), spread over each net's network in proportion to the share Magic
gave each node, which is in proportion to the node's area. A coupling
capacitance is spread over the nodes of the net that has fewer, each part
going to the other net's nearest node. (Splitting it between both nets' nodes
gave the same StrongARM decision times to 0.3 % with two and a half times as
many capacitors, and took half as long again to simulate.)
"""

from __future__ import annotations

import math
import re
from collections.abc import Iterator
from dataclasses import dataclass, field


class ParasiticsError(ValueError):
    """Magic's extraction files are not what `spread` expects."""


@dataclass
class _Node:
    """A node of a SPICE netlist, and where it is in the layout."""

    name: str
    x: float
    y: float
    # The share of its net's capacitance that Magic gave the node.
    weight: float = 0.0


@dataclass
class _Net:
    """A net of the .ext file: its capacitance to the substrate (in
    attofarads) and the nodes it has in the netlist."""

    name: str
    capacitance: float
    location: tuple[float, float]
    killed: bool = False
    nodes: list[_Node] = field(default_factory=list)


def _records(text: str) -> Iterator[list[str]]:
    """The lines of a .ext file, split into words, without quotes."""
    for line in text.splitlines():
        words = [word.strip('"') for word in line.split()]
        if words:
            yield words


def _scale(words: list[str]) -> tuple[float, float]:
    """Capacitance and length scale factors from a `scale` record."""
    return float(words[2]), float(words[3])


def _base(name: str) -> str:
    """A node name as Magic uses it to name the nodes of its network: without
    a trailing `#` (generated names) or `!` (globals)."""
    return name.rstrip("#!")


# Nodes of a net's network are named after it: "y.n3", "a_15_n84.t2".
_NETWORK_NODE = re.compile(r"^(.*)\.[a-z]\d+$")


def _read_ext(ext: str) -> tuple[dict[str, _Net], str, dict[tuple[str, str], float]]:
    """The nets, the substrate's name and the coupling capacitances (by pair
    of nets, in attofarads) of a flat cell's .ext file."""
    nets: dict[str, _Net] = {}
    substrate = ""
    couplings: dict[tuple[str, str], float] = {}
    cap_scale, length_scale = 1.0, 1.0
    for words in _records(ext):
        kind = words[0]
        if kind == "scale":
            cap_scale, length_scale = _scale(words)
        elif kind in ("node", "substrate"):
            name = words[1]
            nets[name] = _Net(
                name,
                float(words[3]) * cap_scale,
                (float(words[4]) * length_scale, float(words[5]) * length_scale),
            )
            if kind == "substrate":
                substrate = name
        elif kind == "cap":
            pair = (min(words[1], words[2]), max(words[1], words[2]))
            couplings[pair] = couplings.get(pair, 0.0) + float(words[3]) * cap_scale
        elif kind in ("use", "merge", "equiv"):
            raise ParasiticsError(
                f"the cell is not flat, or a net has two names ({' '.join(words)})"
            )
    if not substrate:
        raise ParasiticsError("the .ext file names no substrate")
    for a, b in couplings:
        for name in (a, b):
            if name not in nets:
                raise ParasiticsError(f"coupling capacitance to unknown net {name}")
    return nets, substrate, couplings


def _read_networks(res_ext: str, nets: dict[str, _Net]) -> None:
    """Adds each net's network nodes from a .res.ext file, and marks the nets
    the networks replace."""
    by_base: dict[str, _Net] = {}
    for net in nets.values():
        if by_base.setdefault(_base(net.name), net) is not net:
            raise ParasiticsError(f"nets {net.name} and {_base(net.name)} clash")
    length_scale = 1.0
    for words in _records(res_ext):
        kind = words[0]
        if kind == "scale":
            _, length_scale = _scale(words)
        elif kind == "killnode":
            if words[1] not in nets:
                raise ParasiticsError(f"killnode of unknown net {words[1]}")
            nets[words[1]].killed = True
        elif kind == "rnode":
            name = words[1]
            net = nets.get(name)
            if net is None:
                match = _NETWORK_NODE.match(name)
                net = by_base.get(match[1]) if match else None
            if net is None:
                raise ParasiticsError(f"network node {name} belongs to no net")
            net.nodes.append(
                _Node(
                    name,
                    float(words[4]) * length_scale,
                    float(words[5]) * length_scale,
                    weight=float(words[3]),
                )
            )
    for net in nets.values():
        if not net.nodes:
            if net.killed:
                raise ParasiticsError(f"net {net.name} was replaced by no network")
            net.nodes.append(_Node(net.name, *net.location, weight=1.0))
        total = sum(node.weight for node in net.nodes)
        for node in net.nodes:
            # A net without coupling capacitance has no shares; spread its
            # capacitance evenly.
            node.weight = node.weight / total if total > 0 else 1 / len(net.nodes)


def _nearest(net: _Net, x: float, y: float) -> _Node:
    return min(
        net.nodes, key=lambda node: (math.hypot(node.x - x, node.y - y), node.name)
    )


def _spice_nodes(spice: str) -> set[str]:
    """The nodes the elements and subcircuit pins of a netlist connect to (and
    parameters, which are harmless here)."""
    nodes: set[str] = set()
    for line in spice.splitlines():
        words = line.split()
        if not words or words[0].startswith("*"):
            continue
        if words[0].lower() == ".subckt":
            nodes.update(words[2:])
        elif words[0].startswith("+") or not words[0].startswith("."):
            nodes.update(words[1:])
    return nodes


# A parasitic capacitor as ext2spice writes it, e.g.
# "C3 a vss 1.84258f ; **FLOATING", or "C0 g1 g2 0".
_CAPACITOR = re.compile(r"^C\d+ \S+ \S+ [0-9.eE+-]+f?( ;.*)?$")


def spread(spice: str, ext: str, res_ext: str) -> str:
    """`spice`, a netlist that Magic extracted with resistance from a flat
    cell, with its capacitors replaced by the capacitances of the cell's
    .ext file, spread over the resistor networks of its .res.ext file.

    The total capacitance between any two nets, and between each net and the
    substrate, is that of the .ext file.
    """
    nets, substrate, couplings = _read_ext(ext)
    _read_networks(res_ext, nets)
    # Capacitances in attofarads, by pair of nodes.
    capacitances: dict[tuple[str, str], float] = {}

    def add(a: str, b: str, attofarads: float) -> None:
        if a != b and attofarads > 0:
            pair = (min(a, b), max(a, b))
            capacitances[pair] = capacitances.get(pair, 0.0) + attofarads

    # The substrate is one node, as Magic has it.
    ground = nets[substrate].nodes[0].name if nets[substrate].killed else substrate

    def to_substrate(net: _Net, attofarads: float) -> None:
        for node in net.nodes:
            add(node.name, ground, attofarads * node.weight)

    for net in nets.values():
        if net.name != substrate:
            to_substrate(net, net.capacitance)
    for (a, b), attofarads in couplings.items():
        if substrate in (a, b):
            to_substrate(nets[b if a == substrate else a], attofarads)
            continue
        near, far = sorted((nets[a], nets[b]), key=lambda n: (len(n.nodes), n.name))
        for node in near.nodes:
            add(node.name, _nearest(far, node.x, node.y).name, attofarads * node.weight)

    lines = spice.splitlines()
    known = _spice_nodes(spice)
    unknown = sorted({n for pair in capacitances for n in pair} - known)
    if unknown:
        raise ParasiticsError(f"nodes {', '.join(unknown)} are not in the netlist")
    kept: list[str] = []
    for line in lines:
        if line.startswith("C"):
            if not _CAPACITOR.match(line):
                raise ParasiticsError(f"not a parasitic capacitor: {line}")
            continue
        kept.append(line)
    ends = [k for k, line in enumerate(kept) if line.lower().startswith(".ends")]
    if len(ends) != 1:
        raise ParasiticsError(f"expected one subcircuit, found {len(ends)}")
    capacitors = [
        f"C{k} {a} {b} {attofarads / 1000:.6g}f"
        for k, ((a, b), attofarads) in enumerate(sorted(capacitances.items()))
    ]
    result = kept[: ends[0]] + capacitors + kept[ends[0] :]
    return "\n".join(result) + "\n"
