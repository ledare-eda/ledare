"""Checks that a layout gives the mirror images of nets the same parasitics.

A schematic declares which of its parts are each other's mirror image
(`Netlist.symmetric`), which maps each net to its mirror image (see
ic/ledare/circuit/symmetry.py). A symmetric circuit only behaves
symmetrically if its layout is symmetric too: in the StrongARM, 1.7 fF more
on one internal node than on the other gave a 19 mV offset. `compare` checks
the extracted netlist through that map:

* each net's capacitance to every other net (and to the substrate) must be
  that of its mirror image to the other's mirror image;
* the resistances in each net's network, between the terminals of its
  devices and its pin, must be those between the mirror images of the
  terminals in its mirror image's network. A terminal is a schematic device's
  (`M1.d`); the copies of a device with multipliers have one each, so their
  resistances are compared as sorted lists. A part's two ends (a MOSFET's
  source and drain) are compared as one, as the mirror image of one may be
  the other: a switch between the two sides is its own mirror image.

A pin is compared only on nets whose mirror image is another net: a pin of a
net on the axis, such as the clock, is on one side, where a parent block
connects it. The bulk terminals of MOSFETs are left out of resistances: no
current flows through them.

Magic's extraction of a symmetric layout is not exactly symmetric, so values
may differ by the tolerances below. In the StrongARM's first layout,
capacitances differed by at most 0.6 % (GF180MCU) and 1.1 % (SKY130), and
resistances by 2 % (0.65 ohms on the tail, GF180MCU) and 1.3 % (19 of 1500
ohms on vdd, SKY130).
The capacitance tolerance still finds the 0.3 fF (2.5 %) by which a shared
tie ring made the StrongARM's outputs differ.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Mapping
from dataclasses import dataclass

import numpy as np

from ic.ledare.circuit import circuit_pb2, symmetry
from ic.ledare.layout import names

# A value matches its mirror image's if they differ by at most the absolute
# tolerance plus the relative tolerance of the larger.
CAPACITANCE_TOLERANCE = (0.01, 0.01)  # fF, relative
RESISTANCE_TOLERANCE = (1.0, 0.02)  # ohms, relative


@dataclass(frozen=True)
class Mismatch:
    """A parasitic of the layout that differs from its mirror image's."""

    quantity: str
    mirror: str
    value: float
    mirror_value: float
    unit: str


@dataclass(frozen=True)
class Comparison:
    """How many parasitics were compared with their mirror images', and
    those that differ."""

    compared: int
    mismatches: list[Mismatch]


def flat_mirror(package: circuit_pb2.Package) -> tuple[dict[str, str], dict[str, str]]:
    """The mirror image of each net and each device of the flat netlist of
    `package`'s top module, by their flat names (see `names.inside`).

    Inside an instance that is its own mirror image, nets and devices map by
    its module's symmetry; inside one of a pair, to the same in the other.
    """
    modules = {module.name: module for module in package.modules}
    nets: dict[str, str] = {}
    devices: dict[str, str] = {}

    def walk(
        name: str,
        path: Callable[[str], str],
        mirror_path: Callable[[str], str],
        own: bool,
    ) -> None:
        module = modules[name]
        local_nets = symmetry.mirror(modules, name) if own else {}
        local_parts = symmetry.pairs(module) if own else {}
        ports = {port.name for port in module.ports} if name != package.top else set()
        for net in module.netlist.nets:
            if net not in ports:
                nets[path(net)] = mirror_path(local_nets.get(net, net))
        for device in module.netlist.devices:
            devices[path(device.name)] = mirror_path(
                local_parts.get(device.name, device.name)
            )
        for instance in module.netlist.instances:
            other = local_parts.get(instance.name, instance.name)
            walk(
                instance.module,
                lambda n, i=instance.name: path(names.inside(i, n)),
                lambda n, o=other: mirror_path(names.inside(o, n)),
                own and other == instance.name,
            )

    walk(package.top, lambda n: n, lambda n: n, True)
    return nets, devices


class MirrorError(ValueError):
    """An extracted netlist can't be compared with its mirror image."""


