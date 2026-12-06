# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The texts of the lowering's failures, rendered here alone from what each
failure holds, so that no pass composes one (proposals/done/lowering.md, step
11): a constraint that can't hold without a conflict (`HELD`), a conflict's
lead (`LEADS`), what a proof lacks between two shapes (`Lacking`), and of
its first pair, where its objects are a pair whose every relation the
differences ruled out, the rows that rule out each (`unproven`), why a
room's gaps couldn't be determined (`Undetermined`) or its room found
(`Unfound`), and a metric solve that met a limit on its work, of its pass,
the limit and what each kind of its calls spent (`work_limit`, `Pass`,
`Limit`, `Spent`), and what its pass left open where its solve or its proof
met it (`OpenChoices`, `left_open`). A conflict's description and a room's
are their own
methods (`metric.Conflict.describe`, `metric.Room.describe`), which read
their fields alone. The lowering's refusals of a request stay their raises'
text.

It imports nothing of the lowering's at run time, which imports it: the
records that it renders but doesn't hold, a pair ruled out and its orders,
it names for their types alone."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, replace
from typing import TYPE_CHECKING, Literal

if TYPE_CHECKING:
    from ledare.layout.routing.lowering.results import RuledOut
    from ledare.layout.routing.orders import SpatialOrder


def um(nm: int) -> str:
    """``nm`` in um, as the failures say a length."""
    return f"{nm / 1000:g}"


# What a ConstraintError says where it holds no conflict, by its kind: the
# solve's rows that can't all hold, where it was asked for no conflict; a
# reflection, a point its own image, or a relation, that the grid or the
# pinned points rule out, after the constraint's reason; and the graph's
# straight runs in a cycle.
Held = Literal[
    "unheld", "reflection_grid", "own_image", "off_grid", "not_where", "run_cycle"
]

HELD: Mapping[Held, str] = {
    "unheld": "the metric solve's rows can't all hold",
    "reflection_grid": "{reason}: reflection is incompatible with the grid",
    "own_image": (
        "{reason}: a point that is its own image stands on the centre, which is "
        "half a grid step off the grid"
    ),
    "off_grid": "{reason}: the relation is off the grid",
    "not_where": "{reason}: it doesn't hold where they stand",
    "run_cycle": "contradictory geometry: directed straight-run cycle",
}


def held(kind: Held, reason: str) -> str:
    """What a ConstraintError of ``kind`` with no conflict says, of the
    constraint's ``reason``."""
    return HELD[kind].format(reason=reason)


# What a conflict leads with: the default; or, where a room says that no
# gaps would let it hold, whatever the gaps between the rows, or between
# the rows and the frames (`metric.ConstraintError.whatever_the_gaps`).
Lead = Literal["conflict", "rows", "frames"]

LEADS: Mapping[Lead, str] = {
    "conflict": "contradictory geometry constraints",
    "rows": (
        "contradictory geometry constraints, whatever the gaps between the "
        "rows, every row's order and x kept"
    ),
    "frames": (
        "contradictory geometry constraints, whatever the gaps between the "
        "rows and the frames, every row's order and x within its frame kept"
    ),
}

_AFTER = (
    "add a spatial order between the relevant segments, junctions or placed objects"
)


@dataclass(frozen=True)
class Corner:
    """Two shapes of a net's metal that meet corner to corner nearer than
    their layer's least width or space, which DRC finds (proofs.rs): the
    shapes' owners, their layer and net, how far apart they meet, in nm,
    and the rule, its kind as DRC names it and its figure in nm."""

    first: str
    second: str
    layer: str
    net: str
    distance: int
    # "width" or "space", as the crate `cornered` gives it.
    kind: str
    figure: int

    @property
    def layers(self) -> tuple[str, ...]:
        """The layers of the two shapes, one."""
        return (self.layer,)

    @property
    def said(self) -> str:
        """What the proof lacks of the two, before what it asks."""
        rule = "least width" if self.kind == "width" else "space"
        a = f"{self.first} ({self.layer}, {self.net})"
        b = f"{self.second} ({self.layer}, {self.net})"
        return (
            f"{a} and {b}: the net's metal meets itself corner to corner there "
            f"{um(self.distance)} um apart, under {self.layer}'s {rule} of "
            f"{um(self.figure)} um, which DRC finds as a {self.kind}"
        )

    def __str__(self) -> str:
        return (
            f"{self.said}; {_AFTER} that keeps them apart, or change the explicit "
            "path. No detour was chosen."
        )


