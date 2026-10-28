"""How well a layout's transistors match: the rules that the levels of its
schematic's matched groups ask for, measured from the drawn cell.

A matched group (`MatchGroup`; matching presets in `intents=`) has explicit
geometric properties. The usual presets are: minimal, moderate or precise, each a set
of layout techniques that asks for everything the one below it does (see
"Matching helpers and overrides" in ic/ledare/docs/intents.md). Each technique is a
rule here (`RULES`), with a tolerance, measured from the transistor fingers
that fingers.py recognises in the cell's shapes, not from what the code
that drew the cell says it drew, so that a rule holds whoever chose the
technique. Members are compared per unit, finger for finger, so a ratioed
group, such as a current mirror's 1 : 2, is compared as one of one size.
A member's centroid is the mean of its fingers' centres, weighted by their
gate area; the group's array is the bounding box of its members' channels.

Minimal:

* unit devices: every finger of every member has one channel width and
  length (LVS adds up the widths of parallel fingers, so it passes fingers
  drawn unequal);
* gate direction: every gate runs one way;
* distance: the members are joined, linking every two whose nearest
  fingers are within 20 um of each other.

Moderate, also:

* current direction: every member has the same fraction of its fingers
  with its source on the left (below, for a gate along x);
* interdigitation: the members' centroids are within 0.4 of the group's
  extent (between its outermost fingers' centres) of each other, along x
  and along y;
* dummies: every finger of every member has a gate beside it on both
  sides, in its run of diffusion (any device's: a dummy, the schematic's
  or one that the cell reports, as the rows draw at their ends, or
  another member's finger);
* same diffusion lengths: each member's mean of 1/(SA + L/2) + 1/(SB + L/2),
  by which BSIM4's stress model shifts threshold and mobility, within 2 %
  of each other's;
* same metal: on each metal, the fractions of the members' gate area under
  it, of any net, within 1 % of the gate area of each other.

Precise, also:

* common centroid: the members' centroids within 10 nm of each other,
  along x and along y;
* dispersion: each member's second moments about the group's centroid,
  along x and along y, within 5 % of the group's mean squared distance
  from it, so that a gradient's quadratic terms change each member alike;
* compactness: nothing but the group in its array (another device's
  finger, other than a dummy, the schematic's (its source and drain on
  one net and its gate on its bulk) or one that the cell reports, or a
  member of a group that shares a member with this one), and no gap
  wider than 5 um between neighbouring fingers
  in a row of it, or between its neighbouring rows;
* same well edges: each member's mean, over its fingers, of the sum over
  the n-wells' edges within 20 um of (1 um / d)^2, d the distance from a
  point of the channel to the edge, averaged over the channel (the
  weighting of BSIM4's well-proximity model), within 0.01 plus 2 % of the
  largest;
* no unrelated metal: at most 1 % of any member's gate area under metal of
  nets other than its own terminals'.

ic/ledare/docs/proposals/done/matching.md has the measurements that the
tolerances come from.

`report` measures every group of the cell's module, and of the blocks
placed in it, by every explicitly requested geometric property. A placed block's group is
measured where the parent puts it, with its nets as the parent names them,
as the parent's wires run over its blocks and its diffusion and wells come
beside them. A rule that such a group falls short of is the placed
block's (`inner`), not the parent's, only if the cell of the parent's
instance that holds the group (X1's, for `X1/X3:M1/M2`) is one that its
block's own matching test checks, at the block's parameters (`tested`),
and the group falls short of the rule there by itself by as much: that
test reports it then. Otherwise the shortfall counts against the parent,
whose shapes add to it, or whose own code made the cell (an array's unit
cell), which no other test draws.

A cell placed that another block's code made (`foreign`) must be one that
a block's own test checks, of the blocks that the block depends on; the
children test holds its module to a child's parameters
(ic/ledare/children.py). One that no test draws fails the test
(`untested`): only a module of the block's own code may be a cell that no
test of its own checks. A sweep, which doesn't read which cells blocks'
tests draw, nor whose code the modules are, gives `report` neither, so
that its variants, which may place a child at other sizes, are reported,
all their shortfalls the parent's.

A block lists the rules that its groups fall short of on purpose
(`known_mismatches` in its BUILD file), and its test,
`:<block>_<pdk>_matching` (`main`), passes if the rules that fall short
are exactly those, and it places no cell of another block's code that no
test of its own checks. Groups of resistors, capacitors and instances are
listed as not checked, until they have rules of their own.

    matching --layout=module:generator --parameters-file=<rlocation>
             --pdk=<pdk> [--cells=<rlocation>]
             [--known=<group>|<rule>|<why> ...]
             [--tested=<module:generator>|<rlocation> ...]
             [--other=<target>|<module:function>|<module>,... ...]
             [@<rlocation>]

With `--cells`, the cells that the block's layout action drew (a binary
Library), the test reads the layout rather than drawing it, and builds only
the schematic, from the layout generator's schematic generator; a cell of
another module than the schematic's is an error. Without, as for another
layout that a block's package keeps, which no action draws, it draws the
layout in its process. A `--tested` entry is a block's layout generator and
the parameters that its own matching test checks it at on the PDK; an
`--other` entry, a block whose code another block's is, as the children
test reads it (ic/ledare/child.py). `ledare_block` gives the test those of
every block that its library depends on, in a file of arguments (`@`, its
path in the runfiles), and `layout_matching_test` alike for another layout
that a block's package keeps. A test given neither takes every module
placed as the block's own and every shortfall as the block's.
"""

from __future__ import annotations

import argparse
import importlib
import itertools
import math
import os
import re
import sys
import tempfile
import textwrap
from collections import defaultdict
from collections.abc import Collection, Iterator, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Literal

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import arguments, parameters
from ic.ledare import child as child_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.circuit import intents as circuit_intents
from ic.ledare.layout import cell_pb2, verification_pb2
from ic.ledare.layout import fingers as fingers_lib
from ic.ledare.layout.cell import Cell, Shape, from_library
from ic.ledare.layout.fingers import Finger
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block

Level = Literal["minimal", "moderate", "precise"]
LEVELS: tuple[Level, ...] = ("minimal", "moderate", "precise")


# The rules, in the order they are reported, each with the lowest level
# that asks for it.
RULES: dict[str, Level] = {
    "unit devices": "minimal",
    "gate direction": "minimal",
    "distance": "minimal",
    "current direction": "moderate",
    "interdigitation": "moderate",
    "dummies": "moderate",
    "same diffusion lengths": "moderate",
    "same metal": "moderate",
    "common centroid": "precise",
    "dispersion": "precise",
    "compactness": "precise",
    "same well edges": "precise",
    "no unrelated metal": "precise",
}

