"""The lowering's results, and what its passes hand each other: the
separations that its proof lacks (`Lack`, `Unproven`), the vias that the
graph joins, which the order completion reads (`Joined`), a pass's outcome
(`Built`, `Dried`, `FirstPass`, `Decided`), what a request drew as plain
values (`Drawn`) and the first request's decision (`Decision`), and the data
that they carry: a lowering's constraints (`Made`), a choice of vias' cuts
(`CutChoice`), the arrays' rule's selection (`Clusters`) and what its
discovery problem found (`Discovery`). What a lowering drew in its caller's
types (`DrawnGraph`) is the caller's (``routing.lowered``)."""

from __future__ import annotations

from collections.abc import Callable, Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from types import MappingProxyType

from ic.ledare.layout.cell import Edge as CellEdge
from ic.ledare.layout.cell import NamedCut, Shape
from ic.ledare.layout.routing.graph import AccessBound
from ic.ledare.layout.routing.lowering.constraints import Constraints, in_64_bits
from ic.ledare.layout.routing.lowering.failures import Lacking, unproven
from ic.ledare.layout.routing.lowering.metric import UnspecifiedGeometry
from ic.ledare.layout.routing.lowering.placing import Footprint
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.statements import Ordered, SameMetal, Spaced, Widened


@dataclass(frozen=True)
class Before:
    """The cuts drawn before the routing that the arrays' rule holds a via
    apart from on a layer (`Clusters.before`): those that the placed
    objects of ``holders`` hold, by name, "existing geometry" for those
    that none does (`graph_order.holder`); and whether some of them stand
    nearer than the array's space among their own (``crowded``)."""

    holders: frozenset[str]
    crowded: bool


@dataclass(frozen=True)
class Clusters:
    """The arrays' rule as the one solve holds it (decisions/
    authored_routing.md, "Where the lowering's cuts make a cluster ..."):
    the pairs of vias, by cut layer, that it holds apart, which it selects
    before the solve (`_array_rule`); each such layer's array's space and
    a grid step past its reach (``gaps``); the vias whose own cuts on
    a layer stand nearer than the array's space, by via and layer
    (``tight``): a width's block of cuts, and in a pass, a via that it
    holds at a room of two (`held`); and the vias that it holds apart from
    cuts drawn before the routing, by via and layer (``before``), which
    the placed objects that hold those cuts name, as no pass names the
    cuts themselves alike: the rows placed again between a decide pass and
    its draw pass move them."""

    pairs: frozenset[tuple[str, frozenset[str]]] = frozenset()
    gaps: Mapping[str, tuple[int, int]] = field(default_factory=dict)
    tight: frozenset[tuple[str, str]] = frozenset()
    before: Mapping[tuple[str, str], Before] = field(default_factory=dict)

    def gap(
        self, a: Footprint, b: Footprint, tight: Collection[tuple[str, str]] = ()
    ) -> int:
        """The gap that the rule holds between ``a`` and ``b``, two cuts of
        different vias on one layer, or 0: the array's space where both keep
        it among their own cuts, else a grid step past the reach, ``tight``
        held at a room of two here too."""
        if a.layer != b.layer or a.owner == b.owner:
            return 0
        if (a.layer, frozenset((a.owner, b.owner))) not in self.pairs:
            return 0
        space, past = self.gaps[a.layer]
        held = (a.owner, a.layer), (b.owner, b.layer)
        if any(t in self.tight or t in tight for t in held):
            return past
        return space

    def before_gap(
        self, a: Footprint, b: Footprint, tight: Collection[tuple[str, str]] = ()
    ) -> int:
        """The gap that the rule holds between ``a``, a cut of a via of the
        routing's, and ``b``, a cut drawn before the routing on its layer
        or the extent of a placed object, of no layer, which may hold such
        cuts, or 0: where it holds the via apart from the cuts that ``b``'s
        holder holds (``before``), the array's space where both they and
        the via keep it among their own cuts, else a grid step past the
        reach, ``tight`` held at a room of two here too."""
        held = self.before.get((a.owner, a.layer))
        if held is None or b.layer not in (a.layer, "") or b.owner not in held.holders:
            return 0
        space, past = self.gaps[a.layer]
        own = (a.owner, a.layer)
        if held.crowded or own in self.tight or own in tight:
            return past
        return space

    def held(self, choices: Sequence[CutChoice]) -> Clusters:
        """The rule where each of ``choices`` with one option takes it: the
        vias that it holds at a room of two tight on the cuts of its
        room."""
        tight = {
            (via, cut)
            for c in choices
            if len(c.options) == 1
            for via, cuts in c.members
            for cut, way in c.options[0]
            if way is not None and cut in cuts
        }
        return replace(self, tight=self.tight | tight)


