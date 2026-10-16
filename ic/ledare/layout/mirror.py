"""Checks that a layout gives the mirror images of nets the same parasitics.

A schematic declares which of its parts are each other's mirror image
(`Netlist.symmetric`), which maps each net to its mirror image (see
ic/ledare/circuit/symmetry.py). A symmetric circuit only behaves
symmetrically if its layout is symmetric too: in the StrongARM, 1.7 fF more
on one internal node than on the other gave a 19 mV offset. A circuit that
isn't symmetric may declare matched pairs instead (`Netlist.matched`), which
its layout mirrors to match them, as a five-transistor OTA's input pair and
load; they map the nets that have a mirror image when they are pairs
(`symmetry.partial`): the OTA's inputs, but not its load's drains. `compare`
checks the extracted netlist through that map:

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
current flows through them. Nets that the matched pairs give no mirror image
are listed, and left out, both their resistances and their capacitances;
but where a module has symmetric pairs too, those pairs are a symmetry by
themselves, with the matched parts their own mirror images, and such nets
are compared through it: the tail of a symmetric differential pair, fed by
a current mirror that the layout mirrors to match it, whose diode is on one
side.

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
from collections.abc import Callable, Collection, Mapping
from dataclasses import dataclass

import numpy as np
from scipy import sparse
from scipy.sparse import linalg as sparse_linalg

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
    """How many parasitics were compared with their mirror images', those
    that differ, and the nets that the matched pairs give no mirror image,
    which weren't compared through them."""

    compared: int
    mismatches: list[Mismatch]
    unmirrored: list[str]


@dataclass(frozen=True)
class FlatMirror:
    """The mirror images of the nets and devices of a flat netlist, by
    their flat names (see `names.inside`), and the nets that have none."""

    nets: dict[str, str]
    devices: dict[str, str]
    unmirrored: frozenset[str]