# The tolerances, from proposals/done/matching.md's measurements: each between
# what the arrangements that do what its rule is for measure and what those
# that don't measure.
# Members whose nearest fingers are this far apart are joined: a default
# that catches members drawn apart by mistake, not derived from a gradient.
DISTANCE_NM = 20_000
# Interdigitated (ABAB), the centroids are at most about a third of the
# extent apart; side by side, half of it or more.
INTERDIGITATION = 0.4
# Two steps of both PDKs' 5 nm grid: the rows draw common centroids exactly.
CENTROID_NM = 10
# Of the group's mean squared distance from its centroid: a one-row ABBA's
# members are 160 % apart, ABBA BAAB's and a quad's 0 %.
DISPERSION = 0.05
# The arrays measured have rows at most 4.03 um apart and fingers at most
# 1.18 um; a quad with another row between its halves, 9.07 um.
GAP_NM = 5_000
# Of the members' mean: a ratioed mirror's 68 % moved its ratio by -5.8 %
# in SKY130's models, 18 % by -0.65 %.
DIFFUSION_LENGTHS = 0.02
# One edge 10 um away, plus 2 % of the largest sum.
WELL_EDGES = 0.01
WELL_EDGES_OF_LARGEST = 0.02
# Of the gate area.
METAL = 0.01
# A placed block's group, measured in its parent and in its cell by itself,
# differs only by rounding, the cell being moved and turned, unless the
# parent's shapes change it: by more than this, relative to the value.
ROUNDING = 1e-9

# The layers that are metal over a gate: SKY130's local interconnect, the
# metals, and MIM capacitors' top plates.
METALS = ("li", "m1", "m2", "m3", "m4", "m5", "capm")


@dataclass(frozen=True)
class Group:
    """A matched group of the module of the cell placed at `path` ("" for
    the top cell)."""

    path: str
    module: circuit_pb2.Module
    members: tuple[str, ...]
    level: str
    rules: tuple[str, ...] = ()

    @property
    def name(self) -> str:
        return group_name(self.path, self.members)


def group_name(path: str, members: Sequence[str]) -> str:
    """A group's name: its members joined by "/", in the order of their
    names' letters and numbers (M9 before M10), after its instance's path
    and ":" for a group of a placed block."""
    joined = "/".join(sorted(members, key=_natural))
    return f"{path}:{joined}" if path else joined


def _natural(name: str) -> list[tuple[int, str]]:
    """A key that orders names by their letters and numbers: M9 before
    M10."""
    return [
        (int(part), "") if part.isdigit() else (-1, part)
        for part in re.split(r"(\d+)", name)
        if part
    ]


def normal_name(name: str) -> str:
    """The name of the group that `name` names, its members in any order:
    "M6/M5" is "M5/M6", "X1:M2/M1" is "X1:M1/M2"."""
    path, _, members = name.rpartition(":")
    return group_name(path, members.split("/"))


def _rules(level: Level) -> list[str]:
    """The rules of `level`: its own and those of the levels below it."""
    top = LEVELS.index(level)
    return [rule for rule, lowest in RULES.items() if LEVELS.index(lowest) <= top]


# --- Groups and cells -------------------------------------------------------


def _placed(
    cell: Cell, modules: Mapping[str, circuit_pb2.Module], path: str = ""
) -> Iterator[tuple[str, Cell, circuit_pb2.Module]]:
    """`cell` and the cells placed in it, with their paths and modules;
    cells drawn elsewhere, which have no netlist, left out."""
    module = modules.get(cell.name)
    if module is None or cell.external is not None or not module.HasField("netlist"):
        return
    yield path, cell, module
    for instance in cell.instances:
        yield from _placed(
            instance.cell, modules, f"{path}/{instance.name}" if path else instance.name
        )


def groups(cell: Cell, package: circuit_pb2.Package) -> list[Group]:
    """The matched groups of `cell`'s module, sorted by name, then those of
    the cells placed in it, by path and name."""
    modules = {module.name: module for module in package.modules}
    found: list[Group] = []
    for path, _, module in _placed(cell, modules):
        for intent in module.netlist.intents:
            if intent.WhichOneof("kind") != "match":
                continue
            match = intent.match
            if not match.geometry:
                continue
            level = circuit_intents.geometric_grade(match.geometry)
            members = tuple(sorted(match.members, key=_natural))
            rules = tuple(circuit_intents.GEOMETRY[p] for p in match.geometry)
            found.append(Group(path, module, members, level, rules))
    found.sort(key=lambda g: (g.path != "", g.path, g.name))
    return found


def foreign_modules(
    schematic: Block, others: Sequence[child_lib.Other]
) -> dict[str, str]:
    """The modules that another block's code made, of those that
    `schematic` places and that its own modules place, by name, each with
    whose code it is ("made by <module:function>, the code of <target>"):
    of `others`, the blocks that the block depends on, the one that
    declares the generator that made it, or else that defines it in its
    sources, as the children test classifies modules (ic/ledare/child.py's
    `whose`). Inside such a module, its own block's tests look."""
    parent = schematic.origin.generator if schematic.origin else None
    found: dict[str, str] = {}
    visited: set[int] = set()

    def visit(block: Block) -> None:
        if id(block) in visited:
            return
        visited.add(id(block))
        for placed in block.blocks.values():
            made = placed.origin
            owner = (
                None
                if made is None
                else child_lib.whose(made.generator, parent, others)
            )
            if owner is None:
                # The block's own, or a module without a generator, its
                # maker's: what it places is the block's too.
                visit(placed)
            else:
                reference, other = owner
                found[placed.name] = f"made by {reference}, the code of {other.target}"

    visit(schematic)
    return found


def _untested(
    cell: Cell,
    modules: Mapping[str, circuit_pb2.Module],
    drawn: Collection[str],
    foreign: Mapping[str, str],
) -> list[str]:
    """The cells placed in `cell` whose modules another block's code made
    (`foreign`, by name, with whose code each is) and that no test of
    its own draws (`drawn`, their fingerprints), each named by its first
    instance's path, with whose code it is and how many more instances it
    has, by every path to it: inside a cell of the block's own code placed
    twice, it has two. Inside a cell that a block's own test checks, that
    test looks; inside one of the block's own modules, this one; cells
    drawn elsewhere, which have no netlist, are left out."""
    found: dict[str, tuple[str, int]] = {}
    fingerprints: dict[str, str] = {}

    def visit(parent: Cell, prefix: str) -> None:
        for instance in sorted(parent.instances, key=lambda i: _natural(i.name)):
            placed = instance.cell
            module = modules.get(placed.name)
            if module is None or placed.external is not None:
                continue
            if not module.HasField("netlist"):
                continue
            where = prefix + instance.name
            if placed.name not in foreign:
                visit(placed, where + "/")
                continue
            # One cell of a name in a hierarchy (Cell.cells).
            if placed.name not in fingerprints:
                fingerprints[placed.name] = placed.fingerprint()
            if fingerprints[placed.name] not in drawn:
                first, more = found.get(placed.name, (where, -1))
                found[placed.name] = (first, more + 1)

    visit(cell, "")
    return [
        f"{where}, {foreign[name]}"
        + (f" (and {more} more instance{'s' if more > 1 else ''})" if more else "")
        for name, (where, more) in found.items()
    ]


