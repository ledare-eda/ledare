# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks of the points of placed blocks' pins that an extraction records
(toolbox/extraction/pins.rs), against Magic's own runs of the extraction's
flat copy, which the extraction's working directory keeps
(extraction_check.py): Magic's files without the points are its files with
them (`unchanged`); and each point's reading of the reduced network, its
nodes' voltages weighted, is the voltage of the point's own node in the
network as cut, before any reduction (`readings`), each network driven alike
at DC.

The network of reference is Magic's with `extresist reference on`
(third_party/magic/extresist_points.patch): the tiles as cut, each point
inside a cut resistor a node of its own, with none of the reductions of
`ResDoneWithNode` and `ResDoSimplify`; the cut itself still makes the
breakpoints of one coordinate in a tile one node, and a modelled resistor's
head one node.
Both networks are solved alike: the nodes of one name, a port's, are one
node, as the extracted netlist has them; a resistor of no resistance joins
its nodes; the same current is drawn at each device's terminal, by the
device's place and the terminal's order, and at each port, wherever each
network has it; one node is the datum, at 0 V: a port's, or, of a net of no
port, a device's terminal, which the reduction keeps. The currents are
pseudo-random in -1 to 1 A, the same in every run, and the datum's draws
their sum's opposite, so that the nodes of every net differ.

