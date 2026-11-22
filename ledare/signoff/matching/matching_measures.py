"""The matching check's measures (matching.py): its tolerances, a cell as
the rules see it (`Measured`), a group's members, and the rules of a group
of transistors, by its fingers, with those that read a group's places
alone, which a group of resistors' or capacitors' units share
(matching_passives.py). In a library of their own, apart from the report
and the action that measure a block's layout with them, so that each file
says one thing; they measure, as the action does, and judge nothing that a
block lists."""

from __future__ import annotations

import itertools
import math
from collections import defaultdict
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, field
from fractions import Fraction
from typing import Literal

from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, Nets, Shape
from ledare.layout.fingers import Finger
from ledare.layout.geometry import Rect, Within, union_area
from ledare.layout.tech import Tech
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.signoff import passive_units
from ledare.signoff.matching import matching_report_pb2
from ledare.signoff.matching.matching_rules import in_words, natural, three_digits
from ledare.signoff.matching.matching_wiring import (
    SAME_WIRING,
    Wiring,
    compared_terminals,
    same_wiring,
)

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
# Of where the members' contacts stand in their sources and drains, nm:
# two steps of both PDKs' 5 nm grid, as the common centroid's, as the rows
# draw every member's contacts alike. A contact at the corner of a region
# at GF180MCU's MP.9 least width, 0.44 um, stands 40 nm from a centred
# one's place, and on sky130A's least diffusion, 0.42 um, about 85 nm.
CONTACTS_NM = 10
# A placed block's group, measured in its parent and in its cell by itself,
# differs only by rounding, the cell being moved and turned, unless the
# parent's shapes change it: by more than this, relative to the value.
ROUNDING = 1e-9

# The layers that are metal over a gate: SKY130's local interconnect, the
# metals, and MIM capacitors' top plates.
METALS = ("li", "m1", "m2", "m3", "m4", "m5", "capm")

# The conductors below the metals that another net's can lie over or under
# a unit, as GF180MCU's MP.10 names them, "metal, poly or salicided
# diffusion": diffusion, taps and poly of a net, as a channel's diffusion
# and a resistor's body have none.
UNDER_METALS = ("diff", "tap", "poly")

# GF180MCU's MP.10, the rule of `NO_UNRELATED_CONDUCTORS`.
NO_UNRELATED = "no unrelated conductors"

# A MIM capacitor's top plate, which "no MIM above" holds the gates from.
MIM = "capm"

# GF180MCU's G.MIM and G.MIMTM, the rule of `NO_MIM_ABOVE`.
NO_MIM = "no MIM above"

# GF180MCU's MP.9, the rule of `NON_MINIMUM_SIZE`.
NON_MINIMUM = "non-minimum size"

# GF180MCU's MP.13, the rule of `SAME_WELL`.
SAME_WELL = "same well"

# GF180MCU's DFM.10, the rule of `SAME_CONTACT_POSITIONS`.
SAME_CONTACTS = "same contact positions"

# The layer of a transistor's diffusion, its source and drain with a net,
# its channel without (cell.proto).
DIFFUSION = "diff"

# Where a unit lies against the n-wells (`Finger.well`, `Unit.well`), with
# the connected n-well that holds it, where one does (`Finger.region`,
# `Unit.region`).
Lying = tuple[Within, int | None]


@dataclass(frozen=True)
class Least:
    """A resistor or capacitor class's least width and length, from the
    descriptor."""

    width: int
    length: int


@dataclass(frozen=True)
class Sizes:
    """What the non-minimum size holds a matched group's fingers to: the
    least width and length of each device class and polarity, by its name
    and `Polarity`, from the descriptor, and the multiple of them that the
    PDK's sign-off file states; and its strips and plates to: those of each
    resistor and capacitor class, by kind and name."""

    multiple: float
    least: Mapping[tuple[str, int], tuple[int, int]]
    passive: Mapping[tuple[passive_units.Kind, str], Least] = field(
        default_factory=dict
    )

    @staticmethod
    def of(pdk: Pdk, answer: signoff_pb2.MatchedSizes) -> Sizes | None:
        """`pdk`'s, by `answer`, its sign-off file's `matching.sizes`; None
        where it doesn't state a multiple, so that the rule isn't held."""
        if answer.WhichOneof("answer") != "least_multiple":
            return None
        least: dict[tuple[str, int], tuple[int, int]] = {}
        for c in pdk.descriptor.device_classes:
            for polarity, cell in (
                (circuit_pb2.NMOS, c.nmos),
                (circuit_pb2.PMOS, c.pmos),
            ):
                if cell.cell:
                    least[c.name, polarity] = (
                        cell.min_finger_width_nm,
                        cell.min_length_nm,
                    )
        passive: dict[tuple[passive_units.Kind, str], Least] = {}
        for r in pdk.descriptor.resistor_classes:
            passive["resistor", r.name] = Least(r.min_width_nm, r.min_length_nm)
        for k in pdk.descriptor.capacitor_classes:
            passive["capacitor", k.name] = Least(k.min_width_nm, k.min_length_nm)
        return Sizes(answer.least_multiple, least, passive)


def is_dummy(m: circuit_pb2.Mosfet) -> bool:
    """Whether `m` is a dummy: its source and drain on one net, so that it
    conducts nothing, and its gate on its bulk, so that it is off."""
    return m.s == m.d and m.g == m.b