def _unchecked(group: Group) -> str:
    """Why `group`'s rules aren't measured; "" if they are."""
    devices = {d.name: d for d in group.module.netlist.devices}
    kinds = {
        devices[m].WhichOneof("kind") if m in devices else "instance"
        for m in group.members
    }
    if kinds == {"mosfet"}:
        return ""
    what = {
        "pdk_resistor": "resistors",
        "pdk_capacitor": "capacitors",
        "instance": "instances",
    }
    names = " and ".join(sorted(what.get(kind or "", kind or "?") for kind in kinds))
    return f"its members are {names}, which have no rules yet"


def _dummy(m: circuit_pb2.Mosfet) -> bool:
    """Whether `m` is a dummy: its source and drain on one net, so that it
    conducts nothing, and its gate on its bulk, so that it is off."""
    return m.s == m.d and m.g == m.b


class _Measured:
    """A cell, as the rules see it: its fingers, its metal and the names
    of its blocks' nets in it."""

    def __init__(self, cell: Cell, package: circuit_pb2.Package) -> None:
        modules = {module.name: module for module in package.modules}
        self.fingers = fingers_lib.fingers(cell, package)
        self.by_device: dict[tuple[str, str], list[Finger]] = defaultdict(list)
        for f in self.fingers:
            self.by_device[(f.path, f.device)].append(f)
        dummies = {
            (module, name)
            for module in {f.module for f in self.fingers}
            for name, m in _mosfets(modules[module]).items()
            if _dummy(m)
        }
        # The schematic's dummies and those that the cells report (the rows'
        # at their ends), which compactness lets into an array.
        self.dummies = {
            (f.path, f.device)
            for f in self.fingers
            if f.dummy or (f.module, f.device) in dummies
        }
        # Each placed cell's nets as this cell names them: a block's ports
        # by the nets they are connected to, its other nets by their path.
        self._names: dict[str, tuple[dict[str, str], str]] = {}
        self._name_nets(cell, modules, "", {}, "")
        self.metal: dict[str, list[Shape]] = defaultdict(list)
        for path, shape in cell.flat():
            if shape.layer in METALS:
                self.metal[shape.layer].append(
                    Shape(shape.layer, shape.rect, self.net(path, shape.net))
                )

    def _name_nets(
        self,
        cell: Cell,
        modules: Mapping[str, circuit_pb2.Module],
        path: str,
        outer: dict[str, str],
        prefix: str,
    ) -> None:
        self._names[path] = (outer, prefix)
        module = modules.get(cell.name)
        if module is None or not module.HasField("netlist"):
            return
        connections = {
            i.name: {c.port: self.net(path, c.net) for c in i.connections}
            for i in module.netlist.instances
        }
        for instance in cell.instances:
            self._name_nets(
                instance.cell,
                modules,
                f"{path}/{instance.name}" if path else instance.name,
                connections.get(instance.name, {}),
                f"{prefix}{instance.name}/",
            )

    def net(self, path: str, net: str) -> str:
        """Net `net` of the cell placed at `path`, as this cell names it."""
        outer, prefix = self._names.get(path, ({}, f"{path}/" if path else ""))
        return outer.get(net, prefix + net) if net else ""


def _mosfets(module: circuit_pb2.Module) -> dict[str, circuit_pb2.Mosfet]:
    return {
        d.name: d.mosfet
        for d in module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }


# --- Measuring ---------------------------------------------------------------


@dataclass(frozen=True)
class _Member:
    name: str
    fingers: list[Finger]
    # The nets of its terminals, as the measured cell names them.
    own: frozenset[str]

    @property
    def area(self) -> int:
        return sum(f.channel.area for f in self.fingers)

    @property
    def centroid(self) -> tuple[float, float]:
        return _centroid(self.fingers)


def _centre(f: Finger) -> tuple[float, float]:
    c = f.channel
    return (c.x0 + c.x1) / 2, (c.y0 + c.y1) / 2


def _centroid(fingers: Sequence[Finger]) -> tuple[float, float]:
    area = sum(f.channel.area for f in fingers)
    return (
        sum(_centre(f)[0] * f.channel.area for f in fingers) / area,
        sum(_centre(f)[1] * f.channel.area for f in fingers) / area,
    )


def _num(value: float) -> str:
    """`value` to three significant digits, without an exponent or
    trailing zeros: 4.6412 -> "4.64", 0.5 -> "0.5", 160.2 -> "160"."""
    if value == 0 or not math.isfinite(value):
        return f"{value:g}"
    digits = max(0, 2 - math.floor(math.log10(abs(value))))
    text = f"{value:.{digits}f}"
    return text.rstrip("0").rstrip(".") if "." in text else text


def _um(nm: float) -> str:
    return f"{_num(nm / 1000)} um"


def _of(counts: Sequence[tuple[int, str, int]]) -> str:
    """Counts of members' fingers, (count, member, fingers) each: "2 of
    M1's 6 fingers and 4 of M2's 6"."""
    parts = [f"{n} of {name}'s {total}" for n, name, total in counts]
    parts[0] += " finger" if counts[0][2] == 1 else " fingers"
    return _and(parts)


def _and(items: Sequence[str]) -> str:
    """`items` as a list in words: "a", "a and b", "a, b and c"."""
    items = list(items)
    if len(items) <= 1:
        return "".join(items)
    return ", ".join(items[:-1]) + " and " + items[-1]


# The quantities that a rule's verdict depends on, by name, each the worse
# the larger it is: its value, or those that it is the largest of, such as
# each layer's for the same metal. A parent's shapes add to a placed
# block's shortfall if they make any of them larger.
_Parts = dict[str, float]


def _rule(
    rule: str, value: float, limit: float, unit: str, passed: bool, detail: str
) -> verification_pb2.MatchingRule:
    return verification_pb2.MatchingRule(
        rule=rule, value=value, limit=limit, unit=unit, passed=passed, detail=detail
    )