A reading is held to its reference within a regression threshold, not a
bound derived from the reduction: a thousandth of the net's spread of
voltages, the pruning's own setting (`extresist prune 1e-3`), plus, as an
additive bias, the half milliohm that each arm of a delta-to-wye transform
gains (ResTriangleCheck), three arms a transform, which Magic counts for
each net in the points' file, each carrying at most all the current drawn.
The pruning's criterion is a resistor's own, and nothing bounds what it does
applied again and again; nor has the threshold a term for the merges of
resistors under 1 mΩ (`extresist minres 1`, Ledare's joins) or for the
device terminals that a small series fold moves. The readings on the
parents that it holds agree far within it, and it catches real errors: the
first review of the step's pull request put each of the resistor
preamplifier diagram parent's points' weight on its first node, and 8 of its
50 readings failed."""

from __future__ import annotations

import hashlib
import re
import shutil
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

import numpy as np

from ledare.layout import magic_testing
from ledare.pdk.pdk import Pdk

# What each run of Magic writes of the cell, which the points mustn't
# change: its .ext and .res.ext files and its netlist.
COMPARED = ("*.ext", "*.res.ext", "extracted.spice")

# The pruning's tolerance, a share of the net's spread of voltages.
PRUNE = 1e-3

# What a delta-to-wye transform adds to each arm, in ohms, and its arms.
ARM_OHMS = 0.5e-3
ARMS = 3


def rerun(
    magic: Path,
    pdk: Pdk,
    workdir: Path,
    out: Path,
    edit: Callable[[str], str],
) -> Path:
    """Runs Magic again on the flat copy that the extraction's working
    directory `workdir` keeps, in `out`, by the extraction's script edited by
    `edit`. Returns `out`."""
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    shutil.copy(workdir / "flat.gds", out / "flat.gds")
    script = (workdir / "script.tcl").read_text().replace(str(workdir), str(out))
    magic_testing.run_magic(magic, pdk, edit(script), out, parasitics=True)
    return out


def without_points(script: str) -> str:
    """The script without the points that it gives Magic."""
    return "".join(
        line
        for line in script.splitlines(keepends=True)
        if not line.startswith("extresist point ")
    )


def as_reference(script: str) -> str:
    """The script that writes the network of reference: the tiles as cut,
    each point a node of its own."""
    if script.count("\nextract all\n") != 1:
        raise ValueError("the script extracts other than once")
    return script.replace("\nextract all\n", "\nextresist reference on\nextract all\n")


def unchanged(magic: Path, pdk: Pdk, workdir: Path) -> list[str]:
    """The files of Magic's run in `workdir` that differ from those of its
    run without the points (`COMPARED`), by name; and that run's points'
    file, which it mustn't write."""
    plain = rerun(
        magic, pdk, workdir, workdir.parent / (workdir.name + "_plain"), without_points
    )
    differ = []
    for pattern in COMPARED:
        for file in sorted(workdir.glob(pattern)):
            if file.name.endswith(".res.ext") and pattern == "*.ext":
                continue
            other = plain / file.name
            if not other.exists() or other.read_bytes() != file.read_bytes():
                differ.append(file.name)
    differ.extend(f.name for f in plain.glob("*.res.points"))
    return differ


def _quoted(line: str) -> list[str]:
    return re.findall(r'"([^"]*)"', line)


# A place to draw current at: a port, ("port", its name), or a device's
# terminal, (its model, its place's x and y, the terminal's order).
Place = tuple[str, ...]


@dataclass
class _Network:
    """A run's resistor networks: their resistors, each device's terminal's
    node by the device's model and place and the terminal's order, and each
    point's weights, by its shape's name and place, with its net's
    delta-to-wye transforms."""

    resistors: list[tuple[str, str, float]]
    terminals: dict[Place, str]
    points: dict[tuple[str, int, int], dict[str, float]]
    triangles: dict[tuple[str, int, int], int]
    nodes: set[str]


def _network(directory: Path) -> _Network:
    (res_ext,) = directory.glob("*.res.ext")
    (points,) = directory.glob("*.res.points")
    resistors: list[tuple[str, str, float]] = []
    terminals: dict[Place, str] = {}
    nodes: set[str] = set()
    for line in res_ext.read_text().splitlines():
        words = line.split()
        if not words:
            continue
        if words[0] == "rnode":
            nodes.add(_quoted(line)[0])
        elif words[0] == "resist":
            a, b = _quoted(line)
            resistors.append((a, b, float(words[-1])))
            nodes.update((a, b))
        elif words[0] == "device":
            for k, node in enumerate(_quoted(line)):
                terminals[(words[2], words[3], words[4], str(k))] = node
    read: dict[tuple[str, int, int], dict[str, float]] = {}
    triangles: dict[tuple[str, int, int], int] = {}
    count = 0
    for line in points.read_text().splitlines():
        words = line.split()
        if words[0] == "triangles":
            count = int(words[1])
        elif words[0] == "point" and words[4] == "nodes":
            key = (_quoted(line)[0], int(words[2]), int(words[3]))
            n = int(words[5])
            weights = [float(w) for w in words[7 : 7 + 2 * n : 2]]
            read[key] = dict(zip(_quoted(line)[1:], weights, strict=True))
            triangles[key] = count
    return _Network(resistors, terminals, read, triangles, nodes)


def _drawn(key: Place) -> float:
    """The current drawn at a terminal or a port, in A, -1 to 1, the same
    in every run."""
    digest = hashlib.sha256(repr(key).encode()).digest()
    return int.from_bytes(digest[:8], "big") / 2**64 * 2 - 1


def _one(nodes: set[str], resistors: list[tuple[str, str, float]]) -> dict[str, str]:
    """Each node by the node that it is one with, through resistors of no
    resistance."""
    parent = {n: n for n in nodes}

    def find(n: str) -> str:
        while parent[n] != n:
            parent[n] = parent[parent[n]]
            n = parent[n]
        return n

    for a, b, ohms in resistors:
        if ohms == 0 and a in parent and b in parent:
            parent[find(a)] = find(b)
    return {n: find(n) for n in nodes}


def _components(
    nodes: set[str], resistors: list[tuple[str, str, float]]
) -> list[set[str]]:
    parent = {n: n for n in nodes}

    def find(n: str) -> str:
        while parent[n] != n:
            parent[n] = parent[parent[n]]
            n = parent[n]
        return n

    for a, b, _ in resistors:
        parent[find(a)] = find(b)
    groups: dict[str, set[str]] = {}
    for n in nodes:
        groups.setdefault(find(n), set()).add(n)
    return list(groups.values())


def _solve(
    group: set[str],
    resistors: list[tuple[str, str, float]],
    drawn: list[tuple[str, float]],
    datum: str,
) -> dict[str, float]:
    """The voltage of each node of `group`, the currents `drawn` into its
    nodes, `datum` at 0 V."""
    one = _one(group, resistors)
    nodes = sorted(set(one.values()))
    at = {n: k for k, n in enumerate(nodes)}
    g = np.zeros((len(nodes), len(nodes)))
    for a, b, ohms in resistors:
        if a not in one or b not in one or ohms == 0:
            continue
        i, j = at[one[a]], at[one[b]]
        if i != j:
            c = 1.0 / ohms
            g[i, i] += c
            g[j, j] += c
            g[i, j] -= c
            g[j, i] -= c
    current = np.zeros(len(nodes))
    for node, amps in drawn:
        current[at[one[node]]] += amps
    keep = [k for k, n in enumerate(nodes) if n != one[datum]]
    v = np.zeros(len(nodes))
    if keep:
        v[keep] = np.linalg.solve(g[np.ix_(keep, keep)], current[keep])
    return {n: float(v[at[one[n]]]) for n in group}


@dataclass
class Reading:
    """A point's reading of the reduced network and of the network of
    reference, and how far apart they may be."""

    point: tuple[str, int, int]
    reduced: float
    reference: float
    tolerance: float


def readings(reduced: Path, reference: Path) -> list[Reading]:
    """Each point's reading of the reduced network of Magic's run in
    `reduced` and of the network of reference of its run in `reference`
    (`as_reference`), each net driven alike (see the module's
    documentation). A point on a net of less than two places to draw
    current at, whose nodes are all one voltage, has none."""
    red, ref = _network(reduced), _network(reference)
    found = []
    for group in _components(ref.nodes, ref.resistors):
        ports = sorted(n for n in group if re.search(r"\.[a-z][0-9]+$", n) is None)
        keys: list[Place] = [("port", p) for p in ports]
        keys += sorted(k for k, n in ref.terminals.items() if n in group)
        if len(keys) < 2:
            continue
        drawn = {k: _drawn(k) for k in keys[1:]}
        drawn[keys[0]] = -sum(drawn.values())

        def node(network: _Network, key: Place) -> str:
            found = key[1] if key[0] == "port" else network.terminals.get(key)
            if found is None or found not in network.nodes:
                raise ValueError(
                    f"a network lacks the place {key} of {sorted(group)[0]}"
                )
            return found

        reduced_nodes = {node(red, k) for k in keys}
        (reduced_group,) = [
            c for c in _components(red.nodes, red.resistors) if reduced_nodes & c
        ]
        v_ref = _solve(
            group,
            ref.resistors,
            [(node(ref, k), a) for k, a in drawn.items()],
            node(ref, keys[0]),
        )
        v_red = _solve(
            reduced_group,
            red.resistors,
            [(node(red, k), a) for k, a in drawn.items()],
            node(red, keys[0]),
        )
        spread = max(v_ref.values()) - min(v_ref.values())
        total = sum(abs(a) for a in drawn.values())
        for point, weights in ref.points.items():
            if not set(weights) <= group:
                continue
            reduced_weights = red.points[point]
            found.append(
                Reading(
                    point,
                    sum(w * v_red[n] for n, w in reduced_weights.items()),
                    sum(w * v_ref[n] for n, w in weights.items()),
                    PRUNE * spread + red.triangles[point] * ARMS * ARM_OHMS * total,
                )
            )
    return found
