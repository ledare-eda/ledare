"""The matching check's measures (matching.py): its tolerances, a cell as
the rules see it (`Measured`), and the rules of a group of transistors, by
its fingers, which the crate `matching_measures` measures, as it measures a
group of resistors' or capacitors' units (matching_passives.py), through
matching's extension `_matching` (matching_measures.rs; proposals/
layout_in_rust.md, step 15h). The cell is read here, as before, and handed
to the crate once, as plain data, as it is read (`Measured.crossed`); the
same wiring is matching_wiring.py's, which the crate's wiring.rs measures.
In a library of their
own, apart from the report and the action that measure a block's layout
with them, so that each file says one thing; they measure, as the action
does, and judge nothing that a block lists."""

from __future__ import annotations

from collections.abc import Callable, Collection, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass, field

from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, Nets
from ledare.layout.fingers import Finger
from ledare.layout.tech import Tech
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.signoff import passive_units
from ledare.signoff.cell_tree import rect
from ledare.signoff.matching import _matching, matching_report_pb2, matching_rules
from ledare.signoff.matching.matching_wiring import (
    SAME_WIRING,
    Wiring,
    compared_terminals,
    same_wiring,
)

# The equal metal's tolerance, of the gate area, the crate's
# (matching_measures.rs's `METAL`), which the layout's statements hold
# theirs to (statements.py; a test holds the two equal).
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

# The rules that read each part of the cell, which crosses to the crate
# only for a cell whose groups ask for one of them: beyond the members' own
# fingers or units, the other devices' that compactness counts, the metal,
# the conductors under it, the sources' and drains' diffusion and contacts,
# and the n-wells' edges near each channel.
READS_OTHERS = frozenset({"compactness"})
READS_UNDER = frozenset({NO_UNRELATED})
READS_CONTACTS = frozenset({SAME_CONTACTS})
READS_WELLS = frozenset({"same well edges"})

# A group that the cell's measures hold: its path in the cell, its members'
# kind ("mosfet", "resistor" or "capacitor"), its members and its rules.
Asked = tuple[str, str, Sequence[str], Sequence[str]]

# Every kind of member, which a cell measured for any group reads for.
KINDS = ("mosfet", "resistor", "capacitor")


def _metal(
    groups: Sequence[Asked], units: Sequence[passive_units.Unit]
) -> frozenset[str]:
    """The metal layers that `groups`' rules read, of those that apply to
    each one's kind (`_matching.inapplicable`): every metal for the no
    unrelated conductors; for the same metal, those over its units, every
    metal over fingers or a strip and those over a top plate over a plate,
    as the first of its members' `units` says; and MIM's top plates for
    the no MIM above."""
    units_of: dict[tuple[str, str], list[passive_units.Unit]] = {}
    for u in units:
        units_of.setdefault((u.path, u.device), []).append(u)
    found: set[str] = set()
    for path, kind, members, rules in groups:
        skipped = set(_matching.inapplicable(kind)) if kind != "mosfet" else set()
        applying = set(rules) - skipped
        if NO_UNRELATED in applying:
            return frozenset(METALS)
        if "same metal" in applying:
            over = next(
                (u.over for m in members for u in units_of.get((path, m), [])), None
            )
            found |= set(METALS if over is None else (m for m in METALS if m in over))
        if NO_MIM in applying:
            found.add(MIM)
    return frozenset(found)