@dataclass(frozen=True)
class Unfilled:
    """Two shapes that the proof takes as one conductor, which face each
    other nearer than their layer's space with nothing to fill the gap
    (proofs.rs's `unfilled`): their owners and nets, the layer, the gap and
    the space in nm; and why no fill closes it: one of them is a fill
    (``fill``), and their common extent across the gap under the layer's
    least width (``across`` and ``least``, in nm; ``across`` None where it
    is no narrower)."""

    first: str
    first_net: str
    second: str
    second_net: str
    layer: str
    gap: int
    space: int
    fill: bool
    across: int | None
    least: int

    @property
    def layers(self) -> tuple[str, ...]:
        """The layers of the two shapes, one."""
        return (self.layer,)

    @property
    def said(self) -> str:
        """What the proof lacks of the two, before what it asks."""
        whys: list[str] = []
        if self.fill:
            whys.append(
                "one of them is a fill, which isn't filled against other shapes in turn"
            )
        if self.across is not None:
            whys.append(
                f"their common extent across it, {um(self.across)} um, is under "
                f"{self.layer}'s least width, {um(self.least)} um, which a fill "
                "would be"
            )
        why = " and ".join(whys) or "no fill closes it"
        return (
            f"{self.first} ({self.layer}, {self.first_net}) and {self.second} "
            f"({self.layer}, {self.second_net}), which the proof takes as one "
            f"conductor, face each other {um(self.gap)} um apart, under "
            f"{self.layer}'s space of {um(self.space)} um, and nothing fills the "
            f"gap between them: {why}"
        )

    def __str__(self) -> str:
        return (
            f"{self.said}; {_AFTER} that keeps them apart, or change the explicit "
            "path. No detour was chosen."
        )


# What the gap that a proof lacks between two shapes is of (`Unseparated`).
By = Literal["", "top_plate", "bottom_plate", "spacing", "array"]


@dataclass(frozen=True)
class Unseparated:
    """Two shapes that the proof lacks a separation between
    (proofs.rs's `check_separation`): their owners, layers and nets; what the gap
    that it lacks is of (``by``): nothing more than their layers' space
    (""), a MIM capacitor's top plate (``top_plate``), its bottom plate on
    another net, or as the decks grow it, whatever the net, which
    ``statement`` then says (``bottom_plate``), a statement of a spacing
    (``spacing``, its text ``statement``), or an array's cuts (``array``),
    with the gap in nm; and whether they are shapes of one net that the
    routing doesn't join on the first's layer (``one_net``)."""

    first: str
    first_layer: str
    first_net: str
    second: str
    second_layer: str
    second_net: str
    by: By = ""
    gap: int = 0
    statement: str = ""
    one_net: bool = False

    @property
    def layers(self) -> tuple[str, ...]:
        """The layers of the two shapes, each once."""
        if self.first_layer == self.second_layer:
            return (self.first_layer,)
        return (self.first_layer, self.second_layer)

    @property
    def said(self) -> str:
        """What the proof lacks of the two, before what it asks."""
        by = {
            "": "",
            "top_plate": (
                " from a MIM top plate (or proven enclosure of the whole plate)"
            ),
            "bottom_plate": (
                f" of {um(self.gap)} um from a MIM capacitor's bottom plate "
                + (self.statement or "on another net")
            ),
            "spacing": f" of {um(self.gap)} um, by {self.statement}",
            "array": f" of {um(self.gap)} um, as cuts of an array",
        }[self.by]
        if self.one_net:
            by += (
                ", as shapes of one net that the routing doesn't join on "
                f"{self.first_layer}"
            )
        return (
            f"{self.first} ({self.first_layer}, {self.first_net}) and "
            f"{self.second} ({self.second_layer}, {self.second_net}) lack a "
            f"proven separation{by}"
        )

    def __str__(self) -> str:
        return (
            f"{self.said}; {_AFTER}, or change the explicit path. No detour was chosen."
        )