def _unit_devices(members: Sequence[_Member]) -> verification_pb2.MatchingRule:
    sizes: dict[tuple[int, int], dict[str, int]] = defaultdict(lambda: defaultdict(int))
    for m in members:
        for f in m.fingers:
            sizes[(f.width, f.length)][m.name] += 1

    def size(key: tuple[int, int]) -> str:
        return f"{_num(key[0] / 1000)} x {_num(key[1] / 1000)} um"

    if len(sizes) == 1:
        (key,) = sizes
        return _rule("unit devices", 0, 0, "um", True, f"every finger {size(key)}")
    value = max(
        max(abs(a[0] - b[0]), abs(a[1] - b[1]))
        for a, b in itertools.combinations(sizes, 2)
    )
    described = [
        f"{size(key)} ({_and([f'{n} of {name}' for name, n in counts.items()])})"
        for key, counts in sorted(sizes.items(), reverse=True)
    ]
    detail = f"fingers of {len(sizes)} sizes, W x L: {'; '.join(described)}"
    return _rule("unit devices", value / 1000, 0, "um", False, detail)


def _gate_direction(members: Sequence[_Member]) -> verification_pb2.MatchingRule:
    counts: dict[str, dict[str, int]] = defaultdict(lambda: defaultdict(int))
    for m in members:
        for f in m.fingers:
            counts[f.direction][m.name] += 1
    if len(counts) == 1:
        (direction,) = counts
        return _rule("gate direction", 0, 0, "", True, f"every gate along {direction}")
    # The value is the number of fingers whose gates run the less usual way.
    fewer = min(sum(c.values()) for c in counts.values())
    described = [
        f"along {d}: {_and([f'{n} of {name}' for name, n in c.items()])}"
        for d, c in sorted(counts.items(), reverse=True)
    ]
    return _rule("gate direction", fewer, 0, "", False, f"gates {'; '.join(described)}")


def _distance(members: Sequence[_Member]) -> verification_pb2.MatchingRule:
    gaps = {
        (a.name, b.name): min(
            fa.channel.distance(fb.channel) for fa in a.fingers for fb in b.fingers
        )
        for a, b in itertools.combinations(members, 2)
    }
    joined = {members[0].name}
    link, linked = 0.0, ("", "")
    while len(joined) < len(members):
        gap, a, b = min(
            (g, a, b) for (a, b), g in gaps.items() if (a in joined) != (b in joined)
        )
        if gap >= link:
            link, linked = gap, (a, b)
        joined |= {a, b}
    if len(members) == 2:
        detail = f"their nearest fingers {_um(link)} apart"
    else:
        detail = (
            f"linked by nearest fingers at most {_um(link)} apart "
            f"({linked[0]} and {linked[1]})"
        )
    return _rule(
        "distance", link / 1000, DISTANCE_NM / 1000, "um", link <= DISTANCE_NM, detail
    )


def _current_direction(members: Sequence[_Member]) -> verification_pb2.MatchingRule:
    along_x = all(f.direction == "x" for m in members for f in m.fingers)
    side = "below" if along_x else "on the left"
    fractions: dict[str, float] = {}
    counts: list[tuple[int, str, int]] = []
    for m in members:
        # A finger whose source and drain are one net conducts nothing.
        conducting = [f for f in m.fingers if f.source is not None]
        if not conducting:
            continue
        on_first = sum(1 for f in conducting if f.source in ("left", "bottom"))
        fractions[m.name] = on_first / len(conducting)
        counts.append((on_first, m.name, len(conducting)))
    spread = max(fractions.values()) - min(fractions.values()) if fractions else 0.0
    if counts:
        detail = f"sources {side}: {_of(counts)}, {_num(spread * 100)} % apart"
    else:
        detail = "every member's source and drain are one net"
    return _rule("current direction", spread * 100, 0, "%", spread < 1e-9, detail)


def _apart(members: Sequence[_Member]) -> tuple[float, float]:
    """The largest distance between two members' centroids along x and
    along y, nm."""
    cs = [m.centroid for m in members]
    return (
        max(c[0] for c in cs) - min(c[0] for c in cs),
        max(c[1] for c in cs) - min(c[1] for c in cs),
    )


def _interdigitation(members: Sequence[_Member]) -> verification_pb2.MatchingRule:
    every = [f for m in members for f in m.fingers]
    xs = [_centre(f)[0] for f in every]
    ys = [_centre(f)[1] for f in every]
    extent = (max(xs) - min(xs), max(ys) - min(ys))
    apart = _apart(members)
    # Centroids within the common centroid's tolerance coincide.
    fractions = [
        0.0 if apart[k] <= CENTROID_NM or extent[k] == 0 else apart[k] / extent[k]
        for k in range(2)
    ]
    k = 0 if fractions[0] >= fractions[1] else 1
    axis = "xy"[k]
    if fractions[k] == 0:
        detail = "centroids within 10 nm of each other"
    else:
        detail = (
            f"centroids {_um(apart[k])} apart along {axis}, "
            f"{fractions[k]:.2f} of the group's extent there ({_um(extent[k])})"
        )
    value = fractions[k]
    return _rule(
        "interdigitation", value, INTERDIGITATION, "", value <= INTERDIGITATION, detail
    )


def _beside(f: Finger, others: Sequence[Finger]) -> tuple[bool, bool]:
    """Whether a gate of `others` is beside `f` on each side, in its run
    of diffusion: left and right of a gate along y, below and above one
    along x."""
    run, c = f.diffusion, f.channel
    before = after = False
    for g in others:
        if g is f or g.direction != f.direction:
            continue
        o = g.channel
        if f.direction == "y":
            if not (
                o.y0 < run.y1 and o.y1 > run.y0 and o.x0 >= run.x0 and o.x1 <= run.x1
            ):
                continue
            before = before or o.x1 <= c.x0
            after = after or o.x0 >= c.x1
        else:
            if not (
                o.x0 < run.x1 and o.x1 > run.x0 and o.y0 >= run.y0 and o.y1 <= run.y1
            ):
                continue
            before = before or o.y1 <= c.y0
            after = after or o.y0 >= c.y1
    return before, after


def _dummies(
    members: Sequence[_Member], measured: _Measured
) -> verification_pb2.MatchingRule:
    # A gate in a member's run of diffusion is in the runs' bounding box.
    box = Rect.bounding(f.diffusion for m in members for f in m.fingers)
    near = [f for f in measured.fingers if f.channel.overlaps(box)]
    ends: dict[str, int] = {}
    for m in members:
        ends[m.name] = sum(1 for f in m.fingers if not all(_beside(f, near)))
    count = sum(ends.values())
    if count == 0:
        detail = "a gate beside every finger on both sides"
    else:
        detail = "at a diffusion's end: " + _of(
            [(ends[m.name], m.name, len(m.fingers)) for m in members if ends[m.name]]
        )
    return _rule("dummies", count, 0, "", count == 0, detail)