@dataclass(frozen=True)
class Lack:
    """Two shapes that the separation proof lacks apart: each one's owner,
    as the lowering names it, and layer; for a fill, one of the objects
    whose shapes it joins (`Footprint.of`), with the fill's owner, else
    "": a fill's lack names the objects whose pads it joins, not the shape
    too near it (`draw`)."""

    first: str
    first_layer: str
    second: str
    second_layer: str
    first_fill: str = ""
    second_fill: str = ""


class Unproven(UnspecifiedGeometry):
    """Every separation that one lowering's proof lacks, in the graph's
    order (``lacks``); what it lacks of the first pair of shapes
    (``lacking``, `failures.Lacking`), which its text says, and how many
    more pairs lack one (``others``), rendered from them alone
    (`failures.unproven`)."""

    def __init__(
        self, lacking: Lacking, lacks: Sequence[Lack], others: int = 0
    ) -> None:
        super().__init__(unproven(lacking, others))
        self.lacking = lacking
        self.lacks = tuple(lacks)
        self.others = others


# The pairs of vias whose pads on a layer are one conductor, by their names,
# each with those layers (graph_rows.py, ``joined``): the two vias that end a
# segment, on its layer, and a landing with its track's run's vias and the
# track's other landings, on the track's layer.
Joined = Mapping[frozenset[str], frozenset[str]]


# The orders' candidates of a pass that completes the orders that the graph
# leaves open (`open_orders._order_candidates`): those of one relation,
# forced, and those of more, each with its relations, as found.
Candidates = tuple[tuple[SpatialOrder, ...], tuple[tuple[SpatialOrder, ...], ...]]


@dataclass(frozen=True)
class Found:
    """What one pass of a lowering found in its discovery problem: the vias
    that the arrays' rule holds apart, a decide pass's selection before its
    rooms hold it (`array_rule.selected`), None in a pass that selects
    none; and the orders' candidates (`Candidates`), None in a pass that
    completes no order. Whatever it is given, the selection's mappings are
    read-only copies, its sets frozen, and the candidates tuples, so that it
    shares nothing that can change with the pass that found it or with a
    caller."""

    clusters: Clusters | None = None
    candidates: Candidates | None = None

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
        if self.candidates is not None:
            forced, pairs = self.candidates
            candidates = (tuple(forced), tuple(tuple(p) for p in pairs))
            object.__setattr__(self, "candidates", candidates)


@dataclass(frozen=True)
class Discovery:
    """What a lowering found in its discovery problem
    (decisions/authored_routing.md, "The lowering's input, the IR and the
    statements, ..."), which no statement of a gap changes: the groups of
    vias whose cuts its solve chooses together, each a choice of its
    single-cut pass's, its vias sorted, in the order found
    (`passes._choices_of`); and what each pass found that found anything,
    in their order: the single-cut pass's, then the decide pass's
    (`Found`). Its groups and passes are tuples, whatever it is given."""

    groups: tuple[tuple[str, ...], ...] = ()
    passes: tuple[Found, ...] = ()

    def __post_init__(self) -> None:
        object.__setattr__(self, "groups", tuple(tuple(g) for g in self.groups))
        object.__setattr__(self, "passes", tuple(self.passes))

    def then(self, *found: Found) -> Discovery:
        """This discovery with ``found`` after its passes, but each that
        found nothing."""
        kept = tuple(f for f in found if f != Found())
        return replace(self, passes=(*self.passes, *kept))