def _capacitances(spice: str, nets: frozenset[str]) -> dict[frozenset[str], float]:
    """The capacitance between each two nets, and between a net and the
    substrate, in fF."""
    capacitances: dict[frozenset[str], float] = defaultdict(float)
    for a, b, femtofarads in names.capacitors(spice):
        capacitances[frozenset((names.net(a, nets), names.net(b, nets)))] += femtofarads
    return capacitances


def _networks(
    spice: str, nets: frozenset[str]
) -> dict[str, list[tuple[str, str, float]]]:
    """The resistors of each net's network: their nodes and ohms."""
    networks: dict[str, list[tuple[str, str, float]]] = defaultdict(list)
    for line in spice.splitlines():
        words = line.split()
        if len(words) >= 4 and words[0].startswith("R"):
            networks[names.net(words[1], nets)].append(
                (words[1], words[2], float(words[3]))
            )
    return networks


def _resistances(
    net: str, resistors: list[tuple[str, str, float]], nodes: list[str]
) -> np.ndarray:
    """The resistance between each two of `nodes` in the resistor network of
    `net`: the effective resistance, from the network's Laplacian. Raises
    MirrorError if they aren't all connected by it."""
    neighbours: dict[str, set[str]] = defaultdict(set)
    for a, b, _ in resistors:
        neighbours[a].add(b)
        neighbours[b].add(a)
    reached, todo = {nodes[0]}, [nodes[0]]
    while todo:
        for other in neighbours[todo.pop()] - reached:
            reached.add(other)
            todo.append(other)
    apart = sorted(set(nodes) - reached)
    if apart:
        raise MirrorError(
            f"{', '.join(apart)} and {nodes[0]} aren't connected in the network of {net}"
        )
    index: dict[str, int] = {}
    for a, b, _ in resistors:
        index.setdefault(a, len(index))
        index.setdefault(b, len(index))
    for node in nodes:
        index.setdefault(node, len(index))
    laplacian = np.zeros((len(index), len(index)))
    for a, b, ohms in resistors:
        i, j = index[a], index[b]
        laplacian[[i, j], [i, j]] += 1 / ohms
        laplacian[[i, j], [j, i]] -= 1 / ohms
    inverse = np.linalg.pinv(laplacian)
    at = [index[node] for node in nodes]
    diagonal = inverse[at, at]
    return diagonal[:, None] + diagonal[None, :] - 2 * inverse[np.ix_(at, at)]


def _terminals(
    spice: str, package: circuit_pb2.Package, cells: Mapping[str, str]
) -> dict[str, list[tuple[tuple[str, str], str]]]:
    """The terminals on each net: the schematic device's name and terminal,
    and the node of the netlist. Devices in parallel, which can't be told
    apart, are one, named `M1a+M1b`. `cells` are as for `names.check`."""
    mosfets = names.mosfet_cells(package)
    terminals: dict[str, list[tuple[tuple[str, str], str]]] = defaultdict(list)
    for extracted, devices in names.matched(spice, package, cells):
        device = devices[0]
        name = "+".join(sorted(d.name for d in devices))
        if device.cell in mosfets and len(device.nets) == 4:
            # Not the bulk: no current flows through it.
            labels, ends = ["d", "g", "s", ""], (0, 2)
        else:
            labels, ends = ["a", "b", "body"][: len(device.nets)], (0, 1)
        # Magic writes the ends (a MOSFET's source and drain) either way round.
        first, second = ends
        if extracted.nets[first] != device.nets[first]:
            labels[first], labels[second] = labels[second], labels[first]
        for label, node, net in zip(labels, extracted.nodes, extracted.nets):
            if label:
                terminals[net].append(((name, label), node))
    return terminals


# The terminals that are compared with their mirror images as one: a part's
# two ends, which may be either way round in its mirror image.
_ENDS = {"d": "d/s", "s": "d/s", "a": "a/b", "b": "a/b"}