class Measured:
    """A cell, as the rules see it: its fingers, its resistors' strips and
    capacitors' plates where the PDK's layout `rules`, which say how they
    are drawn, are given, its metal, the names of its blocks' nets in it,
    and its conductors' drawings, each conductor's by its path in the cell
    (`Shape.scope`, `drawing`), which a group's waivers are read against,
    and, where the PDK's `tech` is given, its nets' wiring
    (matching_wiring.py), which the same wiring reads, its poly meshed at
    `poly`, poly's typical resistance per square, None where the PDK gives
    none."""

    def __init__(
        self,
        cell: Cell,
        package: circuit_pb2.Package,
        rules: pdk_pb2.LayoutRules | None = None,
        tech: Tech | None = None,
        poly: float | None = None,
        contacts: Collection[str] = (),
    ) -> None:
        modules = {module.name: module for module in package.modules}
        self.fingers = fingers_lib.fingers(cell, package)
        self.by_device: dict[tuple[str, str], list[Finger]] = defaultdict(list)
        for f in self.fingers:
            self.by_device[(f.path, f.device)].append(f)
        self.units = (
            passive_units.units(cell, package, rules) if rules is not None else []
        )
        self.units_of: dict[tuple[str, str], list[passive_units.Unit]] = defaultdict(
            list
        )
        for u in self.units:
            self.units_of[(u.path, u.device)].append(u)
        dummies = {
            (module, name)
            for module in {f.module for f in self.fingers}
            for name, m in mosfets(modules[module]).items()
            if is_dummy(m)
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
        self.net = Nets(cell, package).net
        self.metal: dict[str, list[Shape]] = defaultdict(list)
        # The diffusion, taps and poly of a net, which no unrelated
        # conductors holds with the metal.
        self.under: dict[str, list[Shape]] = defaultdict(list)
        # The sources' and drains' diffusion, and the contacts on it, of the
        # cut layers `contacts`, flat.
        self.diffusion: list[Rect] = []
        self.contacts: list[Rect] = []
        for path, shape in cell.flat():
            if shape.layer in METALS:
                self.metal[shape.layer].append(
                    Shape(
                        shape.layer,
                        shape.rect,
                        self.net(path, shape.net),
                        scope=drawing(path, shape.scope),
                    )
                )
            elif shape.layer in UNDER_METALS and shape.net:
                self.under[shape.layer].append(
                    Shape(
                        shape.layer,
                        shape.rect,
                        self.net(path, shape.net),
                        scope=drawing(path, shape.scope),
                    )
                )
            elif shape.layer in contacts:
                self.contacts.append(shape.rect)
            if shape.layer == DIFFUSION and shape.net:
                self.diffusion.append(shape.rect)
        self.wiring = Wiring(cell, package, tech, poly) if tech is not None else None


def drawing(path: str, scope: str) -> str:
    """The path in a cell of the drawing at `scope` of the cell placed at
    `path` in it, as `Cell.flat` names `path`: the cell's own drawing at
    "" and its flattened subcells' at their paths ("first"), a placed
    block's own at its instance's path ("X1"), and the subcells that it
    flattened after that ("X1/first")."""
    return "/".join(part for part in (path, scope) if part)


def mosfets(module: circuit_pb2.Module) -> dict[str, circuit_pb2.Mosfet]:
    return {
        d.name: d.mosfet
        for d in module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }


# --- Measuring ---------------------------------------------------------------


@dataclass(frozen=True)
class Member:
    name: str
    fingers: list[Finger]
    # The nets of its terminals, as the measured cell names them.
    own: frozenset[str]
    # A resistor's strips or a capacitor's plates, where it has no fingers.
    units: Sequence[passive_units.Unit] = ()

    @property
    def rects(self) -> list[Rect]:
        """Its fingers' channels, or its units' bodies: what the rules that
        read places alone measure."""
        return [f.channel for f in self.fingers] + [u.body for u in self.units]

    @property
    def area(self) -> int:
        return sum(r.area for r in self.rects)

    @property
    def centroid(self) -> tuple[float, float]:
        return centroid(self.rects)


@dataclass(frozen=True)
class Words:
    """How a rule's detail names a group's units, their area and what runs
    one way in each: a finger's gate, a strip's current."""

    unit: str
    over: str
    area: str
    runs: str
    runs_plural: str


WORDS = {
    "mosfet": Words("finger", "the gates", "gate area", "gate", "gates"),
    "resistor": Words("strip", "the strips", "area", "strip's current", "currents"),
    "capacitor": Words("plate", "the plates", "area", "plate", "plates"),
}


def centre(r: Rect) -> tuple[float, float]:
    return (r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2


def centroid(rects: Sequence[Rect]) -> tuple[float, float]:
    area = sum(r.area for r in rects)
    return (
        sum(centre(r)[0] * r.area for r in rects) / area,
        sum(centre(r)[1] * r.area for r in rects) / area,
    )


def um(nm: float) -> str:
    return f"{three_digits(nm / 1000)} um"


def of_units(counts: Sequence[tuple[int, str, int]], noun: str = "finger") -> str:
    """Counts of members' units, (count, member, units) each: "2 of M1's 6
    fingers and 4 of M2's 6"."""
    parts = [f"{n} of {name}'s {total}" for n, name, total in counts]
    parts[0] += f" {noun}" if counts[0][2] == 1 else f" {noun}s"
    return in_words(parts)


# The quantities that a rule's verdict depends on, by name, each the worse
# the larger it is: its value, or those that it is the largest of, such as
# each layer's for the same metal. A parent's shapes add to a placed
# block's shortfall if they make any of them larger.
Parts = dict[str, float]


def make_rule(
    rule: str, value: float, limit: float, unit: str, passed: bool, detail: str
) -> matching_report_pb2.MatchingRule:
    return matching_report_pb2.MatchingRule(
        rule=rule, value=value, limit=limit, unit=unit, passed=passed, detail=detail
    )


def _unit_devices(members: Sequence[Member]) -> matching_report_pb2.MatchingRule:
    sizes: dict[tuple[int, int], dict[str, int]] = defaultdict(lambda: defaultdict(int))
    for m in members:
        for f in m.fingers:
            sizes[(f.width, f.length)][m.name] += 1

    def size(key: tuple[int, int]) -> str:
        return f"{three_digits(key[0] / 1000)} x {three_digits(key[1] / 1000)} um"

    if len(sizes) == 1:
        (key,) = sizes
        return make_rule("unit devices", 0, 0, "um", True, f"every finger {size(key)}")
    value = max(
        max(abs(a[0] - b[0]), abs(a[1] - b[1]))
        for a, b in itertools.combinations(sizes, 2)
    )
    described = [
        f"{size(key)} ({in_words([f'{n} of {name}' for name, n in counts.items()])})"
        for key, counts in sorted(sizes.items(), reverse=True)
    ]
    detail = f"fingers of {len(sizes)} sizes, W x L: {'; '.join(described)}"
    return make_rule("unit devices", value / 1000, 0, "um", False, detail)


def gate_direction(
    directions: Sequence[tuple[str, Sequence[str]]], words: Words = WORDS["mosfet"]
) -> matching_report_pb2.MatchingRule:
    """Every unit one way, by each member's units' directions, a finger's
    gate's or a strip's current's; its value the number of units that run
    the less usual way."""
    counts: dict[str, dict[str, int]] = defaultdict(lambda: defaultdict(int))
    for name, ways in directions:
        for way in ways:
            counts[way][name] += 1
    if len(counts) == 1:
        (direction,) = counts
        detail = f"every {words.runs} along {direction}"
        return make_rule("gate direction", 0, 0, "", True, detail)
    fewer = min(sum(c.values()) for c in counts.values())
    described = [
        f"along {d}: {in_words([f'{n} of {name}' for name, n in c.items()])}"
        for d, c in sorted(counts.items(), reverse=True)
    ]
    detail = f"{words.runs_plural} {'; '.join(described)}"
    return make_rule("gate direction", fewer, 0, "", False, detail)


def same_well(
    wells: Sequence[tuple[str, Sequence[Lying]]], words: Words = WORDS["mosfet"]
) -> matching_report_pb2.MatchingRule:
    """Every unit in one connected n-well, or every one in none, none
    across a well's edge, by where each member's units lie, a finger's
    channel or a strip's body; its value the number of units that don't
    lie where most of the group's do: in another n-well than the commonest,
    out of every well, or across an edge."""
    counts: dict[Lying, dict[str, int]] = defaultdict(lambda: defaultdict(int))
    for name, lying in wells:
        for where in lying:
            counts[where][name] += 1

    def size(key: Lying) -> int:
        return sum(counts[key].values())

    def counted(key: Lying) -> str:
        return in_words([f"{n} of {name}" for name, n in counts[key].items()])

    if len(counts) == 1 and ("across", None) not in counts:
        ((where, _),) = counts
        held = "in one n-well" if where == "in" else "in no n-well"
        return make_rule(SAME_WELL, 0, 0, "", True, f"every {words.unit} {held}")
    total = sum(size(key) for key in counts)
    most = max((size(key) for key in counts if key[0] != "across"), default=0)
    held = sorted(
        (key for key in counts if key[0] == "in"), key=lambda k: (-size(k), k[1])
    )
    described = []
    if len(held) == 1:
        described.append(f"in an n-well: {counted(held[0])}")
    elif held:
        parts = [
            f"{size(key)} in {'one' if k == 0 else 'another'} ({counted(key)})"
            for k, key in enumerate(held)
        ]
        described.append(f"in {len(held)} n-wells: {', '.join(parts)}")
    for key, label in (
        (("out", None), "in no n-well"),
        (("across", None), "across an n-well's edge"),
    ):
        if key in counts:
            described.append(f"{label}: {counted(key)}")
    detail = f"{words.unit}s {'; '.join(described)}"
    return make_rule(SAME_WELL, total - most, 0, "", False, detail)


# Where a side's contacts stand, the quantities that the same contact
# positions compares, each with how a detail names it: their number,
# which must be equal, and their places, within CONTACTS_NM.
_CONTACT_COUNT = ("contacts", "number of contacts")
_CONTACT_PLACES = (
    ("offset", "offset of the contacts from the middle of the gate's width"),
    ("widest", "widest stretch along the gate without a contact"),
    ("nearest", "distance from the gate to the nearest contact"),
    ("farthest", "distance from the gate to the farthest contact"),
)

# A side of a channel by the terminal that its diffusion is: a finger's
# source or drain, or either where they are one net.
Role = Literal["source", "drain", "source or drain"]


def _on_side(channel: Rect, r: Rect, direction: str, first: bool) -> bool:
    """Whether `r` touches `channel` on its first side, left of a gate along
    y or below one along x, or on its other, along the gate's width."""
    if direction == "y":
        if not (r.y0 < channel.y1 and channel.y0 < r.y1):
            return False
        return r.x1 == channel.x0 if first else r.x0 == channel.x1
    if not (r.x0 < channel.x1 and channel.x0 < r.x1):
        return False
    return r.y1 == channel.y0 if first else r.y0 == channel.y1


def contact_places(
    f: Finger, measured: Measured
) -> list[tuple[Role, dict[str, float]]]:
    """Where the contacts stand in `f`'s source and drain, each side of its
    channel that diffusion with a net touches, by its role: their number;
    over the gate's width, how far the middle of their span along the gate
    stands from its middle, and the widest stretch of the width that none
    of them reaches; and across it, the nearest one's distance from the
    gate and the farthest one's, so that a column more or less, beyond the
    nearest, tells. A side without a contact has no contacts, an offset of
    0, its whole width without one and its region's length across as both
    distances, as though one stood at its far end."""
    along_y = f.direction == "y"
    ch = f.channel
    low, high = (ch.y0, ch.y1) if along_y else (ch.x0, ch.x1)
    places: list[tuple[Role, dict[str, float]]] = []
    for first in (True, False):
        regions = [r for r in measured.diffusion if _on_side(ch, r, f.direction, first)]
        if not regions:
            continue
        side = (
            ("left" if first else "right")
            if along_y
            else ("bottom" if first else "top")
        )
        role: Role = (
            "source or drain"
            if f.source is None
            else "source"
            if f.source == side
            else "drain"
        )
        on = [c for c in measured.contacts if any(c.overlaps(r) for r in regions)]
        if not on:
            far = max(r.width if along_y else r.height for r in regions)
            places.append(
                (
                    role,
                    {
                        "contacts": 0,
                        "offset": 0,
                        "widest": high - low,
                        "nearest": far,
                        "farthest": far,
                    },
                )
            )
            continue
        spans = sorted((c.y0, c.y1) if along_y else (c.x0, c.x1) for c in on)
        middle = (spans[0][0] + max(b for _, b in spans)) / 2
        widest, reached = 0, low
        for a, b in spans:
            widest = max(widest, min(a, high) - reached)
            reached = max(reached, min(b, high))
        widest = max(widest, high - reached)
        if along_y:
            gaps = [ch.x0 - c.x1 if first else c.x0 - ch.x1 for c in on]
        else:
            gaps = [ch.y0 - c.y1 if first else c.y0 - ch.y1 for c in on]
        places.append(
            (
                role,
                {
                    "contacts": len(on),
                    "offset": abs(middle - (low + high) / 2),
                    "widest": widest,
                    "nearest": min(gaps),
                    "farthest": max(gaps),
                },
            )
        )
    return places


def _distributions_apart(
    values: Mapping[str, Sequence[float]],
) -> tuple[float, dict[str, float]]:
    """How far apart the members' distributions of `values` are, per unit:
    the largest difference between their quantile functions, each a
    member's values sorted, a value standing for its share, compared on
    every interval between the breakpoints of any of them, so that a share
    of one member's that another's lacks tells, whatever their numbers;
    with each member's value where it is largest."""
    ordered = {name: sorted(v) for name, v in values.items()}
    points = sorted(
        {Fraction(i, len(v)) for v in ordered.values() for i in range(1, len(v) + 1)}
    )
    worst = -1.0
    at: dict[str, float] = {}
    lower = Fraction(0)
    for point in points:
        middle = (lower + point) / 2
        here = {name: v[math.ceil(middle * len(v)) - 1] for name, v in ordered.items()}
        apart = max(here.values()) - min(here.values())
        if apart > worst:
            worst, at = apart, here
        lower = point
    return worst, at


def _plural(role: Role) -> str:
    """How a detail names a role's sides."""
    return {
        "source": "sources",
        "drain": "drains",
        "source or drain": "sources or drains",
    }[role]


def same_contact_positions(
    members: Sequence[Member], measured: Measured
) -> matching_report_pb2.MatchingRule:
    """Every member's contacts standing alike in its sources and drains,
    as GF180MCU's DFM.10 asks of identical devices, one with a contact at
    its diffusion's corner having "higher drain resistance": each member's
    sides' places (`contact_places`), its sources' apart from its
    drains', compared with every other member's sides of the role as
    distributions, per unit (`_distributions_apart`), so that a ratioed
    group is compared as one of one size and one side's corner contact
    among many stands out.
    Their numbers of contacts must be equal; its value the largest
    difference of their places, of any quantity, which must be at most
    CONTACTS_NM."""
    by_role: dict[Role, dict[str, list[dict[str, float]]]] = defaultdict(
        lambda: defaultdict(list)
    )
    for m in members:
        for f in m.fingers:
            for role, place in contact_places(f, measured):
                by_role[role][m.name].append(place)
    compared = {role: sides for role, sides in by_role.items() if len(sides) >= 2}
    if not compared:
        return make_rule(
            SAME_CONTACTS,
            0,
            CONTACTS_NM / 1000,
            "um",
            True,
            "fewer than two members have a source or drain beside a gate",
        )
    counted: tuple[float, str, str, dict[str, float]] = (0.0, "", "", {})
    spread: tuple[float, str, str, dict[str, float]] = (-1.0, "", "", {})
    for role in sorted(compared):
        sides = compared[role]
        for quantity, words in (_CONTACT_COUNT, *_CONTACT_PLACES):
            apart, at = _distributions_apart(
                {name: [p[quantity] for p in places] for name, places in sides.items()}
            )
            found = (apart, _plural(role), words, at)
            if quantity == _CONTACT_COUNT[0]:
                if apart > counted[0]:
                    counted = found
            elif apart > spread[0]:
                spread = found
    value = spread[0]
    passed = counted[0] == 0 and value <= CONTACTS_NM

    def difference(
        found: tuple[float, str, str, dict[str, float]], show: Callable[[float], str]
    ) -> str:
        _, sides, words, at = found
        most = min(at, key=lambda name: (-at[name], natural(name)))
        least = min(at, key=lambda name: (at[name], natural(name)))
        return (
            f"{sides}' {words}: {most}'s {show(at[most])} where {least}'s is "
            f"{show(at[least])}"
        )

    if counted[0]:
        detail = difference(counted, lambda n: f"{n:g}")
    elif not passed:
        detail = f"{difference(spread, um)}, {um(value)} apart"
    else:
        detail = (
            "every member's contacts stand alike in its sources and drains, "
            f"within {um(value)}"
        )
    return make_rule(
        SAME_CONTACTS, value / 1000, CONTACTS_NM / 1000, "um", passed, detail
    )


def distance(
    members: Sequence[Member], words: Words = WORDS["mosfet"]
) -> matching_report_pb2.MatchingRule:
    gaps = {
        (a.name, b.name): min(ra.distance(rb) for ra in a.rects for rb in b.rects)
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
        detail = f"their nearest {words.unit}s {um(link)} apart"
    else:
        detail = (
            f"linked by nearest {words.unit}s at most {um(link)} apart "
            f"({linked[0]} and {linked[1]})"
        )
    return make_rule(
        "distance", link / 1000, DISTANCE_NM / 1000, "um", link <= DISTANCE_NM, detail
    )


def _current_direction(members: Sequence[Member]) -> matching_report_pb2.MatchingRule:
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
        detail = (
            f"sources {side}: {of_units(counts)}, {three_digits(spread * 100)} % apart"
        )
    else:
        detail = "every member's source and drain are one net"
    return make_rule("current direction", spread * 100, 0, "%", spread < 1e-9, detail)


def _apart(members: Sequence[Member]) -> tuple[float, float]:
    """The largest distance between two members' centroids along x and
    along y, nm."""
    cs = [m.centroid for m in members]
    return (
        max(c[0] for c in cs) - min(c[0] for c in cs),
        max(c[1] for c in cs) - min(c[1] for c in cs),
    )


def interdigitation(members: Sequence[Member]) -> matching_report_pb2.MatchingRule:
    every = [r for m in members for r in m.rects]
    xs = [centre(r)[0] for r in every]
    ys = [centre(r)[1] for r in every]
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
            f"centroids {um(apart[k])} apart along {axis}, "
            f"{fractions[k]:.2f} of the group's extent there ({um(extent[k])})"
        )
    value = fractions[k]
    return make_rule(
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
    members: Sequence[Member], measured: Measured
) -> matching_report_pb2.MatchingRule:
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
        detail = "at a diffusion's end: " + of_units(
            [(ends[m.name], m.name, len(m.fingers)) for m in members if ends[m.name]]
        )
    return make_rule("dummies", count, 0, "", count == 0, detail)


def _lod(f: Finger) -> float:
    """BSIM4's 1/(SA + L/2) + 1/(SB + L/2), in 1/um."""
    half = f.length / 2
    return 1000 / (f.sa + half) + 1000 / (f.sb + half)


def _diffusion_lengths(members: Sequence[Member]) -> matching_report_pb2.MatchingRule:
    means = {m.name: sum(_lod(f) for f in m.fingers) / len(m.fingers) for m in members}
    values = list(means.values())
    spread = (max(values) - min(values)) / (sum(values) / len(values))
    detail = (
        "1/(SA + L/2) + 1/(SB + L/2): "
        + in_words([f"{name} {three_digits(v)}" for name, v in means.items()])
        + f" per um, {three_digits(spread * 100)} % apart"
    )
    return make_rule(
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


def _covered(member: Member, shapes: Sequence[Shape]) -> float:
    """The fraction of `member`'s gate area, or its units', under
    `shapes`."""
    area = 0
    for r in member.rects:
        clipped = [c for s in shapes if (c := _clip(s.rect, r)) is not None]
        area += union_area(clipped)
    return area / member.area


def metal_over(members: Sequence[Member], measured: Measured) -> dict[str, list[Shape]]:
    """The metal over the members' array, by layer."""
    box = Rect.bounding(r for m in members for r in m.rects)
    return {
        layer: [s for s in shapes if s.rect.overlaps(box)]
        for layer, shapes in measured.metal.items()
    }


def same_metal(
    members: Sequence[Member],
    metal: Mapping[str, Sequence[Shape]],
    words: Words = WORDS["mosfet"],
    layers: Sequence[str] = METALS,
) -> tuple[matching_report_pb2.MatchingRule, Parts]:
    """The rule, and how far apart the members' fractions are on each of
    `layers`."""
    # The layer whose fractions differ most, or of those that differ alike,
    # the one that covers the most.
    worst, layer_of, fractions = (-1.0, -1.0), "", {}
    spreads: Parts = {}
    for layer in layers:
        over = {m.name: _covered(m, metal.get(layer, [])) for m in members}
        key = (max(over.values()) - min(over.values()), max(over.values()))
        spreads[layer] = key[0] * 100
        if key > worst:
            worst, layer_of, fractions = key, layer, over
    spread, most = worst
    if most == 0:
        detail = f"no metal over {words.over}"
        rule = make_rule("same metal", 0, METAL * 100, "%", True, detail)
        return rule, spreads
    ranked = sorted(fractions.items(), key=lambda item: -item[1])
    parts = [f"{three_digits(v * 100)} % of {name}'s" for name, v in ranked]
    parts[0] += f" {words.area}"
    detail = f"{layer_of} over {in_words(parts)}"
    rule = make_rule(
        "same metal", spread * 100, METAL * 100, "%", spread <= METAL + 1e-12, detail
    )
    return rule, spreads


def no_mim(
    members: Sequence[Member],
    metal: Mapping[str, Sequence[Shape]],
    words: Words = WORDS["mosfet"],
) -> tuple[matching_report_pb2.MatchingRule, Parts]:
    """The rule, and the percentage of each member's gate area under a MIM
    capacitor's top plate."""
    under = {m.name: _covered(m, metal.get(MIM, [])) for m in members}
    worst = max(under.values())
    if worst == 0:
        detail = f"no MIM over {words.over}"
    else:
        ranked = sorted(under.items(), key=lambda item: -item[1])
        parts = [f"{three_digits(v * 100)} % of {name}'s" for name, v in ranked if v]
        parts[0] += f" {words.area}"
        detail = f"a MIM's top plate ({MIM}) over {in_words(parts)}"
    rule = make_rule(NO_MIM, worst * 100, 0, "%", worst == 0, detail)
    return rule, {name: fraction * 100 for name, fraction in under.items()}


def _non_minimum(
    members: Sequence[Member],
    mosfets: Mapping[str, circuit_pb2.Mosfet],
    sizes: Sizes,
) -> matching_report_pb2.MatchingRule:
    """The rule: every finger's width and length against the multiple of
    its class's least; its value the least ratio of a finger's to its
    class's least, which must reach the multiple."""
    worst: tuple[float, str, str, int, int] | None = None
    short: dict[str, tuple[float, str, int, int]] = {}
    for m in members:
        mosfet = mosfets[m.name]
        least_w, least_l = sizes.least[mosfet.device_class, mosfet.polarity]
        for f in m.fingers:
            for what, size, least in (
                ("L", f.length, least_l),
                ("W", f.width, least_w),
            ):
                ratio = size / least
                if worst is None or ratio < worst[0]:
                    worst = (ratio, m.name, what, size, least)
                if ratio < sizes.multiple and (
                    m.name not in short or ratio < short[m.name][0]
                ):
                    short[m.name] = (ratio, what, size, least)
    assert worst is not None
    ratio, name, what, size, least = worst
    if not short:
        detail = (
            f"every finger's L and W at least {sizes.multiple:g} times its "
            f"class's least: the nearest, {name}'s {what} {um(size)}, "
            f"{ratio:.2f} times {um(least)}"
        )
    else:
        alike: dict[tuple[float, str, int, int], list[str]] = defaultdict(list)
        for name, shortest in sorted(short.items(), key=lambda item: natural(item[0])):
            alike[shortest].append(name)
        parts = [
            f"the {what} of {in_words(names)}, {um(size)}, {r:.2f} times the "
            f"least, {um(lst)}"
            for (r, what, size, lst), names in alike.items()
        ]
        detail = f"{'; '.join(parts)}: below {sizes.multiple:g} times"
    return make_rule(NON_MINIMUM, ratio, sizes.multiple, "", not short, detail)


def common_centroid(members: Sequence[Member]) -> matching_report_pb2.MatchingRule:
    apart = _apart(members)
    k = 0 if apart[0] >= apart[1] else 1
    detail = f"centroids {um(apart[k])} apart along {'xy'[k]}"
    return make_rule(
        "common centroid",
        apart[k] / 1000,
        CENTROID_NM / 1000,
        "um",
        apart[k] <= CENTROID_NM,
        detail,
    )


def dispersion(members: Sequence[Member]) -> matching_report_pb2.MatchingRule:
    every = [r for m in members for r in m.rects]
    gx, gy = centroid(every)
    total = sum(r.area for r in every)
    scale = (
        sum(
            ((centre(r)[0] - gx) ** 2 + (centre(r)[1] - gy) ** 2) * r.area
            for r in every
        )
        / total
    )
    moments: dict[str, tuple[float, float]] = {}
    for m in members:
        moments[m.name] = (
            sum((centre(r)[0] - gx) ** 2 * r.area for r in m.rects) / m.area,
            sum((centre(r)[1] - gy) ** 2 * r.area for r in m.rects) / m.area,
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
        + in_words(
            [f"{name} {three_digits(v[k] / 1e6)}" for name, v in moments.items()]
        )
        + f" um^2, {three_digits(value * 100)} % of the group's mean squared distance "
        f"from its centroid ({three_digits(scale / 1e6)} um^2)"
    )
    return make_rule(
        "dispersion", value * 100, DISPERSION * 100, "%", value <= DISPERSION, detail
    )


def gaps(units: Sequence[tuple[str, Rect]]) -> tuple[int, int]:
    """The widest gap between neighbouring `units` in a row, and between
    neighbouring rows, each unit by the way it runs ("y" for a gate along y
    or a strip's current along y, side by side along x; a plate as "y") and
    where it is: a row is the units of one way and one extent across it."""
    rows: dict[tuple[str, int, int], list[tuple[int, int]]] = defaultdict(list)
    for way, c in units:
        if way == "y":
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
    return in_row, between


def compactness(
    path: str,
    members: Sequence[Member],
    allowed: frozenset[str],
    measured: Measured,
) -> tuple[matching_report_pb2.MatchingRule, Parts]:
    """The rule, and its widest gap and how many other devices have
    fingers, strips or plates in the group's array (MP.11 asks it of every
    device); `allowed` are the group's members and those of the groups
    that share a member with it, of the cell placed at `path`."""
    box = Rect.bounding(r for m in members for r in m.rects)

    def inside(rect: Rect) -> bool:
        x, y = centre(rect)
        return box.x0 <= x <= box.x1 and box.y0 <= y <= box.y1

    fingers = sorted(
        {
            f.name
            for f in measured.fingers
            if inside(f.channel)
            and not (f.path == path and f.device in allowed)
            and (f.path, f.device) not in measured.dummies
        }
    )
    others: dict[str, list[str]] = defaultdict(list)
    for u in measured.units:
        if (
            inside(u.body)
            and not (u.path == path and u.device in allowed)
            and not u.dummy
        ):
            noun = WORDS[u.kind].unit
            if u.name not in others[noun]:
                others[noun].append(u.name)
    arrayed = [
        (f.direction, f.channel)
        for f in measured.fingers
        if f.path == path and f.device in allowed and inside(f.channel)
    ] + [
        (u.direction or "y", u.body)
        for u in measured.units
        if u.path == path and u.device in allowed and inside(u.body)
    ]
    in_row, between = gaps(arrayed)
    gap = max(in_row, between)
    count = len(fingers) + sum(len(names) for names in others.values())
    passed = not count and gap <= GAP_NM
    widest = f"its widest gaps {um(in_row)} in a row and {um(between)} between rows"
    if count:
        what = [f"{in_words(fingers)}'s fingers"] if fingers else []
        what += [
            f"{in_words(sorted(names, key=natural))}'s {noun}s"
            for noun, names in sorted(others.items())
        ]
        detail = f"{in_words(what)} in the group's array; {widest}"
    else:
        detail = f"nothing else in the group's array; {widest}"
    rule = make_rule("compactness", gap / 1000, GAP_NM / 1000, "um", passed, detail)
    return rule, {"gap": gap / 1000, "others": count}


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


def _well_edges(members: Sequence[Member]) -> matching_report_pb2.MatchingRule:
    sums = {
        m.name: sum(_well_sum(f) for f in m.fingers) / len(m.fingers) for m in members
    }
    largest = max(sums.values())
    spread = largest - min(sums.values())
    limit = WELL_EDGES + WELL_EDGES_OF_LARGEST * largest
    if largest == 0:
        detail = "no n-well edge within 20 um of the gates"
    else:
        detail = "sums over the n-wells' edges of (1 um / d)^2: " + in_words(
            [f"{name} {three_digits(v)}" for name, v in sums.items()]
        )
    return make_rule("same well edges", spread, limit, "", spread <= limit, detail)


def conductors_at(
    members: Sequence[Member], measured: Measured
) -> dict[str, list[Shape]]:
    """The conductors over and under the members' array, by layer: its
    metal (`metal_over`), and the diffusion, taps and poly of a net."""
    box = Rect.bounding(r for m in members for r in m.rects)
    found = metal_over(members, measured)
    for layer, shapes in measured.under.items():
        found[layer] = [s for s in shapes if s.rect.overlaps(box)]
    return found


def _above(member: Member, layer: str) -> bool:
    """Whether a conductor on `layer` lies above `member`'s units: every
    one but diffusion and taps above a finger's channel or a strip, which
    lie in the field beside them or under them, and those above a top
    plate (`Unit.over`) above a plate."""
    for u in member.units:
        if u.over is not None:
            return layer in u.over
    return layer not in ("diff", "tap")


def unrelated_conductors(
    members: Sequence[Member],
    conductors: Mapping[str, Sequence[Shape]],
    words: Words = WORDS["mosfet"],
) -> tuple[matching_report_pb2.MatchingRule, Parts]:
    """The rule, and the percentage of each member's gate area, or its
    units', over or under other nets' conductors, `conductors` by layer;
    the rule with each drawing's share (`MatchingRule.crossings`), the
    largest of any member's area that the drawing's own conductors cover,
    so that a waiver is read against its own drawing's conductors alone."""
    fractions: dict[str, float] = {}
    shares: dict[str, float] = defaultdict(float)
    for m in members:
        foreign = [
            s for shapes in conductors.values() for s in shapes if s.net not in m.own
        ]
        fractions[m.name] = _covered(m, foreign)
        for scope in {s.scope for s in foreign}:
            share = _covered(m, [s for s in foreign if s.scope == scope])
            shares[scope] = max(shares[scope], share)
    worst = max(fractions.values())
    if worst == 0:
        detail = f"no other nets' conductors over or under {words.over}"
    else:
        # Each member that has any, the most first, with the nets over or
        # under it: a pair's halves under different nets couple to them
        # unalike.
        parts = []
        for m in sorted(members, key=lambda m: -fractions[m.name]):
            if fractions[m.name] == 0:
                continue
            nets: dict[str, set[str]] = defaultdict(set)
            for layer in (*UNDER_METALS, *METALS):
                for s in conductors.get(layer, []):
                    if s.net not in m.own and any(s.rect.overlaps(r) for r in m.rects):
                        nets[layer].add(s.net or "no net")
            sides = [
                f"{side} "
                + in_words(
                    [
                        f"{layer} of {in_words(sorted(n))}"
                        for layer, n in nets.items()
                        if _above(m, layer) == above
                    ]
                )
                for side, above in (("under", True), ("over", False))
                if any(_above(m, layer) == above for layer in nets)
            ]
            area = "" if parts else f" {words.area}"
            share = three_digits(fractions[m.name] * 100)
            parts.append(f"{share} % of {m.name}'s{area} {' and '.join(sides)}")
        # The parts have lists of their own, so a comma before the last.
        detail = ", ".join(parts[:-1]) + ", and " + parts[-1] if parts[1:] else parts[0]
    rule = make_rule(
        NO_UNRELATED,
        worst * 100,
        METAL * 100,
        "%",
        worst <= METAL + 1e-12,
        detail,
    )
    rule.crossings.extend(
        matching_report_pb2.MatchingCrossing(drawing=scope, percent=share * 100)
        for scope, share in sorted(shares.items())
        if share > 0
    )
    return rule, {name: fraction * 100 for name, fraction in fractions.items()}


def measure(
    measured: Measured,
    path: str,
    module: circuit_pb2.Module,
    names: Sequence[str],
    rules: Sequence[str],
    related: frozenset[str],
    sizes: Sizes | None = None,
) -> tuple[dict[str, matching_report_pb2.MatchingRule], dict[str, Parts]]:
    """`rules` of the group of transistors `names` of `module`, of the cell
    placed at `path` in `measured`, and the quantities that each one's
    verdict depends on; the non-minimum size by `sizes`, which a group that
    asks for it has; `related` the members of the groups that share a
    member with it."""
    devices = mosfets(module)
    members = [
        Member(
            name,
            measured.by_device[(path, name)],
            frozenset(
                measured.net(path, net)
                for net in (
                    devices[name].d,
                    devices[name].g,
                    devices[name].s,
                    devices[name].b,
                )
            ),
        )
        for name in names
    ]
    metal = metal_over(members, measured) if {"same metal", NO_MIM} & set(rules) else {}
    out: dict[str, matching_report_pb2.MatchingRule] = {}
    parts: dict[str, Parts] = {}
    for rule in rules:
        if rule == "unit devices":
            out[rule] = _unit_devices(members)
        elif rule == "gate direction":
            out[rule] = gate_direction(
                [(m.name, [f.direction for f in m.fingers]) for m in members]
            )
        elif rule == "distance":
            out[rule] = distance(members)
        elif rule == SAME_WELL:
            out[rule] = same_well(
                [(m.name, [(f.well, f.region) for f in m.fingers]) for m in members]
            )
        elif rule == SAME_CONTACTS:
            out[rule] = same_contact_positions(members, measured)
        elif rule == "current direction":
            out[rule] = _current_direction(members)
        elif rule == "interdigitation":
            out[rule] = interdigitation(members)
        elif rule == "dummies":
            out[rule] = _dummies(members, measured)
        elif rule == "same diffusion lengths":
            out[rule] = _diffusion_lengths(members)
        elif rule == "same metal":
            out[rule], parts[rule] = same_metal(members, metal)
        elif rule == NO_MIM:
            out[rule], parts[rule] = no_mim(members, metal)
        elif rule == NON_MINIMUM:
            assert sizes is not None
            out[rule] = _non_minimum(members, devices, sizes)
        elif rule == "common centroid":
            out[rule] = common_centroid(members)
        elif rule == "dispersion":
            out[rule] = dispersion(members)
        elif rule == "compactness":
            allowed = frozenset(names) | related
            out[rule], parts[rule] = compactness(path, members, allowed, measured)
        elif rule == "same well edges":
            out[rule] = _well_edges(members)
        elif rule == NO_UNRELATED:
            out[rule], parts[rule] = unrelated_conductors(
                members, conductors_at(members, measured)
            )
        elif rule == SAME_WIRING:
            assert measured.wiring is not None
            out[rule], parts[rule] = same_wiring(
                measured.wiring,
                path,
                {
                    name: {
                        t: getattr(devices[name], t)
                        for t in compared_terminals("mosfet")
                    }
                    for name in names
                },
                lambda net: measured.net(path, net),
                "finger",
            )
        parts.setdefault(rule, {"value": out[rule].value})
    return out, parts
