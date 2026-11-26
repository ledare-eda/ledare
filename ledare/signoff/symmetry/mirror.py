"""Checks that a layout gives the mirror images of nets the same parasitics.

Structural intents declare which parts are each other's mirror image
(`Symmetric`), which maps each net to its mirror image (see
ledare/circuit/symmetry.py). A symmetric circuit only behaves
symmetrically if its layout is symmetric too: in the StrongARM, 1.7 fF more
on one internal node than on the other gave a 19 mV offset. A circuit that
isn't symmetric may declare mirrored pairs instead (`Mirrored`), which
its layout mirrors to match them, as a five-transistor OTA's input pair and
load; they map the nets that have a mirror image when they are pairs
(`symmetry.partial`): the OTA's inputs, but not its load's drains.
`ParasiticSymmetry` separately requests C and/or R equality, optionally scoped
to named nets. `compare` checks only those explicit electrical intents
through the structural map:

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
current flows through them. Nets that the mirrored pairs give no mirror image
are listed, and left out, both their resistances and their capacitances;
but where a module has symmetric pairs too, those pairs are a symmetry by
themselves, with the mirrored parts their own mirror images, and such nets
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

Matched groups of MOSFETs (matching presets in `intents=`) are compared too, member with
member, by the explicit electrical intents, also in a module without
pairs (`compare_groups`), on the nets that the members share: every
member's gate, and one of every member's source and drain.

* The same drops (moderate and precise): each member's mean, over its
  copies in the extracted netlist (a finger each), of the potential of its
  terminal on the net, with each device's current at the block's
  operating point flowing into the net at its terminals and out at the
  net's pin, which stands in for where a parent connects it (on a net
  without a pin, the currents add up to zero, and any node will do). Two
  members of n_a and n_b unit fingers may differ by a tenth of the random
  spread of their gate voltages' difference, sigma * sqrt((1 / n_a + 1 /
  n_b) / 2) / 10, where sigma is that of two units at the members' current
  per finger, from a Monte Carlo (see operating_point.py): an offset a
  tenth of the random one widens the spread by half a percent. A limit in
  ohms, as the pairs', would fail a mirror at microamperes a finger for
  microvolts, and pass one at a milliampere for millivolts. Every two
  members are compared, also two that are each other's mirror image: the
  net that they share is then its own image, whose pin the pairs leave
  out, so they never compare the members' drops to it (an OTA load's
  sources' to the supply's pin).
* The same coupling (precise): each member's drain's capacitance to the
  net, per unit finger, within the capacitances' tolerance. A member whose
  drain is on a net that the members share is left out: a diode's is on
  the gates' net, whose capacitance is every member's gate's. Two members
  that are each other's mirror image are left to the pairs, which compare
  the capacitance between their drains' nets and the net with the same
  tolerance, unless the mirrored pairs give one of those nets no mirror
  image (an OTA load's gates' net).

Groups of resistors and of capacitors are compared by the same rules, each
member by its own ends, as a passive's value is set by the voltage across
it, and each to a tenth of the random spread of two units' relative
difference, from a Monte Carlo of two units of the members' cell and size
(see operating_point.py), with Ledare's estimates of a mismatch that the
models don't draw:

* The same drops: the share of each member's voltage that its wiring
  takes at the operating point, (p_a - p_b) / (V_a - V_b), where V is its
  ends' nets' voltage and p its ends' mean potential over its units in
  the extracted netlist, from the net's pin; on a net without one, from
  the mean of what else connects to it, as a pin stands in for what a
  parent connects (a gate that a divider's junction biases), and only on
  a net of nothing but the group's ends from the mean of those, as the
  wire between two units in series is then both's. Two members of n_a
  and n_b units may differ by sigma * sqrt((1 / n_a + 1 / n_b) / 2) / 10:
  a divider's legs are then off by a tenth of their random error, a
  resistor whose wiring carries other devices' currents too, as a load on
  a supply's strap, by as much. A member whose ends are less than 1 mV
  apart is off: the share is of nothing.
* The same coupling: the capacitance per unit of each member's end that
  isn't on a net that the members share to the net, which is in parallel
  with a capacitor: two capacitors may differ by a tenth of the random
  spread of two units, in farads (the unit's capacitance times it), so
  that a DAC's bits' weights are off by a tenth of their random error;
  two resistors by the capacitances' tolerance, as a resistor's mismatch
  is of its resistance. Two members that are each other's mirror image
  are left to the pairs only where the pairs' tolerance, of their whole
  capacitances, holds them as close per unit: a capacitor's limit may be
  stricter. A group whose members share no net, as capacitors in series,
  has nothing to compare, and asks for no units' spread.

Groups of instances aren't compared yet.
"""

from __future__ import annotations

import itertools
import math
from collections import Counter, defaultdict
from collections.abc import Callable, Collection, Mapping
from dataclasses import dataclass, field
from typing import Literal, assert_never

import numpy as np
from scipy import sparse
from scipy.sparse import linalg as sparse_linalg

from ledare.circuit import circuit_pb2, electrical, external_spice, symmetry
from ledare.circuit import devices as circuit_devices
from ledare.circuit import intents as circuit_intents
from ledare.circuit.external_spice import Spice
from ledare.layout import names, parasitics