# What a proof lacks between two shapes (`results.Unproven`).
Lacking = Corner | Unfilled | Unseparated


# What an order says of its items, by its direction.
_WORDS: Mapping[str, str] = {
    "left_to_right": "left of",
    "bottom_to_top": "below",
    "top_to_bottom": "above",
}


def _relation(order: SpatialOrder, locate: Callable[[str], str] | None = None) -> str:
    """``order`` as a relation of its items, each before the next, on its
    layers where it names them: ``a below b on m1``, each item named by
    ``locate``, a client's, where given."""
    items = order.items if locate is None else [locate(i) for i in order.items]
    said = f" {_WORDS[order.direction]} ".join(items)
    return f"{said} on {', '.join(order.layers)}" if order.layers else said


def _settles(order: SpatialOrder, lacked: tuple[str, ...]) -> bool:
    """Whether the differences, ruling ``order`` out, rule out every order
    of its direction and sense that would keep apart two shapes on
    ``lacked``: they do where it names the shapes' layer alone, as any such
    order names that layer and holds at least what ``order`` holds, or, of
    shapes on two layers, every layer, as only an order of every layer
    keeps such shapes apart. An order that names more layers holds more
    than one of the shapes' layer alone, which may hold where it can't."""
    if len(lacked) == 1:
        return order.layers == lacked
    return not order.layers


def unproven(
    lacking: Lacking,
    others: int,
    ruled_out: RuledOut | None = None,
    locate: Callable[[str], str] | None = None,
) -> str:
    """What an Unproven error says: what the proof lacks of its first pair,
    and how many more pairs lack one (``others``); and where the pair's
    objects are one whose every relation the differences ruled out
    (``ruled_out``), each relation with the rows that rule it out
    (`metric.Conflict.describe`, led by the relation), in place of the
    advice to add an order. That no order can keep them apart is said only
    where it is so: where each relation names the shapes' layer alone, or,
    of shapes on two layers, every layer (`_settles`). Where one names more,
    its rows rule out the relation on its layers together, and an order of
    the shapes' layer alone, which holds less, isn't ruled out, which the
    text says to state. Each name of the graph's in it, the pair's two
    shapes' owners, each relation's items and its rows' routing objects, is
    named by ``locate``, a client's, where given, as a conflict's are
    (`metric.Conflict.describe`): the record keeps its names, and only its
    words name them so."""
    more = (
        f" ({others} more {'pair lacks' if others == 1 else 'pairs lack'} one too)"
        if others
        else ""
    )
    if locate is not None:
        lacking = replace(
            lacking, first=locate(lacking.first), second=locate(lacking.second)
        )
    if ruled_out is None:
        return f"{lacking}{more}"
    lacked = lacking.layers
    settled = all(_settles(r.order, lacked) for r in ruled_out.relations)
    if settled:
        head = (
            "no order can keep them apart: every relation contradicts the differences"
        )
        after = "Change what these rows state, or the explicit path."
    else:
        head = (
            "no relation keeps them apart on all the layers that it names "
            "together: each contradicts the differences there"
        )
        alone = f"on {lacked[0]} alone" if len(lacked) == 1 else "on every layer"
        after = (
            f"An order of them {alone} isn't ruled out: state one, or change "
            "what these rows state, or the explicit path."
        )
    lines = [f"{lacking.said}; {head}:"]
    for ruled in ruled_out.relations:
        described = ruled.conflict.describe(locate, _relation(ruled.order, locate))
        lines.extend(f"  {line}" for line in described.splitlines())
    lines.append(f"{after} No detour was chosen.{more}")
    return "\n".join(lines)