@dataclass(frozen=True)
class Drawn:
    """What a request of the lowering drew (`passes.first`,
    `passes.drawing`), as plain values, from which its caller builds its
    own types (`lowered.DrawnGraph`, `Routed`; decisions/authored_routing.md, "The
    lowering is a pure function from data to data, ..."): each point, by
    node; each shape, with its owner; how many constraints the solve held;
    the straight runs; the accesses' bounds; the orders that a picture leaves
    open, as the solve stated or chose them; and what its caller applies to
    the layout (`Layout.apply`), as `Routed` holds it but the snapshot: the
    exports' pins, by net; the wires that it ended at the cell's edge, and
    those that may meet a neighbour's; the spacings, widths and statements
    of the same metal that it kept; why it kept vias at one cut; the way
    that it chose for each via whose cuts it chose; the orders that it
    chose; the vias that statements of single or of two cuts name that its
    graph held, with the cuts that the single ones drew; the statements of
    orders whose two objects it held; and what its discovery problem found
    (`Discovery`)."""

    points: tuple[tuple[str, int, int], ...]
    shapes: tuple[tuple[str, Shape], ...]
    constraints: int
    runs: tuple[tuple[str, tuple[str, ...]], ...] = ()
    access_bounds: tuple[AccessBound, ...] = ()
    orders: tuple[SpatialOrder, ...] = ()
    pins: tuple[tuple[str, Shape], ...] = ()
    to_edges: tuple[tuple[str, str, Shape], ...] = ()
    meeting: tuple[tuple[CellEdge, Shape], ...] = ()
    kept: tuple[Spaced | Widened | SameMetal, ...] = ()
    cuts_kept: tuple[tuple[str, str], ...] = ()
    cuts_chosen: tuple[tuple[str, str], ...] = ()
    orders_chosen: tuple[Ordered, ...] = ()
    vias_found: frozenset[str] = frozenset()
    named_cuts: tuple[NamedCut, ...] = ()
    orders_found: tuple[Ordered, ...] = ()
    discovery: Discovery = field(default_factory=Discovery)


class Built(Exception):
    """A lowering's constraints are made (``assembly.lower``'s ``build_only``):
    ``made``, for the room that they need, and the shapes that cross a
    matched band under equal coverage, as it found or took them
    (``crossings``, `kept_off`); and where the pass completed before it
    raised, each order that the layout states with the order by which its
    solve would hold it (``held``, `Opened.held`)."""

    def __init__(
        self,
        made: Made,
        crossings: frozenset[Crossing],
        held: tuple[tuple[SpatialOrder, SpatialOrder | None], ...] = (),
    ) -> None:
        super().__init__()
        self.made = made
        self.crossings = crossings
        self.held = held


# A difference that the lowering states, b >= a + distance (Constraints.add).
Edge = tuple[str, str, int, str, tuple[str, ...]]

# The bounds of native accesses' landings, by the constraints that prove
# what they keep clear of (see graph_footprints._accesses_bounded).
Bounds = Callable[[Constraints], tuple[list[Edge], list[AccessBound]]]

# A lowering's constraints, as many of what they were given (added) as came
# before the accesses' bounds, and those bounds.
Made = tuple[Constraints, int, Bounds]


@dataclass(frozen=True)
class CutChoice:
    """Vias whose cuts the solve chooses together, an open choice of its
    (decisions/authored_routing.md, "The lowering makes room for a second
    cut at every via ..."), named after its first via: mirror images, or a
    crossing's coupled vias, each with the cuts of its stack that a
    connection has alone at it; the options, each a way of those cuts, by
    cut, two along "x" or "y" or one cut (None), alike at each cut, in the
    order in which the graph's order takes the first that the objective
    allows; the axis that the vias' wires all run along, which the
    objective prefers, None where they run along both or none; and the
    axis of the line that their cuts stand on where the PDK asks for end
    pads at them, which the pads' line ends count rooms across
    (`_line_axis`, `choose_cuts`); the ways that the solve never takes,
    which the decide pass holds for what it reads before the solve
    (`every_way`); and the group that its vias form without statements,
    by which that reads them (``free``, `free_groups`), its own name where
    none splits it."""

    name: str
    members: tuple[tuple[str, frozenset[str]], ...]
    options: tuple[tuple[tuple[str, str | None], ...], ...]
    axis: str | None = None
    line: str | None = None
    left_out: frozenset[str | None] = frozenset()
    free: str = ""


@dataclass(frozen=True)
class Band:
    """A band of the gates of a statement of matching, the gates of one
    statement, of one extent in y and of one row and frame, as the keep-off
    finds them (`keep_off._bands`): the statement, by its text; the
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
    the decide pass classifies it (`kept_off`): its owner, its layer and
    the band (`Band`)."""

    owner: str
    layer: str
    band: Band