def _lod(f: Finger) -> float:
    """BSIM4's 1/(SA + L/2) + 1/(SB + L/2), in 1/um."""
    half = f.length / 2
    return 1000 / (f.sa + half) + 1000 / (f.sb + half)


def _diffusion_lengths(members: Sequence[_Member]) -> verification_pb2.MatchingRule:
    means = {m.name: sum(_lod(f) for f in m.fingers) / len(m.fingers) for m in members}
    values = list(means.values())
    spread = (max(values) - min(values)) / (sum(values) / len(values))
    detail = (
        "1/(SA + L/2) + 1/(SB + L/2): "
        + _and([f"{name} {_num(v)}" for name, v in means.items()])
        + f" per um, {_num(spread * 100)} % apart"
    )
    return _rule(
        "same diffusion lengths",
        spread * 100,
        DIFFUSION_LENGTHS * 100,
        "%",
        spread <= DIFFUSION_LENGTHS,
        detail,
    )


def _clip(rect: Rect, to: Rect) -> Rect | None:
    x0, y0 = max(rect.x0, to.x0), max(rect.y0, to.y0)
    x1, y1 = min(rect.x1, to.x1), min(rect.y1, to.y1)
    if x0 >= x1 or y0 >= y1:
        return None
    return Rect(x0, y0, x1, y1)


def _covered(member: _Member, shapes: Sequence[Shape]) -> float:
    """The fraction of `member`'s gate area under `shapes`."""
    area = 0
    for f in member.fingers:
        clipped = [c for s in shapes if (c := _clip(s.rect, f.channel)) is not None]
        area += union_area(clipped)
    return area / member.area


def _metal_over(
    members: Sequence[_Member], measured: _Measured
) -> dict[str, list[Shape]]:
    """The metal over the members' array, by layer."""
    box = Rect.bounding(f.channel for m in members for f in m.fingers)
    return {
        layer: [s for s in shapes if s.rect.overlaps(box)]
        for layer, shapes in measured.metal.items()
    }


def _same_metal(
    members: Sequence[_Member], metal: Mapping[str, Sequence[Shape]]
) -> tuple[verification_pb2.MatchingRule, _Parts]:
    """The rule, and how far apart the members' fractions are on each
    layer."""
    # The layer whose fractions differ most, or of those that differ alike,
    # the one that covers the most.
    worst, layer_of, fractions = (-1.0, -1.0), "", {}
    spreads: _Parts = {}
    for layer in METALS:
        over = {m.name: _covered(m, metal.get(layer, [])) for m in members}
        key = (max(over.values()) - min(over.values()), max(over.values()))
        spreads[layer] = key[0] * 100
        if key > worst:
            worst, layer_of, fractions = key, layer, over
    spread, most = worst
    if most == 0:
        rule = _rule("same metal", 0, METAL * 100, "%", True, "no metal over the gates")
        return rule, spreads
    ranked = sorted(fractions.items(), key=lambda item: -item[1])
    parts = [f"{_num(v * 100)} % of {name}'s" for name, v in ranked]
    parts[0] += " gate area"
    detail = f"{layer_of} over {_and(parts)}"
    rule = _rule(
        "same metal", spread * 100, METAL * 100, "%", spread <= METAL + 1e-12, detail
    )
    return rule, spreads


def _common_centroid(members: Sequence[_Member]) -> verification_pb2.MatchingRule:
    apart = _apart(members)
    k = 0 if apart[0] >= apart[1] else 1
    detail = f"centroids {_um(apart[k])} apart along {'xy'[k]}"
    return _rule(
        "common centroid",
        apart[k] / 1000,
        CENTROID_NM / 1000,
        "um",
        apart[k] <= CENTROID_NM,
        detail,
    )


def _dispersion(members: Sequence[_Member]) -> verification_pb2.MatchingRule:
    every = [f for m in members for f in m.fingers]
    gx, gy = _centroid(every)
    total = sum(f.channel.area for f in every)
    scale = (
        sum(
            ((_centre(f)[0] - gx) ** 2 + (_centre(f)[1] - gy) ** 2) * f.channel.area
            for f in every
        )
        / total
    )
    moments: dict[str, tuple[float, float]] = {}
    for m in members:
        moments[m.name] = (
            sum((_centre(f)[0] - gx) ** 2 * f.channel.area for f in m.fingers) / m.area,
            sum((_centre(f)[1] - gy) ** 2 * f.channel.area for f in m.fingers) / m.area,
        )
    spreads = [
        max(v[k] for v in moments.values()) - min(v[k] for v in moments.values())
        for k in range(2)
    ]
    k = 0 if spreads[0] >= spreads[1] else 1
    value = spreads[k] / scale if scale > 0 else 0.0
    axis = "xy"[k]
    detail = (
        f"second moments along {axis}: "
        + _and([f"{name} {_num(v[k] / 1e6)}" for name, v in moments.items()])
        + f" um^2, {_num(value * 100)} % of the group's mean squared distance "
        f"from its centroid ({_num(scale / 1e6)} um^2)"
    )
    return _rule(
        "dispersion", value * 100, DISPERSION * 100, "%", value <= DISPERSION, detail
    )


def _compactness(
    group: Group,
    path: str,
    members: Sequence[_Member],
    measured: _Measured,
    related: frozenset[str],
) -> tuple[verification_pb2.MatchingRule, _Parts]:
    """The rule, and its widest gap and how many other devices have
    fingers in the group's array."""
    box = Rect.bounding(f.channel for m in members for f in m.fingers)

    def inside(f: Finger) -> bool:
        x, y = _centre(f)
        return box.x0 <= x <= box.x1 and box.y0 <= y <= box.y1

    allowed = set(group.members) | related
    others = sorted(
        {
            f.name
            for f in measured.fingers
            if inside(f)
            and not (f.path == path and f.device in allowed)
            and (f.path, f.device) not in measured.dummies
        }
    )
    # The rows of the array, each the fingers of one direction and one
    # extent across it, and their positions along it.
    rows: dict[tuple[str, int, int], list[tuple[int, int]]] = defaultdict(list)
    for f in measured.fingers:
        if f.path == path and f.device in allowed and inside(f):
            c = f.channel
            if f.direction == "y":
                rows[("y", c.y0, c.y1)].append((c.x0, c.x1))
            else:
                rows[("x", c.x0, c.x1)].append((c.y0, c.y1))
    in_row = 0
    for spans in rows.values():
        spans.sort()
        in_row = max([in_row, *(b[0] - a[1] for a, b in itertools.pairwise(spans))])
    between = 0
    for direction in ("x", "y"):
        keys = sorted((k[1], k[2]) for k in rows if k[0] == direction)
        between = max([between, *(b[0] - a[1] for a, b in itertools.pairwise(keys))])
    gap = max(in_row, between)
    passed = not others and gap <= GAP_NM
    widest = f"its widest gaps {_um(in_row)} in a row and {_um(between)} between rows"
    if others:
        what = _and(others)
        detail = f"{what}'s fingers in the group's array; {widest}"
    else:
        detail = f"nothing else in the group's array; {widest}"
    rule = _rule("compactness", gap / 1000, GAP_NM / 1000, "um", passed, detail)
    return rule, {"gap": gap / 1000, "others": len(others)}