@dataclass(frozen=True)
class Undetermined:
    """Why a room's solve couldn't determine its gaps (`metric.Room`): it
    is unanchored, nothing anchoring ``names``; or, with None, its least
    gaps depend on the metric solver's box."""

    names: tuple[str, ...] | None = None

    def __str__(self) -> str:
        if self.names is not None:
            return f"its solve is unanchored: nothing anchors {list(self.names)}"
        return (
            "its least gaps depend on the metric solver's box: at them, some "
            "coordinates stand only beyond half of it, where nothing anchors them"
        )


@dataclass(frozen=True)
class Unfound:
    """Why a ConstraintError's room couldn't be found: the failure that
    finding it raised, by its class's name and its text, or, with no
    name, what the function that finds it said (``RoomUnfound``)."""

    text: str
    kind: str = ""

    def __str__(self) -> str:
        return f"{self.kind}: {self.text}" if self.kind else self.text


# A pass of a lowering (lowering.proto's `Pass`, work.rs's), in the order in
# which a lowering runs them: a first request's single-cut pass and its
# decide pass, the draw pass of either request, and a room's request's builds
# and solves.
Pass = Literal["single_cut", "decide", "draw", "room"]

# Whose metric solve a work limit's words name, by its pass.
_WHOSE: Mapping[Pass, str] = {
    "single_cut": "the single-cut pass's",
    "decide": "the decide pass's",
    "draw": "the draw pass's",
    "room": "the room's",
}

# A kind of a metric's calls of CP-SAT (lowering.proto's `Spent.Call`), in the
# order in which a record of their work lists them: a solve of its levels, a
# minimum, which the lowering asks only of the difference of two coordinates,
# a clearance query, a point within half the box, and a conflict's narrowing.
Call = Literal["solve", "minimum", "anchored", "narrow"]

# What a work limit's words call one call of each kind, and more.
_CALLS: Mapping[Call, tuple[str, str]] = {
    "solve": ("solve", "solves"),
    "minimum": ("clearance query", "clearance queries"),
    "anchored": (
        "check of a point within half the box",
        "checks of a point within half the box",
    ),
    "narrow": ("narrowing of a conflict", "narrowings of a conflict"),
}


@dataclass(frozen=True)
class Spent:
    """What one kind of a metric's calls of CP-SAT spent (lowering.proto's
    `Spent`): how many of them called it (``calls``), which a call that the
    metric answers from what it found before doesn't, and the deterministic
    time that they took, in CP-SAT's units, added up in the order of the
    calls (``units``)."""

    call: Call
    calls: int
    units: float


# Which limit on its work a metric solve met (`Limit`): a solve's
# deterministic time, a solve's conflicts, or the deterministic time that a
# metric's solves may take in all, its budget.
Met = Literal["work", "conflicts", "budget"]


@dataclass(frozen=True)
class Limit:
    """A limit on a metric solve's work that it met, at its value
    (lowering.proto's `WorkLimit.limit`): which (``met``), and its value,
    in CP-SAT's deterministic units for ``work`` and ``budget``, a whole
    number of conflicts for ``conflicts``, which a float isn't."""

    met: Met
    value: float

    def __post_init__(self) -> None:
        if self.met == "conflicts" and not isinstance(self.value, int):
            raise TypeError(f"a conflict limit of {self.value!r}, not a whole number")