def compare(
    spice: str, package: circuit_pb2.Package, cells: Mapping[str, str] | None = None
) -> Comparison:
    """Compares the parasitics of the extracted netlist `spice` of
    `package`'s top module with those of their mirror images. `cells` maps
    the cells Magic extracts devices as to the schematic's, as for
    `names.check`."""
    nets, devices = flat_mirror(package)
    known = names.flat_nets(package)
    mismatches: list[Mismatch] = []
    compared = 0

    def check(
        quantity: str,
        mirror: str,
        value: float,
        other: float,
        unit: str,
        tolerance: tuple[float, float],
    ) -> None:
        nonlocal compared
        compared += 1
        absolute, relative = tolerance
        if abs(value - other) > absolute + relative * max(value, other):
            mismatches.append(Mismatch(quantity, mirror, value, other, unit))

    def mirror_net(net: str) -> str:
        return nets.get(net, net)

    def capacitance(pair: frozenset[str]) -> str:
        return "capacitance between " + " and ".join(sorted(pair))

    capacitances = _capacitances(spice, known)
    done: set[frozenset[str]] = set()
    for pair in sorted(capacitances, key=sorted):
        image = frozenset(mirror_net(net) for net in pair)
        if image == pair or pair in done:
            continue
        done.add(image)
        check(
            capacitance(pair),
            capacitance(image),
            capacitances[pair],
            capacitances.get(image, 0.0),
            "fF",
            CAPACITANCE_TOLERANCE,
        )

    ports = {port.name for port in _top(package).ports}
    terminals = _terminals(spice, package, cells or {})
    networks = _networks(spice, known)
    # The sorted resistances between the terminals of two devices (or a
    # pin), by net and the two terminals, with a part's ends as one; and the
    # terminals by name, to describe them.
    groups: dict[tuple[str, tuple[str, str], tuple[str, str]], list[float]] = {}
    described: dict[tuple[str, tuple[str, str], tuple[str, str]], str] = {}
    for net, on_net in terminals.items():
        points = list(on_net)
        if net in ports and mirror_net(net) != net:
            points.append((("pin", ""), net))
        if len(points) < 2:
            continue
        ohms = _resistances(net, networks.get(net, []), [node for _, node in points])
        for i in range(len(points)):
            for j in range(i + 1, len(points)):
                a, b = sorted((points[i][0], points[j][0]))
                ea, eb = sorted((_end(a), _end(b)))
                key = (net, ea, eb)
                groups.setdefault(key, []).append(float(ohms[i, j]))
                described.setdefault(
                    key,
                    f"resistance on {net} between {_terminal(a)} and {_terminal(b)}",
                )

    def mirror_terminal(terminal: tuple[str, str]) -> tuple[str, str]:
        group, label = terminal
        images = sorted(devices.get(device, device) for device in group.split("+"))
        return ("+".join(images), label)

    def describe_terminals(key: tuple[str, tuple[str, str], tuple[str, str]]) -> str:
        net, a, b = key
        return described.get(
            key, f"resistance on {net} between {_terminal(a)} and {_terminal(b)}"
        )

    compared_groups: set[tuple[str, tuple[str, str], tuple[str, str]]] = set()
    for key in sorted(groups):
        net, a, b = key
        ma, mb = sorted((mirror_terminal(a), mirror_terminal(b)))
        image = (mirror_net(net), ma, mb)
        if image == key or key in compared_groups:
            continue
        compared_groups.add(image)
        values, others = sorted(groups[key]), sorted(groups.get(image, []))
        if len(values) != len(others):
            compared += 1
            mismatches.append(
                Mismatch(
                    describe_terminals(key) + f" ({len(values)} paths)",
                    describe_terminals(image) + f" ({len(others)} paths)",
                    max(values, default=0.0),
                    max(others, default=0.0),
                    "ohm",
                )
            )
            continue
        for value, other in zip(values, others):
            check(
                describe_terminals(key),
                describe_terminals(image),
                value,
                other,
                "ohm",
                RESISTANCE_TOLERANCE,
            )
    return Comparison(compared, mismatches)


def _end(terminal: tuple[str, str]) -> tuple[str, str]:
    device, label = terminal
    return device, _ENDS.get(label, label)


def _terminal(terminal: tuple[str, str]) -> str:
    device, label = terminal
    return "the pin" if device == "pin" else f"{device}.{label}"


def _top(package: circuit_pb2.Package) -> circuit_pb2.Module:
    return next(m for m in package.modules if m.name == package.top)


def symmetric(package: circuit_pb2.Package) -> bool:
    """Whether `package`'s top module has symmetric pairs. (A block inside it
    with pairs of its own is checked by its own test: a module without pairs
    needn't use it symmetrically.)"""
    return bool(symmetry.pairs(_top(package)))