def _well_sum(f: Finger) -> float:
    """The mean over `f`'s channel (5 x 5 points) of the sum over the
    n-wells' edges within reach of (1 um / d)^2, d the distance from the
    point to the edge."""
    c = f.channel
    total = 0.0
    for i in range(5):
        for j in range(5):
            px = c.x0 + (i + 0.5) * c.width / 5
            py = c.y0 + (j + 0.5) * c.height / 5
            for e in f.wells:
                d = math.hypot(
                    px - min(max(px, e.x0), e.x1), py - min(max(py, e.y0), e.y1)
                )
                if d < fingers_lib.WELL_REACH_NM:
                    total += (1000 / max(d, 1.0)) ** 2
    return total / 25


def _well_edges(members: Sequence[_Member]) -> verification_pb2.MatchingRule:
    sums = {
        m.name: sum(_well_sum(f) for f in m.fingers) / len(m.fingers) for m in members
    }
    largest = max(sums.values())
    spread = largest - min(sums.values())
    limit = WELL_EDGES + WELL_EDGES_OF_LARGEST * largest
    if largest == 0:
        detail = "no n-well edge within 20 um of the gates"
    else:
        detail = "sums over the n-wells' edges of (1 um / d)^2: " + _and(
            [f"{name} {_num(v)}" for name, v in sums.items()]
        )
    return _rule("same well edges", spread, limit, "", spread <= limit, detail)


def _unrelated_metal(
    members: Sequence[_Member], metal: Mapping[str, Sequence[Shape]]
) -> tuple[verification_pb2.MatchingRule, _Parts]:
    """The rule, and the percentage of each member's gate area under other
    nets' metal."""
    fractions: dict[str, float] = {}
    for m in members:
        foreign = [s for shapes in metal.values() for s in shapes if s.net not in m.own]
        fractions[m.name] = _covered(m, foreign)
    worst = max(fractions.values())
    if worst == 0:
        detail = "no other nets' metal over the gates"
    else:
        # Each member that has any, the most first, with the nets over it:
        # a pair's halves under different nets couple to them unalike.
        parts = []
        for m in sorted(members, key=lambda m: -fractions[m.name]):
            if fractions[m.name] == 0:
                continue
            nets: dict[str, set[str]] = defaultdict(set)
            for layer in METALS:
                for s in metal.get(layer, []):
                    if s.net not in m.own and any(
                        s.rect.overlaps(f.channel) for f in m.fingers
                    ):
                        nets[layer].add(s.net or "no net")
            under = _and([f"{layer} of {_and(sorted(n))}" for layer, n in nets.items()])
            area = "" if parts else " gate area"
            share = _num(fractions[m.name] * 100)
            parts.append(f"{share} % of {m.name}'s{area} under {under}")
        # The parts have lists of their own, so a comma before the last.
        detail = ", ".join(parts[:-1]) + ", and " + parts[-1] if parts[1:] else parts[0]
    rule = _rule(
        "no unrelated metal",
        worst * 100,
        METAL * 100,
        "%",
        worst <= METAL + 1e-12,
        detail,
    )
    return rule, {name: fraction * 100 for name, fraction in fractions.items()}


def _measure(
    measured: _Measured,
    path: str,
    group: Group,
    rules: Sequence[str],
    related: frozenset[str],
) -> tuple[dict[str, verification_pb2.MatchingRule], dict[str, _Parts]]:
    """`rules` of `group` of the cell placed at `path` in `measured`, and
    the quantities that each one's verdict depends on."""
    mosfets = _mosfets(group.module)
    members = [
        _Member(
            name,
            measured.by_device[(path, name)],
            frozenset(
                measured.net(path, net)
                for net in (
                    mosfets[name].d,
                    mosfets[name].g,
                    mosfets[name].s,
                    mosfets[name].b,
                )
            ),
        )
        for name in group.members
    ]
    metal = (
        _metal_over(members, measured)
        if {"same metal", "no unrelated metal"} & set(rules)
        else {}
    )
    out: dict[str, verification_pb2.MatchingRule] = {}
    parts: dict[str, _Parts] = {}
    for rule in rules:
        if rule == "unit devices":
            out[rule] = _unit_devices(members)
        elif rule == "gate direction":
            out[rule] = _gate_direction(members)
        elif rule == "distance":
            out[rule] = _distance(members)
        elif rule == "current direction":
            out[rule] = _current_direction(members)
        elif rule == "interdigitation":
            out[rule] = _interdigitation(members)
        elif rule == "dummies":
            out[rule] = _dummies(members, measured)
        elif rule == "same diffusion lengths":
            out[rule] = _diffusion_lengths(members)
        elif rule == "same metal":
            out[rule], parts[rule] = _same_metal(members, metal)
        elif rule == "common centroid":
            out[rule] = _common_centroid(members)
        elif rule == "dispersion":
            out[rule] = _dispersion(members)
        elif rule == "compactness":
            out[rule], parts[rule] = _compactness(
                group, path, members, measured, related
            )
        elif rule == "same well edges":
            out[rule] = _well_edges(members)
        elif rule == "no unrelated metal":
            out[rule], parts[rule] = _unrelated_metal(members, metal)
        parts.setdefault(rule, {"value": out[rule].value})
    return out, parts


def _related(group: Group, every: Sequence[Group]) -> frozenset[str]:
    """The members of the groups of `group`'s cell that share a member
    with it, but for its own."""
    mine = set(group.members)
    return (
        frozenset(
            member
            for other in every
            if other.path == group.path and set(other.members) & mine
            for member in other.members
        )
        - mine
    )


def _meets(rules: Sequence[verification_pb2.MatchingRule], level: str) -> str:
    """The highest level up to `level` whose rules all pass, or "none"."""
    passed = {r.rule: r.passed for r in rules}
    meets = "none"
    if level == "custom":
        return "custom" if all(passed.values()) else "none"
    for candidate in LEVELS:
        if all(passed.get(rule, False) for rule in _rules(candidate)):
            meets = candidate
        else:
            break
    return meets