def _positional(numeral: str) -> str:
    """``numeral``, a decimal as Python writes a float (``repr``, or
    ``format``'s "g"), as 110.0, 1e-09 or 1.798e+308, written without an
    exponent and without zeros past its last figure: 110, 0.000000001,
    1798 and 305 zeros. Its figures moved, never computed again, so that
    the words don't depend on the thread's decimal context, its precision
    or its traps, nor round a finite value past a float's range to
    infinity; a numeral of no figures (inf, nan) as it is."""
    mantissa, _, power = numeral.partition("e")
    sign = "-" if mantissa.startswith("-") else ""
    whole, _, fraction = mantissa.removeprefix("-").partition(".")
    if not (whole + fraction).isdigit():
        return numeral
    figures = whole + fraction
    # Where the point stands among the figures, padded with zeros to reach
    # it from either side.
    point = len(whole) + int(power or "0")
    if point < 1:
        figures, point = "0" * (1 - point) + figures, 1
    figures += "0" * (point - len(figures))
    whole, fraction = figures[:point].lstrip("0") or "0", figures[point:].rstrip("0")
    return sign + whole + (f".{fraction}" if fraction else "")


def exact(units: float) -> str:
    """``units`` as the shortest decimal that reads back as it, without an
    exponent, as a failure names a limit at its value (decisions/
    routing.md, "Budget the metric solve's work in CP-SAT's
    deterministic time and its conflicts, ..."): a build's as 10 and 110, a
    tool's 1e-9 as 0.000000001."""
    return _positional(repr(units))


def rounded(units: float) -> str:
    """``units`` to four significant digits, without an exponent, as a work
    limit's words say what its calls spent, which its record holds
    exactly."""
    return _positional(format(units, ".4g"))


# A kind of an item that an order names, by the IR's kinds, never a client's
# syntax (lowering.proto's `OrderKinds`, failures.rs's `ItemKind`): a node by
# its kind, a segment, or an object by its role of its native row, one of no
# row an object; in that order, the graph's.
Kind = Literal[
    "pin",
    "junction",
    "via",
    "boundary",
    "segment",
    "bound",
    "rail",
    "metal",
    "support",
    "object",
]

# What the words call an item of each kind, and two of it.
_KINDS: Mapping[Kind, tuple[str, str]] = {
    "pin": ("a pin", "two pins"),
    "junction": ("a junction", "two junctions"),
    "via": ("a via", "two vias"),
    "boundary": ("a boundary", "two boundaries"),
    "segment": ("a segment", "two segments"),
    "bound": ("a row's bound", "two rows' bounds"),
    "rail": ("a row's rail", "two rows' rails"),
    "metal": ("a row's metal", "two rows' metals"),
    "support": ("a contact's support", "two contacts' supports"),
    "object": ("a placed object", "two placed objects"),
}

# Every kind, in their order.
KINDS: tuple[Kind, ...] = tuple(_KINDS)


@dataclass(frozen=True)
class OrderKinds:
    """The pairs of one kind of item and another whose order a pass left
    open (lowering.proto's `OrderKinds`): the two kinds, in their order
    (``KINDS``), how many pairs, and how many relations their solve chose
    among in all."""

    first: Kind
    second: Kind
    pairs: int
    relations: int


@dataclass(frozen=True)
class OpenPair:
    """A pair whose order a pass left open (lowering.proto's `OpenPair`):
    its two items, by the graph's names, the earlier in the graph's order
    first, a straight run of several segments by its first; and how many
    relations that keep them apart its solve chose among."""

    items: tuple[str, ...]
    relations: int


@dataclass(frozen=True)
class OpenChoices:
    """What a pass left its solve to choose, where its solve or its proof met
    a limit on the metric's work (lowering.proto's `OpenChoices`), counted
    from what the pass holds, by the graph's names: the choices of vias'
    cuts of which the solve keeps more than one option, by name (``rooms``),
    and how many of them the heuristic mode narrowed; the pairs whose order
    the solve chooses, grouped by the kinds of their two items, the most
    pairs first (``order_kinds``), and each (``pairs``); the gaps between
    rows and between frames that the solve widens; and the choices of the
    solve's own: the pads' sides; the frame clearances, the sides on which
    two frames' shapes stand apart and a pinned gap between frames' larger
    of the stated gap and the rules'; the places by a matched group's gates,
    a side of a gate kept off under the same metal or the keep-off, or a
    place over them under equal coverage; and the latch-up steps, one for
    each choice of a step, which several rows may share."""

    rooms: tuple[str, ...] = ()
    heuristic_rooms: int = 0
    order_kinds: tuple[OrderKinds, ...] = ()
    pairs: tuple[OpenPair, ...] = ()
    row_gaps: int = 0
    frame_gaps: int = 0
    pad_sides: int = 0
    frame_sides: int = 0
    same_metal: int = 0
    latch_up_steps: int = 0


