"""The matching check's measures (matching.py): its tolerances, a cell as
the rules see it (`Measured`), and the rules of a group of transistors, by
its fingers, which the crate `matching_measures` measures, as it measures a
group of resistors' or capacitors' units (matching_passives.py), through
matching's extension `_matching` (matching_measures.rs; proposals/
layout_in_rust.md, step 15h). The cell is read of the cells' message, in
Rust (cell.rs, step 16g), and handed to the crate once (`Measured`); the
same wiring is matching_wiring.py's, which the crate's wiring.rs measures.
In a library of their
own, apart from the report and the action that measure a block's layout
with them, so that each file says one thing; they measure, as the action
does, and judge nothing that a block lists."""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, field

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.tech import Tech, TechError
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.signoff import passive_units
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.matching import _matching, matching_report_pb2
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


# A group that the cell's measures hold: its path in the cell, its members'
# kind ("mosfet", "resistor" or "capacitor"), its members and its rules.
Asked = tuple[str, str, Sequence[str], Sequence[str]]


class Measured:
    """A cell, as the rules see it: its fingers, its resistors' strips and
    capacitors' plates where the PDK's layout `rules`, which say how they
    are drawn, are given, its metal, the names of its blocks' nets in it,
    and its conductors' drawings, each conductor's by its path in the cell
    (`drawing`), which a group's waivers are read against, and, where the
    PDK's `tech` is given, its nets' wiring (matching_wiring.py), which the
    same wiring reads, its poly meshed at `poly`, poly's typical resistance
    per square, None where the PDK gives none.

    The cell is read once, in Rust, of its library's bytes (the crate
    `matching_cell`, cell.rs, proposals/layout_in_rust.md, step 16g): its
    fingers, its units, its dummies, its nets and, where `tech` is given,
    the cell flat and its inlets, which the wiring crosses when a group
    first asks; and what its groups, `groups`, read alone crosses to the
    measures' crate (`crossed`), nothing for a cell without a group (None).
    Without `groups`, everything crosses, as for a group of every kind and
    rule. It refuses as the Python did: fingers.py's FingerError,
    passive_units.py's UnitError, network.py's ElectromigrationError."""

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
        _one_cell_per_name(cell)
        try:
            library = cell._library_bytes(tech.pdk.name if tech is not None else "")
        except KeyError as error:
            # A shape's source that cell.proto doesn't name, which no drawing
            # makes, and which the cells' library can't hold.
            raise ValueError(
                f"{cell.name}'s cells name a shape's source {error.args[0]!r}, which "
                "cell.proto names no source of, so that the matching check, which "
                "reads their library, can't read them"
            ) from error
        crossed, nets, wiring = _matching.read(
            library,
            package.SerializeToString(deterministic=True),
            None if rules is None else rules.SerializeToString(deterministic=True),
            None if tech is None else tech.descriptor_bytes,
            list(contacts),
            None
            if groups is None
            else [
                (path, kind, list(members), list(asked))
                for path, kind, members, asked in groups
            ],
            ElectromigrationError,
            TechError,
        )
        # Each placed cell's nets as this cell names them: a block's ports
        # by the nets they are connected to, its other nets by their path.
        self.net = nets.net
        self.wiring: Wiring | None = (
            None
            if wiring is None or tech is None
            else Wiring(wiring, tech.pdk.name, poly)
        )
        self.crossed: _matching.Measured | None = crossed


def _drawn(cell: Cell) -> tuple[object, ...]:
    """What `cell` draws, in its order: its shapes, its instances and its
    pins, as the cell's reading reads them."""
    return (
        tuple((s.layer, s.rect, s.net, s.scope) for s in cell.shapes),
        tuple((i.name, i.cell.name, i.transform) for i in cell.instances),
        tuple((p.net, p.layer, p.rect) for p in cell.pins),
    )


def _one_cell_per_name(top: Cell) -> None:
    """Refuses two cells of one name in `top`'s hierarchy that draw alike
    but in another order, which the cells' library, holding one cell of a
    name by its fingerprint, would read as the first's (a ValueError): no
    drawing makes them, as a drawing's cells of one name are one cell. Two
    of other drawings the library refuses itself, `Cell.cells`' CellError.
    Linear in the cells: a fingerprint, which walks the cells below, is
    taken only of two cells of one name whose own drawings differ.
    Walked on a stack of its own, so that a hierarchy of any depth is read
    (decisions/layout_library.md, "A cell records each MIM capacitor and
    resistor that it turns a quarter; ...")."""
    named: dict[str, Cell] = {}
    seen: set[int] = set()
    stack = [top]
    while stack:
        cell = stack.pop()
        if id(cell) in seen:
            continue
        seen.add(id(cell))
        known = named.setdefault(cell.name, cell)
        # Each cell's own drawing compared first, which reads no cell below
        # it, and the fingerprints only where two drawings differ, so that
        # the guard's work is linear in the cells: two of other
        # fingerprints the library refuses itself, and the guard leaves
        # them to it.
        if known is not cell and _drawn(known) != _drawn(cell):
            if known.fingerprint() != cell.fingerprint():
                return
            raise ValueError(
                f"two cells named {cell.name} draw alike but in other orders, which "
                "the matching check, reading one cell of a name, can't tell apart"
            )
        stack.extend(instance.cell for instance in cell.instances)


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