def report(
    cell: Cell,
    package: circuit_pb2.Package,
    pdk: str,
    known: Mapping[str, Mapping[str, str]] | None = None,
    tested: Collection[Cell] = (),
    foreign: Mapping[str, str] | None = None,
) -> verification_pb2.MatchingReport:
    """How well finished `cell` meets the levels of its module's matched
    groups and those of the blocks placed in it; `package` has the
    circuit's modules, which the cells are named after. `known` are the
    rules that the groups fall short of on purpose, by group name and rule,
    with why (`known_mismatches`). `tested` are cells that their blocks'
    own matching tests check: a placed block's group falls short of a rule
    in its own right (`inner`) only where the parent places it as one of
    them. `foreign` are the modules that other blocks' code made, by name,
    with whose code each is (`foreign_modules`): a cell of one that isn't
    one of `tested` is listed as `untested`, which fails the test. A sweep
    gives neither `tested` nor `foreign`."""
    out = verification_pb2.MatchingReport(cell=cell.name, pdk=pdk)
    every = groups(cell, package)
    checked = [g for g in every if not _unchecked(g)]
    children = {instance.name: instance.cell for instance in cell.instances}
    drawn = {c.fingerprint() for c in tested}
    if foreign:
        modules = {module.name: module for module in package.modules}
        out.untested.extend(_untested(cell, modules, drawn, foreign))
    # The instances of this cell whose cells a block's own test checks, which
    # hold groups.
    own = {
        head
        for head in {g.path.partition("/")[0] for g in checked if g.path}
        if children[head].fingerprint() in drawn
    }
    measured: dict[str, _Measured] = {}
    try:
        if checked:
            measured[""] = _Measured(cell, package)
        for head in own:
            measured[head] = _Measured(children[head], package)
    except fingers_lib.FingerError as error:
        out.error = str(error)
        return out
    for group in every:
        entry = out.groups.add(
            name=group.name,
            module=group.module.name,
            level=group.level,
            unchecked=_unchecked(group),
        )
        if entry.unchecked:
            continue
        related = _related(group, every)
        rules = group.rules
        results, parts = _measure(measured[""], group.path, group, rules, related)
        head, _, rest = group.path.partition("/")
        failing = [rule for rule in rules if not results[rule].passed]
        if head in own and failing:
            # The rules that fall short here, measured in the cell of the
            # instance that holds the group, by itself: those that fall
            # short there by as much are that cell's, which its own test
            # measures.
            alone, alone_parts = _measure(measured[head], rest, group, failing, related)
            for rule in failing:
                results[rule].inner = not alone[rule].passed and not _adds(
                    parts[rule], alone_parts[rule]
                )
        entry.rules.extend(results[rule] for rule in rules)
        entry.meets = _meets(entry.rules, group.level)
    _known(out, known or {})
    return out


def _adds(here: _Parts, alone: _Parts) -> bool:
    """Whether a placed block's group falls further short of a rule where
    it is placed (`here`) than in the cell that holds it by itself
    (`alone`): whether any quantity that the rule's verdict depends on is
    larger there, beyond rounding."""
    return any(
        value > alone.get(name, 0.0) + ROUNDING * max(1.0, abs(alone.get(name, 0.0)))
        for name, value in here.items()
    )


def _known(
    out: verification_pb2.MatchingReport, known: Mapping[str, Mapping[str, str]]
) -> None:
    """Marks the rules that `known` lists in `out`, and lists the entries
    that name nothing measured."""
    entries = {entry.name: entry for entry in out.groups}
    for name, rules in sorted(known.items()):
        entry = entries.get(normal_name(name))
        if entry is None:
            out.unknown.append(f"{name}: no such group")
            continue
        if entry.unchecked:
            out.unknown.append(f"{name}: not checked, as {entry.unchecked}")
            continue
        measured = {r.rule: r for r in entry.rules}
        for rule, why in sorted(rules.items()):
            if rule not in RULES:
                # The symmetry test's rules don't reach this test (see
                # ledare.bzl), so a rule of neither test's is misspelt.
                out.unknown.append(
                    f"{name}: no rule {rule!r} (see matching.RULES, and "
                    "mirror.RULES for the symmetry test's)"
                )
            elif rule not in measured:
                out.unknown.append(
                    f"{name}: {rule} is not required by this group's intents"
                )
            elif not why.strip():
                # A rule is listed by its reason, which says why to people.
                out.unknown.append(f"{name}: no reason for {rule}")
            else:
                measured[rule].known = why


# --- The report, for people, and the test's verdict --------------------------


def shortfalls(
    group: verification_pb2.MatchingGroup,
) -> list[verification_pb2.MatchingRule]:
    """The rules of `group` that the layout measured falls short of: not a
    placed block's group's that are its cell's own (`inner`), which its
    block's own test reports."""
    return [r for r in group.rules if not r.passed and not r.inner]


def _holder(group: verification_pb2.MatchingGroup) -> str:
    """The instance that holds a placed block's group: "X1" for
    "X1/X3:M1/M2"."""
    return group.name.partition(":")[0].partition("/")[0]


def summary(report: verification_pb2.MatchingReport) -> str:
    """What `report` says, for people: each group's shortfalls, the
    groups that weren't checked, and the cells placed that no test of their
    own draws that another block's code made."""
    untested = "".join(
        "\n"
        + textwrap.fill(
            f"placed as a cell that no test of its own checks: {entry}",
            width=79,
            initial_indent="  ",
            subsequent_indent="    ",
            break_on_hyphens=False,
        )
        for entry in report.untested
    )
    if report.error:
        return (
            f"Matching of {report.cell} on {report.pdk}: its fingers couldn't be "
            f"recognised:\n{report.error}{untested}"
        )
    if not report.groups:
        return (
            f"{report.cell} has no geometric matching intents, so nothing to "
            f"measure{untested}"
        )
    checked = [g for g in report.groups if not g.unchecked]
    short = [g for g in checked if shortfalls(g)]
    if checked:
        verdict = f"{len(short)} of {len(checked)} groups fall short of their level"
    else:
        verdict = "no group is checked"
    lines = [f"Matching of {report.cell} on {report.pdk}: {verdict}"]
    for g in report.groups:
        head = f"{g.name} ({g.level}): "
        if g.unchecked:
            text = head + f"not checked: {g.unchecked}"
        elif all(r.passed for r in g.rules):
            text = head + (
                "meets its intents" if g.level == "custom" else "meets its level"
            )
        else:
            parts = []
            for r in shortfalls(g):
                part = f"{r.rule}: {r.detail} (limit {_limit(r)})"
                if r.known:
                    part += f", known: {r.known}"
                parts.append(part)
            inner = [r.rule for r in g.rules if not r.passed and r.inner]
            if inner:
                # What they measure, the block's own test prints.
                parts.append(
                    f"as in {_holder(g)}'s cell by itself, which its block's own "
                    f"test checks: {_and(inner)}"
                )
            text = head + f"meets {g.meets}; " + "; ".join(parts)
        # A number keeps its unit on its line.
        text = re.sub(r"(\d) (um|%)", "\\1\xa0\\2", text)
        wrapped = textwrap.fill(
            text,
            width=79,
            initial_indent="  ",
            subsequent_indent="    ",
            break_on_hyphens=False,
        )
        lines.append(wrapped.replace("\xa0", " "))
    return "\n".join(lines) + untested