def flat_mirror(package: circuit_pb2.Package, matched: bool = True) -> FlatMirror:
    """The mirror image of each net and each device of the flat netlist of
    `package`'s top module. If `matched`, its matched pairs are pairs too,
    so some of its nets may have none (see `symmetry.partial`); otherwise
    the matched parts are their own mirror images, as in the symmetry of its
    symmetric pairs.

    Inside an instance that is its own mirror image, nets and devices map by
    its module's symmetry, of its symmetric pairs: the parent maps the
    instance's ports by it, and the block's own test checks its matched
    pairs. Inside one of a pair, they map to the same in the other.
    """
    modules = {module.name: module for module in package.modules}
    nets: dict[str, str] = {}
    devices: dict[str, str] = {}
    unmirrored: set[str] = set()

    def walk(
        name: str,
        path: Callable[[str], str],
        mirror_path: Callable[[str], str],
        own: bool,
    ) -> None:
        module = modules[name]
        top = name == package.top
        local_nets: Mapping[str, str] = {}
        local_parts: Mapping[str, str] = {}
        if top and matched:
            local_nets = symmetry.partial(modules, name)
            local_parts = symmetry.pairs(module) | symmetry.matched(module)
        elif own:
            local_nets = symmetry.mirror(modules, name)
            local_parts = symmetry.pairs(module)
        ports = {port.name for port in module.ports} if not top else set()
        for net in module.netlist.nets:
            if top and net not in local_nets:
                unmirrored.add(net)
            elif net not in ports:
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
    return FlatMirror(nets, devices, frozenset(unmirrored))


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
    MirrorError if they aren't all connected by it.

    With one node of the network grounded, its Laplacian is invertible, and
    the effective resistance between a and b is G[a, a] + G[b, b] - 2 G[a,
    b], where G is the inverse, with the grounded node's row and column
    zero. Only G's columns of `nodes` are needed, which a sparse
    factorization gives in about linear time: an extracted net can have
    thousands of resistors, one per contact."""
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
    # The part of the network that `nodes` are in, nodes[0] grounded.
    index: dict[str, int] = {}
    for a, b, _ in resistors:
        for node in (a, b):
            if node in reached and node != nodes[0]:
                index.setdefault(node, len(index))
    inverse = np.zeros((len(nodes), len(nodes)))
    if index:
        # Entries of the Laplacian, summed where they repeat.
        rows: list[int] = []
        columns: list[int] = []
        values: list[float] = []
        for a, b, ohms in resistors:
            if a not in reached:
                continue
            i, j = index.get(a), index.get(b)
            for k in (i, j):
                if k is not None:
                    rows.append(k)
                    columns.append(k)
                    values.append(1 / ohms)
            if i is not None and j is not None:
                rows += [i, j]
                columns += [j, i]
                values += [-1 / ohms, -1 / ohms]
        size = len(index)
        laplacian = sparse.csc_matrix((values, (rows, columns)), shape=(size, size))
        wanted = sorted({index[node] for node in nodes if node in index})
        unit = np.zeros((size, len(wanted)))
        unit[wanted, np.arange(len(wanted))] = 1
        solved = sparse_linalg.splu(laplacian).solve(unit)
        column = {k: c for c, k in enumerate(wanted)}
        at = [index.get(node) for node in nodes]
        for p, k in enumerate(at):
            for q, m in enumerate(at):
                if k is not None and m is not None:
                    inverse[p, q] = solved[k, column[m]]
    diagonal = np.diag(inverse)
    return diagonal[:, None] + diagonal[None, :] - 2 * inverse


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
    `package`'s top module with those of their mirror images, where they
    have one. `cells` maps the cells Magic extracts devices as to the
    schematic's, as for `names.check`."""
    flat = flat_mirror(package)
    symmetric = (
        flat_mirror(package, matched=False)
        if flat.unmirrored and symmetry.pairs(_top(package))
        else None
    )

    def through(nets: Collection[str]) -> FlatMirror | None:
        """The mirror images through which a parasitic of `nets` is
        compared: those of the symmetric and the matched pairs, unless they
        give one of the nets none, and then the symmetric pairs' symmetry,
        if there are symmetric pairs; None if there is none."""
        return symmetric if any(net in flat.unmirrored for net in nets) else flat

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

    def capacitance(pair: frozenset[str]) -> str:
        return "capacitance between " + " and ".join(sorted(pair))

    capacitances = _capacitances(spice, known)
    done: set[frozenset[str]] = set()
    for pair in sorted(capacitances, key=sorted):
        mirrored = through(pair)
        if mirrored is None:
            continue
        image = frozenset(mirrored.nets.get(net, net) for net in pair)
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
        mirrored = through([net])
        if mirrored is None:
            continue
        points = list(on_net)
        if net in ports and mirrored.nets.get(net, net) != net:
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

    def mirror_terminal(
        terminal: tuple[str, str], mirrored: FlatMirror
    ) -> tuple[str, str]:
        group, label = terminal
        images = sorted(
            mirrored.devices.get(device, device) for device in group.split("+")
        )
        return ("+".join(images), label)

    def describe_terminals(key: tuple[str, tuple[str, str], tuple[str, str]]) -> str:
        net, a, b = key
        return described.get(
            key, f"resistance on {net} between {_terminal(a)} and {_terminal(b)}"
        )

    compared_groups: set[tuple[str, tuple[str, str], tuple[str, str]]] = set()
    for key in sorted(groups):
        net, a, b = key
        mirrored = through([net])
        assert mirrored is not None, "only such nets have groups"
        ma, mb = sorted((mirror_terminal(a, mirrored), mirror_terminal(b, mirrored)))
        image = (mirrored.nets.get(net, net), ma, mb)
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
    return Comparison(compared, mismatches, sorted(flat.unmirrored))


def _end(terminal: tuple[str, str]) -> tuple[str, str]:
    device, label = terminal
    return device, _ENDS.get(label, label)


def _terminal(terminal: tuple[str, str]) -> str:
    device, label = terminal
    return "the pin" if device == "pin" else f"{device}.{label}"


def _top(package: circuit_pb2.Package) -> circuit_pb2.Module:
    return next(m for m in package.modules if m.name == package.top)


def symmetric(package: circuit_pb2.Package) -> bool:
    """Whether `package`'s top module has symmetric or matched pairs, whose
    mirror images to compare. (A block inside it with pairs of its own is
    checked by its own test: a module without pairs needn't use it
    symmetrically.)"""
    top = _top(package)
    return bool(symmetry.pairs(top) or symmetry.matched(top))