def _counted(n: int, one: str, more: str) -> str:
    """``n`` of what ``one`` calls one, and ``more`` more or none."""
    return f"{n} {one if n == 1 else more}"


def _listed(said: Sequence[str], last: str = "and") -> str:
    """``said`` joined by commas, and ``last`` before the last."""
    if len(said) < 2:
        return "".join(said)
    return ", ".join(said[:-1]) + f" {last} " + said[-1]


# How many groups of pairs the words name, the most pairs first; they count
# the pairs of the others together. The record holds every group.
_GROUPS_SAID = 3


def _between(group: OrderKinds) -> str:
    """Between which kinds of items ``group``'s pairs are."""
    if group.first == group.second:
        return f"between {_KINDS[group.first][1]}"
    return f"between {_KINDS[group.first][0]} and {_KINDS[group.second][0]}"


def _orders(open_: OpenChoices) -> int:
    """How many pairs' orders a pass left open."""
    return sum(g.pairs for g in open_.order_kinds)


def shrinks(pass_: Pass, open_: OpenChoices) -> str:
    """What to state to shrink a metric solve that stopped at its limit or
    its budget, of a pass that left ``open_``, in the order that shrinks it
    most: the cuts of vias and the gaps as a drawing chose them, the
    heuristic mode of the cuts' choices where a room isn't in it, and
    subcells for a large layout; an order between two items, where one is
    open, last. The single-cut pass draws every via with one cut, frees
    every gap, stated or not, opens no choice of an ambiguous order (a
    stated one enters as constraints alone) and builds no pad's side
    (``dry``), so that stating cuts, gaps, the heuristic mode or an order
    removes none of its choices: subcells are all that it is advised. Its
    matched groups' keep-off choices, which a waiver skips, aren't
    advised."""
    subcells = "draw a large layout as subcells"
    if pass_ == "single_cut":
        return f"to shrink the solve, {subcells}"
    ways: list[str] = []
    chosen: list[str] = []
    if open_.rooms:
        chosen.append("each via's cuts")
    if open_.row_gaps:
        chosen.append("each gap between rows")
    if open_.frame_gaps:
        chosen.append("each gap between frames")
    if chosen:
        ways.append(f"state {_listed(chosen)} as a drawing that finished chose them")
    if len(open_.rooms) > open_.heuristic_rooms:
        ways.append('use `cut_choices("heuristic")`')
    ways.append(subcells)
    if _orders(open_) or open_.pad_sides:
        ways.append("state an order between two items")
    return f"to shrink the solve, {_listed(ways, 'or')}"


