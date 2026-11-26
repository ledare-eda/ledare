"""The matching check's measures (matching.py): its tolerances, a cell as
the rules see it (`Measured`), a group's members, and the rules of a group
of transistors, by its fingers, which the crate `matching_measures`
measures (matching_measures.rs, through matching's extension `_matching`),
with those that read a group's places alone, which a group of resistors'
or capacitors' units share (matching_passives.py) and which are this
file's until they are the crate's too (proposals/layout_in_rust.md, step
15h). The cell is read here, as before, and handed to the crate once, as
plain data (`Measured.crossed`); the same wiring stays matching_wiring.py's.
In a library of their own, apart from the report and the action that
measure a block's layout with them, so that each file says one thing; they
measure, as the action does, and judge nothing that a block lists."""

from __future__ import annotations

import itertools
from collections import defaultdict
from collections.abc import Collection, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass, field

from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, Nets, Shape
from ledare.layout.fingers import Finger
from ledare.layout.geometry import Rect, Within, union_area
from ledare.layout.tech import Tech
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.signoff import passive_units
from ledare.signoff.cell_tree import rect
from ledare.signoff.matching import _matching, matching_report_pb2, matching_rules
from ledare.signoff.matching.matching_rules import in_words, natural, three_digits
from ledare.signoff.matching.matching_wiring import (
    SAME_WIRING,
    Wiring,
    compared_terminals,
    same_wiring,
)

# The tolerances, from proposals/done/matching.md's measurements: each between
# what the arrangements that do what its rule is for measure and what those
# that don't measure. Those of the rules that the passives' groups share,
# which matching_measures.rs holds too; the transistors' own are its alone.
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
# Of the gate area.
METAL = 0.01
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


# A rectangle as the crate takes it (`cell_tree.rect`).
Box = tuple[int, int, int, int]

# The rules of a group of transistors that read each part of the cell
# beyond its fingers, which crosses to the crate only for a cell whose
# groups ask for one of them: the metal, the conductors under it, the
# sources' and drains' diffusion and contacts, the n-wells' edges near each
# channel, and the passives' units.
READS_METAL = frozenset({"same metal", NO_MIM, NO_UNRELATED})
READS_UNDER = frozenset({NO_UNRELATED})
READS_CONTACTS = frozenset({SAME_CONTACTS})
READS_WELLS = frozenset({"same well edges"})
READS_UNITS = frozenset({"compactness"})


class Measured:
    """A cell, as the rules see it: its fingers, its resistors' strips and
    capacitors' plates where the PDK's layout `rules`, which say how they
    are drawn, are given, its metal, the names of its blocks' nets in it,
    and its conductors' drawings, each conductor's by its path in the cell
    (`Shape.scope`, `drawing`), which a group's waivers are read against,
    and, where the PDK's `tech` is given, its nets' wiring
    (matching_wiring.py), which the same wiring reads, its poly meshed at
    `poly`, poly's typical resistance per square, None where the PDK gives
    none.

    The cell is read once, here, and handed to the crate as it is read
    (`crossed`), as plain data, which a Rust reading of the cell will build
    in its place (proposals/layout_in_rust.md, step 16g): its fingers, each
    with whether it is a dummy, and of the rest only what `reads`, the
    rules of the cell's groups of transistors, read (`READS_METAL`, ...).
    Where `places`, it keeps the same as Python's lists too, for the rules
    that read places alone, which the passives' groups read here until
    they are the crate's; a cell without a group of passives needs none,
    and keeps no second copy. `release` drops both after the cell's last
    group."""

    def __init__(
        self,
        cell: Cell,
        package: circuit_pb2.Package,
        rules: pdk_pb2.LayoutRules | None = None,
        tech: Tech | None = None,
        poly: float | None = None,
        contacts: Collection[str] = (),
        reads: Collection[str] = matching_rules.RULES,
        places: bool = True,
    ) -> None:
        modules = {module.name: module for module in package.modules}
        fingers = fingers_lib.fingers(cell, package)
        units = passive_units.units(cell, package, rules) if rules is not None else []
        dummies = {
            (module, name)
            for module in {f.module for f in fingers}
            for name, m in mosfets(modules[module]).items()
            if is_dummy(m)
        }
        # The schematic's dummies and those that the cells report (the rows'
        # at their ends), which compactness lets into an array.
        self.dummies = {
            (f.path, f.device)
            for f in fingers
            if f.dummy or (f.module, f.device) in dummies
        }
        # Each placed cell's nets as this cell names them: a block's ports
        # by the nets they are connected to, its other nets by their path.
        self.net = Nets(cell, package).net
        self.fingers: list[Finger] = []
        self.units: list[passive_units.Unit] = []
        self.by_device: dict[tuple[str, str], list[Finger]] = defaultdict(list)
        self.units_of: dict[tuple[str, str], list[passive_units.Unit]] = defaultdict(
            list
        )
        self.metal: dict[str, list[Shape]] = defaultdict(list)
        # The diffusion, taps and poly of a net, which no unrelated
        # conductors holds with the metal.
        self.under: dict[str, list[Shape]] = defaultdict(list)
        # The sources' and drains' diffusion, and the contacts on it, of the
        # cut layers `contacts`, flat.
        self.diffusion: list[Rect] = []
        self.contacts: list[Rect] = []
        if places:
            self.fingers = fingers
            self.units = units
            for f in fingers:
                self.by_device[(f.path, f.device)].append(f)
            for u in units:
                self.units_of[(u.path, u.device)].append(u)
        asked = frozenset(reads)
        metal = places or bool(asked & READS_METAL)
        under = places or bool(asked & READS_UNDER)
        cuts = places or bool(asked & READS_CONTACTS)
        wells = bool(asked & READS_WELLS)

        def flat() -> Iterator[tuple[int, str, Box, str, str]]:
            """The shapes that the crate reads, as they are read, kept
            where `places`: (kind, layer, rectangle, net, drawing), the kind
            0 for metal, 1 for a conductor under it, 2 for diffusion, 3 for
            a contact."""
            for path, shape in cell.flat():
                if shape.layer in METALS:
                    if metal:
                        net = self.net(path, shape.net)
                        scope = drawing(path, shape.scope)
                        if places:
                            self.metal[shape.layer].append(
                                Shape(shape.layer, shape.rect, net, scope=scope)
                            )
                        yield 0, shape.layer, rect(shape.rect), net, scope
                elif shape.layer in UNDER_METALS and shape.net:
                    if under:
                        net = self.net(path, shape.net)
                        scope = drawing(path, shape.scope)
                        if places:
                            self.under[shape.layer].append(
                                Shape(shape.layer, shape.rect, net, scope=scope)
                            )
                        yield 1, shape.layer, rect(shape.rect), net, scope
                elif shape.layer in contacts and cuts:
                    if places:
                        self.contacts.append(shape.rect)
                    yield 3, shape.layer, rect(shape.rect), "", ""
                if shape.layer == DIFFUSION and shape.net and cuts:
                    if places:
                        self.diffusion.append(shape.rect)
                    yield 2, shape.layer, rect(shape.rect), "", ""

        self.wiring = Wiring(cell, package, tech, poly) if tech is not None else None
        # Crossed last, after the reading that the Python did, which raises
        # first where it raises.
        self.crossed: _matching.Measured | None = crossing(
            fingers,
            units if places or asked & READS_UNITS else (),
            flat(),
            self.dummies,
            wells,
        )

    def release(self) -> None:
        """Drops what the cell's groups read, the crate's copy and the
        Python's, after its last group."""
        self.crossed = None
        self.fingers, self.units = [], []
        self.by_device.clear()
        self.units_of.clear()
        self.metal.clear()
        self.under.clear()
        self.diffusion, self.contacts = [], []