def _limit(rule: verification_pb2.MatchingRule) -> str:
    return f"{_num(rule.limit)} {rule.unit}" if rule.unit else _num(rule.limit)


def problems(report: verification_pb2.MatchingReport) -> list[str]:
    """Why the matching test fails: a cell placed that another block's code
    made and that no test of its own checks, a rule that falls short that
    `known_mismatches` doesn't list, a listed one that doesn't fall short,
    an entry that names nothing measured; none if it passes."""
    found = [
        f"{entry}, is placed as a cell that no test of its own checks, which only "
        "a module of this block's own code may be: place it as a child's target "
        "draws it, at the child's parameters, with its layout (see the children "
        "test)"
        for entry in report.untested
    ]
    if report.error:
        return [report.error, *found]
    for g in report.groups:
        for r in g.rules:
            if not r.passed and not r.inner and not r.known:
                found.append(
                    f"{g.name} falls short of {r.rule}, which known_mismatches "
                    "doesn't list"
                )
            elif r.known and r.passed:
                found.append(
                    f"{g.name} meets {r.rule}, which known_mismatches lists as a "
                    "shortfall"
                )
            elif r.known and r.inner:
                found.append(
                    f"{g.name} falls short of {r.rule} as much in {_holder(g)}'s "
                    "cell by itself, which its block's own test checks: list it "
                    "there, not in this block's known_mismatches"
                )
    found += [f"known_mismatches: {entry}" for entry in report.unknown]
    return found


# --- The test ----------------------------------------------------------------


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _outputs() -> Path:
    directory = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    return Path(directory) if directory else Path(tempfile.mkdtemp())


def known_mismatches(entries: Sequence[str]) -> dict[str, dict[str, str]]:
    """`--known` arguments, "<group>|<rule>|<why>", by group and rule."""
    known: dict[str, dict[str, str]] = defaultdict(dict)
    for entry in entries:
        group, rule, why = entry.split("|", 2)
        known[group][rule] = why
    return dict(known)


def _generator(spec: str) -> LayoutGenerator[Any]:
    """The layout generator that `spec`, "module:generator", names."""
    module, _, attribute = spec.partition(":")
    generator = getattr(importlib.import_module(module), attribute)
    if not isinstance(generator, LayoutGenerator):
        raise TypeError(f"{spec} is not a layout generator")
    return generator


def _params(generator: LayoutGenerator[Any], rlocation: str) -> Message:
    return parameters.parse(
        _runfile(rlocation).read_text(), generator.schematic.parameters_type, rlocation
    )


def tested_cells(entries: Sequence[str], cell: Cell, pdk: Pdk) -> list[Cell]:
    """The cells placed in `cell`, at any depth, that their blocks' own
    matching tests draw, of those that `--tested` entries name: each a
    block's layout generator and the parameter file it is drawn from on
    `pdk`, "<module:generator>|<rlocation>"."""
    placed = set(cell.cells()) - {cell.name}
    found: list[Cell] = []
    for entry in entries:
        spec, _, rlocation = entry.partition("|")
        generator = _generator(spec)
        params = _params(generator, rlocation)
        # Only a block placed here is drawn: a block's cell is named after
        # its module, which its schematic gives.
        if generator.schematic(params, pdk).name in placed:
            found.append(generator(params, pdk))
    return found


def layout_of(
    generator: LayoutGenerator[Any], params: Message, pdk: Pdk, cells: str = ""
) -> tuple[Cell, Block]:
    """The layout that `generator` draws from `params` on `pdk`, and its
    schematic: read from `cells`, the rlocation of the cells that the
    block's layout action drew, if given; otherwise drawn here."""
    if not cells:
        layout = generator.draw(params, pdk)
        return layout.cell, layout.schematic
    schematic = generator.schematic(params, pdk)
    library = cell_pb2.Library.FromString(_runfile(cells).read_bytes())
    if library.top != schematic.name:
        raise ValueError(
            f"{cells} has the cells of {library.top}, not of the module that "
            f"{generator.name} lays out from these parameters, {schematic.name}"
        )
    return from_library(library), schematic


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Measures a block's layout by its matched groups' rules.",
    )
    parser.add_argument("--layout", required=True, help="module:generator")
    parser.add_argument("--parameters-file", required=True, help="rlocation")
    parser.add_argument("--pdk", required=True)
    parser.add_argument(
        "--cells",
        default="",
        help="rlocation of the cells that the layout action drew, a Library",
    )
    parser.add_argument(
        "--known", action="append", default=[], help="<group>|<rule>|<why>"
    )
    parser.add_argument(
        "--tested", action="append", default=[], help="<module:generator>|<rlocation>"
    )
    parser.add_argument(
        "--other",
        action="append",
        default=[],
        help="<target>|<module:function>|<module>,...",
    )
    # A file of arguments, one a line, is named by its path in the runfiles.
    args = arguments.parse(parser, argv)
    generator = _generator(args.layout)
    params = _params(generator, args.parameters_file)
    pdk = pdk_lib.load(args.pdk)
    cell, schematic = layout_of(generator, params, pdk, args.cells)
    result = report(
        cell,
        schematic.package,
        pdk.name,
        known_mismatches(args.known),
        tested_cells(args.tested, cell, pdk),
        foreign_modules(schematic, [child_lib.other(entry) for entry in args.other]),
    )
    path = _outputs() / "matching_report.textproto"
    path.write_text(text_format.MessageToString(result))
    print(summary(result))
    print(f"Report: {path}")
    found = problems(result)
    if found:
        if result.untested:
            print("\nThe layout fails the matching test:")
        else:
            print("\nThe layout's shortfalls aren't those of known_mismatches:")
        for problem in found:
            print(f"  {problem}")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