def band_unheld(crossings: Iterable[Crossing]) -> str:
    """Why the first of ``crossings``, in a message's order, can't be held by
    its message (lowering.proto's `Band`): its band's bottom or top, from
    its row, past the 64 bits in which the message holds it, a value derived
    from the request that the lowering doesn't take (decisions/
    authored_routing.md, "The lowering's requests and its results ... are
    messages ..."); "" where each fits. The lowering holds a band exact, as
    it holds a crossing between its passes, and refuses one only where a
    message would take it: a decision (`passes._decision`) and a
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


class Dried(Exception):
    """A lowering solved and its cuts placed, not drawn (``assembly.lower``'s
    ``dry``): ``first``, what it would draw."""

    def __init__(self, first: FirstPass) -> None:
        super().__init__("solved, not drawn")
        self.first = first
        # What the pass found in its discovery problem, which
        # ``assembly.lower`` gives it.
        self.found = Found()


@dataclass(frozen=True)
class FirstPass:
    """A lowering solved with every via one cut, before it draws
    (`assembly.lower`'s ``dry``, the single-cut pass of `_lower_cut_choices`):
    each node's point, by name; the shapes that it would draw, each with its
    owner; what was drawn before it; each node's net; and the native pins'
    shapes, by node."""

    points: Mapping[str, tuple[int, int]]
    drawn: tuple[tuple[str, Shape], ...]
    base: tuple[Shape, ...]
    nets: Mapping[str, str]
    terminals: Mapping[str, Shape]


@dataclass(eq=False)
class Decided(Exception):
    """A lowering's decide pass (`assembly.lower`): the option that the solve
    chose for each of its choices of vias' cuts, by name; each row's offset
    where it put the rows, and each frame's across, by its variable
    ($row.<name>, $frame.<name>); the gaps between the rows there, top to
    bottom, or None where it put every row where it stands; the orders that it
    took of those that a picture leaves open; the gaps between frames side by
    side there, left to right (``apart``); and what it found in the discovery
    problem, which the draw pass holds too: the vias that the arrays' rule
    holds apart, its selection (``clusters``), and the shapes that cross a
    matched band under equal coverage (``crossings``, `kept_off`)."""

    chosen: Mapping[str, int]
    offsets: Mapping[str, int]
    gaps: tuple[int, ...] | None
    orders: tuple[SpatialOrder, ...]
    apart: tuple[int, ...]
    clusters: Clusters
    crossings: frozenset[Crossing]
    # What the pass found in its discovery problem, which ``assembly.lower``
    # gives it.
    found: Found = field(default_factory=Found)


@dataclass(frozen=True)
class Decision:
    """What a lowering's first request decided where its solve put the
    native rows elsewhere than they stand (`passes.first`), as values: what
    the drawing request draws by (`passes.drawing`), on the rows that its
    caller places at ``gaps`` and ``apart`` (``Snapshot.widened``), so that
    nothing is solved twice. The decide pass's, as `Decided` holds them:
    the option that the solve chose of each choice of vias' cuts, by name;
    each row's offset and each frame's across, by variable; the gaps
    between the rows there, top to bottom; the orders that it took of those
    that a picture leaves open; the gaps between frames side by side, left
    to right; the vias that the arrays' rule holds apart; and the shapes
    that cross a matched band under equal coverage. The single-cut pass's
    (`passes._choices_of`): the choices of vias' cuts (``choices``); the
    vias whose cut a connection has alone, with those cuts (``targets``);
    and those that statements of single cuts name (``stated``), which the
    drawing's connections by one cut are held to. And what the two passes'
    discovery problems found, which the drawing reports (``discovery``).
    Its mappings are read-only copies, its sequences tuples."""

    chosen: Mapping[str, int]
    offsets: Mapping[str, int]
    gaps: tuple[int, ...]
    orders: tuple[SpatialOrder, ...]
    apart: tuple[int, ...]
    clusters: Clusters
    crossings: frozenset[Crossing]
    choices: tuple[CutChoice, ...]
    targets: Mapping[str, frozenset[str]]
    stated: frozenset[str]
    discovery: Discovery = field(default_factory=Discovery)