class Measured:
    """A cell, as the rules see it: its fingers, its resistors' strips and
    capacitors' plates where the PDK's layout `rules`, which say how they
    are drawn, are given, its metal, the names of its blocks' nets in it,
    and its conductors' drawings, each conductor's by its path in the cell
    (`drawing`), which a group's waivers are read against, and, where the
    PDK's `tech` is given, its nets' wiring (matching_wiring.py), which the
    same wiring reads, its poly meshed at `poly`, poly's typical resistance
    per square, None where the PDK gives none.

    The cell is read once, here, and handed to the crate as it is read
    (`crossed`), as plain data, which a Rust reading of the cell will build
    in its place (proposals/layout_in_rust.md, step 16g), of what its
    groups, `groups`, read alone: their members' kinds say whose fingers,
    each with whether it is a dummy, and whose units cross, and the rules
    that apply to each one's kind what else (`READS_OTHERS`, `_metal`,
    ...); nothing crosses for a cell without a group (`crossed` None).
    Without `groups`, everything crosses, as for a group of every kind and
    rule. No copy of it is kept here."""

    def __init__(
        self,
        cell: Cell,
        package: circuit_pb2.Package,
        rules: pdk_pb2.LayoutRules | None = None,
        tech: Tech | None = None,
        poly: float | None = None,
        contacts: Collection[str] = (),
        groups: Sequence[Asked] | None = None,
    ) -> None:
        modules = {module.name: module for module in package.modules}
        fingers = fingers_lib.fingers(cell, package)
        units = passive_units.units(cell, package, rules) if rules is not None else []
        schematic = {
            (module, name)
            for module in {f.module for f in fingers}
            for name, m in mosfets(modules[module]).items()
            if is_dummy(m)
        }
        # The schematic's dummies and those that the cells report (the rows'
        # at their ends), which compactness lets into an array.
        dummies = {
            (f.path, f.device)
            for f in fingers
            if f.dummy or (f.module, f.device) in schematic
        }
        # Each placed cell's nets as this cell names them: a block's ports
        # by the nets they are connected to, its other nets by their path.
        self.net = Nets(cell, package).net
        if groups is None:
            kinds: frozenset[str] = frozenset(KINDS)
            asked = frozenset(matching_rules.RULES)
            metal = frozenset(METALS)
        else:
            kinds = frozenset(kind for _, kind, _, _ in groups)
            asked = frozenset(rule for _, _, _, rules in groups for rule in rules)
            metal = _metal(groups, units)
        under = bool(asked & READS_UNDER)
        cuts = bool(asked & READS_CONTACTS)

        def flat() -> Iterator[tuple[int, str, Box, str, str]]:
            """The shapes that the crate reads, as they are read: (kind,
            layer, rectangle, net, drawing), the kind 0 for metal, 1 for a
            conductor under it, 2 for diffusion, 3 for a contact of the cut
            layers `contacts`."""
            for path, shape in cell.flat():
                if shape.layer in METALS:
                    if shape.layer in metal:
                        net = self.net(path, shape.net)
                        scope = drawing(path, shape.scope)
                        yield 0, shape.layer, rect(shape.rect), net, scope
                elif shape.layer in UNDER_METALS and shape.net:
                    if under:
                        net = self.net(path, shape.net)
                        scope = drawing(path, shape.scope)
                        yield 1, shape.layer, rect(shape.rect), net, scope
                elif shape.layer in contacts and cuts:
                    yield 3, shape.layer, rect(shape.rect), "", ""
                if shape.layer == DIFFUSION and shape.net and cuts:
                    yield 2, shape.layer, rect(shape.rect), "", ""

        self.wiring = Wiring(cell, package, tech, poly) if tech is not None else None
        others = bool(asked & READS_OTHERS)
        passives = bool({"resistor", "capacitor"} & set(kinds))
        # Crossed last, after the reading that the Python did, which raises
        # first where it raises.
        self.crossed: _matching.Measured | None = (
            crossing(
                fingers if "mosfet" in kinds or others else (),
                units if passives or others else (),
                flat(),
                dummies,
                bool(asked & READS_WELLS),
            )
            if kinds
            else None
        )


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
        (
            (
                u.path,
                u.device,
                u.kind,
                rect(u.body),
                u.direction,
                u.a_side,
                list(u.contacts),
                (u.well, u.region),
                None if u.over is None else list(u.over),
                u.dummy,
            )
            for u in units
        ),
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


# A member as the crate takes it: its name, its terminals' nets as the
# cell names them, its device class and a transistor's polarity (0 of a
# passive).
Crossed = tuple[str, list[str], str, int]


def by_the_crate(
    measured: Measured,
    path: str,
    kind: str,
    members: Sequence[Crossed],
    rules: Sequence[str],
    related: frozenset[str],
    sizes: Sizes | None,
    wiring: Callable[[], Mapping[str, Mapping[str, str]]],
    noun: str,
) -> tuple[dict[str, matching_report_pb2.MatchingRule], dict[str, Parts]]:
    """`rules` of a group of `kind` ("mosfet", "resistor" or "capacitor"),
    `members`, of the cell placed at `path` in `measured`, and the
    quantities that each one's verdict depends on: the crate's, each rule
    but the same wiring, matching_wiring.py's, each in its place,
    of the members' terminals that `wiring` gives, its units named `noun`.
    An error that the crate met is raised at its rule, after the same
    wiring of a rule before it, or before every rule where it was met
    first."""
    asked = (
        (
            sizes.multiple,
            list(sizes.least.items()),
            [
                ((k, c), (least.width, least.length))
                for (k, c), least in sizes.passive.items()
            ],
        )
        if sizes is not None and NON_MINIMUM in rules
        else None
    )
    if measured.crossed is None:
        raise ValueError("the cell crossed nothing to measure: it has no group")
    results, before, error = measured.crossed.measure(
        path, kind, list(members), list(rules), set(related), asked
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
                wiring(),
                lambda net: measured.net(path, net),
                noun,
            )
        elif at < len(results) and (found := results[at]) is not None:
            name, value, limit, unit, passed, detail, why, crossings, own = found
            out[rule] = make_rule(name, value, limit, unit, passed, detail)
            if why:
                out[rule].inapplicable = why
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
    verdict depends on (`by_the_crate`); the non-minimum size by `sizes`,
    which a group that asks for it has; `related` the members of the groups
    that share a member with it."""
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
            int(devices[name].polarity),
        )
        for name in names
    ]
    return by_the_crate(
        measured,
        path,
        "mosfet",
        members,
        rules,
        related,
        sizes,
        lambda: {
            name: {t: getattr(devices[name], t) for t in compared_terminals("mosfet")}
            for name in names
        },
        "finger",
    )