def left_open(open_: OpenChoices) -> str:
    """What a pass left its solve to choose (``open_``), as a work limit's
    words say it, counted: each kind that it left open, in a fixed order, the
    order choices first, by the groups of their items' kinds, the most pairs
    first (a stable sort, so that groups of as many keep the record's
    order), the first three named and the others' pairs counted together,
    and the vias' cuts with how many are heuristic."""
    said: list[str] = []
    groups = sorted(open_.order_kinds, key=lambda g: -g.pairs)
    orders = sum(g.pairs for g in groups)
    if orders:
        named = [f"{g.pairs} {_between(g)}" for g in groups[:_GROUPS_SAID]]
        others = sum(g.pairs for g in groups[_GROUPS_SAID:])
        if others:
            named.append(f"{others} between other items")
        counted = _counted(orders, "order choice", "order choices")
        said.append(f"{counted} ({_listed(named)})")
    if open_.rooms:
        counted = _counted(
            len(open_.rooms), "choice of a via's cuts", "choices of vias' cuts"
        )
        heuristic = (
            f" ({open_.heuristic_rooms} heuristic)" if open_.heuristic_rooms else ""
        )
        said.append(counted + heuristic)
    for n, one, more in (
        (open_.row_gaps, "gap between rows", "gaps between rows"),
        (open_.frame_gaps, "gap between frames", "gaps between frames"),
        (open_.pad_sides, "pad's side of a shape", "pads' sides of shapes"),
        (open_.frame_sides, "frame clearance choice", "frame clearance choices"),
        (
            open_.same_metal,
            "place by a matched group's gates",
            "places by matched groups' gates",
        ),
        (
            open_.latch_up_steps,
            "latch-up step choice",
            "latch-up step choices",
        ),
    ):
        if n:
            said.append(_counted(n, one, more))
    if not said:
        return "the pass left nothing open"
    return f"the pass left open {_listed(said)}"


def work_limit(
    pass_: Pass,
    what: str,
    limit: Limit,
    spent: Sequence[Spent],
    open_: OpenChoices | None = None,
) -> str:
    """What a metric solve that met ``limit`` says (`metric.WorkLimit`): the
    pass whose metric it was (``pass_``); the limit at its value, a solve's
    with what it solved (``what``), where it applies (a level of a solve and
    a query each, or a search of one, for a conflict limit) and that what the
    one that stopped there needs is unknown, with the advice to state some of
    the lowering's open choices, as it proves nothing; and what each kind of
    the metric's calls had spent (``spent``), in their order, rounded, added
    up over them. Where its pass's solve or proof met it, what to state to
    shrink the solve (`shrinks`) and what the pass left open (``open_``,
    `left_open`), in that advice's place, and after what the budget's calls
    spent."""
    whose = f"{_WHOSE[pass_]} metric solve"
    units = "of CP-SAT's deterministic units"
    # What the calls spent, its units named once: "of them" where the limit
    # is in those units.
    said: list[str] = []
    for i, s in enumerate(spent):
        one, more = _CALLS[s.call]
        counted = f"its {s.calls} {one if s.calls == 1 else more}"
        if i == 0:
            of = "of them" if limit.met != "conflicts" else units
            said.append(f"{counted} spent {rounded(s.units)} {of}")
        else:
            said.append(f"{counted} {rounded(s.units)}")
    calls = (
        ", ".join(said[:-1]) + " and " + said[-1] if len(said) > 1 else "".join(said)
    )
    if limit.met == "budget":
        head = f"{whose} exhausted its total budget of {exact(limit.value)} {units}"
        head = f"{head}: {calls}" if calls else head
        if open_ is None:
            return head
        return f"{head}; {shrinks(pass_, open_)}; {left_open(open_)}"
    if limit.met == "conflicts":
        # CP-SAT applies a conflict limit to each search of a solve, and a
        # level may run several, whose conflicts it reports together
        # (cpsat.cc's `Stopped`): the limit isn't a level's or a query's.
        met = f"its conflict limit, {limit.value} conflicts"
        applies = "which CP-SAT applies to each search of a solve separately"
    else:
        # A level of a solve and a query have each the whole limit, while
        # what the calls spent is added up over them: the one that stopped
        # ran to the limit, so what it needs to finish isn't known.
        met = f"its work limit, {exact(limit.value)} {units}"
        applies = "which applies to each level of a solve and to each query separately"
    head = (
        f"{whose} of {what} reached {met}, {applies}, so that what the one "
        "that stopped there would need to finish is unknown"
        + (f" (in all, {calls})" if calls else "")
    )
    advice = (
        "state some of the lowering's open choices"
        if open_ is None
        else f"{shrinks(pass_, open_)}; {left_open(open_)}"
    )
    return f"{head}: it proves nothing of the layouts that the routing states; {advice}"
