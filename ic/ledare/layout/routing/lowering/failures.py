"""The texts of the lowering's failures, rendered here alone from what each
failure holds, so that no pass composes one (proposals/lowering.md, step
11): a constraint that can't hold without a conflict (`HELD`), a conflict's
lead (`LEADS`), what a proof lacks between two shapes (`Lacking`), and of
its first pair, where its objects are a pair whose every relation the
differences ruled out, the rows that rule out each (`unproven`), why a
room's gaps couldn't be determined (`Undetermined`) or its room found
(`Unfound`), and a metric solve that met a limit on its work, of its pass,
the limit and what each kind of its calls spent (`work_limit`, `Pass`,
`Limit`, `Spent`). A conflict's description and a room's are their own
methods (`metric.Conflict.describe`, `metric.Room.describe`), which read
their fields alone. The lowering's refusals of a request stay their raises'
text.

It imports nothing of the lowering's at run time, which imports it: the
records that it renders but doesn't hold, a pair ruled out and its orders,
it names for their types alone."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import TYPE_CHECKING, Literal

if TYPE_CHECKING:
    from ic.ledare.layout.routing.lowering.results import RuledOut
    from ic.ledare.layout.routing.orders import SpatialOrder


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
    # "width" or "space", as `connectivity.cornered` gives it.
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
    another net (``bottom_plate``), a statement of a spacing
    (``spacing``, its text ``statement``) or an array's cuts (``array``),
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
                f" of {um(self.gap)} um from a MIM capacitor's bottom plate on "
                "another net"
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


def _relation(order: SpatialOrder) -> str:
    """``order`` as a relation of its items, each before the next, on its
    layers where it names them: ``a below b on m1``."""
    said = f" {_WORDS[order.direction]} ".join(order.items)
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


def unproven(lacking: Lacking, others: int, ruled_out: RuledOut | None = None) -> str:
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
    text says to state."""
    more = (
        f" ({others} more {'pair lacks' if others == 1 else 'pairs lack'} one too)"
        if others
        else ""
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
        described = ruled.conflict.describe(lead=_relation(ruled.order))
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
    authored_routing.md, "Budget the metric solve's work in CP-SAT's
    deterministic time and its conflicts, ..."): a build's as 10 and 110, a
    tool's 1e-9 as 0.000000001."""
    return _positional(repr(units))


def rounded(units: float) -> str:
    """``units`` to four significant digits, without an exponent, as a work
    limit's words say what its calls spent, which its record holds
    exactly."""
    return _positional(format(units, ".4g"))


def work_limit(pass_: Pass, what: str, limit: Limit, spent: Sequence[Spent]) -> str:
    """What a metric solve that met ``limit`` says (`metric.WorkLimit`): the
    pass whose metric it was (``pass_``); the limit at its value, a solve's
    with what it solved (``what``), with the advice to state some of the
    lowering's open choices, as it proves nothing; and what each kind of the
    metric's calls had spent (``spent``), in their order, rounded."""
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
        head = f"{whose} exceeded its budget of {exact(limit.value)} {units}"
        return f"{head}: {calls}" if calls else head
    if limit.met == "conflicts":
        met = f"its conflict limit, {limit.value} conflicts"
    else:
        met = f"its work limit, {exact(limit.value)} {units}"
    head = f"{whose} of {what} reached {met}" + (f" ({calls})" if calls else "")
    return (
        f"{head}: it proves nothing of the layouts that the routing states; state "
        "some of the lowering's open choices"
    )