# The parasitic rules of matched groups and how groups are named, which
# the symmetry test's verdict shares (mirror_rules.py).
from ledare.signoff.symmetry.mirror_rules import COUPLING, DROPS, RULES, group_name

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
class Compared:
    """A parasitic of the layout compared with its mirror image's, and the
    most by which the two may differ: the absolute tolerance plus the
    relative tolerance of the larger."""

    quantity: str
    mirror: str
    value: float
    mirror_value: float
    unit: str
    limit: float


@dataclass(frozen=True)
class Comparison:
    """How many parasitics were compared with their mirror images', those
    that differ, and the nets that the mirrored pairs give no mirror image,
    which weren't compared through them; and each value compared within a
    limit, passing or not, with its limit, so that a pair's margin is kept.
    A net whose resistances between two terminals number differently from
    its image's has no such comparison, only a mismatch."""

    compared: int
    mismatches: list[Mismatch]
    unmirrored: list[str]
    comparisons: list[Compared] = field(default_factory=list)


@dataclass(frozen=True)
class FlatMirror:
    """The mirror images of the nets and devices of a flat netlist, by
    their flat names (see `names.inside`), and the nets that have none."""

    nets: dict[str, str]
    devices: dict[str, str]
    unmirrored: frozenset[str]


def flat_mirror(package: circuit_pb2.Package, mirrored: bool = True) -> FlatMirror:
    """The mirror image of each net and each device of the flat netlist of
    `package`'s top module. If `mirrored`, its mirrored pairs are pairs too,
    so some of its nets may have none (see `symmetry.partial`); otherwise
    the mirrored parts are their own mirror images, as in the symmetry of its
    symmetric pairs.

    Inside an instance that is its own mirror image, nets and devices map by
    its module's symmetry, of its symmetric pairs: the parent maps the
    instance's ports by it, and the block's own test checks its mirrored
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
        if top and mirrored:
            local_nets = symmetry.partial(modules, name)
            local_parts = symmetry.pairs(module) | symmetry.mirrored(module)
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


def _capacitances(spice: Spice, nets: frozenset[str]) -> dict[frozenset[str], float]:
    """The capacitance between each two nets, and between a net and the
    substrate, in fF."""
    return {
        pair: value / 1e-15
        for pair, value in parasitics.capacitances(spice, nets).items()
    }


def _networks(
    spice: Spice, nets: frozenset[str]
) -> dict[str, list[tuple[str, str, float]]]:
    """The resistors of each net's network: their nodes and ohms."""
    networks: dict[str, list[tuple[str, str, float]]] = defaultdict(list)
    for card in spice.cards:
        if card.kind == "R":
            a, b = card.nodes
            networks[names.net(a, nets)].append(
                (a, b, external_spice.number(card.value))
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
    grounded = _grounded(net, resistors, nodes)
    inverse = np.zeros((len(nodes), len(nodes)))
    if grounded is not None:
        index, factor = grounded
        wanted = sorted({index[node] for node in nodes if node in index})
        unit = np.zeros((len(index), len(wanted)))
        unit[wanted, np.arange(len(wanted))] = 1
        solved = factor.solve(unit)
        column = {k: c for c, k in enumerate(wanted)}
        at = [index.get(node) for node in nodes]
        for p, k in enumerate(at):
            for q, m in enumerate(at):
                if k is not None and m is not None:
                    inverse[p, q] = solved[k, column[m]]
    diagonal = np.diag(inverse)
    return diagonal[:, None] + diagonal[None, :] - 2 * inverse


def _grounded(
    net: str, resistors: list[tuple[str, str, float]], nodes: list[str]
) -> tuple[dict[str, int], sparse_linalg.SuperLU] | None:
    """The part of the resistor network of `net` that `nodes` are in, with
    nodes[0] grounded: an index of its other nodes, and a sparse LU
    factorization of its Laplacian over them, which is invertible; None if
    nodes[0] is its only node. Raises MirrorError if `nodes` aren't all
    connected by it."""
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
        for node in (a, b):
            if node in reached and node != nodes[0]:
                index.setdefault(node, len(index))
    if not index:
        return None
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
    return index, sparse_linalg.splu(laplacian)


def _potentials(
    net: str,
    resistors: list[tuple[str, str, float]],
    reference: str,
    currents: Mapping[str, float],
) -> dict[str, float]:
    """The potential of each node of `currents` in the resistor network of
    `net`, in volts, with `currents` flowing into the net at its nodes, in
    amperes, and out of it at `reference`, which is at 0 V. Raises
    MirrorError if the nodes aren't all connected to `reference`."""
    nodes = [reference, *currents]
    grounded = _grounded(net, resistors, nodes)
    if grounded is None:
        return dict.fromkeys(currents, 0.0)
    index, factor = grounded
    injected = np.zeros(len(index))
    for node, amperes in currents.items():
        if node in index:
            injected[index[node]] += amperes
    potentials = factor.solve(injected)
    return {
        node: float(potentials[index[node]]) if node in index else 0.0
        for node in currents
    }


def _extracted_terminals(
    spice: Spice, package: circuit_pb2.Package, cells: Mapping[str, str]
) -> list[tuple[str, list[tuple[str, str, str]]]]:
    """Each device of the extracted netlist that is a schematic device: the
    schematic device's name, and each of its terminals' label, node and
    net, but a MOSFET's bulk, through which no current flows. Devices in
    parallel, which can't be told apart, are one, named `M1a+M1b`. `cells`
    are as for `names.check`."""
    mosfets = names.mosfet_cells(package)
    diodes = names.diode_cells(package)
    found: list[tuple[str, list[tuple[str, str, str]]]] = []
    for extracted, devices in names.matched(spice, package, cells):
        device = devices[0]
        name = "+".join(sorted(d.name for d in devices))
        ends: tuple[int, int] | None
        if device.cell in mosfets and len(device.nets) == 4:
            labels, ends = ["d", "g", "s", ""], (0, 2)
        elif device.cell in diodes:
            # Its anode and cathode, in order, which `names.matched` holds.
            labels, ends = ["a", "c"], None
        else:
            labels, ends = ["a", "b", "body"][: len(device.nets)], (0, 1)
        # Magic writes the ends (a MOSFET's source and drain) either way round.
        if ends is not None:
            first, second = ends
            if extracted.nets[first] != device.nets[first]:
                labels[first], labels[second] = labels[second], labels[first]
        found.append(
            (
                name,
                [
                    (label, node, net)
                    for label, node, net in zip(labels, extracted.nodes, extracted.nets)
                    if label
                ],
            )
        )
    return found


def _terminals(
    spice: Spice, package: circuit_pb2.Package, cells: Mapping[str, str]
) -> dict[str, list[tuple[tuple[str, str], str]]]:
    """The terminals on each net: the schematic device's name and terminal,
    and the node of the netlist (see `_extracted_terminals`)."""
    terminals: dict[str, list[tuple[tuple[str, str], str]]] = defaultdict(list)
    for name, on_nets in _extracted_terminals(spice, package, cells):
        for label, node, net in on_nets:
            terminals[net].append(((name, label), node))
    return terminals


# The terminals that are compared with their mirror images as one: a part's
# two ends, which may be either way round in its mirror image.
_ENDS = {"d": "d/s", "s": "d/s", "a": "a/b", "b": "a/b"}


def _mirrors(
    package: circuit_pb2.Package,
) -> tuple[FlatMirror, Callable[[Collection[str]], FlatMirror | None]]:
    """The mirror images of the symmetric and the mirrored pairs, and a
    function that gives the mirror images through which a parasitic of some
    nets is compared: those, unless they give one of the nets none, and
    then the symmetric pairs' symmetry, if there are symmetric pairs; None
    if there is none."""
    flat = flat_mirror(package)
    symmetric = (
        flat_mirror(package, mirrored=False)
        if flat.unmirrored and symmetry.pairs(_top(package))
        else None
    )

    def through(nets: Collection[str]) -> FlatMirror | None:
        return symmetric if any(net in flat.unmirrored for net in nets) else flat

    return flat, through


def _required(
    package: circuit_pb2.Package,
    kind: str,
    pair: Collection[str],
    image: Collection[str],
) -> bool:
    """Whether an explicit top-module intent covers this mirror comparison.

    A parent can impose its own intents on its flattened circuit. Child
    intents also remain in the child module for its own verification.
    """
    return any(
        electrical.covers(c.mirror_parasitics, kind, pair, image)
        for c in _top(package).netlist.intents
        if c.WhichOneof("kind") == "mirror_parasitics"
    )


def compare(
    spice: Spice, package: circuit_pb2.Package, cells: Mapping[str, str] | None = None
) -> Comparison:
    """Compares the parasitics of the extracted netlist `spice`, parsed
    (ledare/circuit/external_spice.py), of `package`'s top module with those of their mirror images, where they
    have one. `cells` maps the cells Magic extracts devices as to the
    schematic's, as for `names.check`."""
    flat, through = _mirrors(package)
    known = names.flat_nets(package)
    mismatches: list[Mismatch] = []
    comparisons: list[Compared] = []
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
        limit = absolute + relative * max(value, other)
        comparisons.append(Compared(quantity, mirror, value, other, unit, limit))
        if abs(value - other) > limit:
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
        if (
            image == pair
            or pair in done
            or not _required(package, "capacitance", pair, image)
        ):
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
        if mirrored is None or not _required(
            package, "resistance", (net,), (mirrored.nets.get(net, net),)
        ):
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
    return Comparison(compared, mismatches, sorted(flat.unmirrored), comparisons)


# Two members' drops may differ by this fraction of the random spread of
# their gate voltages' difference, or, of resistors and capacitors, of
# their values' relative difference; and two capacitors' coupling per unit
# by this fraction of their values' spread.
MISMATCH_FRACTION = 0.1

# Below this current per unit finger, in amperes, a group's members are off
# at the operating point, and their drops aren't compared: they are then
# differences of potentials that no current sets. The symmetry test fails
# unless the block lists the drops as known (see ledare/signoff/reading.py).
_OFF_AMPERES = 1e-9

# Below this voltage across a resistor or a capacitor of a group, in volts,
# the share of it that the wiring takes isn't compared: it is a share of
# nothing that a bias sets.
_OFF_VOLTS = 1e-3

# Why a group's drops aren't checked without an operating point: the block
# has no spec, its spec refuses DC states (`refused`), or it declares them
# and none was measured, which the symmetry test and the sweep never do
# (see `operating_point.unchecked_drops`, which chooses among them).
NO_SPEC = "the block has no spec, which would declare its DC states"
UNMEASURED = "the block's spec declares DC states, but none was measured"


def refused(reason: str) -> str:
    """Why a group's drops aren't checked when the block's spec refuses DC
    states, `no_operating_point=reason`."""
    return f"the block's spec refuses DC states: {reason}"


@dataclass(frozen=True)
class OperatingPoint:
    """What the drops of matched groups are computed with: each device's
    current at the block's operating point, and the random spread of two
    units' gate voltages (see ledare/signoff/symmetry/operating_point.py)."""

    # The current into each terminal of each device, in amperes, by the
    # device's name in the flat netlist (see `names.inside`) and terminal:
    # "d", "g", "s" and "b" of a MOSFET, "a", "b" and "body" of a resistor.
    currents: Mapping[str, Mapping[str, float]]
    # The standard deviation, in volts, of the difference of the gate
    # voltages of two units, each a finger of the given MOSFET's cell,
    # finger width and length, diode-connected and carrying the given
    # amperes: the lower 95 % bound of its Monte Carlo samples' estimate
    # (`spec.sigma`), 0.90 times it of 100 samples, so that a high draw
    # doesn't loosen the drops' limit.
    unit_sigma: Callable[[circuit_pb2.Mosfet, float], float]
    # The voltage of each terminal of each device, in volts, as `currents`
    # gives their currents, which the drops of resistors and capacitors are
    # a share of; empty where no group of them asks for the drops.
    voltages: Mapping[str, Mapping[str, float]] = field(default_factory=dict)


@dataclass(frozen=True)
class PassiveUnit:
    """What a group of resistors or capacitors is compared with: the random
    spread of two of its units (see ledare/signoff/symmetry/operating_point.py)."""

    # The standard deviation of the relative difference of two units'
    # values, each of the members' cell and size, of multiplier 1, over 100
    # Monte Carlo samples of mismatch at the nominal condition: the lower
    # 95 % bound of its estimate, as `OperatingPoint.unit_sigma`'s.
    spread: float
    # A unit's value, the samples' mean: ohms or farads.
    value: float
    # Where the spread rests on a mismatch of Ledare's choosing, in its
    # words, "with Ledare's estimated resistor mismatch"; empty where it
    # rests on the PDK's models alone.
    resting: str = ""


@dataclass(frozen=True)
class MemberComparison:
    """Two members of a matched group compared on a net that they share:
    each one's value, and the most by which the two may differ."""

    net: str
    member: str
    value: float
    other: str
    other_value: float
    limit: float
    # "V" for the drops, "fF" for the coupling.
    unit: str

    @property
    def difference(self) -> float:
        return abs(self.value - self.other_value)

    @property
    def short(self) -> bool:
        """Whether the values differ by more than the limit."""
        return self.difference > self.limit

    @property
    def excess(self) -> float:
        """The difference over the limit."""
        if self.limit > 0:
            return self.difference / self.limit
        return math.inf if self.difference else 0.0


@dataclass(frozen=True)
class RuleComparison:
    """A parasitic rule of a group's level: the comparisons of its members,
    or why it wasn't measured."""

    rule: str
    comparisons: list[MemberComparison] = field(default_factory=list)
    not_checked: str = ""
    # How many comparisons of two members it leaves to the pairs, which
    # compare them as each other's mirror image.
    covered: int = 0
    # For the drops: the current per unit finger at which the members were
    # compared, in amperes, and the standard deviation of the difference of
    # two units' gate voltages there, in volts, its lower 95 % bound
    # (`OperatingPoint.unit_sigma`).
    finger_current: float = 0.0
    unit_sigma: float = 0.0
    # For a group of resistors or capacitors: the spread of two units'
    # relative difference that its limits are a fraction of, and what it
    # rests on (`PassiveUnit`).
    unit_spread: float = 0.0
    resting: str = ""
    # Whether the group's members are resistors or capacitors.
    passive: bool = False

    @property
    def shortfalls(self) -> list[MemberComparison]:
        return [c for c in self.comparisons if c.short]

    @property
    def worst(self) -> MemberComparison | None:
        """The comparison furthest over its limit, or nearest it."""
        if not self.comparisons:
            return None
        return max(self.comparisons, key=lambda c: c.excess)


@dataclass(frozen=True)
class GroupComparison:
    """A matched group of the top module, and the parasitic rules that its
    level asks for."""

    # Its members joined by "/", e.g. "M1/M2", as a target's
    # `known_violations` names it.
    group: str
    # "minimal", "moderate" or "precise".
    level: str
    rules: list[RuleComparison]
    # Why its rules weren't measured, e.g. for a group of resistors.
    not_checked: str = ""


def groups(package: circuit_pb2.Package) -> list[circuit_pb2.MatchGroup]:
    """The matched groups of `package`'s top module."""
    return [
        intent.match
        for intent in _top(package).netlist.intents
        if intent.WhichOneof("kind") == "match"
    ]


# The kinds of device whose groups the symmetry test compares.
_Compared = Literal["mosfet", "pdk_resistor", "pdk_capacitor"]


def _members(
    group: circuit_pb2.MatchGroup, devices: Mapping[str, circuit_pb2.Device]
) -> tuple[_Compared, list[circuit_pb2.Device]] | None:
    """The kind of `group`'s members and the members, if they are devices
    of a kind that the symmetry test compares: MOSFETs, resistors or
    capacitors (validation gives a group members of one kind)."""
    members = [devices.get(member) for member in group.members]
    found = [m for m in members if m is not None]
    if len(found) != len(members) or not found:
        return None
    kind = circuit_devices.which(found[0])
    match kind:
        case "mosfet" | "pdk_resistor" | "pdk_capacitor":
            if all(circuit_devices.which(m) == kind for m in found):
                return kind, found
            return None
        case (
            "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            return None
        case _:
            assert_never(kind)


def needs_operating_point(package: circuit_pb2.Package) -> bool:
    """Whether a matched group of `package`'s top module asks for the same
    drops, which are computed at the block's operating point: a group of
    MOSFETs, resistors or capacitors with an explicit WiringDropMatch
    intent."""
    devices = {d.name: d for d in _top(package).netlist.devices}
    return any(
        RULES[DROPS] in group.electrical and _members(group, devices) is not None
        for group in groups(package)
    )


def needs_units(package: circuit_pb2.Package) -> bool:
    """Whether a matched group of `package`'s top module may need the
    spread of two of its units (`PassiveUnit`): a group of resistors or
    capacitors that asks for the same drops, or of capacitors for the same
    coupling. Which units it needs, the comparison finds
    (calibration.py's `plan`)."""
    devices = {d.name: d for d in _top(package).netlist.devices}
    for group in groups(package):
        found = _members(group, devices)
        if found is None:
            continue
        kind, _ = found
        match kind:
            case "pdk_resistor":
                if RULES[DROPS] in group.electrical:
                    return True
            case "pdk_capacitor":
                if group.electrical:
                    return True
            case (
                "mosfet"
                | "pdk_diode"
                | "ideal_resistor"
                | "ideal_capacitor"
                | "ideal_inductor"
                | "voltage_source"
                | "current_source"
                | "vcvs"
                | "vccs"
            ):
                pass
            case _:
                assert_never(kind)
    return False


def unit_of(member: circuit_pb2.Device) -> circuit_pb2.Device:
    """A unit of `member`, a resistor or a capacitor: the same cell and
    size, of multiplier 1, by the name "unit"."""
    unit = circuit_pb2.Device()
    unit.CopyFrom(member)
    unit.name = "unit"
    passive = getattr(unit, circuit_devices.kind(unit))
    passive.multiplier = 1
    for terminal in circuit_devices.KINDS[circuit_devices.kind(unit)].terminals:
        setattr(passive, terminal, "")
    return unit


def _units(member: circuit_pb2.Device) -> int:
    """How many units a resistor or a capacitor is, its multiplier."""
    return getattr(member, circuit_devices.kind(member)).multiplier


def _ends(member: circuit_pb2.Device) -> tuple[str, str]:
    """The nets of a resistor's or a capacitor's two ends, `a`'s first."""
    kind = circuit_devices.kind(member)
    ends = circuit_devices.KINDS[kind].ends
    assert ends is not None, f"{kind} has two ends"
    passive = getattr(member, kind)
    return getattr(passive, ends[0]), getattr(passive, ends[1])


def _shared(members: list[circuit_pb2.Device]) -> list[tuple[str, dict[str, str]]]:
    """The nets that the members share: every member's gate, and those that
    are one of every member's source and drain; with each member's terminal
    on each ("g", "s" or "d")."""
    shared: list[tuple[str, dict[str, str]]] = []
    gates = {m.mosfet.g for m in members}
    if len(gates) == 1:
        shared.append((gates.pop(), {m.name: "g" for m in members}))
    ends = set.intersection(*({m.mosfet.d, m.mosfet.s} for m in members))
    for net in sorted(ends - {net for net, _ in shared}):
        shared.append(
            (net, {m.name: "s" if m.mosfet.s == net else "d" for m in members})
        )
    return shared


def _drain(member: circuit_pb2.Device, label: str, sources: set[str]) -> str:
    """The net of `member`'s drain, as the same coupling compares it on a
    net where its terminal is `label`: on a net that is one of its ends
    (its source's), its other end; on its gate's, its end that isn't on a
    net that is one of every member's ends (`sources`), or else the
    schematic's drain."""
    d, s = member.mosfet.d, member.mosfet.s
    if label == "s":
        return d
    if label == "d":
        return s
    return s if d in sources and s not in sources else d


def compare_groups(
    spice: Spice,
    package: circuit_pb2.Package,
    cells: Mapping[str, str] | None = None,
    operating: OperatingPoint | None = None,
    *,
    without: str,
    units: Callable[[circuit_pb2.Device], PassiveUnit] | None = None,
) -> list[GroupComparison]:
    """Compares the members of each matched group of `package`'s top
    module by the explicit electrical intents, in the
    extracted netlist `spice`, parsed, on the nets that they share; the coupling
    only where the symmetry of the pairs doesn't compare them (see the
    module's docstring). The drops are computed at `operating`, and aren't
    without it, for the reason `without`, which
    `operating_point.unchecked_drops` gives. A group of resistors or
    capacitors is held to the spread of two of its units, which `units`
    gives of a unit (`unit_of`), as calibration.py's `collect` or
    operating_point.py's `passive_units` measure it.
    `cells` are as for `compare`."""
    found = groups(package)
    if not found:
        return []
    top = _top(package)
    devices = {d.name: d for d in top.netlist.devices}
    instances = {i.name for i in top.netlist.instances}
    ports = {port.name for port in top.ports}
    _, through = _mirrors(package)
    known = names.flat_nets(package)
    extracted = _extracted_terminals(spice, package, cells or {})
    copies = Counter(name for name, _ in extracted)
    terminals: dict[str, list[tuple[str, str, str]]] = defaultdict(list)
    for name, on_nets in extracted:
        for label, node, net in on_nets:
            terminals[net].append((name, label, node))
    capacitances = _capacitances(spice, known)
    networks = _networks(spice, known)

    def covered(a: str, b: str, pair: Collection[str], image: Collection[str]) -> bool:
        """Whether the pairs' comparison compares the capacitances between
        the two net pairs of members `a` and `b`: whether they are each other's
        mirror image through it."""
        mirrored = through((*pair, *image))
        return (
            mirrored is not None
            and mirrored.devices.get(a) == b
            and _required(package, "capacitance", pair, image)
        )

    def potentials(
        net: str, at: OperatingPoint
    ) -> tuple[list[tuple[str, str, str]], dict[str, float]]:
        """The terminals on `net` in the extracted netlist, and each one's
        node's potential, in volts, with every device's current at `at`
        flowing into the net at its terminals and out at its pin, or, on a
        net without a pin, which draws what it is fed, at its first node."""
        on_net = terminals.get(net, [])
        if not on_net:
            raise MirrorError(f"{net} has no terminals in the extracted netlist")
        # The current into the net at each node: what the devices'
        # terminals there draw from it, each copy of a device (a finger,
        # or a multiplier) its share.
        injected: dict[str, float] = defaultdict(float)
        for name, label, node in on_net:
            amperes = sum(
                at.currents.get(device, {}).get(label, 0.0)
                for device in name.split("+")
            )
            injected[node] -= amperes / copies[name]
        # What the terminals don't exchange flows out of the net at its
        # pin, which stands in for where a parent connects it. A net
        # without a pin draws what it is fed, so any node will do.
        reference = net if net in ports else on_net[0][2]
        return on_net, _potentials(net, networks.get(net, []), reference, injected)

    def mean(
        on_net: list[tuple[str, str, str]],
        at: Mapping[str, float],
        net: str,
        member: str,
        label: str,
    ) -> float:
        """The mean potential of `member`'s terminal `label` on `net`, over
        its copies."""
        nodes = [
            node for name, found, node in on_net if (name, found) == (member, label)
        ]
        if not nodes:
            raise MirrorError(
                f"{member} has no terminal on {net} in the extracted netlist"
            )
        return float(np.mean([at[n] for n in nodes]))

    def drops(members: list[circuit_pb2.Device]) -> RuleComparison:
        if operating is None:
            return RuleComparison(DROPS, not_checked=without)
        units = {m.name: m.mosfet.fingers * m.mosfet.multiplier for m in members}
        current = sum(
            abs(operating.currents.get(m.name, {}).get("d", 0.0)) for m in members
        ) / sum(units.values())
        if current < _OFF_AMPERES:
            return RuleComparison(
                DROPS,
                not_checked=(
                    f"the members carry {current:.3g} A per finger at the operating "
                    "point, less than 1 nA: they are off"
                ),
            )
        first = members[0].mosfet
        unit = circuit_pb2.Mosfet(
            cell=first.cell,
            device_class=first.device_class,
            polarity=first.polarity,
            finger_width_nm=first.finger_width_nm,
            length_nm=first.length_nm,
            fingers=1,
            multiplier=1,
        )
        sigma = operating.unit_sigma(unit, current)
        comparisons: list[MemberComparison] = []
        for net, labels in _shared(members):
            on_net, at = potentials(net, operating)
            means = {
                member.name: mean(on_net, at, net, member.name, labels[member.name])
                for member in members
            }
            # Also members that are each other's mirror image: the net is
            # then its own, and the pairs leave its pin out.
            for a, b in itertools.combinations([m.name for m in members], 2):
                spread = math.sqrt((1 / units[a] + 1 / units[b]) / 2)
                comparisons.append(
                    MemberComparison(
                        net,
                        a,
                        means[a],
                        b,
                        means[b],
                        MISMATCH_FRACTION * sigma * spread,
                        "V",
                    )
                )
        return RuleComparison(
            DROPS, comparisons, finger_current=current, unit_sigma=sigma
        )

    def coupling(members: list[circuit_pb2.Device]) -> RuleComparison:
        shared = _shared(members)
        nets = {net for net, _ in shared}
        sources = {net for net, labels in shared if "g" not in labels.values()}
        absolute, relative = CAPACITANCE_TOLERANCE
        comparisons: list[MemberComparison] = []
        covered_by_pairs = 0
        for net, labels in shared:
            drains: dict[str, str] = {}
            for member in members:
                drain = _drain(member, labels[member.name], sources)
                # A diode's drain is on the gates' net, which every member
                # shares: its capacitance is every member's gate's.
                if drain not in nets:
                    drains[member.name] = drain
            values = {
                name: capacitances.get(frozenset((drain, net)), 0.0)
                / (devices[name].mosfet.fingers * devices[name].mosfet.multiplier)
                for name, drain in drains.items()
            }
            for a, b in itertools.combinations(values, 2):
                if covered(a, b, (net, drains[a]), (net, drains[b])):
                    covered_by_pairs += 1
                    continue
                comparisons.append(
                    MemberComparison(
                        net,
                        a,
                        values[a],
                        b,
                        values[b],
                        absolute + relative * max(values[a], values[b]),
                        "fF",
                    )
                )
        return RuleComparison(COUPLING, comparisons, covered=covered_by_pairs)

    def passive_drops(members: list[circuit_pb2.Device]) -> RuleComparison:
        if operating is None:
            return RuleComparison(DROPS, not_checked=without)
        across: dict[str, float] = {}
        for member in members:
            voltages = operating.voltages.get(member.name, {})
            a, b = circuit_devices.KINDS[circuit_devices.kind(member)].ends or ("", "")
            if a not in voltages or b not in voltages:
                raise MirrorError(
                    f"the operating point gives no voltage of {member.name}'s ends"
                )
            across[member.name] = voltages[a] - voltages[b]
        off = [m.name for m in members if abs(across[m.name]) < _OFF_VOLTS]
        if off:
            return RuleComparison(
                DROPS,
                not_checked=(
                    f"{off[0]}'s ends are {abs(across[off[0]]):.3g} V apart at the "
                    "operating point, less than 1 mV: the share of it that its "
                    "wiring takes is of nothing"
                ),
            )
        if units is None:
            return RuleComparison(DROPS, not_checked=_NO_UNITS)
        unit = units(unit_of(members[0]))
        if not unit.spread:
            return RuleComparison(DROPS, not_checked=_unspread(unit))
        names_of = {m.name for m in members}
        ends = {m.name: _ends(m) for m in members}
        labels = circuit_devices.KINDS[circuit_devices.kind(members[0])].ends
        assert labels is not None, "a passive has two ends"
        # Each end's potential, from its net's pin; on a net without one,
        # from what else connects to it, as a pin stands in for what a
        # parent connects: the mean of the other devices' terminals on it,
        # a gate that the junction of a divider biases; and only on a net
        # of nothing but the group's ends, from the mean of those, as the
        # wire between two units in series is then both's.
        nets = sorted({net for pair in ends.values() for net in pair})
        at: dict[str, dict[str, float]] = {}
        on: dict[str, list[tuple[str, str, str]]] = {}
        for net in nets:
            on[net], found = potentials(net, operating)
            if net not in ports:
                others = [
                    found[node]
                    for name, label, node in on[net]
                    if name not in names_of or label not in labels
                ]
                group = [found[node] for name, _, node in on[net] if name in names_of]
                middle = float(np.mean(others or group))
                found = {node: value - middle for node, value in found.items()}
            at[net] = found

        def potential(member: str, end: int) -> float:
            """The mean potential of `member`'s end `end`, 0 or 1."""
            net = ends[member][end]
            return mean(on[net], at[net], net, member, labels[end])

        shares = {
            m.name: (potential(m.name, 0) - potential(m.name, 1)) / across[m.name]
            for m in members
        }
        comparisons = [
            MemberComparison(
                "",
                a.name,
                shares[a.name],
                b.name,
                shares[b.name],
                MISMATCH_FRACTION
                * unit.spread
                * math.sqrt((1 / _units(a) + 1 / _units(b)) / 2),
                "",
            )
            for a, b in itertools.combinations(members, 2)
        ]
        return RuleComparison(
            DROPS,
            comparisons,
            unit_spread=unit.spread,
            resting=unit.resting,
            passive=True,
        )

    def passive_coupling(members: list[circuit_pb2.Device]) -> RuleComparison:
        ends = {m.name: _ends(m) for m in members}
        shared = set.intersection(*(set(pair) for pair in ends.values()))
        # The pairs of members to compare on each net that they all share,
        # each member by its other end, unless that is on such a net too,
        # where it would be every member's; found before the units' spread
        # is asked for, which a group with none to compare needs none of.
        pairs: list[tuple[str, str, str, dict[str, str]]] = []
        for net in sorted(shared):
            others = {
                m.name: next((end for end in ends[m.name] if end != net), net)
                for m in members
            }
            others = {name: end for name, end in others.items() if end not in shared}
            pairs += [(net, a, b, others) for a, b in itertools.combinations(others, 2)]
        kind = circuit_devices.kind(members[0])
        unit: PassiveUnit | None = None
        match kind:
            case "pdk_capacitor":
                if pairs and units is None:
                    return RuleComparison(COUPLING, not_checked=_NO_UNITS)
                if pairs and units is not None:
                    unit = units(unit_of(members[0]))
                    if not unit.spread:
                        return RuleComparison(COUPLING, not_checked=_unspread(unit))
            case (
                "pdk_resistor"
                | "mosfet"
                | "pdk_diode"
                | "ideal_resistor"
                | "ideal_capacitor"
                | "ideal_inductor"
                | "voltage_source"
                | "current_source"
                | "vcvs"
                | "vccs"
            ):
                pass
            case _:
                assert_never(kind)
        absolute, relative = CAPACITANCE_TOLERANCE
        comparisons: list[MemberComparison] = []
        covered_by_pairs = 0
        for net, a, b, others in pairs:
            totals = [
                capacitances.get(frozenset((others[name], net)), 0.0) for name in (a, b)
            ]
            n_a, n_b = _units(devices[a]), _units(devices[b])
            values = (totals[0] / n_a, totals[1] / n_b)
            if unit is None:
                limit = absolute + relative * max(values)
            else:
                # In parallel with the capacitors: their values' spread in
                # fF.
                limit = (
                    MISMATCH_FRACTION
                    * unit.spread
                    * unit.value
                    / 1e-15
                    * math.sqrt((1 / n_a + 1 / n_b) / 2)
                )
            # Left to the pairs only where their tolerance, of the members'
            # whole capacitances, holds the values per unit within this
            # limit too, per unit of the member of fewer: a capacitor's
            # limit may be stricter.
            if (
                covered(a, b, (net, others[a]), (net, others[b]))
                and (absolute + relative * max(totals)) / min(n_a, n_b) <= limit
            ):
                covered_by_pairs += 1
                continue
            comparisons.append(
                MemberComparison(net, a, values[0], b, values[1], limit, "fF")
            )
        return RuleComparison(
            COUPLING,
            comparisons,
            covered=covered_by_pairs,
            unit_spread=unit.spread if unit is not None else 0.0,
            resting=unit.resting if unit is not None else "",
            passive=True,
        )

    results: list[GroupComparison] = []
    for group in found:
        label = group_name(group.members)
        level = circuit_intents.geometric_grade(group.geometry)
        if not group.electrical:
            results.append(GroupComparison(label, level, []))
            continue
        compared = _members(group, devices)
        if compared is None:
            first = group.members[0]
            what = "instances" if first in instances else "parts"
            results.append(
                GroupComparison(
                    label, level, [], f"groups of {what} aren't compared yet"
                )
            )
            continue
        kind, members = compared
        parallel = sorted(
            name
            for name in copies
            if "+" in name and set(name.split("+")) & set(group.members)
        )
        if parallel:
            results.append(
                GroupComparison(
                    label,
                    level,
                    [],
                    f"{parallel[0].replace('+', ' and ')} are in parallel, on the "
                    "same nets, which the extracted netlist can't tell apart",
                )
            )
            continue
        measure: dict[str, Callable[[list[circuit_pb2.Device]], RuleComparison]]
        match kind:
            case "mosfet":
                measure = {DROPS: drops, COUPLING: coupling}
            case "pdk_resistor" | "pdk_capacitor":
                measure = {DROPS: passive_drops, COUPLING: passive_coupling}
            case _:
                assert_never(kind)
        results.append(
            GroupComparison(
                label,
                level,
                [
                    measure[rule](members)
                    for rule, property in RULES.items()
                    if property in group.electrical
                ],
            )
        )
    return results


# Why a group of resistors or capacitors isn't compared where no units'
# spread was measured, which the symmetry test and the sweep never leave so.
_NO_UNITS = "no spread of two of its units was measured"


def _unspread(unit: PassiveUnit) -> str:
    """Why a group of resistors or capacitors isn't compared where two of
    its units' samples don't spread, as where the block declines Ledare's
    estimate of their mismatch."""
    dealt = f" ({unit.resting})" if unit.resting else ""
    return (
        f"two of its units' Monte Carlo samples don't spread{dealt}: nothing "
        "to hold its wiring to a fraction of"
    )


def _end(terminal: tuple[str, str]) -> tuple[str, str]:
    device, label = terminal
    return device, _ENDS.get(label, label)


def _terminal(terminal: tuple[str, str]) -> str:
    device, label = terminal
    return "the pin" if device == "pin" else f"{device}.{label}"


def _top(package: circuit_pb2.Package) -> circuit_pb2.Module:
    return next(m for m in package.modules if m.name == package.top)


def symmetric(package: circuit_pb2.Package) -> bool:
    """Whether `package`'s top module has symmetric or mirrored pairs, whose
    mirror images to compare. (A block inside it with pairs of its own is
    checked by its own test: a module without pairs needn't use it
    symmetrically.)"""
    top = _top(package)
    return bool(symmetry.pairs(top) or symmetry.mirrored(top))