def crossing(
    fingers: Iterable[Finger],
    units: Iterable[passive_units.Unit],
    shapes: Iterable[tuple[int, str, Box, str, str]],
    dummies: Collection[tuple[str, str]],
    wells: bool,
) -> _matching.Measured:
    """The crate's cell, each element converted as it is given: `fingers`,
    each with whether `dummies` holds it, its n-wells' edges where `wells`;
    `units`; and `shapes`, (kind, layer, rectangle, net, drawing) each, the
    kind 0 for metal, 1 for a conductor under it, 2 for diffusion and 3 for
    a contact."""
    return _matching.Measured(
        (
            (
                f.path,
                f.device,
                rect(f.channel),
                f.direction,
                f.source,
                rect(f.diffusion),
                (f.well, f.region),
                [(e.x0, e.y0, e.x1, e.y1) for e in f.wells] if wells else [],
                (f.path, f.device) in dummies,
            )
            for f in fingers
        ),
        ((u.path, u.device, u.kind, rect(u.body), u.direction, u.dummy) for u in units),
        shapes,
    )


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
    member with it. The crate measures each rule but the same wiring, which
    is matching_wiring.py's, each in its place: an error that the crate
    met is raised at its rule, after the same wiring of a rule before it,
    or before every rule where it was met first."""
    devices = mosfets(module)
    members = [
        (
            name,
            [
                measured.net(path, net)
                for net in (
                    devices[name].d,
                    devices[name].g,
                    devices[name].s,
                    devices[name].b,
                )
            ],
            devices[name].device_class,
            devices[name].polarity,
        )
        for name in names
    ]
    asked = (
        (sizes.multiple, list(sizes.least.items()))
        if sizes is not None and NON_MINIMUM in rules
        else None
    )
    if measured.crossed is None:
        raise ValueError("the cell's measures were released after its last group")
    results, before, error = measured.crossed.measure(
        path, members, list(rules), set(related), asked
    )
    if before and error is not None:
        raise error
    out: dict[str, matching_report_pb2.MatchingRule] = {}
    parts: dict[str, Parts] = {}
    for at, rule in enumerate(rules):
        if rule == SAME_WIRING:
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
        elif at < len(results) and (found := results[at]) is not None:
            name, value, limit, unit, passed, detail, crossings, own = found
            out[rule] = make_rule(name, value, limit, unit, passed, detail)
            out[rule].crossings.extend(
                matching_report_pb2.MatchingCrossing(drawing=scope, percent=percent)
                for scope, percent in crossings
            )
            if own is not None:
                parts[rule] = own
        elif error is not None:
            raise error
        parts.setdefault(rule, {"value": out[rule].value})
    return out, parts
