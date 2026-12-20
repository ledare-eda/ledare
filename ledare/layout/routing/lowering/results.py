# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The lowering's results as records: the separations that its proof lacks
(`Lack`, `Unproven`), what a request drew as plain values (`Drawn`), and the
data that they carry: the arrays' rule's selection (`Clusters`), the shapes
that cross a matched band (`Crossing`, `Band`) and what its discovery
problem found (`Discovery`, `Found`, each by the pass that found it,
`Candidates`), the pairs whose every relation the differences rule out
among them (`RuledOut`, `Ruled`); a drawing's objective's levels
(`Objective`) and its decide pass's two at that pass's point
(`DecidedLevels`), the CP-SAT work of a request's passes (`Work`,
`PassWork`, of failures.py's `Pass` and `Spent`) and each open choice's
value as a request drew it (`Choices`, `RoomTaken`, `RoomVia`,
`OrderTaken`, `SideTaken`, `GapTaken`, `FrameGapTaken`, which
layout/choices.py holds apart from the lowering, as layout.py names them);
the limits that a request was solved at, which every result names
(`Limits`); and the 64 bits in which a message holds a whole number
(`in_64_bits`). The lowering is the Rust program `lower` (results.rs holds
these in Rust), which the drawing program runs (draw/lowering.rs)."""

from __future__ import annotations

from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from types import MappingProxyType

from ledare.layout.cell import Edge as CellEdge
from ledare.layout.cell import NamedCut, Shape
from ledare.layout.choices import Choices as Choices
from ledare.layout.choices import FrameGapTaken as FrameGapTaken
from ledare.layout.choices import GapTaken as GapTaken
from ledare.layout.choices import OrderTaken as OrderTaken
from ledare.layout.choices import RoomMode as RoomMode
from ledare.layout.choices import RoomTaken as RoomTaken
from ledare.layout.choices import RoomVia as RoomVia
from ledare.layout.choices import SideTaken as SideTaken
from ledare.layout.routing.graph import AccessBound
from ledare.layout.routing.lowering.failures import Lacking, Pass, Spent, unproven
from ledare.layout.routing.lowering.metric import (
    Conflict,
    UnspecifiedGeometry,
    named_like,
)
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.statements import Ordered, SameMetal, Spaced, Widened

# The most that a message holds a whole number in, as the lowering holds a
# difference, a bound or a coefficient of its solve: 64 bits.
_MOST = 2**63 - 1


def in_64_bits(value: int) -> bool:
    """Whether ``value`` fits the 64 bits in which a message holds a whole
    number (lowering.proto), as the lowering holds a difference, a bound or
    a coefficient of its solve."""
    return -_MOST - 1 <= value <= _MOST


@dataclass(frozen=True)
class Limits:
    """The limits that a request of the lowering was solved at, which every
    result of its program names (lowering.proto's `Limits`; decisions/
    routing.md, "Budget the metric solve's work in CP-SAT's
    deterministic time and its conflicts, ..."): the deterministic time, in
    CP-SAT's units, and the conflicts that one solve may take (``work``,
    ``conflicts``), the deterministic time that a metric's solves may take
    in all (``budget``), and the CP-SAT workers for branching solves
    (``workers``). A build's are 50, 100,000, 200 and 1; only a tool that a
    designer runs, or a test, asks for others, as the drawing program's own
    flags (draw/draw_arguments.rs's `LIMITS`), so that its result is never
    taken for a build's."""

    work: float
    conflicts: int
    budget: float
    workers: int = 1


@dataclass(frozen=True)
class PassWork:
    """The CP-SAT work of one pass (``pass_``, lowering.proto's ``pass``, a
    keyword of Python's): what each kind of call that it made spent, each
    kind once, in the order of `failures.Call`, and its units in all, each
    call's added in their order."""

    pass_: Pass
    spent: tuple[Spent, ...] = ()
    units: float = 0.0


@dataclass(frozen=True)
class Work:
    """The CP-SAT work of a request's passes, in the order that they ran, a
    drawing request's first request's before its own, and their units in
    all, each pass's added in that order: of the solve, not of what it drew
    or decided, as a lowering with its choices stated spends otherwise and
    draws the same."""

    passes: tuple[PassWork, ...] = ()
    units: float = 0.0


@dataclass(frozen=True)
class Objective:
    """The lowering's objective's levels at what a request drew, each as
    decisions/routing.md defines it ("The lowering's objective is
    lexicographic: ..."), evaluated at the drawing, not taken from a solve's
    optima: the connections that the vias' rooms make by one cut, but those
    that statements of single cuts name; the cuts of rooms of two that stand
    across the line that they land on; of each bound that a passive row
    keeps beyond its neighbour which the gaps' floors don't hold, the
    outermost's first, the rows between it as far apart as they stand, in
    nm (``rows_between``), none where no such bound is given; the lengths'
    terms, the cell's box's height and width, in nm, None where the request
    has none, and the wire length, in nm; the reach of the cell's bounded
    edges, in nm; and the choices of vias' rooms other than their preferred
    options."""

    connections_by_one_cut: int = 0
    line_ends: int = 0
    box_height: int | None = None
    box_width: int | None = None
    wire_length: int = 0
    bounded_edges: int = 0
    choices_not_preferred: int = 0
    rows_between: tuple[int, ...] = ()


@dataclass(frozen=True)
class DecidedLevels:
    """A decide pass's levels of the objective at its own point, each as
    `Objective` defines it, evaluated at that point as a drawing's are: the
    wire length and the reach of the cell's bounded edges, in nm. The draw
    pass is to draw what the decide pass decided, so a drawing's two are
    meant to be these (docs/proposals/done/lowering_objective.md, "Step 1 in
    detail")."""

    wire_length: int = 0
    bounded_edges: int = 0


@dataclass(frozen=True)
class Before:
    """The cuts drawn before the routing that the arrays' rule holds a via
    apart from on a layer (`Clusters.before`): those that the placed
    objects of ``holders`` hold, by name, "existing geometry" for those
    that none does (graph_order.rs's `Holders::holder`); and whether some
    of them stand nearer than the array's space among their own
    (``crowded``)."""

    holders: frozenset[str]
    crowded: bool


@dataclass(frozen=True)
class Clusters:
    """The arrays' rule as the one solve holds it (decisions/
    routing.md, "Where the lowering's cuts make a cluster ..."):
    the pairs of vias, by cut layer, that it holds apart, which it selects
    before the solve (array_rule.rs's `array_rule`); each such layer's
    array's space and a grid step past its reach (``gaps``); the vias whose
    own cuts on a layer stand nearer than the array's space, by via and
    layer (``tight``): a width's block of cuts, and in a pass, a via that
    it holds at a room of two (results.rs's `Clusters::held`); and the vias
    that it holds apart from cuts drawn before the routing, by via and
    layer (``before``), which the placed objects that hold those cuts name,
    as no pass names the cuts themselves alike: the rows placed again
    between a decide pass and its draw pass move them."""

    pairs: frozenset[tuple[str, frozenset[str]]] = frozenset()
    gaps: Mapping[str, tuple[int, int]] = field(default_factory=dict)
    tight: frozenset[tuple[str, str]] = frozenset()
    before: Mapping[tuple[str, str], Before] = field(default_factory=dict)


@dataclass(frozen=True)
class Lack:
    """Two shapes that the separation proof lacks apart: each one's owner,
    as the lowering names it, and layer; for a fill, one of the objects
    whose shapes it joins (placing.rs's `Footprint`), with the fill's owner,
    else "": a fill's lack names the objects whose pads it joins, not the
    shape too near it. And whether its two objects are a pair whose every
    relation the differences ruled out before the solve (``ruled_out``,
    `RuledOutPair`), which no completed order can keep apart; and whether
    what it lacks is a separation (``unseparated``, `Unseparated`), as
    against a corner's or a fill's, which only the first pair's lacking
    says in full."""

    first: str
    first_layer: str
    second: str
    second_layer: str
    first_fill: str = ""
    second_fill: str = ""
    ruled_out: bool = False
    unseparated: bool = False


@dataclass(frozen=True)
class Ruled:
    """A relation that the differences rule out before the solve: the
    order, and the rows that rule it out (``conflict``), its difference
    that can't hold first and then the longest path of differences back,
    each taken once, adding up to 0 >= its excess, which is positive
    (open_orders.rs's `ruling`), which `Conflict.describe` says."""

    order: SpatialOrder
    conflict: Conflict


@dataclass(frozen=True)
class RuledOutPair:
    """A pair of objects whose every relation the differences rule out
    before the solve, as the candidates report it (open_orders.rs's
    `open_orders`): its two objects as the candidates read them, a straight
    run of several segments by its first, as the proof names its footprint,
    the earlier in the graph's order first; and each relation that the
    completion offers, in that order. The rows that rule each relation out
    are found only where the proof lacks the pair (`RuledOut`): most such
    pairs the proof holds apart, as an array's neighbours, whose boxes no
    order keeps apart. Its sequences are tuples, whatever it is given."""

    items: tuple[str, ...]
    relations: tuple[SpatialOrder, ...]

    def __post_init__(self) -> None:
        object.__setattr__(self, "items", tuple(self.items))
        object.__setattr__(self, "relations", tuple(self.relations))


@dataclass(frozen=True)
class RuledOut:
    """A pair of objects whose every relation the differences rule out
    before the solve, as a proof that lacks it reports it (passes.rs's
    `explained`): the candidates' pair (`RuledOutPair`), each relation with
    the rows that rule it out on all the layers that it names together, as
    the decide pass's completion finds them. No completed order can keep the two
    apart, but an order of
    fewer layers may, and the separation proof may still, of their shapes
    one pair at a time and by every row of the solve
    (decisions/routing.md, "Every layout completes its
    orders in the lowering's solve, ...").
    Its sequences are tuples, whatever it is given."""

    items: tuple[str, ...]
    relations: tuple[Ruled, ...]

    def __post_init__(self) -> None:
        object.__setattr__(self, "items", tuple(self.items))
        object.__setattr__(self, "relations", tuple(self.relations))


class Unproven(UnspecifiedGeometry):
    """Every separation that one lowering's proof lacks, in the graph's
    order (``lacks``); what it lacks of the first pair of shapes
    (``lacking``, `failures.Lacking`), which its text says, how many more
    pairs lack one (``others``), and where the first pair's objects are a
    pair whose every relation the differences ruled out, that pair
    (``ruled_out``, None where they aren't), whose rows its text says in
    place of the advice to add an order; rendered from them alone
    (`failures.unproven`), its graph's names named by ``locate``, a
    client's, where given, and then a client's ``notes``, as a conflict's
    are (`metric.ConstraintError`): what a client adds, which the lowering
    never raises (``plain``, `located`)."""

    def __init__(
        self,
        lacking: Lacking,
        lacks: Sequence[Lack],
        others: int = 0,
        ruled_out: RuledOut | None = None,
        *,
        locate: Callable[[str], str] | None = None,
        notes: Sequence[str] = (),
    ) -> None:
        super().__init__(
            "\n".join((unproven(lacking, others, ruled_out, locate), *notes))
        )
        self.lacking = lacking
        self.lacks = tuple(lacks)
        self.others = others
        self.ruled_out = ruled_out
        self.notes = tuple(notes)
        self._locate = locate

    @property
    def plain(self) -> bool:
        """Whether it holds what the lowering raises it with alone: nothing
        that names its graph's things, nor notes, which a client adds."""
        return self._locate is None and not self.notes

    def located(
        self, locate: Callable[[str], str], notes: Sequence[str] = ()
    ) -> Unproven:
        """The same failure, its records and the limits that it names
        (`metric.named_like`), with its graph's names named by ``locate``,
        as a client places them, and ``notes`` after its text."""
        found = Unproven(
            self.lacking,
            self.lacks,
            self.others,
            self.ruled_out,
            locate=locate,
            notes=notes,
        )
        return named_like(found, self).with_traceback(self.__traceback__)


@dataclass(frozen=True)
class Candidates:
    """The orders' candidates of a pass that completes the orders that the
    graph leaves open (open_orders.rs's `order_candidates`): those of one
    relation, forced, and those of more, each with its relations, as found;
    and those whose every relation the differences rule out before the
    solve, in the graph's order, without the rows that rule them out
    (``ruled_out``, `RuledOutPair`). Its sequences are tuples, whatever it
    is given."""

    forced: tuple[SpatialOrder, ...] = ()
    pairs: tuple[tuple[SpatialOrder, ...], ...] = ()
    ruled_out: tuple[RuledOutPair, ...] = ()

    def __post_init__(self) -> None:
        object.__setattr__(self, "forced", tuple(self.forced))
        object.__setattr__(self, "pairs", tuple(tuple(p) for p in self.pairs))
        object.__setattr__(self, "ruled_out", tuple(self.ruled_out))


@dataclass(frozen=True)
class Found:
    """What one pass of a lowering found in its discovery problem: the vias
    that the arrays' rule holds apart, a decide pass's selection before its
    rooms hold it (array_rule.rs's `selected`), None in a pass that selects
    none; the orders' candidates (`Candidates`), None in a pass that
    completes no order; and the pass that found them (``pass_``,
    lowering.proto's ``pass``, a keyword of Python's), by which a reader
    matches what it found to the work that it spent (`Work`). Whatever it is
    given, the selection's mappings are read-only copies and its sets
    frozen, and the candidates' sequences are tuples, so that it shares
    nothing that can change with the pass that found it or with a caller."""

    clusters: Clusters | None = None
    candidates: Candidates | None = None
    pass_: Pass = field(kw_only=True)

    def __post_init__(self) -> None:
        if self.clusters is not None:
            given = self.clusters
            clusters = replace(
                given,
                pairs=frozenset(given.pairs),
                gaps=MappingProxyType(dict(given.gaps)),
                tight=frozenset(given.tight),
                before=MappingProxyType(dict(given.before)),
            )
            object.__setattr__(self, "clusters", clusters)


@dataclass(frozen=True)
class Discovery:
    """What a lowering found in its discovery problem
    (decisions/routing.md, "The lowering's input, the IR and the
    statements, ..."), which no statement of a gap changes: the groups of
    vias whose cuts its solve chooses together, each a choice of its
    single-cut pass's, its vias sorted, in the order found
    (passes.rs's `choices_of`); and what each pass found that found anything,
    in their order: the single-cut pass's, then the decide pass's
    (`Found`). Its groups and passes are tuples, whatever it is given."""

    groups: tuple[tuple[str, ...], ...] = ()
    passes: tuple[Found, ...] = ()

    def __post_init__(self) -> None:
        object.__setattr__(self, "groups", tuple(tuple(g) for g in self.groups))
        object.__setattr__(self, "passes", tuple(self.passes))

    def then(self, *found: Found) -> Discovery:
        """This discovery with ``found`` after its passes, but each that
        found nothing, whichever pass it is of."""
        kept = tuple(
            f for f in found if f.clusters is not None or f.candidates is not None
        )
        return replace(self, passes=(*self.passes, *kept))


@dataclass(frozen=True)
class Drawn:
    """What a request of the lowering drew (passes.rs's `first` and
    `drawing`), as plain values, from which its caller builds its
    own types (`lowered.DrawnGraph`, `Routed`; decisions/routing.md, "The
    lowering is a pure function from data to data, ..."): each point, by
    node; each shape, with its owner; how many constraints the solve held;
    the straight runs; the accesses' bounds; the orders that a picture leaves
    open, as the solve stated or chose them; and what its caller applies to
    the layout (`Layout.apply`), as `Routed` holds it but the snapshot: the
    exports' pins, by net; the wires that it ended at the cell's edge, and
    those that may meet a neighbour's; the spacings, widths and statements
    of the same metal that it kept; why it kept vias at one cut; the vias
    that statements of single or of two cuts name that its graph held,
    with the cuts that the single ones drew; the statements of
    orders whose two objects it held; the rooms of the end pads that it
    kept, each with its via, which it draws none of
    (decisions/routing.md, "The lowering keeps the room of the end
    pad ..."); and what its discovery problem found
    (`Discovery`); its objective's levels at what it drew (`Objective`);
    its decide pass's two at that pass's point (`DecidedLevels`), None
    where nothing was open and the decide pass drew, and that pass's point
    of each node, by name, as ``points`` gives its own, which it draws, none where nothing was open (``decided_points``); the CP-SAT
    work of
    the passes that drew it, a drawing request's first request's before
    its own (`Work`); and each open choice's value as it drew it
    (`Choices`). And the limits that the request
    was solved at, which the program's result names beside the drawing
    (`Result.limits`), and which the caller's side sets
    (``lowered.drawing``): None where no result gave the record, as one
    decoded from a drawing's message alone, which holds none. The decide
    pass's levels, the work and the limits are of the solve, not of what it
    drew, so two drawings alike compare equal whatever they are, as a
    lowering with its choices stated spends otherwise, and with every
    choice stated decides nothing, and draws the same."""

    points: tuple[tuple[str, int, int], ...]
    shapes: tuple[tuple[str, Shape], ...]
    constraints: int
    runs: tuple[tuple[str, tuple[str, ...]], ...] = ()
    access_bounds: tuple[AccessBound, ...] = ()
    orders: tuple[SpatialOrder, ...] = ()
    pins: tuple[tuple[str, Shape], ...] = ()
    to_edges: tuple[tuple[str, str, Shape], ...] = ()
    meeting: tuple[tuple[CellEdge, Shape, bool], ...] = ()
    kept: tuple[Spaced | Widened | SameMetal, ...] = ()
    cuts_kept: tuple[tuple[str, str], ...] = ()
    vias_found: frozenset[str] = frozenset()
    named_cuts: tuple[NamedCut, ...] = ()
    orders_found: tuple[Ordered, ...] = ()
    end_rooms: tuple[tuple[str, Shape], ...] = ()
    discovery: Discovery = field(default_factory=Discovery)
    objective: Objective = field(default_factory=Objective)
    decided: DecidedLevels | None = field(default=None, compare=False)
    decided_points: tuple[tuple[str, int, int], ...] = field(default=(), compare=False)
    work: Work = field(default_factory=Work, compare=False)
    limits: Limits | None = field(default=None, compare=False)
    choices: Choices = field(default_factory=Choices)
    # The cuts that its vias drew alone on their cut layers, each with its
    # via (lowering.proto's `Drawn.single_vias`), as the message carries them.
    single_vias: tuple[NamedCut, ...] = ()


@dataclass(frozen=True)
class Band:
    """A band of the gates of a statement of matching, the gates of one
    statement, of one extent in y and of one row and frame, as the keep-off
    finds them (keep_off.rs's `bands`): the statement, by its text; the
    variable that its gates move with in y, a row's offset, ``$zero`` where
    none, and their bottom and top above it; and the variable that they
    move with in x, a frame's offset, ``$zero`` where none."""

    statement: str
    row: str
    y0: int
    y1: int
    frame: str


@dataclass(frozen=True)
class Crossing:
    """A shape's crossing of a band of a statement of equal coverage, as
    the decide pass classifies it (keep_off.rs's `kept_off`): its owner, its layer and
    the band (`Band`)."""

    owner: str
    layer: str
    band: Band


def band_unheld(crossings: Iterable[Crossing]) -> str:
    """Why the first of ``crossings``, in a message's order, can't be held by
    its message (lowering.proto's `Band`): its band's bottom or top, from
    its row, past the 64 bits in which the message holds it, a value derived
    from the request that the lowering doesn't take (decisions/
    routing.md, "The lowering's requests and its results ... are
    messages ..."); "" where each fits. The lowering holds a band exact, as
    it holds a crossing between its passes, and refuses one only where a
    message would take it: a decision (passes.rs's `decision`) and a
    ConstraintError's crossings (`messages.failure_of`)."""
    for c in sorted(
        crossings,
        key=lambda c: (
            c.owner,
            c.layer,
            c.band.statement,
            c.band.row,
            c.band.y0,
            c.band.y1,
            c.band.frame,
        ),
    ):
        b = c.band
        if not (in_64_bits(b.y0) and in_64_bits(b.y1)):
            return (
                f"{b.statement}: the band that {c.owner} ({c.layer}) crosses, {b.y0} "
                f"to {b.y1} nm from {b.row}, past the 64 bits in which its message "
                "holds it"
            )
    return ""
