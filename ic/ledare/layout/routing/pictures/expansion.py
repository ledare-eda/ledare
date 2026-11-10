"""Expand a routing picture into the routing IR, on placed native rows.

The picture is a front end: everything it says becomes ``Design`` calls
(bundles, collectors, accesses, pins, vias, wires, orders, exports) and
point correspondences, which ``lower`` realizes as usual. Positions in the
picture are ordinal; they become spatial orders between neighbours that face
each other and could conflict, never coordinates.
"""

from __future__ import annotations

import time
from collections import Counter
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence
from contextlib import contextmanager
from contextvars import ContextVar
from dataclasses import dataclass, field, replace
from fractions import Fraction
from functools import partial
from itertools import pairwise
from keyword import iskeyword
from typing import Literal

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.layout import Layout, LayoutError, Snapshot
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.authoring import (
    Boundary,
    Bundle,
    Collector,
    Design,
    EscapeSide,
    Group,
    Junction,
    Layer,
    Named,
    Obstacle,
    OrderDirection,
    Path,
    Point,
    Routing,
    Terminal,
    Via,
    Wire,
)
from ic.ledare.layout.routing.lowering import (
    DrawnGraph,
    Lack,
    Unproven,
    across_rows,
    lower,
    room,
    straight_runs,
)
from ic.ledare.layout.routing.metric import (
    ConstraintError,
    Room,
    RoomUnfound,
    Unanchored,
)
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import contacts, glyphs, statements
from ic.ledare.layout.routing.pictures.naming import Names
from ic.ledare.layout.routing.pictures.picture import Attached as _Attached
from ic.ledare.layout.routing.pictures.picture import (
    Band,
    Cell,
    Label,
    Picture,
    PictureError,
    Run,
    collectors,
)
from ic.ledare.layout.routing.pictures.picture import Collected as _Collected
from ic.ledare.layout.routing.pictures.picture import (
    annotation_owner as annotation_owner,
)
from ic.ledare.layout.routing.pictures.picture import attachments as attachments
from ic.ledare.layout.routing.pictures.picture import kept_label as _drawn
from ic.ledare.layout.routing.transforms import transformed_side
from ic.ledare.layout.rows.declarations import Transistors
from ic.ledare.layout.rows.native import (
    Capacitors,
    NativeContact,
    NativeRow,
    NativeRows,
    PassiveRow,
    Resistors,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.layout.techniques import (
    SameMetal,
    SingleCuts,
    Spaced,
    Stated,
    Widened,
    stated_problem,
)

Transform = Literal["mirror_x", "mirror_y", "half_turn"]
# The side of a row that a rail is taken on beyond: its end's.
_Along = Literal["left", "right"]
_ALONG: tuple[_Along, ...] = ("left", "right")


@dataclass(frozen=True)
class Symmetry:
    """Elements that are each other's images under ``transform``.

    ``pairs`` renames nets, column names and rows, each pair stated once. The
    centre comes from renamed column and row pairs, or from ``center`` (a
    column name). ``within`` limits the check to the lines from one row or
    named line to another; ``about`` names two bundles, each as its row and
    its label, ``row.net.sd`` or ``row.net.g``: the correspondence reflects
    about the midpoint of their first contacts. ``frame``, on a picture of
    frames side by side, which takes a declaration only within one frame,
    names it: the declaration holds that frame's columns, from the span of
    the frame before it to the next one's, the gaps either side included,
    and takes its centre from that frame's rows.
    """

    transform: Transform
    pairs: Mapping[str, str]
    center: str | None = None
    within: tuple[str, str] | None = None
    about: tuple[str, str] | None = None
    frame: str | None = None

    def rename(self, name: str) -> str:
        for a, b in self.pairs.items():
            if name == a:
                return b
            if name == b:
                return a
        return name

    def __str__(self) -> str:
        """As a block declares it: ``mirror_x(x="out", inp="inn", X="O")``,
        with the pairs that a keyword can't name in a mapping first, as in
        ``mirror_x({"M1.d": "M10.d"}, inp="inn")``."""
        mapped = {a: b for a, b in self.pairs.items() if not _keyword(a)}
        words = [f'{a}="{b}"' for a, b in self.pairs.items() if a not in mapped]
        if mapped:
            mapping = ", ".join(f'"{a}": "{b}"' for a, b in mapped.items())
            words.insert(0, f"{{{mapping}}}")
        if self.center is not None:
            words.append(f'center="{self.center}"')
        for keyword, value in (("within", self.within), ("about", self.about)):
            if value is not None:
                words.append(f'{keyword}=("{value[0]}", "{value[1]}")')
        if self.frame is not None:
            words.append(f'frame="{self.frame}"')
        return f"{self.transform}({', '.join(words)})"


def mirror_x(
    names: Mapping[str, str] | None = None,
    /,
    *,
    center: str | None = None,
    within: tuple[str, str] | None = None,
    about: tuple[str, str] | None = None,
    frame: str | None = None,
    **pairs: str,
) -> Symmetry:
    """A left-right mirror image, renaming ``pairs``; ``names`` holds pairs
    that aren't identifiers, as nets named after a terminal (`M1.d`) are;
    ``frame`` names the frame that it holds, on a picture of frames."""
    return Symmetry("mirror_x", _pairs(names, pairs), center, within, about, frame)


def mirror_y(
    names: Mapping[str, str] | None = None,
    /,
    *,
    within: tuple[str, str] | None = None,
    about: tuple[str, str] | None = None,
    frame: str | None = None,
    **pairs: str,
) -> Symmetry:
    """A top-bottom mirror image; ``names`` and ``frame`` as for
    ``mirror_x``."""
    return Symmetry("mirror_y", _pairs(names, pairs), None, within, about, frame)


def half_turn(
    names: Mapping[str, str] | None = None,
    /,
    *,
    center: str | None = None,
    within: tuple[str, str] | None = None,
    about: tuple[str, str] | None = None,
    frame: str | None = None,
    **pairs: str,
) -> Symmetry:
    """A half turn; ``names`` and ``frame`` as for ``mirror_x``."""
    return Symmetry("half_turn", _pairs(names, pairs), center, within, about, frame)


def _keyword(name: str) -> bool:
    """Whether a declaration can rename ``name`` by keyword."""
    return (
        name.isidentifier()
        and not iskeyword(name)
        and name not in ("center", "within", "about", "frame")
    )


def _pairs(names: Mapping[str, str] | None, pairs: Mapping[str, str]) -> dict[str, str]:
    both = sorted(set(names or {}) & set(pairs))
    if both:
        raise PictureError(f"renamed twice: {', '.join(both)}")
    return {**(names or {}), **pairs}


@dataclass(frozen=True)
class Expansion:
    """The routing a picture states, and what its symmetry check found."""

    routing: Routing
    graph: core.Graph
    asymmetric: tuple[str, ...]
    points: Mapping[Cell, str]
    # Lines and columns (first, last, first, last) each drawn object spans.
    extents: Mapping[str, tuple[int, int, int, int]] = field(default_factory=dict)
    picture: Picture | None = None
    # What each element of the picture became, by its position.
    notes: tuple[tuple[Cell, str], ...] = ()
    # Each symmetry declaration, how many pairs of points it maps onto each
    # other, and how many points, each its own image, it holds on its axis
    # (at its centre, for a half turn): the correspondences that the
    # lowering keeps.
    symmetry: tuple[tuple[Symmetry, int, int], ...] = ()
    # The rows the picture was expanded on; which contacts (binding names,
    # or contacts.gap_key) the elements took, by cell and as drawn; and
    # each routing object as the picture draws it, for messages.
    native: NativeRows | None = None
    taken: tuple[tuple[str, Cell, str], ...] = ()
    elements: Mapping[str, tuple[Cell, str]] = field(default_factory=dict)
    # Where the element of each entry of ``asymmetric`` is drawn, which
    # explain prints beside it: the entries name elements, not positions,
    # so that a test that pins them survives an edit.
    asymmetric_at: Mapping[str, Cell] = field(default_factory=dict)
    # The wire that each run of the picture became, by its index, where
    # it became one: for following names through an edit (testing.py).
    wires: Mapping[int, str] = field(default_factory=dict)
    # Each statement of a technique (shield, clear), and whether the
    # picture draws it: `draw` states them to the layout, whose `finish`
    # checks them in the drawn cell.
    techniques: tuple[statements.Verdict, ...] = ()
    # The pairs of vias that a run joins, by their names, and the layers
    # of the runs that join them, on which their pads are one conductor: the
    # expansion orders no two that a column joins, and draw() completes an
    # order between two on any layer but those.
    joined: Mapping[frozenset[str], frozenset[str]] = field(default_factory=dict)
    # On each track that two rows share, the collector and the contact (its
    # binding name) that each via, escape and access is of, by the member's
    # name: draw() refuses two contacts that the lowering can't keep a via
    # each apart on (_crowded).
    shared: Mapping[str, tuple[str, str]] = field(default_factory=dict)
    # The runs' free ends (no end at nothing), by their points' names, each
    # with the port that it touches alone, or "": draw names an end that
    # nothing places, with what would place it (_unanchored).
    free_ends: Mapping[str, str] = field(default_factory=dict)
    # Each column ordered beside rows that have none of its layers and
    # standing within other rows' brackets, by side, where it first stands
    # beside one: the orders keep it beyond the first rows' ends at every
    # size, and the others' items within theirs, which fails where the
    # first grow past the others (_Expander._held).
    beside_rows: tuple[tuple[Cell, str], ...] = ()
    # Each port's label, a rail's named as a port too, by where it starts,
    # with its text and its net: draw notes there a port whose pins reach
    # one edge only, which the schematic doesn't declare (_noted_edges).
    ports: Mapping[Cell, tuple[str, str]] = field(default_factory=dict)

    def explain(self, pdk: str | None = None) -> str:
        """The picture with a ruler, each overlay's lines under the lines
        they draw on, and where an overlay covers the picture below without
        connecting; what each of its elements became, the rows' contacts and
        which elements take them, the claims that the contacts contradict
        (left to right, and side by side), each column or point whose x no
        contact fixes, with what the orders keep either side of it, what
        stands beside a row that has none of its layers, each symmetry
        declaration with the number of pairs it maps, what the symmetry
        check found, each statement of a technique and whether it holds, and
        the orders generated: for checking a reading of the picture. ``pdk``
        is named in the contacts' heading and the contradictions."""
        out = []
        if self.picture is not None:
            out += [self.picture.ruled(), *self.picture.covering()]
        out.append("Elements, by line and column:")
        for cell, note in sorted(self.notes):
            out.append(f"  {contacts.at(cell)}  {note}")
        if self.native is not None:
            out += contacts.listing(self.native, self.taken, pdk)
            found = self.contradictions(pdk)
            heading = "Claims that the contacts contradict:"
            out.append(heading if found else f"{heading} none")
            out += [f"  {text}" for text in found]
            columns = contacts.free(self.graph, self.native, self.elements)
            heading = "Free left to right"
            out.append(
                f"{heading}: each column or point whose x no contact fixes, by its "
                "first element, with how far the contacts bound it, the column "
                "whose image it is, and the nearest that the orders keep left and "
                "right of it, between which the lowering places it by its wires' "
                "length, so that a change of the rows' gaps may move it:"
                if columns
                else f"{heading}: none"
            )
            out += [f"  {contacts.at(cell)}  {text}" for cell, text in columns]
            heading = "Beside rows that have none of their layers"
            out.append(
                f"{heading}, and within others' brackets, by column and side "
                "(where the rows beside it grow past the others, its orders "
                "fail; drawn within their brackets too, it may stand over "
                "them):"
                if self.beside_rows
                else f"{heading}: none"
            )
            for cell, text in sorted(self.beside_rows):
                out.append(f"  {contacts.at(cell)}  {text}")
        out.append("Symmetry:" if self.symmetry else "Symmetry: none declared")
        for i, (declared, pairs, own) in enumerate(self.symmetry):
            counted = f"{pairs} pair" + ("" if pairs == 1 else "s")
            if own:
                points = f"{own} point" + ("" if own == 1 else "s")
                half = declared.transform == "half_turn"
                counted += f" and {points} {'at its centre' if half else 'on its axis'}"
            out.append(f"  {declared.transform} {i}, {counted}: {declared}")
        out.append("Asymmetric:" if self.asymmetric else "Asymmetric: none")
        for problem in self.asymmetric:
            cell = self.asymmetric_at.get(problem)
            where = f"{contacts.at(cell)}  " if cell is not None else ""
            out.append(f"  {where}{problem}")
        out.append("Techniques:" if self.techniques else "Techniques: none stated")
        out += [f"  {line}" for v in self.techniques for line in str(v).split("\n")]
        out.append(f"Orders generated: {len(self.graph.orders)}")
        out += [f"  {_said(order)}" for order in self.graph.orders]
        return "\n".join(out) + "\n"

    def contradictions(
        self, pdk: str | None = None, graph: core.Graph | None = None
    ) -> tuple[str, ...]:
        """The picture's left-to-right claims (in ``graph``, else the
        expansion's) that the native contacts contradict; see contacts.py."""
        if self.native is None:
            return ()
        return contacts.contradictions(
            graph or self.graph,
            self.native,
            self.elements,
            pdk,
            self.points,
            self.extents,
        )

    def located(self, name: str) -> str:
        """A routing object's name, with where the picture draws it for
        locating it: ``via.N.high (L8C46)``."""
        cell = self.where(name)
        return f"{name} ({contacts.at(cell)})" if cell is not None else name

    def where(self, name: str) -> Cell | None:
        """Where the picture draws a routing object: an element where it
        stands; a contact where the first element that takes it does; a
        group's member, such as a collector's escape, where the group's
        first drawn member is."""
        if name in self.elements:
            return self.elements[name][0]
        sources = {
            n.name: n.source for n in self.graph.nodes if isinstance(n, core.Pin)
        }
        if name in sources:
            return next((c for k, c, _ in self.taken if k == sources[name]), None)
        for group in _groups(self.routing.definitions):
            members = _members(group)
            if name in members or name == group.name:
                drawn = [m for m in members if m in self.elements]
                if drawn:
                    return self.elements[drawn[0]][0]
        return None

    def relate(self, a: str, b: str, *, beside: bool = False) -> SpatialOrder | None:
        """The order the picture states between two objects, if it states one:
        by line where they are on different lines, else left to right; or,
        ``beside``, left to right only."""
        ea, eb = self._extent(a), self._extent(b)
        if ea is None or eb is None:
            return None
        # Lines say nothing of heights across frames side by side: what
        # stands in two frames' columns is related left to right only.
        if not beside and self._framed_apart(ea, eb):
            beside = True
        if not beside and (ea[1] < eb[0] or eb[1] < ea[0]):
            low, high = (a, b) if ea[0] > eb[1] else (b, a)
            return SpatialOrder(
                "bottom_to_top", (low, high), f"picture: {low} below {high}"
            )
        if ea[3] < eb[2] or eb[3] < ea[2]:
            left, right = (a, b) if ea[3] < eb[2] else (b, a)
            return SpatialOrder(
                "left_to_right", (left, right), f"picture: {left} left of {right}"
            )
        return None

    def _framed_apart(
        self, a: tuple[int, int, int, int], b: tuple[int, int, int, int]
    ) -> bool:
        """Whether extents ``a`` and ``b`` stand in the columns of two
        different frames side by side, each within one frame's."""
        p = self.picture
        if p is None or not p.frames:
            return False
        one = {p.frame_at(a[2]), p.frame_at(a[3])}
        two = {p.frame_at(b[2]), p.frame_at(b[3])}
        return len(one) == len(two) == 1 and None not in one | two and one != two

    def _extent(self, name: str) -> tuple[int, int, int, int] | None:
        if name in self.extents:
            return self.extents[name]
        # A collector's own vias and escapes are drawn as the collector.
        for owner, extent in self.extents.items():
            if name.startswith(owner + "."):
                return extent
        return None


def _said(order: SpatialOrder) -> str:
    """An order as explain prints it: ``a below b (on m1, m2)``, its items in
    order, of a chain of more than two too."""
    word = " below " if order.direction == "bottom_to_top" else " left of "
    on = f" (on {', '.join(order.layers)})" if order.layers else ""
    return word.join(order.items) + on


def _groups(definitions: Sequence[object]) -> Iterator[Group]:
    """The groups among ``definitions`` and in them, innermost first."""
    for definition in definitions:
        if isinstance(definition, Group):
            yield from _groups(definition.members)
            yield definition


def _members(group: Group) -> list[str]:
    """The names of a group's members, and of theirs, in order."""
    names: list[str] = []
    for member in group.members:
        names.append(member.name)
        if isinstance(member, Group):
            names += _members(member)
        elif isinstance(member, Path):
            names += [wire.name for wire in member.segments]
    return names


@dataclass(frozen=True)
class Drawn:
    """A lowered expansion, the orders ``draw`` added to it, and the rows
    that it lowered on: those it was given, or where a lowering that needed
    more room between them placed them again, as ``draw`` applied them to
    the layout (``Layout.native_rows``).

    And what drawing it took, by which a picture's lowering time and a
    test's timeout are measured, and which no comparison of drawings
    reads: how many times ``draw`` lowered the graph, on every placement of
    the rows and for every pass of orders that it added or turned, the
    lowering that drew included, and the seconds that ``draw`` took, its
    checks, lowerings and placements together."""

    lowered: DrawnGraph
    completed: tuple[SpatialOrder, ...]
    native: NativeRows
    lowerings: int = field(default=0, compare=False)
    seconds: float = field(default=0.0, compare=False)


class Explained(Exception):
    """Raised by ``draw`` while ``explaining``: the expansion is what was
    wanted, not the layout."""

    def __init__(self, expansion: Expansion) -> None:
        super().__init__("explained")
        self.expansion = expansion


_explaining: ContextVar[bool] = ContextVar("explaining", default=False)


@contextmanager
def explaining() -> Iterator[None]:
    """Within it, ``draw`` raises ``Explained`` with its expansion instead
    of lowering it, so that a block's picture layout can be explained by
    running it."""
    token = _explaining.set(True)
    try:
        yield
    finally:
        _explaining.reset(token)


_unheld: ContextVar[bool] = ContextVar("unheld", default=False)

# Why an end's image doesn't hold it, where the image lies behind the end.
_BEHIND = "lies behind it"


@contextmanager
def ends_unheld() -> Iterator[None]:
    """Within it, ``expand`` doesn't refuse an end at nothing that no
    declaration holds: for the edit tests, which compare an edit's routing
    without the declarations where the declarations refuse it. Such an
    expansion doesn't lower."""
    token = _unheld.set(True)
    try:
        yield
    finally:
        _unheld.reset(token)


def draw(
    layout: Layout, expansion: Expansion, native: NativeRows, *, attempts: int = 40
) -> Drawn:
    """Lower an expansion. Where the separation proof lacks two objects
    apart that no order relates on the layer of its two shapes, add the
    order the picture states between them, on that layer (see _completing),
    for every such pair that the lowering finds, and lower again: the picture
    said it; the facing rules missed it, or the layers where the objects face
    don't keep their other layers apart. Each pass of added orders costs one
    more lowering, up to ``attempts`` of them. Where orders that it added by
    line take part in a conflict of the constraints, and the picture draws
    their objects in different columns too, it turns them to their orders
    left to right, with their images under the picture's symmetry, and
    lowers again: a pass of turns costs a lowering too, up to ``attempts``
    of them, apart from the passes of added orders (see _turns). Orders that
    the expansion states never turn, only those that draw added.

    First, the picture's statements of techniques are stated on draw's
    snapshot of the layout (``Snapshot.state``), and of the layout with
    the lowering that draws, whose ``finish`` checks them in the drawn
    cell; a picture that declares itself its own image top to bottom as a
    whole (``mirror_y`` without ``within`` or ``frame``) marks the cell so,
    for its fill (``Cell.top_to_bottom``), once that lowering draws; and
    its arrows are checked against
    the schematic's port edges, which raises a PictureError for an exported
    port whose pin doesn't reach its edge (and notes, for explain, a port
    without one whose pins reach one edge only), and its matched groups
    against the gaps that it derives, which raises one for a group whose
    centroids they could move apart (``_check_mirrored_rows``). Then, before
    each lowering, the picture's left-to-right claims are checked against
    ``native``'s contacts, which raises a PictureError for a claim that they
    contradict. A lowering whose constraints contradict raises
    ConstraintError with their conflict, each element named with where the
    picture draws it; one that leaves a point that nothing places, such as a
    run's end at a port alone, raises a PictureError naming where the
    picture draws it.

    Where the rows are too near for what the picture draws between them,
    and the layout lets those gaps widen (``place_rows``'s ``auto``,
    ``at_least``), draw places the rows again on its snapshot of the layout
    (``Snapshot.widened``), once its turns have failed, and draws again
    there from scratch, without the orders that it added on
    the nearer rows: so that derived gaps draw what they draw stated. It
    places them at the least gaps at which the picture's own orders hold
    with those that it added that the failing constraints name (``_needs``),
    a step from which the gaps may grow again; where it first draws, they
    needn't be the least at which it would. Gaps that the picture's
    declarations keep each other's images (``_gaps_together``) are held
    equal in that room and in its lowerings' errors' rooms (``lower``'s
    ``alike``), as alone it may be one side's, a pinned one holding the
    others as wide, which draw places so before it first lowers
    (``_held_images``). Where frames stand side by side (``place_frames``),
    the gaps between them widen alike, each frame placed at least the
    room's gap from the one before, or as far as the rules between their
    shapes at their new heights ask. Each placement costs a draw, up to
    ``attempts`` of them. Every lowering is on the snapshot, and draws
    nothing: what the one that draws drew, the rows as it placed them
    among it, draw applies to the layout (``Layout.apply``), which a draw
    that fails leaves as it was given. The ``Drawn`` that it returns says
    how many lowerings it took, and how long."""
    start = time.perf_counter()
    # Everything that draw does to the layout is staged on a snapshot of
    # it and applied with the lowering that draws: a draw that fails leaves
    # the layout as it was given. Even while explaining: a statement that
    # the layout can't hold (a shield that isn't a supply) mustn't be
    # listed as holding.
    given = layout.snapshot()
    snapshot = given.state(*(verdict.statement for verdict in expansion.techniques))
    # A picture that is its own image top to bottom as a whole gets the
    # block's fill so too (ic/ledare/layout/fill/fill.py).
    top_to_bottom = any(
        declared.transform == "mirror_y"
        and declared.within is None
        and declared.frame is None
        for declared, _, _ in expansion.symmetry
    )
    replaced = snapshot.native_rows
    if (
        native is given.native_rows
        and replaced is not None
        and replaced is not given.native_rows
    ):
        # Nets stated to keep single cuts: the rows placed again where they
        # stood, their heads on those nets one cut (``Snapshot.state``).
        native = replaced
        expansion = replace(expansion, native=native)
    # A spacing's distance on each layer, by this layout's rules, which
    # explain lists.
    expansion = replace(
        expansion,
        techniques=tuple(v.measured(snapshot.tech) for v in expansion.techniques),
    )
    expansion = _noted_edges(layout, expansion)
    if _explaining.get():
        raise Explained(expansion)
    _check_edges(layout, expansion)
    _check_mirrored_rows(layout, expansion, native)
    if native is not snapshot.native_rows:
        raise LayoutError(
            f"{layout.schematic.name}: draw's rows aren't the layout's "
            "(layout.native_rows), which a lowering may have placed again, wider"
        )
    picture = expansion.picture
    together = [] if picture is None else _gaps_together(picture, expansion, native)
    # The sets of gaps that the room holds equal, each of more than one.
    alike = [images for images in together if len(images) > 1]
    lowerings = 0
    # Each lowering is on the snapshot, where the rows are placed again,
    # wider, and what the one that draws drew is applied to the layout, the
    # techniques stated on the snapshot with it.
    snapshot = _held_images(snapshot, native, alike)
    assert snapshot.native_rows is not None
    native = snapshot.native_rows
    for _ in range(attempts):
        drawn = _drawn_on(snapshot, expansion, native, attempts, alike)
        lowerings += drawn.lowerings
        if isinstance(drawn, Drawn):
            layout.apply(drawn.lowered.routed)
            if top_to_bottom:
                layout.cell.top_to_bottom = True
            layout._completed += [_said(order) for order in drawn.completed]
            return replace(
                drawn, lowerings=lowerings, seconds=time.perf_counter() - start
            )
        if not native.any_free:
            raise _on_its_axis(replace(expansion, native=native), drawn.error)
        room = drawn.needs()
        if room is None or not room.widens or room.gaps is None:
            # The error's own room, which counts every order that draw
            # added, so that the error never names free gaps that draw
            # could have widened; it too holds the images' gaps equal.
            room = drawn.error.room
        if room is None or not room.widens or room.gaps is None:
            error = drawn.error.whatever_the_gaps()
            held = _pinned_images(native, alike, room)
            if held:
                error = error.noted(held)
            raise _on_its_axis(replace(expansion, native=native), error)
        snapshot = snapshot.widened(
            tuple(g.least for g in room.gaps), tuple(g.least for g in room.frames)
        )
        assert snapshot.native_rows is not None
        native = snapshot.native_rows
    raise PictureError(
        f"the rows were placed again {attempts} times, each further apart, "
        "and the picture still needs more room"
    )


@dataclass(frozen=True)
class _Short:
    """A draw whose constraints can't hold on its rows: the error that
    ``draw`` raises unless it widens them, and the room that it widens
    them by (``_needs``)."""

    error: ConstraintError
    needs: Callable[[], Room | None]
    # How many times it lowered the graph on these rows.
    lowerings: int


def _drawn_on(
    snapshot: Snapshot,
    expansion: Expansion,
    native: NativeRows,
    attempts: int,
    alike: Sequence[Sequence[int]] = (),
) -> Drawn | _Short:
    """``draw`` on the rows as ``native`` places them, in ``snapshot``,
    which it doesn't move: completing and turning orders, from scratch; or, where its
    constraints can't hold on them, the error and the room that it needs
    (``_Short``). Either counts the lowerings that it took on them."""
    graph = expansion.graph
    checked = replace(expansion, native=native)
    _check(checked, graph, snapshot.pdk.name)
    completed: list[SpatialOrder] = []
    # The pairs whose order by line made the constraints contradict, which
    # are ordered left to right instead (see _turns).
    turned: set[frozenset[str]] = set()
    # The last error whose orders by line draw turned, which says what room
    # between the rows they need, with the turns before it, which held: if
    # its turns fail too, the error does. An earlier one's room would count
    # orders by line that a later pass turned and that hold so. And the
    # orders that draw had added then.
    turning: ConstraintError | None = None
    before_turns: list[SpatialOrder] = []
    passes = turnings = lowerings = 0
    # Whether a second cut's conflict that wider rows would mend comes up
    # to be turned, as on rows whose gaps are free, where the rows are
    # pinned: until no turn holds, when the lowering keeps its cuts itself
    # (`lowering._lower_doubled`), so that the same rows draw alike
    # whichever of their gaps are free.
    turnable = True
    while passes < attempts:
        try:
            lowerings += 1
            lowered = lower(
                snapshot,
                graph,
                native.pins,
                native.objects,
                native.object_layers,
                native.object_spaces,
                widen=False,
                alike=alike,
                turns=turnable,
            )
            return Drawn(lowered, tuple(completed), native, lowerings)
        except ConstraintError as error:
            # A turn whose order left to right the contacts contradict is no
            # way out: leave it, and report the conflict that it was to undo.
            turns: dict[int, SpatialOrder] = {}
            for i, order in sorted(_turns(expansion, completed, error).items()):
                trial = turns | {i: order}
                orders = [trial.get(k, o) for k, o in enumerate(completed)]
                with_trial = replace(graph, orders=(*expansion.graph.orders, *orders))
                if not checked.contradictions(snapshot.pdk.name, with_trial):
                    turns = trial
            # The orders that the room for widening the rows counts (see
            # _needs): this error's, or, by line, the turned ones'.
            needing, needed = error, completed
            if turns:
                turning, before_turns = error, completed
            elif turning is not None and error.room is None:
                needing, needed = turning, before_turns
                made = error.made
                error = ConstraintError(
                    str(error), error.conflict, partial(_by_line, turning)
                )
                # The failed lowering's constraints, which the loops read,
                # stay on the error made in its place.
                error.made = made
            if not turns and turnable and error.second_cut:
                turnable = False
                continue
            located = error.located(checked.located)
            if not turns:
                return _Short(
                    located,
                    partial(
                        _needs, snapshot, expansion, native, needed, needing, alike
                    ),
                    lowerings,
                )
            if turnings == attempts:
                noted = located.noted(
                    f"(after {attempts} passes of orders that draw turned left to "
                    "right, as the orders that it added by line contradicted the "
                    "constraints)"
                )
                raise _on_its_axis(checked, noted) from None
            turnings += 1
            completed = [turns.get(i, order) for i, order in enumerate(completed)]
            turned |= {frozenset(order.items) for order in turns.values()}
            graph = replace(graph, orders=(*expansion.graph.orders, *completed))
        except Unanchored as error:
            raise _unanchored(checked, error) from None
        except Unproven as error:
            passes += 1
            _crowded(checked, error.lacks, snapshot.pdk.name)
            added = _completions(
                snapshot.tech, expansion, graph.orders, error.lacks, turned
            )
            if not added:
                raise
            completed += added
            # One at a time, so that a contradiction names the order that
            # brought it.
            before = graph.orders
            for i, order in enumerate(added):
                graph = replace(graph, orders=(*before, *added[: i + 1]))
                _check(checked, graph, snapshot.pdk.name, order)
    raise PictureError(f"no proof after {attempts} passes of added orders")


def _unanchored(expansion: Expansion, error: Unanchored) -> PictureError:
    """``error`` where the picture draws what nothing places, and for a
    run's free end, what would place it."""
    said: list[str] = []
    for variable in error.names:
        name, _, axis = variable.rpartition(".")
        if axis not in ("x", "y"):
            name, axis = variable, ""
        way = {"x": " left to right", "y": " bottom to top", "": ""}[axis]
        drawn = expansion.elements.get(name)
        named = f"{drawn[1]} ({name})" if drawn else name
        what = f"nothing places {named}{way}"
        cell = expansion.where(name)
        if cell is not None:
            what = f"line {cell[0] + 1}, column {cell[1] + 1}: {what}"
        if name in expansion.free_ends:
            port = expansion.free_ends[name]
            past = "above" if axis == "y" else "right of"
            what += (
                ": "
                + ("a port holds nothing in place, and " if port else "")
                + f"no order puts the end {past} anything that is placed. Take "
                "the run on to an arrow at the cell's edge, or end it at a label "
                "or at a via that joins something placed"
                + ("; the port may stand anywhere along it" if port else "")
            )
        said.append(what)
    return PictureError("\n".join(said))


def _needs(
    snapshot: Snapshot,
    expansion: Expansion,
    native: NativeRows,
    completed: Sequence[SpatialOrder],
    error: ConstraintError,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """The room between the rows that ``error``'s constraints need, of the
    picture's own orders and those of the orders that draw ``completed``
    that take part in its conflict: the others draw added on these rows,
    and wider rows, on which it draws again from scratch, may not need
    them, so the room that counts them, the error's, may be wider than the
    picture needs. Where the narrowing of the conflict stopped short, as on
    a machine too slow for the solve's budget, its rows are partial, so it
    counts every order that draw completed rather than depend on how far
    it got. Each set of ``alike``, the gaps that the picture's declarations
    keep each other's images (``_gaps_together``), is held equal, so that
    the rows stand as their images do."""
    conflict = error.conflict
    if conflict is None:
        return None
    if conflict.chooses and not across_rows(conflict, bool(native.frames)):
        # A choice of the same metal that no place holds, whatever the gaps
        # between the rows, whose room, a solve of every choice, would cost
        # the solve's budget for nothing.
        return None
    taking = [
        order
        for order in completed
        if conflict.stopped
        or any(row.reason.startswith(f"{order.label(0)}: ") for row in conflict.rows)
    ]
    graph = replace(expansion.graph, orders=(*expansion.graph.orders, *taking))
    return room(
        snapshot,
        graph,
        native.pins,
        native.objects,
        native.object_layers,
        native.object_spaces,
        alike=alike,
    )


def _by_line(turning: ConstraintError) -> Room | None:
    """The room between the rows that ``turning``'s constraints need, where
    draw turned the orders by line that took part in them, and the turns
    failed too."""
    room = turning.room
    if turning.unfound:
        # Said by the error that this room is for, as finding it failed.
        raise RoomUnfound(turning.unfound)
    if room is None or room.gaps is None:
        return None
    return replace(
        room,
        of="Kept by line rather than turned left to right, the orders that draw "
        "added and more room between the rows",
    )


def _turns(
    expansion: Expansion, completed: Sequence[SpatialOrder], error: ConstraintError
) -> dict[int, SpatialOrder]:
    """The orders by line among ``completed`` that take part in ``error``'s
    conflict, and those between their objects' images under each of the
    picture's symmetry declarations, by their index, each turned to the
    order left to right that the picture states between its two objects
    too, where it draws them in different columns as well as on different
    lines: diagonal neighbours, which the proof may need apart either way,
    and which the rows' room may let stand beside each other but not one
    above the other. An image's order would take part in a conflict as its
    image's does, which the correspondence holds it to, so it turns in the
    same pass rather than a lowering later. Nothing turns for a conflict
    that the solve's budget left unnarrowed (``stopped``), whose rows depend
    on how fast the machine solved."""
    conflict = error.conflict
    if conflict is None or conflict.stopped:
        return {}
    rows = conflict.rows

    def takes_part(order: SpatialOrder) -> bool:
        # As the lowering gives its constraints' reasons; completed orders
        # all have names, so their index among the graph's orders is moot.
        label = f"{order.label(0)}: "
        return any(row.reason.startswith(label) for row in rows)

    pairs = {frozenset(order.items) for order in completed if takes_part(order)}
    pairs |= {
        frozenset(image[n] for n in pair)
        for image in _images(expansion.graph)
        for pair in pairs
        if all(n in image for n in pair)
    }
    turns: dict[int, SpatialOrder] = {}
    for i, order in enumerate(completed):
        if order.direction == "left_to_right" or frozenset(order.items) not in pairs:
            continue
        beside = expansion.relate(*order.items, beside=True)
        if beside is not None:
            turns[i] = replace(beside, layers=order.layers)
    return turns


def _images(graph: core.Graph) -> list[dict[str, str]]:
    """Each correspondence of ``graph`` as a map from a routing object's
    name to its image's: the points that it pairs, either way round, and
    the segments whose ends are images of each other's."""
    images: list[dict[str, str]] = []
    ends = {frozenset((s.start, s.end)): s.name for s in graph.segments}
    for c in graph.correspondences:
        image = {a: b for a, b in c.pairs} | {b: a for a, b in c.pairs}
        for s in graph.segments:
            if s.start in image and s.end in image:
                mate = ends.get(frozenset((image[s.start], image[s.end])))
                if mate is not None:
                    image[s.name] = mate
        images.append(image)
    return images


def _crowded(expansion: Expansion, lacks: Sequence[Lack], pdk: str) -> None:
    """Raise for two contacts of a track that two rows share whose vias,
    escapes or accesses the separation proof lacks apart: the contacts fix
    their x and the track their y, so no order can part them. One row's
    contacts of a net stand further apart than a via's pitch; two rows' may
    not."""
    native = expansion.native
    if native is None:
        return
    for lack in lacks:
        if lack.first_fill or lack.second_fill:
            # A fill's lack names the objects whose pads it joins, not the
            # shape too near it, so their contacts don't say whether an
            # order can part the two.
            continue
        a, b = expansion.shared.get(lack.first), expansion.shared.get(lack.second)
        if a is None or b is None or a[0] != b[0] or a[1] == b[1]:
            continue
        found = contacts.contacts(native)
        one, two = sorted((found[a[1]], found[b[1]]), key=lambda c: c.x)
        layers = " and ".join(dict.fromkeys((lack.first_layer, lack.second_layer)))
        raise PictureError(
            f"{a[0]}: {one}, at x {contacts.um(one.x)}, and {two}, at x "
            f"{contacts.um(two.x)}, are {contacts.um(two.x - one.x)} µm apart on "
            f"{pdk}, too near for a via each on one track: the lowering's proof "
            f"lacks {expansion.located(lack.first)} and "
            f"{expansion.located(lack.second)} apart on {layers}, which no order "
            "can give, as the contacts fix their x. Collect the two rows' "
            "contacts on two tracks; one via for both (proposals/"
            "routing_pictures.md, gap 8) isn't drawn yet"
        )


def _on_its_axis(expansion: Expansion, error: ConstraintError) -> ConstraintError:
    """``error``, with a note for each point in its conflict that a
    declaration holds on its axis across x as its own image: where the axis
    stands, midway between the declaration's two contacts, and the contact,
    or the gap between two, that the picture draws the point at, with their
    x, which the conflict reaches only through a chain of its rows."""
    native, conflict = expansion.native, error.conflict
    if native is None or conflict is None:
        return error
    found = contacts.contacts(native)
    sources = {
        n.name: n.source for n in expansion.graph.nodes if isinstance(n, core.Pin)
    }
    notes: list[str] = []
    for row in conflict.rows:
        # The row names the point twice, its own image, then what it's about.
        own = len(row.names) > 1 and row.names[0] == row.names[1]
        point = row.names[0] if own else ""
        if not point or dict(row.terms) != {point + ".x": 2}:
            continue
        # The declaration whose row it is, which its reason names first.
        held = next(
            (
                c
                for c in expansion.graph.correspondences
                if row.reason.startswith(c.name + ": ")
                and c.transform in ("mirror_x", "half_turn")
                and "x" not in c.free
            ),
            None,
        )
        about = [sources.get(p, p) for p in held.about] if held else []
        if held is None or any(p not in found for p in about):
            continue
        a, b = (found[p] for p in about)
        # Midway between the two contacts' windows, as the lowering's.
        twice = sum(native.pins[p].rect.x0 + native.pins[p].rect.x1 for p in about)
        note = (
            f"{expansion.located(point)} is its own image under {held.transform}, "
            f"which holds it on its axis, at x {contacts.um(twice // 4)}, "
            f"midway between {a} and {b}"
        )
        cell = expansion.where(point)
        for taken, at, _ in expansion.taken:
            left, _, right = taken.partition("|")
            if at != cell or left not in found or (right and right not in found):
                continue
            one = found[left]
            if right:
                two = found[right]
                note += (
                    f"; the picture draws it in the gap between {one}, at x "
                    f"{contacts.um(one.x)}, and {two}, at x {contacts.um(two.x)}"
                )
            else:
                note += f"; the picture draws it at {one}, at x {contacts.um(one.x)}"
            break
        notes.append(note)
    return error.noted("\n".join(notes)) if notes else error


def _completions(
    tech: Tech,
    expansion: Expansion,
    orders: Sequence[SpatialOrder],
    lacks: Sequence[Lack],
    turned: Collection[frozenset[str]] = (),
) -> list[SpatialOrder]:
    """The orders that the picture states between the objects of ``lacks``,
    each on the layer of its two shapes, those between the same two objects
    merged, but for those that ``orders`` already give: an order that keeps
    the two shapes apart, on every layer or on the ones this one would,
    can't be the proof's lack. Two objects ``turned`` are ordered left to
    right."""

    def given(order: SpatialOrder) -> bool:
        return any(
            o.items == order.items
            and (
                not o.layers
                or (bool(order.layers) and set(order.layers) <= set(o.layers))
            )
            for o in orders
        )

    added: dict[tuple[str, tuple[str, ...]], SpatialOrder] = {}
    for lack in lacks:
        order = expansion.relate(lack.first, lack.second)
        if order is None:
            continue
        if frozenset(order.items) in turned:
            order = expansion.relate(lack.first, lack.second, beside=True) or order
        if lack.first_layer == lack.second_layer and lack.first_layer:
            runs = expansion.joined.get(frozenset(order.items), frozenset())
            order = replace(order, layers=_completing(tech, lack.first_layer, runs))
        if given(order):
            continue
        key = (order.direction, order.items)
        known = added.get(key)
        if known is None:
            added[key] = order
        elif known.layers and order.layers:
            layers = tuple(dict.fromkeys((*known.layers, *order.layers)))
            added[key] = replace(known, layers=layers)
        else:
            added[key] = replace(known, layers=())
    return list(added.values())


def _completing(tech: Tech, layer: str, runs: Collection[str] = ()) -> tuple[str, ...]:
    """The layers of an order that keeps apart two shapes on ``layer``: that
    layer alone, as on every layer it would also keep apart the objects'
    other pads, which the proof didn't ask for (the StrongARM's input
    fingers doubled on gf180mcuD then had no room with layered orders); with
    a cut, the metals whose pads enclose it, which face wherever the cuts
    do, but for the layers of ``runs`` that join the two objects, two vias,
    whose pads on them are one conductor: a column, or a track, along which
    the pads may overlap."""
    if not tech.is_cut(layer):
        return (layer,)
    return (
        layer,
        *(m for m in tech.connects(layer) if m in tech.metals and m not in runs),
    )


def _check(
    expansion: Expansion,
    graph: core.Graph,
    pdk: str,
    added: SpatialOrder | None = None,
) -> None:
    """Raise for the first claim that the contacts contradict. Once draw
    has added an order, every claim found involves one that it added, which
    explain doesn't see."""
    found = expansion.contradictions(pdk, graph)
    if not found:
        return
    others = f"{len(found) - 1} more" if len(found) > 1 else ""
    if added is None:
        note = f"{others}, which explain lists" if others else ""
    else:
        a, b = (expansion.located(item) for item in added.items)
        word = "left of" if added.direction == "left_to_right" else "below"
        note = (
            f"after draw added {a} {word} {b}, an order that the lowering's proof "
            "needed" + (f"; {others}" if others else "")
        )
    raise PictureError(found[0] + (f"\n({note})" if note else ""))


_DRAW_TO: dict[glyphs.Side, str] = {
    "top": "column to the picture's first line",
    "bottom": "column to the picture's last line",
    "left": "track to the picture's leftmost column",
    "right": "track to the picture's rightmost column",
}


def _frame_of(symmetry: Symmetry, native: NativeRows) -> int | None:
    """The place, left to right from 0, of the frame that ``symmetry``
    holds, which ``expand`` checks that it names; None for a declaration
    over a picture of one frame, which names none."""
    if symmetry.frame is None:
        return None
    return [f.name for f in native.frames].index(symmetry.frame)


def _columns(picture: Picture, frame: int | None) -> tuple[int, int]:
    """The first and last columns of ``picture`` that a declaration of
    ``frame`` holds: from the column after the span of the frame before it
    to the one before the next frame's span, the gaps either side
    included, whose columns are both neighbours'; every column, where it
    names no frame."""
    if frame is None:
        return 0, picture.width
    spans = picture.frames
    first = spans[frame - 1][1] + 1 if frame > 0 else 0
    last = spans[frame + 1][0] - 1 if frame + 1 < len(spans) else picture.width
    return first, last


def _within(picture: Picture, symmetry: Symmetry) -> tuple[int, int]:
    """The first and last lines of ``picture`` that ``symmetry`` holds."""
    if symmetry.within is None:
        return 0, len(picture.lines) - 1
    lines: list[int] = []
    for name in symmetry.within:
        band = next((b for b in picture.bands if b.name == name), None)
        if band is not None:
            lines.extend(band.lines)
            continue
        named = [k for k, v in picture.line_names.items() if v == name]
        if not named:
            raise PictureError(f"no row or line named {name}")
        lines.extend(named)
    return min(lines), max(lines)


def _twice_y(picture: Picture, symmetry: Symmetry, frame: int | None = None) -> int:
    """Twice the line of the axis about which ``symmetry`` turns
    ``picture`` top to bottom: midway between the first pair of rows that
    it pairs, of ``frame``'s rows where it holds one frame, else between
    its first and last lines."""
    bands = {b.name: b for b in picture.bands if frame is None or b.frame == frame}
    for a, b in symmetry.pairs.items():
        if a in bands and b in bands:
            upper, lower = sorted((bands[a], bands[b]), key=lambda band: band.lines[0])
            return upper.lines[0] + lower.lines[-1]
    if symmetry.within is None:
        raise PictureError(
            f"{symmetry.transform} needs a pair of rows, or within=(first, last)"
        )
    first, last = _within(picture, symmetry)
    return first + last


# The groups' rules that keep their members' centroids together across y,
# which the gaps between their rows can move apart.
_ACROSS_ROWS = (
    circuit_pb2.MatchGroup.COMMON_CENTROID,
    circuit_pb2.MatchGroup.EQUAL_SECOND_MOMENTS,
)


def _gaps_together(
    picture: Picture, expansion: Expansion, native: NativeRows
) -> list[list[int]]:
    """The gaps between ``native``'s rows (by their place in
    ``native.adjacent``) that move together, as each a declaration's image:
    a declaration that turns the rows top to bottom (mirror_y, half_turn)
    and maps points onto each other keeps the gaps that the lowering
    derives within its lines each other's images, as the mirror bank's does
    (one that maps nothing keeps nothing); where frames stand side by side,
    those of the frame that it holds. Each gap is in one list; one that no
    declaration pairs is alone in its own."""
    names = [r.declaration.name for r in native.rows]
    bands = {b.name: b for b in picture.bands}
    # Each row by its frame and its lines, as the picture draws it.
    rows = {
        (bands[n].frame, bands[n].lines): i for i, n in enumerate(names) if n in bands
    }
    gaps = native.adjacent
    index = {pair: k for k, pair in enumerate(gaps)}
    parent = list(range(len(gaps)))

    def find(gap: int) -> int:
        while parent[gap] != gap:
            gap = parent[gap]
        return gap

    for declared, pairs, _ in expansion.symmetry:
        if declared.transform not in ("mirror_y", "half_turn") or not pairs:
            continue
        frame = _frame_of(declared, native)
        twice = _twice_y(picture, declared, frame)
        first, last = _within(picture, declared)
        image: dict[int, int] = {}
        for (held, lines), i in rows.items():
            if (frame is None or held == frame) and first <= lines[0] <= lines[
                -1
            ] <= last:
                mirrored = tuple(sorted(twice - line for line in lines))
                if (held, mirrored) in rows:
                    image[i] = rows[(held, mirrored)]
        # The gap between two rows, the one above and the one below, is the
        # image of the one between their images, turned over.
        for gap, (above, below) in enumerate(gaps):
            a, b = image.get(above), image.get(below)
            if a is not None and b is not None and (b, a) in index:
                parent[find(gap)] = find(index[(b, a)])
    together: dict[int, list[int]] = {}
    for gap in range(len(parent)):
        together.setdefault(find(gap), []).append(gap)
    return list(together.values())


def _placed_gaps(native: NativeRows) -> list[int]:
    """The gaps between ``native``'s rows as placed, by their place in
    ``NativeRows.adjacent``."""
    rows = native.rows
    return [rows[u].envelope.y0 - rows[v].envelope.y1 for u, v in native.adjacent]


def _gap_name(native: NativeRows, k: int) -> str:
    u, v = native.adjacent[k]
    return f"{native.rows[u].declaration.name} to {native.rows[v].declaration.name}"


def _held_images(
    snapshot: Snapshot, native: NativeRows, alike: Sequence[Sequence[int]]
) -> Snapshot:
    """``snapshot`` with the rows as ``draw`` first lowers on them: each set of gaps that the
    picture's declarations keep each other's images (``alike``) placed
    equal, each gap of it that the layout lets widen as wide as the widest
    of the set is placed, or, where the layout pins one, as the pinned one
    is placed, so that the rows stand as their images do before any room
    widens them, which then holds them equal; placed again only where one
    is narrower. The rules or an author's ``at_least`` can place images
    apart, and a draw whose routing fits there would keep them so. Raises
    a PictureError where the pinned ones of a set are placed at different
    widths, or one that the layout lets widen is placed wider than its
    pinned image, or where the rows can't be placed so."""
    placed = _placed_gaps(native)
    gaps = list(placed)
    for images in alike:
        pinned = [k for k in images if not native.free[k]]
        widths = sorted({placed[k] for k in pinned})
        if len(widths) > 1:
            raise PictureError(
                "the picture's declarations keep the gaps "
                + ", ".join(f"{_gap_name(native, k)} {placed[k]} nm" for k in pinned)
                + " each other's images, but the layout places them at different "
                f"widths, which it pins: state both {widths[-1]} nm, or each at least "
                f"{widths[-1]} nm"
            )
        width = widths[0] if widths else max(placed[k] for k in images)
        for k in images:
            if not native.free[k]:
                continue
            if placed[k] > width:
                raise PictureError(
                    f"the gap {_gap_name(native, k)} is placed {placed[k]} nm apart "
                    "(by the rules, or by its at_least), wider than its image under "
                    f"the picture's symmetry, {_gap_name(native, pinned[0])}, which "
                    f"the layout pins at {width} nm: state that one at least "
                    f"{placed[k]} nm, or let it widen (auto)"
                )
            gaps[k] = width
    if gaps == placed:
        return snapshot
    frames = native.frames
    apart = tuple(b.envelope.x0 - a.envelope.x1 for a, b in pairwise(frames))
    held = ", ".join(
        f"{_gap_name(native, k)} {gaps[k]} nm (placed {placed[k]})"
        for k in range(len(gaps))
        if gaps[k] != placed[k]
    )
    try:
        return snapshot.widened(tuple(gaps), apart)
    except LayoutError as error:
        raise PictureError(
            f"draw places the rows again, each gap as wide as its images under "
            f"the picture's symmetry ({held}), but they can't be placed so: {error}"
        ) from error


def _pinned_images(
    native: NativeRows, alike: Sequence[Sequence[int]], room: Room | None
) -> str:
    """A note for an error whose ``room`` widens a gap that the layout pins
    and that holds images that it lets widen as wide (``_held_images``):
    which they are; else empty."""
    if room is None or room.gaps is None:
        return ""
    held = [
        (k, p)
        for images in alike
        for p in images
        if not native.free[p] and room.gaps[p].least > room.gaps[p].placed
        for k in images
        if native.free[k]
    ]
    if not held:
        return ""
    pairs = ", ".join(
        f"{_gap_name(native, k)} as wide as {_gap_name(native, p)}" for k, p in held
    )
    return (
        f"(draw holds {pairs}: the picture's declarations keep them each other's "
        "images, and the layout pins the second. Let both widen (auto), or state "
        "both; a value stated from this room may need another step, as the room "
        "is the least for these constraints, not for those that a wider "
        "placement draws)"
    )


def _check_mirrored_rows(
    layout: Layout, expansion: Expansion, native: NativeRows
) -> None:
    """Refuse a matched group whose centroids the gaps that the lowering
    derives could move apart. A gap that widens moves the rows above it
    against those below, and the members' centroids by each one's share of
    its places below it: apart, where the shares differ. Gaps that a
    declaration keeps each other's images (``_gaps_together``) widen
    together, as draw holds them equal (``lower``'s ``alike``), and a
    pinned one holds its images (``_held_images``), by the members' shares
    below them summed, which a member placed alike in each row and its
    image gives each the same. A declaration over the mirror bank's middle
    rows alone let the gaps it derived put its middle pair 35 nm off the
    array's middle at another size. Where frames stand side by side, a gap
    between a frame's rows moves the rows away from its aligned row against
    every other frame's; and a gap between frames moves the frames right of
    it across, the members' centroids by each one's share of its places
    there, which no declaration pairs, where the lowering may widen it or
    any gap that moves it (``_moving_frames``), as a pinned one is set
    again by the rules between the frames at their new heights."""
    picture = expansion.picture
    if picture is None or not native.any_free:
        return
    places: list[dict[str, int]] = []
    for placed in native.rows:
        declared = placed.declaration
        counts: dict[str, int] = {}
        if isinstance(declared, Transistors):
            for device in (*declared.left, *(declared.right or ())):
                counts[device] = counts.get(device, 0) + 1
        places.append(counts)
    together = _gaps_together(picture, expansion, native)
    for intent in layout.schematic.module.netlist.intents:
        if intent.WhichOneof("kind") != "match":
            continue
        if not set(intent.match.geometry) & set(_ACROSS_ROWS):
            continue
        members = tuple(intent.match.members)
        totals = {m: sum(p.get(m, 0) for p in places) for m in members}
        rows = [i for i, p in enumerate(places) if any(p.get(m) for m in members)]
        if len(rows) < 2 or not all(totals.values()):
            continue

        def away(gap: int, member: str) -> Fraction:
            # The member's share of its places in the rows that the gap moves
            # against the others: those below it, in its frame; where frames
            # stand side by side, those away from the frame's aligned row,
            # which stays where it is: below the gap where the aligned row
            # stands above it, else above it, which move up against the
            # other frames.
            upper, lower = native.adjacent[gap]
            frame = native.rows[upper].frame
            held = dict(
                zip((f.name for f in native.frames), native.aligned, strict=True)
            )
            side = (
                range(upper + 1)
                if frame in held and held[frame] >= lower
                else range(lower, len(places))
            )
            moved = sum(
                places[r].get(member, 0)
                for r in side
                if native.rows[r].frame == native.rows[upper].frame
            )
            return Fraction(moved, totals[member])

        def right(gap: int, member: str) -> Fraction:
            # The rows of the frames right of a gap between frames.
            after = {f.name for f in native.frames[gap + 1 :]}
            beyond = sum(
                places[r].get(member, 0)
                for r in range(len(places))
                if native.rows[r].frame in after
            )
            return Fraction(beyond, totals[member])

        moving = sorted(
            gap
            for gaps in together
            # A stated gap holds its images where it is (_held_images).
            if all(native.free[g] for g in gaps)
            and len({sum(away(g, m) for g in gaps) for m in members}) > 1
            for gap in gaps
        )
        if not moving:
            _check_across_frames(native, members, right)
            continue
        top, bottom = (native.rows[r].declaration.name for r in (rows[0], rows[-1]))
        listed = ", ".join(
            f"{native.rows[native.adjacent[g][0]].declaration.name} to "
            f"{native.rows[native.adjacent[g][1]].declaration.name}"
            for g in moving
        )
        which = f"gap {listed}" if len(moving) == 1 else f"gaps {listed}"
        those = "that gap" if len(moving) == 1 else "those gaps"
        raise PictureError(
            f"{'/'.join(members)} stand in rows {top} to {bottom} in unequal "
            f"shares, and the lowering derives the {which}, which could move the "
            "members' centroids apart, as no declaration pairs each with an image "
            f"that moves them back: state {those}, or place each member alike in "
            "each row and its image and declare mirror_y (or half_turn) "
            f"within=({top!r}, {bottom!r}) over points drawn alike, which keeps "
            "the gaps that it derives each other's images"
        )


def _check_across_frames(
    native: NativeRows,
    members: Sequence[str],
    right: Callable[[int, str], Fraction],
) -> None:
    """Refuse ``members`` of a matched group in unequal shares (``right``,
    each one's share of its places right of a gap between frames) on the
    two sides of a gap between frames that the lowering may move."""
    for k in range(len(native.frames) - 1):
        if len({right(k, m) for m in members}) == 1:
            continue
        movers = _moving_frames(native, k)
        if not movers:
            continue
        left, after = native.frames[k].name, native.frames[k + 1].name
        how = (
            "the lowering derives that gap"
            if native.frames_free[k]
            else "the rules between the frames set that pinned gap again at the "
            "heights where the lowering places them"
        )
        raise PictureError(
            f"{'/'.join(members)} stand on both sides of the gap between frames "
            f"{left} and {after} in unequal shares, and {how}, which could move the "
            "members' centroids apart: state as numbers the gaps that move it "
            f"({', '.join(movers)}), or place each member's share of its places on "
            "each side of it alike"
        )


def _moving_frames(native: NativeRows, k: int) -> list[str]:
    """The gaps that a lowering may widen which can move the gap between
    frames ``k`` and ``k + 1`` across: that gap, where it is free; a gap
    between frames before it, which moves the frames from there on against
    those before, whose shapes the rules keep frame ``k + 1`` from too; and
    a gap between the rows of any frame up to ``k + 1``, which places the
    frames again at new heights, where the rules between their shapes set
    the gap again, though it is pinned (``Layout.place_frames``)."""
    names = [f.name for f in native.frames]
    found = [
        f"frames {names[j]} to {names[j + 1]}"
        for j in range(k + 1)
        if native.frames_free[j]
    ]
    up_to = set(names[: k + 2])
    found += [
        f"{native.rows[u].declaration.name} to {native.rows[v].declaration.name}"
        for (u, v), loose in zip(native.adjacent, native.free, strict=True)
        if loose and native.rows[u].frame in up_to
    ]
    return found


def _check_edges(layout: Layout, expansion: Expansion) -> None:
    """Each port that the picture exports and the schematic says a parent
    joins at an edge of the cell has a pin that an arrow takes to that edge.
    A port the picture doesn't export is left to ``Layout.finish``, which
    checks the pins whoever drew them: a block that draws a port's edge pin
    itself doesn't export the port from its picture."""
    graph = expansion.graph
    located = expansion.located
    nodes = {n.name: n for n in graph.nodes}
    segments = {s.name: s for s in graph.segments}
    # The conductors, by a node of each: wires join their ends, vias what
    # they stand on.
    parent: dict[str, str] = {}

    def find(name: str) -> str:
        while parent.get(name, name) != name:
            name = parent[name]
        return name

    for s in graph.segments:
        parent[find(s.start)] = find(s.end)
    for n in graph.nodes:
        if isinstance(n, core.Via) and n.at is not None:
            parent[find(n.name)] = find(n.at)
    for net, edge in sorted(layout.schematic.edges.items()):
        exported = _exported(graph, net)
        if not exported:
            continue
        reaching = [
            s.name
            for s in graph.segments
            if any(
                isinstance(node := nodes.get(end), core.Boundary) and node.side == edge
                for end in (s.start, s.end)
            )
        ]
        if set(exported) & set(reaching):
            continue
        glyph = glyphs.EDGE_GLYPH[edge]
        pins = (
            f"its pin, {located(exported[0])}, ends at no {glyph}"
            if len(exported) == 1
            else f"none of its pins ({', '.join(map(located, exported))}) ends "
            f"at a {glyph}"
        )
        joined = {find(segments[name].start) for name in exported if name in segments}
        same = [name for name in reaching if find(segments[name].start) in joined]
        how = (
            f"{located(same[0])} does: move the port onto it"
            if same
            else f"draw its pin's {_DRAW_TO[edge]} and end it with {glyph}"
        )
        raise PictureError(
            f"the schematic says that a parent joins {net} at the {edge} edge, but "
            f"{pins}: {how}"
        )


def _noted_edges(layout: Layout, expansion: Expansion) -> Expansion:
    """``expansion`` with a note, for explain, at each label of a port that
    the schematic declares no edge for and whose pins the picture's arrows
    take to one edge of the cell only: a parent can join it at that edge
    alone, which the schematic doesn't say, so that the block declares the
    edge once a parent is to join it there (decisions/layout_library.md,
    "Where a parent joins a port is the schematic's, ...")."""
    graph = expansion.graph
    nodes = {n.name: n for n in graph.nodes}
    segments = {s.name: s for s in graph.segments}
    edges = layout.schematic.edges
    notes: list[tuple[Cell, str]] = []
    for cell, (text, net) in sorted(expansion.ports.items()):
        if net in edges:
            continue
        sides = {
            node.side
            for name in _exported(graph, net)
            for end in (segments[name].start, segments[name].end)
            if isinstance(node := nodes.get(end), core.Boundary)
        }
        if len(sides) == 1:
            (side,) = sides
            notes.append(
                (
                    cell,
                    f"{text}: port {net}, reaching only the cell's {side} edge, "
                    "which the schematic doesn't declare: a parent that is to join "
                    f'it there needs edge="{side}"',
                )
            )
    return replace(expansion, notes=(*expansion.notes, *notes)) if notes else expansion


def _no_column(label: Label, why: str) -> str:
    """Why a port marked ↕ exports nothing: it is on no column."""
    return (
        f"{label.text}{glyphs.BOTH} exports the whole column that its port is "
        f"on, from end to end, but {why}"
    )


def _exported(graph: core.Graph, net: str) -> list[str]:
    """The segments that the pins of ``net`` are: each exported segment,
    and, for a run's export, every segment of its straight run, in the
    graph's order."""
    exports = [e for e in graph.exports if e.net == net]
    names = {e.segment for e in exports}
    if any(e.run for e in exports):
        alias = {
            n.name: n.at if isinstance(n, core.Via) and n.at else n.name
            for n in graph.nodes
        }
        for run in straight_runs(graph.segments, alias):
            members = {s.name for s in run}
            if any(e.run and e.segment in members for e in exports):
                names |= members
    return [s.name for s in graph.segments if s.name in names]


def expand(
    picture: Picture,
    native: NativeRows,
    *,
    name: str,
    symmetry: Sequence[Symmetry] = (),
    techniques: Sequence[Stated] = (),
) -> Expansion:
    """The routing ``picture`` states on ``native``'s rows. Each generated
    order separates its two items only on the layers where they face; a row
    or a rail faces on all of them (see the proposal's finding 2).

    ``techniques`` are statements of the techniques that the picture draws
    (``shield``, ``clear``, ``spacing``), which it is checked against, and a
    spacing becomes the routing IR's, which the lowering keeps: a PictureError
    names each way that it breaks them, but while ``explaining``, when the
    expansion lists them instead."""
    return _Expander(picture, native, name).expand(symmetry, techniques)


def _passing(cell: Cell, layer: str, what: str) -> PictureError:
    """An overlay's run of ``layer`` over metal of its layer below, ``what``,
    at a cell of the picture below."""
    return PictureError(
        f"line {cell[0] + 1}, column {cell[1] + 1} of the picture below: the "
        f"overlay's {layer} run passes over {what} without joining it, which "
        f"would short them on {layer}: an overlay's run passes over metal of "
        "other layers only; join them with a via, or draw one on another layer"
    )


def _error(cell: Cell, message: str) -> PictureError:
    return PictureError(f"line {cell[0] + 1}, column {cell[1] + 1}: {message}")


def _one_layer(cell: Cell, layers: Sequence[str], runs: Sequence[Run]) -> PictureError:
    """A via at ``cell`` that joins ``layers``, one or none, saying where a
    run of another layer passes a cell beside it without joining it, as a
    column drawn a cell out of line passes its via; but not an overlay's,
    which would join it with a via of its own."""
    message = f"a via joins two layers; this one has {'one' if layers else 'none'}"
    line, col = cell
    for run in runs if layers else ():
        if run.overlaid or run.layer in layers:
            continue
        across = "on the via's line" if run.horizontal else "in the via's column"
        sides = (
            ((line - 1, col), (line + 1, col))
            if run.horizontal
            else ((line, col - 1), (line, col + 1))
        )
        for at in sides:
            if at in run.cells:
                message += (
                    f", {layers[0]}, and an {run.layer} run passes beside it "
                    f"without joining it, at line {at[0] + 1}, column {at[1] + 1}: "
                    f"draw that run {across}, if they are to join"
                )
                return _error(cell, message)
    return _error(cell, message)


Orderable = Point | Wire | Obstacle


@dataclass
class _Item:
    """Something drawn that an order can name, with its picture extent."""

    ref: Orderable
    lines: tuple[int, int]  # first and last line
    cols: tuple[int, int]  # first and last column
    layers: frozenset[str]
    net: str
    native: bool = False  # x fixed natively: no left-right order to another
    band: str | None = None  # an obstacle's own row
    left_ref: Orderable | None = None
    right_ref: Orderable | None = None
    ends: frozenset[str] = frozenset()  # the points it touches
    cell: Cell | None = None  # a cell on its line, to find its track

    def touches(self, other: _Item) -> bool:
        mine = self.ends | {self.ref.name}
        theirs = other.ends | {other.ref.name}
        return bool(mine & theirs)


@dataclass
class _Beside:
    """What is drawn in one column, on one side of rows that have none of
    its layers (_Expander._beside_row): the line where it first stands
    beside one, its layers and nets, and each row by its first line there."""

    line: int
    layers: set[str] = field(default_factory=set)
    nets: set[str] = field(default_factory=set)
    rows: dict[str, int] = field(default_factory=dict)


@dataclass(frozen=True)
class _Narrower:
    """A note whose access landing or collector track may stand over its row."""

    index: int
    landings: frozenset[str]
    band: Band
    side: EscapeSide
    collector: bool = False


@dataclass
class _Expander:
    picture: Picture
    native: NativeRows
    name: str
    design: Design = field(init=False)
    rows: dict[str, NativeRow] = field(init=False)
    points: dict[Cell, Point] = field(default_factory=dict)
    wires: dict[int, Wire] = field(default_factory=dict)  # run index -> wire
    buses: dict[int, Collector] = field(default_factory=dict)  # run index -> collector
    consumed: set[int] = field(default_factory=set)  # runs realized otherwise
    bundles: dict[tuple[str, str, str], Bundle] = field(default_factory=dict)
    collectors: dict[int, Collector] = field(default_factory=dict)  # by label index
    items: list[_Item] = field(default_factory=list)
    run_nets: dict[int, str] = field(default_factory=dict)
    node_nets: dict[Cell, str] = field(default_factory=dict)
    names: set[str] = field(default_factory=set)
    obstacles: dict[str, Obstacle] = field(default_factory=dict)
    rail_obstacles: dict[str, Obstacle] = field(default_factory=dict)
    tracks: dict[Cell, int] = field(default_factory=dict)
    rail_pins: dict[tuple[str, int], Terminal] = field(default_factory=dict)
    straps: dict[str, list[tuple[int, Wire]]] = field(default_factory=dict)
    label_straps: dict[int, list[Wire]] = field(default_factory=dict)
    port_nets: dict[Cell, str] = field(default_factory=dict)  # by label start
    notes: list[tuple[Cell, str]] = field(default_factory=list)
    taken: list[tuple[str, Cell, str]] = field(default_factory=list)
    elements: dict[str, tuple[Cell, str]] = field(default_factory=dict)
    free_ends: dict[str, str] = field(default_factory=dict)
    # What stands beside rows that have none of its layers, by its columns
    # and side, for Expansion.beside_rows.
    beside_rows: dict[tuple[tuple[int, int], _Along], _Beside] = field(
        default_factory=dict
    )
    # Accesses and collectors whose contacts all stop short of their row's
    # widest, marked by _mark_narrower where no order keeps them beyond it.
    narrower: list[_Narrower] = field(default_factory=list)
    # The wire that each port label exports, by the label's start.
    port_wires: dict[Cell, str] = field(default_factory=dict)
    # What labels and annotations join besides runs and vias, and each
    # net's ports by what they export, for the statements' landings
    # (statements.Traced); the first contact of each annotation's straps,
    # by the label's id, which a port after it exports.
    joins: list[tuple[statements.Key, statements.Key]] = field(default_factory=list)
    port_keys: dict[str, set[statements.Key]] = field(default_factory=dict)
    label_keys: dict[int, str] = field(default_factory=dict)
    # Where each element that the symmetry check reports is drawn.
    checked_at: dict[str, Cell] = field(default_factory=dict)
    # The pairs of vias that a run joins, and its layers (see _joined).
    joined: dict[frozenset[str], frozenset[str]] = field(default_factory=dict)
    # The wires that take each rail on to the cell's edges, by line, and
    # those of them that go on from a landing beyond the row's bracket, whose
    # pin is the whole straight run of the rail's m1 from the rail's end.
    rail_wires: dict[str, list[Wire]] = field(default_factory=dict)
    rail_runs: set[str] = field(default_factory=set)
    # The rows' sides where landings stand beyond the bracket, and those
    # landings, by row (_beyond).
    extended: set[tuple[str, str]] = field(default_factory=set)
    landed: dict[str, set[str]] = field(default_factory=dict)
    # The bundles of tracks that two rows share, by name: each contact's
    # row, and which of that row's it is, and of how many (see _shared).
    shared: dict[str, dict[str, tuple[str, int, int]]] = field(default_factory=dict)
    # Their members: Expansion.shared.
    track_members: dict[str, tuple[str, str]] = field(default_factory=dict)
    # The landings on collectors' tracks (◆), by name: the collector's name
    # and the track's layer, on which two of one track's landings are one
    # conductor.
    track_landings: dict[str, tuple[str, str]] = field(default_factory=dict)
    # The pins of passive terminals that runs start at, by the run's index
    # and its end: 0 its first cell's, 1 its last's (_terminals).
    terminal_ends: dict[tuple[int, int], Terminal] = field(default_factory=dict)
    naming: Names = field(init=False)

    def __post_init__(self) -> None:
        self.design = Design(self.name)
        self.rows = {r.declaration.name: r for r in self.native.rows}
        self.naming = Names(self.picture)

    # Names --------------------------------------------------------------

    def unique(self, base: str) -> str:
        name, i = base, 1
        while name in self.names:
            i += 1
            name = f"{base}.{i}"
        self.names.add(name)
        return name

    @staticmethod
    def at(cell: Cell) -> str:
        return contacts.at(cell)

    def note(self, cell: Cell, text: str) -> None:
        self.notes.append((cell, text))

    @staticmethod
    def contacts(bundle: Bundle, row: str, label: Label) -> str:
        kind = "gate" if label.terminal_kind == "gate" else "sd"
        n = len(bundle.contacts)
        if n == 1:
            return f"{row}'s one {label.net} {kind} contact"
        return f"{row}'s {n} {label.net} {kind} contacts"

    def which(self, bundle: Bundle, terminal: Terminal) -> str:
        """Which of a bundle's contacts ``terminal`` is, and its x; on a
        track that two rows share, which of its row's too."""
        k = bundle.contacts.index(terminal) + 1
        x = contacts.um(self.contact_x(terminal))
        row = self._row_of(bundle, terminal)
        return f"contact {k} of {len(bundle.contacts)}{row} (x {x})"

    def gap(self, bundle: Bundle, pair: tuple[Terminal, Terminal]) -> str:
        k = bundle.contacts.index(pair[0]) + 1
        a, b = (contacts.um(self.contact_x(t)) for t in pair)
        rows = ""
        if bundle.name in self.shared:
            first, second = (self._row_of(bundle, t)[2:] for t in pair)
            rows = f", {first} and {second}"
        return (
            f"the gap between contacts {k} and {k + 1} of {len(bundle.contacts)}"
            f"{rows} (x {a} and {b})"
        )

    def _row_of(self, bundle: Bundle, terminal: Terminal) -> str:
        """``, qd's contact 1 of 5``: which of its row's contacts
        ``terminal`` is, where ``bundle`` is a track's that two rows share,
        else nothing. It stands outside the position, so that explain's
        comparison of the PDKs reports a row that differs, and absorbs a
        count, as for any contact."""
        numbered = self.shared.get(bundle.name)
        if numbered is None:
            return ""
        row, k, n = numbered[terminal.source]
        return f", {row}'s contact {k} of {n}"

    def took(
        self, contact: Terminal | tuple[Terminal, Terminal], cell: Cell, text: str
    ) -> None:
        """Record that the element at ``cell``, drawn ``text``, takes a
        contact, or the gap between two."""
        key = (
            contact.source
            if isinstance(contact, Terminal)
            else contacts.gap_key(contact[0].source, contact[1].source)
        )
        self.taken.append((key, cell, text))

    def element(self, thing: Named, cell: Cell, text: str) -> None:
        """How the picture draws a routing object, for messages; the first
        description stands."""
        self.elements.setdefault(thing.name, (cell, text))

    # Entry --------------------------------------------------------------

    def expand(
        self, symmetry: Sequence[Symmetry], techniques: Sequence[Stated]
    ) -> Expansion:
        self._check_rows()
        self._check_declarations(symmetry)
        self._overlays_joining_nothing()
        attached = self._attachments()
        self._trace_nets(attached)
        for band in self.picture.bands:
            row = self._row(band)
            # A row is its active area; a tap row's m1 is also its rail.
            self.obstacles[band.name] = self.design.obstacle(row.obstacle)
            self.element(
                self.obstacles[band.name],
                (band.lines[0], band.left),
                f"row {band.name}",
            )
            if row.rail is not None:
                self.rail_obstacles[band.name] = self.design.obstacle(row.rail.obstacle)
        self._labels_at_landings(attached)
        self._collectors(attached)
        self._landings_off_tracks()
        self._accesses(attached)
        self._annotations(attached)
        self._terminals(attached)
        self._landings()
        self._rails_to_edges()
        self._stubs(attached)
        self._generic(attached)
        self._passing_over()
        self._edges_drawn()
        self._exports(attached)
        self._rail_exports()
        self._orders()
        self._spacings(techniques)
        self._widths(techniques)
        self._same_metals(techniques)
        routing = self.design.finish()
        graph = routing.graph()
        self._mark_narrower(graph.orders)
        correspondences = list(graph.correspondences)
        # An element is asymmetric if no declared symmetry matches it: the
        # bank's symmetries each cover part of it.
        problems: dict[str, list[str]] = {}
        matched: set[str] = set()
        declared: list[tuple[Symmetry, int, int]] = []
        # The images that hold each point, by declaration: for the ends at
        # nothing, which only their images hold.
        images: dict[str, list[tuple[int, str]]] = {}
        reports: list[dict[str, str]] = []
        for i, s in enumerate(symmetry):
            found, checked = self._correspond(s, i)
            correspondences.extend(found)
            held = [a == b for c in found for a, b in c.pairs]
            declared.append((s, held.count(False), held.count(True)))
            reports.append(checked)
            for c in found:
                for a, b in c.pairs:
                    images.setdefault(a, []).append((i, b))
                    images.setdefault(b, []).append((i, a))
            for element, problem in checked.items():
                if not problem:
                    matched.add(element)
                elif len(symmetry) == 1:
                    problems.setdefault(element, []).append(problem)
                else:
                    label = f"{s.transform} {i}"
                    problems.setdefault(element, []).append(f"{problem} ({label})")
        # Which declaration was meant to match an element isn't known, so
        # each one's reason is given.
        asymmetric: dict[str, Cell] = {}
        for element, reasons in problems.items():
            if element not in matched:
                asymmetric.setdefault("; ".join(reasons), self.checked_at[element])
        self._ends_held(symmetry, images, reports)
        graph = replace(graph, correspondences=tuple(correspondences))
        extents: dict[str, tuple[int, int, int, int]] = {}
        for item in self.items:
            extent = (*item.lines, *item.cols)
            extents.setdefault(item.ref.name, extent)
            if (
                item.native
                and isinstance(item.ref, Via)
                and ".collect." in item.ref.name
            ):
                extents.setdefault(item.ref.name.rsplit(".", 1)[0], extent)
        for cell, point in self.points.items():
            extents.setdefault(point.name, (cell[0], cell[0], cell[1], cell[1]))
        verdicts = self._techniques(techniques, graph.orders, symmetry)
        return Expansion(
            routing,
            graph,
            tuple(asymmetric),
            {cell: p.name for cell, p in self.points.items()},
            extents,
            self.picture,
            tuple(self.notes),
            tuple(declared),
            self.native,
            tuple(self.taken),
            self.elements,
            asymmetric,
            {index: wire.name for index, wire in self.wires.items()},
            verdicts,
            self.joined,
            self.track_members,
            self.free_ends,
            tuple(
                (
                    (beside.line, cols[0]),
                    f"{_drawn_layers(beside.layers)}, {side} of "
                    f"{_row_names(beside.rows)}, within the brackets of "
                    f"{_row_names(held)}",
                )
                for (cols, side), beside in self.beside_rows.items()
                if (held := self._held(cols, beside))
            ),
            {
                (lb.line, lb.start): (lb.text, net)
                for lb in self.picture.labels
                if (lb.kind == "port" or lb.exported)
                and (net := self.port_nets.get((lb.line, lb.start), lb.net))
            },
        )

    def _spacings(self, techniques: Sequence[Stated]) -> None:
        """Each spacing that the picture states, as the routing IR's, which
        the lowering keeps, named as the statement is written."""
        for statement in dict.fromkeys(techniques):
            if isinstance(statement, Spaced) and not stated_problem(statement):
                self.design.spacing(
                    str(statement), statement.a, statement.b, times=statement.times
                )

    def _widths(self, techniques: Sequence[Stated]) -> None:
        """Each width that the picture states, as the routing IR's, which
        the lowering draws, named as the statement is written."""
        for statement in dict.fromkeys(techniques):
            if isinstance(statement, Widened) and not stated_problem(statement):
                self.design.width(
                    str(statement),
                    statement.nets,
                    statement.nm,
                    layers=statement.layers or None,
                )

    def _same_metals(self, techniques: Sequence[Stated]) -> None:
        """Each statement of the same metal over matched devices' gates that
        the picture states, as the routing IR's, which the lowering holds,
        named as the statement is written."""
        for statement in dict.fromkeys(techniques):
            if isinstance(statement, SameMetal) and not stated_problem(statement):
                self.design.same_metal(
                    str(statement), statement.members, coverage=statement.coverage
                )

    def _techniques(
        self,
        techniques: Sequence[Stated],
        orders: Sequence[SpatialOrder],
        symmetry: Sequence[Symmetry] = (),
    ) -> tuple[statements.Verdict, ...]:
        """Each statement's verdict on the picture; a PictureError for those
        that it breaks, but while explaining, which lists them."""
        traced = statements.Traced(
            self.picture,
            self.native,
            self.run_nets,
            self.node_nets,
            tuple(self.joins),
            {net: frozenset(keys) for net, keys in self.port_keys.items()},
            orders,
            {item.ref.name: item.net for item in self.items},
            tuple(
                (str(s) if len(symmetry) == 1 else f"{s.transform} {i}", s.pairs)
                for i, s in enumerate(symmetry)
            ),
            {
                net: s
                for s in techniques
                if isinstance(s, Widened) and not stated_problem(s)
                for net in s.nets
            },
            {
                net: s
                for s in techniques
                if isinstance(s, SingleCuts) and not stated_problem(s)
                for net in s.nets
            },
        )
        verdicts = tuple(statements.check(traced, s) for s in techniques)
        broken = [v.error() for v in verdicts if v.problems]
        if broken and not _explaining.get():
            raise PictureError("\n".join(broken))
        return verdicts

    def _check_declarations(self, symmetry: Sequence[Symmetry]) -> None:
        """That each declaration on a picture of frames side by side holds
        one frame, which it names (``frame=``), and none on a picture of
        one frame names one: symmetry across frames waits for a block that
        needs it (proposals/done/composition.md, decision 6)."""
        names = [f.name for f in self.native.frames]
        for s in symmetry:
            if not names and s.frame is not None:
                raise PictureError(
                    f"{s}: frame= names the frame that a declaration holds on a "
                    "picture of frames side by side, but the rows are placed as one "
                    "(Layout.place_rows): leave it out"
                )
            if names and s.frame is None:
                raise PictureError(
                    f"{s}: a picture of frames side by side takes a declaration "
                    f"within one frame, which frame= names ({', '.join(names)}): "
                    "symmetry across frames waits for a block that needs it "
                    "(proposals/done/composition.md, decision 6)"
                )
            if names and s.frame not in names:
                raise PictureError(
                    f"{s}: no frame {s.frame}; the frames are {', '.join(names)}"
                )
            if names:
                self._check_frame_names(s)

    def _check_frame_names(self, symmetry: Symmetry) -> None:
        """That the columns and rows that a declaration within a frame names,
        in its pairs and its ``within``, are its frame's, which a
        declaration holds alone: another frame's would have no image there,
        without a word of why."""
        p = self.picture
        frame = self._frame(symmetry)
        left, right = self._columns(symmetry)
        framed = {b.name: b.frame for b in p.bands}
        header = set(p.header.values())
        for name in (n for pair in symmetry.pairs.items() for n in pair):
            if name in header and not left <= p.column(name) <= right:
                raise PictureError(
                    f"{symmetry}: column {name} stands outside frame "
                    f"{symmetry.frame}'s columns"
                )
            if name in framed and framed[name] != frame:
                raise PictureError(
                    f"{symmetry}: row {name} is no row of frame {symmetry.frame}"
                )
        for name in symmetry.within or ():
            if name in framed and framed[name] != frame:
                raise PictureError(
                    f"{symmetry}: within's {name} is no row of frame "
                    f"{symmetry.frame}; name its own rows or the lines'"
                )

    def _check_rows(self) -> None:
        names = [b.name for b in self.picture.bands]
        if self.picture.frames or self.native.frames:
            self._check_frames()
        for band in self.picture.bands:
            if band.name not in self.rows:
                raise _error((band.lines[0], 0), f"no placed row named {band.name}")
        order = [r.declaration.name for r in self.native.rows]
        if not self.native.frames and names != [n for n in order if n in names]:
            raise PictureError(
                f"rows are drawn in the order {names}, but placed in the order {order}"
            )
        missing = [n for n in order if n not in names]
        if missing:
            # Where frames stand side by side, a first field that names a
            # line where the first frame's row has no brackets.
            lines = [
                f"line {line + 1} is named {name}"
                for line, name in sorted(self.picture.line_names.items())
                if self.picture.frames and name in missing
            ]
            hint = (
                f" ({'; '.join(lines)}, as a first field names the line where "
                "the first frame's row draws no brackets)"
                if lines
                else ""
            )
            raise PictureError(f"placed rows {missing} are not drawn{hint}")
        # A resistor row's last line is its tap's rail, its body, as its tap
        # is below its resistors; the labels of their terminals stand on the
        # lines above it (_terminal).
        for band in self.picture.bands:
            declaration = self.rows[band.name].declaration
            if isinstance(declaration, Capacitors):
                # A capacitor row has no rail: a capacitor has no body terminal.
                drawn = sorted(
                    c
                    for c in self.picture.rails
                    if self.picture.rail_rows.get(c) == band.name
                )
                if drawn:
                    raise _error(
                        drawn[0],
                        f"{band.name} is a row of a capacitor, which has no rail: "
                        "draw none on its lines",
                    )
            if not isinstance(declaration, Resistors):
                continue
            lines = {
                c[0]
                for c in self.picture.rails
                if self.picture.rail_rows.get(c) == band.name
            }
            if lines != {band.lines[-1]} or len(band.lines) < 2:
                raise _error(
                    (band.lines[0], band.left),
                    f"{band.name} is a row of resistors, whose last line is its "
                    "tap's rail, their body: draw the rail on that line alone, "
                    "below the line of its resistors' lower terminals",
                )

    def _check_frames(self) -> None:
        """That the picture draws the frames that are placed side by side,
        as many, left to right, each one's rows in its columns, top to
        bottom, as placed."""
        p, placed = self.picture, self.native.frames
        if not placed:
            raise PictureError(
                f"the picture draws {len(p.frames)} frames side by side, but the "
                "rows are placed as one (Layout.place_rows): place frames with "
                "Layout.place_frames, or draw one"
            )
        names = ", ".join(f.name for f in placed)
        if not p.frames:
            raise PictureError(
                f"the rows are placed in {len(placed)} frames side by side ({names}), "
                "but the picture draws one: give the margin a field per frame, "
                "left to right"
            )
        if len(p.frames) != len(placed):
            raise PictureError(
                f"the picture draws {len(p.frames)} frames side by side, but "
                f"{len(placed)} are placed ({names})"
            )
        for k, f in enumerate(placed):
            drawn = [b for b in p.bands if b.frame == k]
            for band in drawn:
                if band.name not in self.rows:
                    raise _error((band.lines[0], 0), f"no placed row named {band.name}")
                other = self.rows[band.name].frame
                if other != f.name:
                    raise _error(
                        (band.lines[0], 0),
                        f"row {band.name} is drawn in the columns of frame {f.name}, "
                        f"field {k + 1} of the margin, but placed in frame {other}",
                    )
            order = [b.name for b in drawn]
            if order != [n for n in f.rows if n in order]:
                raise PictureError(
                    f"frame {f.name}'s rows are drawn in the order {order}, but "
                    f"placed in the order {list(f.rows)}"
                )

    def _row(self, band: Band) -> NativeRow:
        return self.rows[band.name]

    def _rail_band(self, cell: Cell) -> Band:
        """The row whose rail ``cell`` is."""
        name = self.picture.rail_rows[cell]
        return next(b for b in self.picture.bands if b.name == name)

    # Attachments --------------------------------------------------------

    def _attachments(self) -> list[_Attached]:
        return attachments(self.picture)

    # Nets ---------------------------------------------------------------

    def _trace_nets(self, attached: Sequence[_Attached]) -> None:
        parent: dict[str, str] = {}

        def find(x: str) -> str:
            parent.setdefault(x, x)
            while parent[x] != x:
                parent[x] = parent[parent[x]]
                x = parent[x]
            return x

        def union(a: str, b: str) -> None:
            parent[find(a)] = find(b)

        def run_key(run: Run) -> str:
            return f"run {run.index}"

        def node_key(cell: Cell) -> str:
            return f"node {cell[0]} {cell[1]}"

        for run in self.picture.runs:
            find(run_key(run))
            for node in (run.start, run.end):
                if node is not None:
                    union(run_key(run), node_key(node))
        named: dict[str, set[str]] = {}
        for a in attached:
            if a.run is not None:
                key = run_key(a.run)
            elif a.node is not None:
                key = node_key(a.node)
            else:
                continue
            if a.label.kind == "bundle" or (
                a.label.kind == "port" and a.label.text != "@"
            ):
                named.setdefault(key, set()).add(a.label.net)
            elif a.label.kind == "terminal":
                _, contact = self._terminal(a.label)
                named.setdefault(key, set()).add(contact.shape.net)
        for cell, net in self.picture.rails.items():
            for arm in ("l", "r"):
                dl, dc = glyphs.STEP[arm]
                other = (cell[0] + dl, cell[1] + dc)
                if other in self.picture.nodes and net:
                    named.setdefault(node_key(other), set()).add(net)
        by_root: dict[str, set[str]] = {}
        for key, nets in named.items():
            by_root.setdefault(find(key), set()).update(nets)
        for run in self.picture.runs:
            nets = by_root.get(find(run_key(run)), set())
            if len(nets) > 1:
                raise _error(run.first, f"one conductor joins nets {sorted(nets)}")
            self.run_nets[run.index] = next(iter(nets), "")
        for cell in self.picture.nodes:
            nets = by_root.get(find(node_key(cell)), set())
            if len(nets) > 1:
                raise _error(cell, f"one conductor joins nets {sorted(nets)}")
            self.node_nets[cell] = next(iter(nets), "")

    def net_of_run(self, run: Run) -> str:
        return self.run_nets.get(run.index, "")

    def net_of_node(self, cell: Cell) -> str:
        return self.node_nets.get(cell, "")

    # Bundles ------------------------------------------------------------

    def _band_for(self, label: Label) -> Band:
        """A label on a row's line names that row's contacts; on a channel line,
        the row its escapes leave: below for ↑, above for ↓."""
        band = self.picture.band_of(label.line, label.start)
        if band is not None:
            return band
        # The rows of the frame whose columns it stands in.
        frame = self.picture.frame_at(label.start)
        bands = [b for b in self.picture.bands if b.frame == frame]
        if label.arrow == "up":
            below = [b for b in bands if b.lines[0] > label.line]
            if below:
                return below[0]
        elif label.arrow == "down":
            above = [b for b in bands if b.lines[-1] < label.line]
            if above:
                return above[-1]
        raise _error(
            (label.line, label.start),
            f"{label.text}: on a channel line, ↑ or ↓ says whose contacts these are",
        )

    def bundle(self, label: Label, band: Band | None = None) -> Bundle:
        band = band or self._band_for(label)
        row = self._row(band)
        key = (band.name, label.net, label.terminal_kind)
        if key not in self.bundles:
            sources = row.sources(label.net, kind=label.terminal_kind)
            if not sources:
                raise _error(
                    (label.line, label.start),
                    f"row {band.name} has no {label.terminal_kind} contacts on {label.net}",
                )
            self.bundles[key] = self.design.bundle(
                self.unique(f"{band.name}.{label.net}.{label.terminal_kind}"),
                sources=sources,
                layer="m1",
            )
        return self.bundles[key]

    def contact_x(self, terminal: Terminal) -> int:
        return self.native.pins[terminal.source].rect.cx

    def contact_y(self, terminal: Terminal) -> int:
        return self.native.pins[terminal.source].rect.cy

    # Collectors ---------------------------------------------------------

    def _collectors(self, attached: Sequence[_Attached]) -> None:
        # Which labels and runs make up each collector is the picture's
        # (picture.collectors), which the kept form keeps too.
        for collected in collectors(self.picture, attached):
            a = collected.labels[0]
            direction: glyphs.Arm = a.side
            runs, nodes = list(collected.runs), list(collected.vias)
            labels = list(collected.labels)
            both = collected.both
            self._one_bundle(collected, attached)
            # Each label names its row's contacts, on a channel line by its
            # arrow: the labels of a run between them may name the two rows
            # either side of the line, whose contacts the track takes both.
            band = self._band_for(a.label)
            rows = {id(x): self._band_for(x.label) for x in labels}
            facing = next((rows[id(x)] for x in labels if rows[id(x)] != band), None)
            if facing is not None and not both:
                x = next(x for x in labels if rows[id(x)] == facing)
                raise _error(
                    (x.label.line, x.label.start),
                    f"{_drawn(x.label)} names {facing.name}'s contacts, but the "
                    f"collector's first label, {_drawn(a.label)}, names "
                    f"{band.name}'s: one track takes two rows' contacts from a run "
                    "between their labels; draw the run on to the label",
                )
            # The upper row's bundle first, whichever label is: which stands
            # left means nothing, and the graph's order breaks the lowering's
            # ties.
            bands = list(self.picture.bands)
            own = {
                id(x): self.bundle(x.label, rows[id(x)])
                for x in sorted(labels, key=lambda x: bands.index(rows[id(x)]))
            }
            if facing is None:
                bundle = own[id(a)]
                side: EscapeSide | tuple[EscapeSide, ...] = self._side(a.label)
                for x in labels[1:]:
                    if self._side(x.label) != side:
                        raise _error(
                            (x.label.line, x.label.start),
                            f"{_drawn(x.label)} and {_drawn(a.label)} name "
                            f"{band.name}'s contacts on one collector, escaping "
                            "on sides that differ: one row's contacts escape to "
                            "their track on one side (on a channel line, ↓ and ↑ "
                            "name the rows above and below)",
                        )
            else:
                bundle, side = self._shared(labels, rows, own)
            layer = runs[0].layer
            if both:
                interior = nodes
                taps = interior
                end_tap = None
            else:
                taps = nodes[:1]
                end_tap = nodes[0] if nodes else None
                runs = list(collected.reach)
            landings = self._track_landings(collected, layer)
            spine, spine_layer = self._spine(bundle, taps, a, layer, both)
            collector = self.design.collect(
                self.unique(f"{bundle.name}.collect"),
                bundle,
                layer=_layer(layer),
                side=side,
                spine=spine,
                spine_layer=spine_layer,
            )
            for run in runs:
                self.consumed.add(run.index)
                self.buses[run.index] = collector
            landed = [
                self._land(collector, cell, top, a.label) for cell, top in landings
            ]
            first, last = collector.taps[0], collector.taps[-1]
            if both:
                for cell in taps:
                    if spine is not None:
                        self.points[cell] = collector.spine
                    elif len(collector.taps) % 2:
                        self.points[cell] = collector.taps[len(collector.taps) // 2]
                    else:
                        raise _error(
                            cell,
                            f"{bundle.name}: an even bundle has no middle contact to "
                            "join; rise from the gap instead, or join an end",
                        )
            elif end_tap is not None:
                at_end = last if direction == "r" else first
                self.points[end_tap] = collector.spine if spine is not None else at_end
            # A via touching one of the collector's labels is its tap at that
            # end: the left label's first contact, the right label's last.
            ends = sorted(labels, key=lambda x: x.label.start)
            for other in attached:
                if other.node is None or other.node in self.points:
                    continue
                if not any(other.label is x.label for x in labels):
                    continue
                if other.label is ends[-1].label and other.side == "r":
                    self.points[other.node] = last
                elif other.label is ends[0].label and other.side == "l":
                    self.points[other.node] = first
                else:
                    continue
                self._meets_end(other.node, collector, labels, other.label)
            for x in labels:
                mine, row = own[id(x)], rows[id(x)]
                side_word = "above" if self._side(x.label) == "up" else "below"
                with_other = (
                    ""
                    if facing is None
                    else f", on one track with "
                    f"{(facing if row == band else band).name}'s"
                )
                self.note(
                    (x.label.line, x.label.start),
                    f"{_drawn(x.label)}: collector {collector.name}: "
                    f"{self.contacts(mine, row.name, x.label)} on {layer}, "
                    f"{side_word} them{with_other}",
                )
                escape = self._side(x.label)
                if all(
                    self._on_narrower_finger(row, contact, escape)
                    for contact in mine.contacts
                ):
                    self.narrower.append(
                        _Narrower(
                            len(self.notes) - 1,
                            frozenset(t.name for t in collector.taps)
                            | {collector.spine.name},
                            row,
                            escape,
                            collector=True,
                        )
                    )
            for cell, point in self.points.items():
                if point is collector.spine and spine is not None:
                    where = (
                        self.which(bundle, spine)
                        if isinstance(spine, Terminal)
                        else self.gap(bundle, spine)
                    )
                    self.note(
                        cell,
                        f"• spine of {collector.name}, rising on {spine_layer} "
                        f"at {where}",
                    )
                    self.took(spine, cell, "•")
                    self.element(point, cell, f"{a.label.text}'s spine")
                elif point in collector.taps:
                    k = collector.taps.index(point)
                    self.note(
                        cell,
                        f"• {collector.name}'s via at "
                        f"{self.which(bundle, bundle.contacts[k])}",
                    )
                    self.took(bundle.contacts[k], cell, "•")
                    self.element(point, cell, f"{a.label.text}'s via")
            # Its labels stand for all its contacts: each label for its row's,
            # where its row's vias, escapes and accesses are drawn, and the
            # track's spine and wires at its left label.
            left = ends[0].label
            here = (left.line, left.start)
            at: dict[str, Label] = {}
            for x in ends if facing is not None else ends[:1]:
                for contact in own[id(x)].contacts:
                    self.took(contact, (x.label.line, x.label.start), _word(x.label))
                    at.setdefault(contact.source, x.label)
            for contact, tap, access in zip(
                bundle.contacts, collector.taps, collector.accesses, strict=True
            ):
                mine = at[contact.source]
                for member in (tap, access.wire, access):
                    self.element(
                        member, (mine.line, mine.start), f"{mine.text}'s collector"
                    )
                    if facing is not None:
                        self.track_members[member.name] = (
                            collector.name,
                            contact.source,
                        )
            for member in (collector.spine, *collector.wires):
                self.element(member, here, f"{left.text}'s collector")
            cols = collected.columns
            line = runs[0].cells[0][0]
            self.collectors[id(a)] = collector
            # Its track joins its contacts, its runs, its vias and its
            # landings.
            members = {*collector.taps, collector.spine, *landed}
            for contact in bundle.contacts:
                self.joins += [(run.index, contact.source) for run in runs]
                self.joins += [
                    (cell, contact.source)
                    for cell, point in self.points.items()
                    if point in members
                ]
            self.items.append(
                _Item(
                    first,
                    (line, line),
                    (cols[0], cols[-1]),
                    frozenset({"m1", layer}),
                    a.label.net,
                    native=True,
                    left_ref=first,
                    right_ref=last,
                    ends=frozenset(t.name for t in collector.taps)
                    | {collector.spine.name}
                    | {via.name for via in landed},
                    cell=runs[0].cells[0],
                )
            )

    def _track_landings(
        self, collected: _Collected, layer: str
    ) -> list[tuple[Cell, str]]:
        """The landings (◆) on a collector's track, each with the layer it
        rises to: those between its labels, or between its one label and its
        first via. Each stands within the track, a run of the track's layer
        on either side of it, and joins the track to a column above it."""
        found: list[tuple[Cell, str]] = []
        reach = collected.reach
        for k, cell in enumerate(collected.nodes):
            if cell not in collected.landings:
                if not collected.both:
                    break  # its end contact: a run past it is a feed
                continue
            node = self.picture.nodes[cell]
            if k + 1 >= len(reach) or any(
                node.arms.get(arm) != layer for arm in ("l", "r")
            ):
                raise _error(
                    cell,
                    f"{glyphs.LANDING} stands within its track, which is drawn on "
                    f"both sides of it, on {layer}: a column at the track's end "
                    f"rises from its end contact's via, {glyphs.VIA}",
                )
            lower = [
                lay
                for lay in node.layers
                if glyphs.layer_index(lay) < glyphs.layer_index(layer)
            ]
            if lower:
                raise _error(
                    cell,
                    f"{glyphs.LANDING} joins its track, on {layer}, to a column "
                    f"above it, not to {lower[0]}: a contact's stub lands on the "
                    f"contact's own via, {glyphs.VIA}",
                )
            higher = [
                lay
                for lay in node.layers
                if glyphs.layer_index(lay) > glyphs.layer_index(layer)
            ]
            if not higher:
                raise _error(
                    cell,
                    f"{glyphs.LANDING} joins its track, on {layer}, to a column "
                    f"above it, but nothing above {layer} meets it: draw the "
                    "column that lands there",
                )
            found.append((cell, max(higher, key=glyphs.layer_index)))
        return found

    def _land(self, collector: Collector, cell: Cell, top: str, label: Label) -> Via:
        """The via that lands a column on ``collector``'s track at ``cell``,
        from the track's layer to ``top``: anywhere along the track, where
        its column stands, its pad there the track's metal."""
        via = self.design.land(
            self.unique(self.naming.landing(cell)), collector, top=_layer(top)
        )
        self.points[cell] = via
        self.track_landings[via.name] = (collector.name, collector.layer)
        self.joins.append((cell, collector.bundle.contacts[0].source))
        self.element(via, cell, f"the landing on {label.text}'s track")
        self.note(
            cell,
            f"{glyphs.LANDING} {via.name}: lands on {collector.name}'s track, "
            f"{collector.layer} to {top}, where its column stands, from the "
            "track's first contact to its last",
        )
        self.items.append(self._point_item(via, cell))
        return via

    def _labels_at_landings(self, attached: Sequence[_Attached]) -> None:
        """A label touching a landing would take a contact there, which a
        landing doesn't: a contact's access lands on its own via."""
        for a in attached:
            if a.node is not None and self.picture.nodes[a.node].landing:
                raise _error(
                    (a.label.line, a.label.start),
                    f"{_drawn(a.label)} touches {glyphs.LANDING} at "
                    f"{self.at(a.node)}, a landing, which takes no contact: a "
                    f"contact's access lands on its own via, {glyphs.VIA}",
                )

    def _landings_off_tracks(self) -> None:
        """Every landing stands on a collector's track, which _collectors
        has drawn it on; a rail keeps • for its landings."""
        rails = self.picture.rails
        for cell, node in sorted(self.picture.nodes.items()):
            if not node.landing or cell in self.points:
                continue
            if (cell[0], cell[1] - 1) in rails or (cell[0], cell[1] + 1) in rails:
                raise _error(
                    cell,
                    f"{glyphs.LANDING} lands a column on a collector's track, not "
                    "on a rail: a column lands on a rail with a via, "
                    f"{glyphs.VIA}, which can only be a landing there, as a rail "
                    'draws no contact (pictures.md, "Landings on a rail")',
                )
            raise _error(
                cell,
                f"{glyphs.LANDING} lands a column on a collector's track, "
                "between the contacts that its labels collect, but this one "
                "stands on no collector's track: on a wire that no label "
                "collects, or a feed past a collector's via, a column lands "
                f"on a via, {glyphs.VIA}",
            )

    def _one_bundle(self, collected: _Collected, attached: Sequence[_Attached]) -> None:
        """A collector's track collects what its labels name, one bundle (of
        one row, or of the two rows either side of its line): a label of
        another bundle of its net is refused at the end of one of its runs,
        a feed past its via included, which would make a collector of its
        own that nothing joins to this one, and at one of its vias, which it
        would take nothing from."""
        a = collected.labels[0]
        runs = {run.index for run in collected.runs}
        vias = set(collected.vias if collected.both else collected.vias[:1])
        # And the vias at its labels' ends.
        vias |= {
            x.node
            for x in attached
            if x.node is not None and any(x.label is y.label for y in collected.labels)
        }
        for x in attached:
            if x.label.kind != "bundle" or x.label.text == a.label.text:
                continue
            if x.run is not None and x.run.horizontal and x.run.index in runs:
                where = f"the run that {_drawn(a.label)} collects {a.label.text} on"
            elif x.node is not None and x.node in vias:
                where = f"the via that {_drawn(a.label)} collects {a.label.text} at"
            else:
                continue
            raise _error(
                (x.label.line, x.label.start),
                f"{_drawn(x.label)} ends {where}: a track collects one bundle, of "
                "one row or of the two rows either side of its line, which each "
                "label names",
            )

    def _shared(
        self,
        labels: Sequence[_Attached],
        rows: Mapping[int, Band],
        own: Mapping[int, Bundle],
    ) -> tuple[Bundle, tuple[EscapeSide, ...]]:
        """One track for the contacts of the two rows either side of its
        line, which face it: their bundles' contacts together, left to right
        as the rows place them, and the side that each escapes on, towards
        the track. Two contacts whose windows overlap across x would need
        one via for both, which a track doesn't draw: refused, here without
        the rules; draw() refuses two nearer than the rules let a via stand
        on each (_crowded)."""
        bands = list(self.picture.bands)
        by_row: dict[str, tuple[Label, Band, Bundle]] = {}
        for x in labels:
            by_row.setdefault(rows[id(x)].name, (x.label, rows[id(x)], own[id(x)]))
        upper, lower = sorted(by_row.values(), key=lambda r: bands.index(r[1]))
        sides: dict[str, EscapeSide] = {}
        numbered: dict[str, tuple[str, int, int]] = {}
        for label, row, mine in (upper, lower):
            for k, contact in enumerate(mine.contacts, 1):
                sides[contact.source] = self._side(label)
                numbered[contact.source] = (row.name, k, len(mine.contacts))
        merged = sorted(
            (*upper[2].contacts, *lower[2].contacts), key=lambda t: self.contact_x(t)
        )
        for one, two in zip(merged, merged[1:]):
            left, right = (self.native.pins[t.source].rect for t in (one, two))
            if left.x1 > right.x0:
                found = contacts.contacts(self.native)
                label = upper[0]
                raise _error(
                    (label.line, label.start),
                    f"{_drawn(label)} and {_drawn(lower[0])} collect "
                    f"{found[one.source]} and {found[two.source]}, at x "
                    f"{contacts.um(self.contact_x(one))} and "
                    f"{contacts.um(self.contact_x(two))}, whose windows overlap "
                    "across x: one track takes a via for each contact, which "
                    "can't stand on both. Collect the two rows' contacts on two "
                    "tracks, or strap contacts that face each other on m1 (a "
                    "join, or a stub between the rows' labels)",
                )
        label = upper[0]
        bundle = self.design.bundle(
            self.unique(
                f"{upper[1].name}+{lower[1].name}.{label.net}.{label.terminal_kind}"
            ),
            sources=[t.source for t in merged],
            layer="m1",
        )
        self.shared[bundle.name] = numbered
        return bundle, tuple(sides[t.source] for t in merged)

    def _side(self, label: Label) -> EscapeSide:
        if label.arrow not in ("up", "down"):
            raise _error(
                (label.line, label.start),
                f"{label.text}: a collected bundle needs ↑ or ↓ for its escapes",
            )
        return label.arrow

    def _meets_end(
        self,
        cell: Cell,
        collector: Collector,
        labels: Sequence[_Attached],
        label: Label,
    ) -> None:
        """Refuse a column that meets the via touching a collector's label,
        its end contact, above that via's top: it joins the track, and
        nothing above it but where the spine rises at that contact too."""
        node = self.picture.nodes[cell]
        via, layer = self.points[cell], collector.layer
        top = via.top if isinstance(via, Via) else layer
        higher = [
            lay
            for lay in (
                *(lay for arm, lay in node.arms.items() if arm in "ud"),
                *node.stacked,
            )
            if glyphs.layer_index(lay) > glyphs.layer_index(top)
        ]
        if higher:
            spine = (
                "a column from a • between its labels, the collector's spine"
                if len(labels) > 1
                else "the label at the run's other end, which makes this • the "
                "collector's spine"
            )
            raise _error(
                cell,
                f"a column on {max(higher, key=glyphs.layer_index)} meets the • at "
                f"{_drawn(label)}, {collector.name}'s end contact there, which "
                f"joins only its track on {layer}: draw a run on {layer} from it "
                f"to the column's via (•━•), or {spine}",
            )

    def _spine(
        self,
        bundle: Bundle,
        taps: Sequence[Cell],
        attached: _Attached,
        layer: str,
        both: bool,
    ) -> tuple[Terminal | tuple[Terminal, Terminal] | None, Layer | None]:
        if not taps:
            return None, None
        if len(taps) > 1:
            raise _error(taps[1], "a collector has at most one via between its labels")
        node = self.picture.nodes[taps[0]]
        # A column rising from the via, or a layer that an overlay's via
        # stacked on it adds.
        higher = [
            lay
            for lay in (
                *(lay for arm, lay in node.arms.items() if arm in "ud"),
                *node.stacked,
            )
            if glyphs.layer_index(lay) > glyphs.layer_index(layer)
        ]
        if not higher:
            return None, None
        spine_layer = _layer(max(higher, key=glyphs.layer_index))
        contacts = bundle.contacts
        if both:
            if len(contacts) % 2:
                return contacts[len(contacts) // 2], spine_layer
            k = len(contacts) // 2
            return (contacts[k - 1], contacts[k]), spine_layer
        end = contacts[-1] if attached.side == "r" else contacts[0]
        return end, spine_layer

    # Accesses -----------------------------------------------------------

    def _accesses(self, attached: Sequence[_Attached]) -> None:
        for a in attached:
            if a.label.kind != "bundle":
                continue
            if a.node is not None and a.node not in self.points:
                band = self._band_for(a.label)
                self._access(a.label, band, a.node, self._side(a.label))
            elif a.run is not None and not a.run.horizontal:
                run = a.run
                end = run.end if a.side == "d" else run.start
                if end is None or end in self.points:
                    continue  # a stub to a collector's via, or to a label: a join
                if run.layer != "m1":
                    raise _error(run.first, "a contact's stub is m1")
                band = self.picture.band_of(a.label.line, a.label.start)
                if band is None:
                    raise _error(
                        (a.label.line, a.label.start), "a stub leaves a row's label"
                    )
                self._access(a.label, band, end, "down" if a.side == "d" else "up")
                self.consumed.add(run.index)

    def _access(self, label: Label, band: Band, cell: Cell, side: EscapeSide) -> None:
        bundle = self.bundle(label, band)
        terminal = self._own_contact(label, band, bundle)
        node = self.picture.nodes[cell]
        # Its runs' layers, and those that an overlay's via stacked on it adds.
        layers = [lay for lay in node.layers if lay != "m1"]
        top = max(layers or ["m2"], key=glyphs.layer_index)
        access = self.design.access(
            self.unique(f"{bundle.name}.access"),
            terminal,
            layer=_layer(top),
            side=side,
        )
        self.points[cell] = access.landing
        self.joins.append((cell, terminal.source))
        self.items.append(self._point_item(access.landing, cell, native=True))
        here = (label.line, label.start)
        self.took(terminal, here, _word(label))
        self.element(access.landing, here, f"{label.text}'s access")
        self.element(access.wire, here, f"{label.text}'s access")
        self.note(
            (label.line, label.start),
            f"{_drawn(label)}: access {access.name}: {band.name}'s {label.net} "
            f"{'gate' if label.terminal_kind == 'gate' else 'sd'} "
            f"{self.which(bundle, terminal)}, leaving {side} to {self.at(cell)} on "
            f"{top}",
        )
        if self._on_narrower_finger(band, terminal, side):
            self.narrower.append(
                _Narrower(
                    len(self.notes) - 1, frozenset({access.landing.name}), band, side
                )
            )
        self.note(cell, f"• landing of {access.name}")

    def _on_narrower_finger(
        self, band: Band, terminal: Terminal, side: EscapeSide
    ) -> bool:
        """Whether ``terminal``'s contact, escaping to ``side``, stops short
        there of the furthest of its row's contacts of its kind, as a
        narrower finger's does among wider ones."""
        row = self._row(band)
        mine = next((c for c in row.contacts if c.name == terminal.source), None)
        if mine is None or mine.up != (side == "up"):
            return False
        rects = [c.shape.rect for c in row.contacts if c.kind == mine.kind]
        if side == "up":
            return mine.shape.rect.y1 < max(r.y1 for r in rects)
        return mine.shape.rect.y0 > min(r.y0 for r in rects)

    def _mark_narrower(self, orders: Sequence[SpatialOrder]) -> None:
        """Mark accesses and collectors on narrower fingers where nothing in
        ``orders`` keeps their landing or track beyond the row, directly or
        through other items: they may stand inside the row's outline."""
        above: dict[str, set[str]] = {}
        for order in orders:
            if order.direction == "left_to_right":
                continue
            chain = order.items
            if order.direction == "top_to_bottom":
                chain = tuple(reversed(chain))
            for low, high in zip(chain, chain[1:]):
                above.setdefault(low, set()).add(high)

        def reached(starts: set[str]) -> set[str]:
            seen, todo = set(starts), list(starts)
            while todo:
                for name in above.get(todo.pop(), ()):
                    if name not in seen:
                        seen.add(name)
                        todo.append(name)
            return seen

        for candidate in self.narrower:
            band, side = candidate.band, candidate.side
            ends = set(candidate.landings)
            for item in self.items:
                if candidate.landings & item.ends:
                    ends |= {item.ref.name, self._against(item).name}
            row = {self.obstacles[band.name].name}
            if band.name in self.rail_obstacles:
                row.add(self.rail_obstacles[band.name].name)
            kept = (
                bool(reached(row) & ends) if side == "up" else bool(reached(ends) & row)
            )
            if not kept:
                cell, text = self.notes[candidate.index]
                mark = (
                    "all collected contacts stop short of the row's widest, and "
                    "nothing orders its track beyond the row: it may stand "
                    "inside the row's outline, over the narrower fingers"
                    if candidate.collector
                    else "on a finger narrower than the row's widest, and "
                    "nothing orders its landing beyond the row: it, and a track "
                    "there, may stand inside the row's outline, over the narrower "
                    "fingers"
                )
                self.notes[candidate.index] = (
                    cell,
                    f"{text}, {mark}",
                )

    def _own_contact(self, label: Label, band: Band, bundle: Bundle) -> Terminal:
        """One contact of a bundle: the only one, or, where a row's bundle is
        labelled once per contact, the one in the same place left to right."""
        if len(bundle.contacts) == 1:
            return bundle.contacts[0]
        same = sorted(
            (other for other in self.picture.labels if other.text == label.text),
            key=lambda other: other.start,
        )
        same = [o for o in same if self._band_for(o) == band]
        if len(same) != len(bundle.contacts):
            raise _error(
                (label.line, label.start),
                f"{label.text}: {len(bundle.contacts)} contacts, {len(same)} labels; "
                "label each contact once, or collect them",
            )
        return bundle.contacts[[o is label for o in same].index(True)]

    # Passive terminals ---------------------------------------------------

    def _terminal(self, label: Label) -> tuple[Band, NativeContact]:
        """The terminal that ``label`` (``R1.a``) names, of its band's
        passive row: in a resistor row, a terminal at its resistor's top is
        labelled on the row's first line, one at its bottom on a line below
        it, above the rail's, so that what the picture draws at the bottom
        terminals stands below what it draws at the top ones; a capacitor's
        terminals span its plate's height, so their labels stand on any of
        its row's lines."""
        cell = (label.line, label.start)
        band = self.picture.band_of(label.line, label.start)
        assert band is not None  # parse keeps terminals within brackets
        row = self._row(band)
        if not isinstance(row.declaration, PassiveRow):
            raise _error(
                cell,
                f"{label.text} names a passive device's terminal, but {band.name} "
                "is no passive row, of resistors or of a capacitor",
            )
        device, terminal = label.device
        contact = row.terminal(device, terminal)
        if contact is None:
            raise _error(
                cell,
                f"{band.name} has no terminal {label.text}: it draws "
                f"{', '.join(row.declaration.names)}, each with terminals a and b",
            )
        if isinstance(row.declaration, Capacitors):
            return band, contact
        top = contact.shape.rect.cy > row.active.cy
        if top and label.line != band.lines[0]:
            raise _error(
                cell,
                f"{label.text} is at {device}'s top, so its label stands on "
                f"{band.name}'s first line, line {band.lines[0] + 1}",
            )
        if not top and label.line in (band.lines[0], band.lines[-1]):
            raise _error(
                cell,
                f"{label.text} is at {device}'s bottom, so its label stands on a "
                f"line of {band.name} below its first and above its rail's, lines "
                f"{band.lines[1] + 1} to {band.lines[-2] + 1}",
            )
        return band, contact

    def _terminals(self, attached: Sequence[_Attached]) -> None:
        """What touches each passive terminal's label: a via, which lands
        on the terminal, anywhere within its metal, as a landing on a rail
        does; or a run, of the terminal's metal, which starts at the
        terminal. Each takes a pin of the terminal of its own."""
        touched: set[int] = set()
        for a in attached:
            if a.label.kind != "terminal":
                continue
            touched.add(id(a.label))
            band, contact = self._terminal(a.label)
            label = a.label
            here = (label.line, label.start)
            layer = contact.shape.layer
            base = self.unique(f"{band.name}.{label.text}")
            # Explain lists the terminal among its row's contacts, with the
            # label that takes it.
            self.taken.append((contact.name, here, label.text))
            if a.node is not None:
                if a.node in self.points:
                    raise _error(
                        a.node,
                        f"the via that lands on {label.text} touches another label "
                        "too: a via lands on one terminal",
                    )
                node = self.picture.nodes[a.node]
                if isinstance(self._row(band).declaration, Capacitors):
                    self._capacitor_landing(label, band.name, layer, a.node)
                top = max(node.layers or ("m2",), key=glyphs.layer_index)
                if glyphs.layer_index(top) <= glyphs.layer_index(layer):
                    instead = (
                        f"draw what lands there above {layer}"
                        if layer != glyphs.LAYERS[-1]
                        else f"no metal is above it: draw a run on {layer} from "
                        f"{label.text} instead"
                    )
                    raise _error(
                        a.node,
                        f"a landing on {label.text} joins {layer} alone, which a "
                        f"via can't: {instead}",
                    )
                pin = self.design.pin(self.unique(f"{base}.pin"), source=contact.name)
                via = self.design.via(
                    self.unique(f"{base}.landing"),
                    bottom=_layer(layer),
                    top=_layer(top),
                    at=pin,
                )
                self.points[a.node] = via
                self.joins.append((a.node, contact.name))
                self.items.append(self._point_item(via, a.node))
                self.element(via, a.node, f"the landing on {label.text}")
                self.note(
                    here,
                    f"{label.text}: {band.name}'s {label.text}, {contact.shape.net}, "
                    f"landed on by {via.name} at {self.at(a.node)}",
                )
                self.note(
                    a.node,
                    f"• landing on {band.name}'s {label.text} "
                    f"({contact.shape.net}), {layer} to {top}",
                )
                continue
            run = a.run
            assert run is not None
            if run.layer != layer:
                # A via lands on a capacitor's terminal a from above only,
                # and on its terminal b not at all (_capacitor_landing).
                landing = ""
                if isinstance(self._row(band).declaration, Resistors):
                    landing = ", or land on the terminal with a via"
                elif label.device[1] == "a" and layer != glyphs.LAYERS[-1]:
                    landing = f", or land on it with a via from {layer} up"
                raise _error(
                    run.first,
                    f"a run that touches {label.text} starts at the terminal, on "
                    f"its metal, {layer}, not {run.layer}: draw it on {layer}"
                    f"{landing}",
                )
            # The run's end that touches the label: its first cell, right
            # of the label or below it, else its last.
            end = 0 if a.side in ("r", "d") else 1
            pin = self.design.pin(self.unique(f"{base}.pin"), source=contact.name)
            self.terminal_ends[(run.index, end)] = pin
            self.joins.append((run.index, contact.name))
            self.element(pin, here, label.text)
            self.note(
                here,
                f"{label.text}: {band.name}'s {label.text}, {contact.shape.net}, "
                f"where the {run.layer} run at {self.at(run.first)} starts",
            )
        for label in self.picture.labels:
            if label.kind == "terminal" and id(label) not in touched:
                raise _error(
                    (label.line, label.start),
                    f"{label.text} touches nothing: a via that touches a terminal's "
                    "label lands on it, and a run that touches it starts at it",
                )

    def _capacitor_landing(
        self, label: Label, row: str, layer: str, cell: Cell
    ) -> None:
        """Raise for a via at ``cell`` that can't land on a capacitor's
        terminal that ``label`` names, on ``layer``, the metal above the
        bottom plate, which lies under both terminals: one whose pad below
        that metal would stand on the plate, and any on terminal b, whose
        metal, over the plate's cuts, is only as wide as their enclosure,
        narrower than a via's pad from it up on every PDK."""
        node = self.picture.nodes[cell]
        low = min(node.layers or (layer,), key=glyphs.layer_index)
        if glyphs.layer_index(low) < glyphs.layer_index(layer):
            raise _error(
                cell,
                f"the via that lands on {label.text} goes up from its metal, "
                f"{layer}, but {low} meets it, below, where the capacitor's bottom "
                f"plate is: draw a run on {layer} from {label.text} out of {row}, "
                "and the via beyond it",
            )
        if label.device[1] == "b":
            raise _error(
                cell,
                f"no via lands on {label.text}: its {layer}, over the bottom "
                "plate's cuts, is only as wide as their enclosure, narrower than "
                f"a via's pad: draw a run on {layer} from {label.text} out of "
                f"{row}, and the via beyond it",
            )

    # Annotations: straps, diodes, joins ---------------------------------

    def _annotations(self, attached: Sequence[_Attached]) -> None:
        touching = {id(a.label) for a in attached if a.label.kind == "bundle"}
        for label in self.picture.labels:
            if label.kind != "bundle" or id(label) in touching:
                continue
            if label.diode:
                self._diode(label)
            elif label.arrow == "both":
                self._join(label)
            elif label.arrow in ("up", "down"):
                self._rail_straps(label)
            else:
                raise _error((label.line, label.start), f"{label.text} touches nothing")

    def _rail_straps(self, label: Label) -> None:
        band = self.picture.band_of(label.line, label.start)
        if band is None:
            raise _error((label.line, label.start), "rail straps leave a row's line")
        # The tap row next to it in its own frame.
        bands = [b for b in self.picture.bands if b.frame == band.frame]
        i = bands.index(band)
        j = i + 1 if label.arrow == "down" else i - 1
        if (
            not 0 <= j < len(bands)
            or self._row(bands[j]).rail is None
            or isinstance(self._row(bands[j]).declaration, Resistors)
        ):
            raise _error(
                (label.line, label.start),
                f"{label.text}: no tap row {label.arrow} from {band.name}",
            )
        tap = self._row(bands[j])
        assert tap.rail is not None
        bundle = self.bundle(label, band)
        direction: Literal["up", "down"] = "down" if label.arrow == "down" else "up"
        for terminal in bundle.contacts:
            x = self.contact_x(terminal)
            key = (tap.declaration.name, x)
            if key not in self.rail_pins:
                self.rail_pins[key] = self.design.pin(
                    self.unique(f"{tap.declaration.name}.rail.{len(self.rail_pins)}"),
                    source=tap.rail.name,
                )
            wire = self.design.wire(
                self.unique(f"{bundle.name}.strap"),
                terminal,
                self.rail_pins[key],
                layer="m1",
                direction=direction,
            )
            self.straps.setdefault(tap.declaration.name, []).append((x, wire))
            self.label_straps.setdefault(id(label), []).append(wire)
            self.joins.append((terminal.source, f"rail:{tap.declaration.name}"))
            self.label_keys.setdefault(id(label), terminal.source)
            here = (label.line, label.start)
            self.took(terminal, here, _word(label))
            self.element(wire, here, f"{label.text}'s rail strap")
        self.note(
            (label.line, label.start),
            f"{_drawn(label)}: rail straps: {self.contacts(bundle, band.name, label)}"
            f", each strapped on m1 {direction} to {tap.declaration.name}'s rail",
        )

    def _diode(self, label: Label) -> None:
        band = self.picture.band_of(label.line, label.start)
        if band is None:
            raise _error((label.line, label.start), "a diode connection is on its row")
        row = self._row(band)
        sd = self.bundle(label, band)
        gates = row.sources(label.net, kind="gate")
        if not gates:
            raise _error(
                (label.line, label.start), f"{label.net} has no gate in {band.name}"
            )
        gate_key = (band.name, label.net, "gate")
        if gate_key not in self.bundles:
            self.bundles[gate_key] = self.design.bundle(
                self.unique(f"{band.name}.{label.net}.gate"), sources=gates, layer="m1"
            )
        gate_bundle = self.bundles[gate_key]
        # Each contact straps to the gate bar beside it, or to a joint where
        # its group has no bar of its own; one m1 bus joins bars and joints.
        points: dict[int, Point] = {self.contact_x(g): g for g in gate_bundle.contacts}
        above = self.contact_y(gate_bundle.contacts[0]) > self.contact_y(sd.contacts[0])
        for terminal in sd.contacts:
            x = self.contact_x(terminal)
            if x not in points:
                points[x] = self.design.junction(
                    self.unique(f"{sd.name}.diode_joint"), layer="m1"
                )
            wire = self.design.wire(
                self.unique(f"{sd.name}.diode"),
                terminal,
                points[x],
                layer="m1",
                direction="up" if above else "down",
            )
            self.label_straps.setdefault(id(label), []).append(wire)
        here = (label.line, label.start)
        for terminal in (*sd.contacts, *gate_bundle.contacts):
            self.took(terminal, here, _word(label))
            self.joins.append((terminal.source, sd.contacts[0].source))
        self.label_keys[id(label)] = sd.contacts[0].source
        self.note(
            (label.line, label.start),
            f"{_drawn(label)}: diode connection: {self.contacts(sd, band.name, label)}"
            ", each strapped on m1 to the gate bar beside it or to a joint"
            + (
                f"; one m1 bus joins {len(points)} bars and joints"
                if len(points) > 1
                else ""
            ),
        )
        ordered = [points[x] for x in sorted(points)]
        for left, right in zip(ordered, ordered[1:]):
            self.design.wire(
                self.unique(f"{sd.name}.diode_bus"),
                left,
                right,
                layer="m1",
                direction="right",
            )

    def _join(self, label: Label) -> None:
        # The rows above and below it in the frame whose columns it stands in.
        frame = self.picture.frame_at(label.start)
        bands = [b for b in self.picture.bands if b.frame == frame]
        below = [b for b in bands if b.lines[0] > label.line]
        above = [b for b in bands if b.lines[-1] < label.line]
        if not below or not above:
            raise _error((label.line, label.start), "a join sits between two rows")
        low = self.bundle(label, below[0])
        high = self.bundle(label, above[-1])
        tops = {self.contact_x(t): t for t in high.contacts}
        self.note(
            (label.line, label.start),
            f"{_drawn(label)}: join: {self.contacts(low, below[0].name, label)}, "
            f"each strapped on m1 up to the facing contact of {above[-1].name}",
        )
        for terminal in low.contacts:
            top = tops.get(self.contact_x(terminal))
            if top is None:
                raise _error(
                    (label.line, label.start),
                    f"{label.text}: {terminal.source} faces no contact above",
                )
            self.took(terminal, (label.line, label.start), _word(label))
            self.took(top, (label.line, label.start), _word(label))
            self.joins.append((terminal.source, top.source))
            self.design.wire(
                self.unique(f"{low.name}.join"),
                terminal,
                top,
                layer="m1",
                direction="up",
            )

    # Rail landings ------------------------------------------------------

    def _landings(self) -> None:
        """A via on a rail's line, beside the rail, lands on it, once. Within
        the row's brackets it lands on the native rail, which holds its m1
        pad: the pad is the rail's metal wherever the via stands along it, so
        that it needs no order against the row's straps to the rail, whose
        contacts the picture doesn't place. Drawn at the rail's end, the rail
        on one side of it only, it stands beyond those straps on that side.
        Beyond the brackets, it lands on the rail's m1 taken on to it
        (_beyond)."""
        p = self.picture
        beyond: dict[tuple[str, _Along], list[Cell]] = {}
        for cell in p.nodes:
            if cell in self.points:
                continue
            sides: tuple[glyphs.Arm, ...] = ("l", "r")
            arms = [
                arm
                for arm in sides
                if (cell[0] + glyphs.STEP[arm][0], cell[1] + glyphs.STEP[arm][1])
                in p.rails
            ]
            if not arms:
                continue
            dl, dc = glyphs.STEP[arms[0]]
            rail = (cell[0] + dl, cell[1] + dc)
            band = self._rail_band(rail)
            row = self._row(band)
            if row.rail is None:
                raise _error(cell, f"{band.name} has no rail")
            # Beyond the brackets, on the rail taken on; on a bracket's
            # column, it is at the rail's end, as within them.
            if cell[1] < band.left or cell[1] > band.right:
                side: _Along = "left" if cell[1] < band.left else "right"
                beyond.setdefault((band.name, side), []).append(cell)
                continue
            # The landing's pin is named after it.
            name = self.unique(f"{band.name}.landing")
            pin = self.design.pin(self.unique(f"{name}.pin"), source=row.rail.name)
            via = self._landing(name, band, cell, pin)
            self.note(
                cell,
                f"• landing on {band.name}'s rail ({p.rails[rail] or 'its net'}), "
                f"m1 to {via.top}",
            )
            straps = self.straps.get(band.name, [])
            if straps and len(arms) == 1:
                arm = arms[0]
                x, wire = (max if arm == "l" else min)(straps, key=lambda s: s[0])
                self.design.order(
                    self.unique(f"{band.name}.landing_beside_straps"),
                    "left_to_right",
                    [wire, via] if arm == "l" else [via, wire],
                )
            self.items.append(self._point_item(via, cell))
        for band in p.bands:
            for side in _ALONG:
                landings = beyond.get((band.name, side), [])
                arrow = self._rail_beyond(band, side, landings)
                if landings:
                    self._beyond(band, side, landings, arrow)

    def _landing(self, name: str, band: Band, cell: Cell, at: Point | None) -> Via:
        """The via that lands on ``band``'s rail at ``cell``, from m1 to the
        top layer that it joins there."""
        node = self.picture.nodes[cell]
        top = max(node.layers or ("m2",), key=glyphs.layer_index)
        if top == "m1":
            raise _error(
                cell,
                f"a landing on {band.name}'s rail joins m1 alone, which a via "
                "can't: draw what lands there on m2 or above",
            )
        via = self.design.via(name, bottom="m1", top=_layer(top), at=at)
        self.points[cell] = via
        self.joins.append((cell, f"rail:{band.name}"))
        self.element(via, cell, f"the landing on {band.name}'s rail")
        return via

    def _rail_beyond(
        self, band: Band, side: _Along, landings: Sequence[Cell]
    ) -> Cell | None:
        """The arrow that takes ``band``'s rail on to the cell's edge on
        ``side``, if one does. The rail drawn beyond the row's bracket there
        goes on from the bracket, unbroken but by the columns across it and
        its name, to the last of ``landings`` or to the arrow; anything else
        is refused, as it doesn't say where the rail's m1 ends."""
        p = self.picture
        step = -1 if side == "left" else 1
        bracket = band.left if side == "left" else band.right
        drawn = [
            c
            for c in p.rails
            if p.rail_rows.get(c) == band.name and (c[1] - bracket) * step > 0
        ]
        if not drawn and not landings:
            return None
        line = (drawn or landings)[0][0]
        arrow = next(
            (
                c
                for c, s in p.rail_edges.items()
                if c[0] == line and s == side and p.rail_rows.get(c) == band.name
            ),
            None,
        )
        outward = sorted((*drawn, *landings), key=lambda c: c[1] * step)
        ends = sorted(landings, key=lambda c: c[1] * step)
        outer = arrow or (ends[-1] if ends else None)
        if outer is None:
            raise _error(
                outward[-1],
                f"{band.name}'s rail beyond its bracket goes on to nothing: end "
                "it at a landing there, or take it on to the cell's "
                f"{side} edge with {glyphs.EDGE_GLYPH[side]}",
            )
        if arrow is None and (outward[-1][1] - outer[1]) * step > 0:
            raise _error(
                outward[-1],
                f"{band.name}'s rail beyond its bracket goes on past its last "
                "landing to nothing: end it at the landing, or take it on to the "
                f"cell's {side} edge with {glyphs.EDGE_GLYPH[side]}",
            )
        crossing = {c for r in p.runs if not r.horizontal for c in r.cells}
        named = {
            (line, col)
            for label in p.labels
            if label.kind == "rail" and label.line == line
            for col in range(label.span[0], label.span[1] + 1)
        }
        for col in range(bracket + step, outer[1], step):
            here = (line, col)
            if not (
                here in p.rails or here in crossing or here in named or here in landings
            ):
                raise _error(
                    here,
                    f"{band.name}'s rail beyond its bracket is broken here: draw "
                    f"its m1 on to {self.at(outer)}",
                )
        return arrow

    def _beyond(
        self, band: Band, side: _Along, cells: Sequence[Cell], arrow: Cell | None
    ) -> None:
        """The landings on ``band``'s rail beyond its bracket on ``side``: the
        rail drawn there is the rail's m1 taken on from its end, as tall as
        the rail and at its height, to each landing in turn, and on to the
        cell's edge where ``arrow`` ends it, so that the rail reaches columns
        beyond the row. That m1 covers each landing's pad, which is then the
        rail's metal, as on the rail, and needs no order against the row's
        straps to the rail."""
        p = self.picture
        row = self._row(band)
        assert row.rail is not None
        outward = sorted(cells, key=lambda c: c[1], reverse=side == "left")
        name = f"{band.name}.rail.{side}"
        start: Point = self.design.pin(self.unique(f"{name}.end"), source=row.rail.name)
        net = next(
            (n for c, n in p.rails.items() if p.rail_rows.get(c) == band.name and n),
            "its net",
        )
        for cell in outward:
            via = self._landing(self.unique(f"{band.name}.landing"), band, cell, None)
            wire = self.design.wire(
                self.unique(f"rail.{band.name}.{side}"),
                start,
                via,
                layer="m1",
                direction=side,
                continues=True,
            )
            self.element(wire, cell, f"{band.name}'s rail taken on to its landing")
            self.note(
                cell,
                f"• landing on {band.name}'s rail ({net}) beyond its bracket, "
                f"m1 to {via.top}: {wire.name} takes the rail on to it, m1",
            )
            self.items.append(self._point_item(via, cell))
            # It lands on its own row's rail, as what ends at it does: no
            # order against that row (_orders).
            self.landed.setdefault(band.name, set()).add(via.name)
            start = via
        if arrow is not None:
            boundary = self.design.boundary(
                self.unique(self.naming.edge(arrow, side)), layer="m1", side=side
            )
            wire = self.design.wire(
                self.unique(f"rail.{band.name}.{side}"),
                start,
                boundary,
                layer="m1",
                direction=side,
                continues=True,
            )
            self.points[arrow] = boundary
            # Its pin is the whole of the rail's m1 beyond the rail's end.
            self.rail_wires.setdefault(band.name, []).append(wire)
            self.rail_runs.add(wire.name)
            glyph = glyphs.EDGE_GLYPH[side]
            self.element(boundary, arrow, f"the rail's {glyph}")
            self.element(wire, arrow, f"{band.name}'s rail to the cell's {side} edge")
            self.note(
                arrow,
                f"{glyph}: {wire.name} takes {band.name}'s rail ({net}) on to the "
                f"cell's {side} edge, from its last landing, m1",
            )
        self.extended.add((band.name, side))

    # Rails to the cell's edges ---------------------------------------------

    def _rails_to_edges(self) -> None:
        """Each rail's arrow, ← or →, takes the tap row's rail on to the
        cell's edge on that side: an m1 wire as wide as the rail, at its
        height, from its end to a boundary, so that it meets the rail of a
        neighbour that abuts the cell there. Where landings stand beyond the
        row's bracket on that side, _beyond has taken it on through them."""
        p = self.picture
        for cell, side in sorted(p.rail_edges.items()):
            band = self._rail_band(cell)
            if (band.name, side) in self.extended:
                continue
            row = self._row(band)
            if row.rail is None:
                raise _error(
                    cell,
                    f"{glyphs.EDGE_GLYPH[side]}: {band.name} has no rail to take to "
                    f"the cell's {side} edge",
                )
            name = f"{band.name}.rail.{side}"
            # The wire continues the rail, from its end and as tall as it:
            # what else lands on the rail joins it there (Design.wire's
            # continues).
            pin = self.design.pin(self.unique(f"{name}.end"), source=row.rail.name)
            boundary = self.design.boundary(
                self.unique(self.naming.edge(cell, side)), layer="m1", side=side
            )
            wire = self.design.wire(
                self.unique(f"rail.{band.name}.{side}"),
                pin,
                boundary,
                layer="m1",
                direction="left" if side == "left" else "right",
                continues=True,
            )
            self.points[cell] = boundary
            self.rail_wires.setdefault(band.name, []).append(wire)
            glyph = glyphs.EDGE_GLYPH[side]
            self.element(boundary, cell, f"the rail's {glyph}")
            self.element(wire, cell, f"{band.name}'s rail to the cell's {side} edge")
            self.note(
                cell,
                f"{glyph}: {wire.name} takes {band.name}'s rail "
                f"({p.rails[cell] or 'its net'}) on to the cell's {side} edge, m1",
            )

    def _rail_exports(self) -> None:
        """A rail named as a port, `@vss`, exports its wires to the cell's
        edges, each a pin of the port, or with no arrow the rail itself."""
        p = self.picture
        for label in p.labels:
            if not label.exported:
                continue
            band = self._rail_band(
                next(
                    (label.line, col)
                    for col in (
                        label.start - 1,
                        label.start - 2,
                        label.span[1] + 1,
                        label.span[1] + 2,
                    )
                    if (label.line, col) in p.rail_rows
                )
            )
            here = (label.line, label.start)
            if label.arrow == "both":
                raise _error(here, _no_column(label, f"it names {band.name}'s rail"))
            wires = self.rail_wires.get(band.name, [])
            for wire in wires:
                self.design.export(
                    self.unique(f"{label.net}_port"),
                    label.net,
                    wire,
                    run=wire.name in self.rail_runs,
                )
            if wires:
                what = ", ".join(w.name for w in wires)
                self.note(here, f"{label.text}: port {label.net}, exporting {what}")
                continue
            row = self._row(band)
            assert row.rail is not None
            rail = self.design.pin(
                self.unique(f"{band.name}.rail.pin"), source=row.rail.name
            )
            self.design.export(self.unique(f"{label.net}_port"), label.net, rail)
            self.note(
                here, f"{label.text}: port {label.net}, exporting {band.name}'s rail"
            )

    def _column(self, run: Run) -> tuple[Run, ...]:
        """The column that vertical ``run`` is in, from its top down: the
        runs of its layer that go on from it straight up and down through
        the vias and joints on it, as far as one does, as the lowering's
        straight run goes on (`lowering.straight_runs`)."""
        p = self.picture

        def going(run: Run, up: bool) -> list[Run]:
            found: list[Run] = []
            while True:
                node = run.start if up else run.end
                if node is None:
                    return found
                following = [
                    other
                    for other in p.runs
                    if not other.horizontal
                    and other.layer == run.layer
                    and (other.end if up else other.start) == node
                ]
                if len(following) != 1:
                    return found
                run = following[0]
                found.append(run)

        return (*reversed(going(run, True)), run, *going(run, False))

    def _column_end(self, run: Run, up: bool) -> str:
        """What the column's top (``up``) or bottom run ends at, for explain:
        the cell's edge where an arrow ends it, else the via or joint there,
        else the free end's cell."""
        node = run.start if up else run.end
        cell = node if node is not None else (run.first if up else run.last)
        point = self.points.get(cell)
        if isinstance(point, Boundary):
            return f"the cell's {point.side} edge"
        if point is not None:
            return point.name
        return f"its end at {self.naming.cell(cell)}"

    # Stubs: m1 from a collector's via to a facing contact -----------------

    def _stubs(self, attached: Sequence[_Attached]) -> None:
        # An m1 run between two labels straps one contact to the other.
        ends: dict[int, list[_Attached]] = {}
        for a in attached:
            if a.label.kind == "bundle" and a.run is not None and not a.run.horizontal:
                ends.setdefault(a.run.index, []).append(a)
        for index, both in ends.items():
            if len(both) != 2 or index in self.consumed:
                continue
            upper, lower = sorted(both, key=lambda x: x.label.line)
            run = self.picture.runs[index]
            if run.layer != "m1":
                raise _error(run.first, "a strap between two contacts is m1")
            low_band = self.picture.band_of(lower.label.line, lower.label.start)
            high_band = self.picture.band_of(upper.label.line, upper.label.start)
            if low_band is None or high_band is None:
                raise _error(run.first, "a strap joins the labels of two rows")
            low = self.bundle(lower.label, low_band)
            high = self.bundle(upper.label, high_band)
            pairs = self._facing_pairs(low, high, run.first)
            self.note(
                run.first,
                f"m1 straps from {low_band.name}'s {lower.label.text} contacts up to "
                f"the facing ones of {high_band.name}'s {upper.label.text}: "
                f"{len(pairs)}",
            )
            straps = [
                self.design.wire(
                    self.unique(f"{low.name}.strap"),
                    bottom,
                    top,
                    layer="m1",
                    direction="up",
                )
                for bottom, top in pairs
            ]
            for bottom, top in pairs:
                self.took(bottom, run.first, "m1 strap")
                self.took(top, run.first, "m1 strap")
                self.joins += [(index, bottom.source), (bottom.source, top.source)]
            for strap in straps:
                self.element(strap, run.first, "the m1 straps")
            # A port beside the run exports the first strap, as a port after
            # an annotation does.
            self.wires[index] = straps[0]
            self.consumed.add(index)
        for a in attached:
            if a.label.kind != "bundle" or a.run is None or a.run.horizontal:
                continue
            if a.run.index in self.consumed:
                continue
            run = a.run
            node = run.end if a.side == "d" else run.start
            if node is None or node not in self.points:
                continue
            band = self.picture.band_of(a.label.line, a.label.start)
            if band is None:
                raise _error(
                    (a.label.line, a.label.start), "a stub leaves a row's label"
                )
            bundle = self.bundle(a.label, band)
            via = self.points[node]
            terminal = self._facing(bundle, via, (a.label.line, a.label.start))
            self.note(
                run.first,
                f"m1 stub from {band.name}'s {a.label.text} "
                f"{self.which(bundle, terminal)} to the via at {self.at(node)}",
            )
            # The stub runs up from whichever of the two is lower.
            up = a.side == "u"
            self.wires[run.index] = self.design.wire(
                self.unique(f"{bundle.name}.stub"),
                terminal if up else via,
                via if up else terminal,
                layer="m1",
                direction="up",
            )
            self.consumed.add(run.index)
            self.took(terminal, run.first, "m1 stub")
            self.joins += [(run.index, terminal.source), (node, terminal.source)]
            self.element(self.wires[run.index], run.first, "the m1 stub")

    def _facing_pairs(
        self, low: Bundle, high: Bundle, cell: Cell
    ) -> list[tuple[Terminal, Terminal]]:
        """Contacts straight above one another, or the only two there are."""
        if len(low.contacts) == 1 and len(high.contacts) == 1:
            return [(low.contacts[0], high.contacts[0])]
        tops = {self.contact_x(t): t for t in high.contacts}
        pairs = [
            (t, tops[self.contact_x(t)])
            for t in low.contacts
            if self.contact_x(t) in tops
        ]
        if not pairs:
            raise _error(cell, f"no contact of {low.name} faces one of {high.name}")
        return pairs

    def _facing(self, bundle: Bundle, point: Point, cell: Cell) -> Terminal:
        """The contact straight above or below a collector's via."""
        x = None
        for collector in self.collectors.values():
            for tap, contact in zip(
                collector.taps, collector.bundle.contacts, strict=False
            ):
                if tap is point:
                    x = self.contact_x(contact)
            if collector.spine is point and collector.selection is not None:
                sel = collector.selection
                x = (
                    self.contact_x(sel)
                    if isinstance(sel, Terminal)
                    else (self.contact_x(sel[0]) + self.contact_x(sel[1])) // 2
                )
        if x is None and len(bundle.contacts) == 1:
            return bundle.contacts[0]
        for terminal in bundle.contacts:
            if self.contact_x(terminal) == x:
                return terminal
        raise _error(cell, f"{bundle.name}: no contact faces the via")

    # What an overlay's vias stand on and its runs pass over --------------

    def _overlays_joining_nothing(self) -> None:
        """An overlay's via that stands on no metal below and has one layer
        joins nothing, as where the picture below was edited and the
        overlay wasn't: say so, before a collector below, which the via
        doesn't stand on, says that it has no spine."""
        p = self.picture
        for cell, node in sorted(p.nodes.items()):
            if not (node.via and node.overlaid) or len(node.layers) > 1:
                continue
            if (cell[0], cell[1] - 1) in p.rails or (cell[0], cell[1] + 1) in p.rails:
                continue  # it lands on the rail beside it
            has = f"one layer, {node.layers[0]}," if node.layers else "no layer"
            raise PictureError(
                f"line {cell[0] + 1}, column {cell[1] + 1} of the picture below: "
                f"the overlay's via has {has} and stands on no metal below, so "
                "it joins nothing: draw it on a via or a run below. An edit of "
                "the picture below that moves what it stood on is made in the "
                "overlay too"
            )

    def _passing_over(self) -> None:
        """An overlay's run passes over the picture below without joining
        it, so only over metal of other layers: over a via with a pad on
        the run's layer, a run or a bend of its layer, or, on m1, a rail,
        its name included, or a label, whose contacts and their straps are
        m1, it would short them. A via joins them; a run that retraces one
        below is that run. Its cells are counted as the picture below
        counts them, which the message says."""
        p = self.picture
        below: dict[Cell, list[tuple[str, str]]] = {}
        for run in p.runs:
            if not run.overlaid:
                for cell in run.cells:
                    below.setdefault(cell, []).append(
                        (run.layer, f"an {run.layer} run")
                    )
        for cell in p.rails:
            below.setdefault(cell, []).append(("m1", f"{p.rails[cell]}'s rail"))
        for label in p.labels:
            if label.overlaid or label.kind == "port":
                continue
            what = (
                f"{label.text}'s rail"
                if label.kind == "rail"
                else f"{_drawn(label)}, whose contacts and their straps are m1,"
            )
            for col in range(label.span[0], label.span[1] + 1):
                below.setdefault((label.line, col), []).append(("m1", what))
        for run in p.runs:
            if not run.overlaid:
                continue
            for cell in run.cells:
                node = p.nodes.get(cell)
                if node is not None and not node.overlaid:
                    point = self.points.get(cell)
                    if isinstance(point, Via):
                        low, high = point.bottom, point.top
                        what = f"{point.name}, a via from {low} to {high},"
                    else:
                        low = high = node.layers[0]
                        what = f"an {low} {'via' if node.via else 'bend'}"
                    index = glyphs.layer_index(run.layer)
                    if glyphs.layer_index(low) <= index <= glyphs.layer_index(high):
                        raise _passing(cell, run.layer, what)
                for layer, what in below.get(cell, []):
                    if layer == run.layer:
                        raise _passing(cell, run.layer, what)

    # Everything else: vias, bends, free ends, wires -----------------------

    def _generic(self, attached: Sequence[_Attached]) -> None:
        p = self.picture
        for cell, node in sorted(p.nodes.items()):
            if cell in self.points:
                continue
            if node.via:
                layers = node.layers
                if len(layers) < 2:
                    raise _one_layer(cell, layers, p.runs)
                point: Point = self.design.via(
                    self.unique(self.naming.via(cell)),
                    bottom=_layer(layers[0]),
                    top=_layer(layers[-1]),
                )
                self.note(
                    cell,
                    f"• via {point.name}, {layers[0]} to {layers[-1]}"
                    + (f", {self.net_of_node(cell)}" if self.net_of_node(cell) else ""),
                )
                self.element(point, cell, "the via")
            else:
                point = self.design.junction(
                    self.unique(self.naming.bend(cell)), layer=_layer(node.layers[0])
                )
                self.note(cell, f"bend {point.name} on {node.layers[0]}")
                self.element(point, cell, "the bend")
            self.points[cell] = point
            self.items.append(self._point_item(point, cell))
        # The port that a run's free end touches, by the end's cell: it holds
        # nothing that places the end.
        ports: dict[Cell, Label] = {}
        for a in attached:
            r = a.run
            if a.label.kind != "port" or r is None:
                continue
            if r.horizontal and (a.label.line, a.label.start) not in r.cells:
                ports[r.first if a.side == "r" else r.last] = a.label
            elif not r.horizontal and a.side in "ud":
                ports[r.first if a.side == "d" else r.last] = a.label
        for run in p.runs:
            if run.index in self.consumed:
                continue
            ends: list[Point] = []
            for k, (node, free) in enumerate(
                ((run.start, run.first), (run.end, run.last))
            ):
                if node is not None:
                    ends.append(self.points[node])
                    continue
                # A run that a terminal's label touches starts at a pin of
                # the terminal (_terminals).
                pin = self.terminal_ends.get((run.index, k))
                if pin is not None:
                    ends.append(pin)
                    continue
                side = p.edges.get(free)
                if free not in self.points and side is not None:
                    self.points[free] = self.design.boundary(
                        self.unique(self.naming.edge(free, side)),
                        layer=_layer(run.layer),
                        side=side,
                    )
                    glyph = glyphs.EDGE_GLYPH[side]
                    self.element(self.points[free], free, f"the run's {glyph}")
                elif free not in self.points:
                    # An end at nothing reaches toward its images, which
                    # hold it (see _ends_held).
                    self.points[free] = self.design.junction(
                        self.unique(self.naming.end(free)),
                        layer=_layer(run.layer),
                        reaching=free in p.ends,
                    )
                    what = "end at nothing" if free in p.ends else "end"
                    port = ports[free].text if free in ports else ""
                    if port:
                        what = f"end at {port}"
                    if free not in p.ends:
                        self.free_ends[self.points[free].name] = port
                    self.element(self.points[free], free, f"the run's {what}")
                ends.append(self.points[free])
            start, end = ends
            if run.horizontal:
                wire = self.design.wire(
                    self.unique(self.naming.wire(run)),
                    start,
                    end,
                    layer=_layer(run.layer),
                    direction="right",
                )
            else:
                wire = self.design.wire(
                    self.unique(self.naming.wire(run)),
                    end,
                    start,
                    layer=_layer(run.layer),
                    direction="up",
                )
            self.wires[run.index] = wire
            self.element(wire, run.first, f"the {run.layer} run")
            net = self.net_of_run(run)
            begin = run.start or run.first
            finish = run.end or run.last
            self.note(
                run.first,
                f"wire {wire.name} on {run.layer}, {self.at(begin)} to "
                f"{self.at(finish)}" + (f", {net}" if net else ""),
            )
            for cell in (run.first, run.last):
                side = p.edges.get(cell)
                if side is not None:
                    self.note(
                        cell,
                        f"{glyphs.EDGE_GLYPH[side]}: {wire.name} reaches the cell's "
                        f"{side} edge, {run.layer}",
                    )
            touching = frozenset({start.name, end.name})
            cols = [c for _, c in run.cells]
            lines = [line for line, _ in run.cells]
            if run.horizontal:
                self.items.append(
                    _Item(
                        wire,
                        (lines[0], lines[0]),
                        (min(cols) - 1, max(cols) + 1),
                        frozenset({run.layer}),
                        self.net_of_run(run),
                        ends=touching,
                        cell=run.cells[0],
                    )
                )
            else:
                self.items.append(
                    _Item(
                        wire,
                        (min(lines) - 1, max(lines) + 1),
                        (cols[0], cols[0]),
                        frozenset({run.layer}),
                        self.net_of_run(run),
                        ends=touching,
                    )
                )

    def _edges_drawn(self) -> None:
        """Every arrow ends a wire at the cell's edge, and every end at
        nothing ends a wire where its image is: a run that a label draws
        otherwise (a collector's track, a stub, a strap) can't."""
        for cell, side in sorted(self.picture.edges.items()):
            if not isinstance(self.points.get(cell), Boundary):
                raise _error(
                    cell,
                    f"{glyphs.EDGE_GLYPH[side]} ends a run that a label draws, which "
                    "doesn't reach the cell's edge: end it at a via, and draw the "
                    "wire on to the edge from there",
                )
        for cell in sorted(self.picture.ends):
            if not isinstance(self.points.get(cell), Junction):
                raise _error(
                    cell,
                    f"{glyphs.END} ends a run that a label draws, which "
                    "ends where its contacts do: end it at a via, and draw the wire "
                    "on from there",
                )

    def _point_item(self, point: Point, cell: Cell, native: bool = False) -> _Item:
        layers: frozenset[str]
        if isinstance(point, Via):
            lo, hi = glyphs.layer_index(point.bottom), glyphs.layer_index(point.top)
            layers = frozenset(glyphs.LAYERS[lo : hi + 1])
        elif isinstance(point, Junction):
            layers = frozenset({point.layer})
        else:
            layers = frozenset({"m1"})
        return _Item(
            point,
            (cell[0], cell[0]),
            (cell[1], cell[1]),
            layers,
            self.net_of_node(cell),
            native=native,
            cell=cell,
        )

    # Exports ------------------------------------------------------------

    def _exports(self, attached: Sequence[_Attached]) -> None:
        for a in attached:
            if a.label.kind != "port":
                continue
            if a.run is not None:
                wire = self.wires.get(a.run.index)
                bus = self.buses.get(a.run.index)
                if wire is None and bus is not None and bus.wires:
                    wire = bus.wires[0]
                net = self.net_of_run(a.run)
                if wire is None:
                    raise _error(
                        (a.label.line, a.label.start), "this port's run draws no wire"
                    )
                # A port marked ↕ beside a column exports all of it, from end
                # to end: a strap from the cell's bottom edge to its top, or
                # a column from a contact to one edge.
                whole = a.label.arrow == "both"
                if whole and a.run.horizontal:
                    raise _error(
                        (a.label.line, a.label.start),
                        _no_column(a.label, "the port is on a track"),
                    )
            elif a.node is not None:
                raise _error(
                    (a.label.line, a.label.start), "a port names a run, not a via"
                )
            else:
                continue
            name = a.label.net or net
            self.port_nets[(a.label.line, a.label.start)] = name
            if a.label.net and net and a.label.net != net:
                raise _error(
                    (a.label.line, a.label.start), f"@{a.label.net} is drawn on {net}"
                )
            self.design.export(self.unique(f"{name}_port"), name, wire, run=whole)
            self.port_wires[(a.label.line, a.label.start)] = wire.name
            self.port_keys.setdefault(name, set()).add(a.run.index)
            exporting = wire.name
            if whole:
                column = self._column(a.run)
                exporting = (
                    f"the whole column through {wire.name}, from "
                    f"{self._column_end(column[-1], up=False)} to "
                    f"{self._column_end(column[0], up=True)}"
                )
            self.note(
                (a.label.line, a.label.start),
                f"{a.label.text}: port {name}, exporting {exporting}",
            )
        # A port beside an annotation exports its first strap.
        for label in self.picture.labels:
            if label.kind != "port":
                continue
            if any(a.label is label for a in attached):
                continue
            owner = annotation_owner(self.picture, label)
            straps = self.label_straps.get(id(owner)) if owner else None
            if not straps:
                raise _error((label.line, label.start), f"{label.text} touches nothing")
            assert owner is not None
            if label.arrow == "both":
                raise _error(
                    (label.line, label.start),
                    _no_column(label, f"the port is on the straps of {_drawn(owner)}"),
                )
            net = owner.net
            if label.net and label.net != net:
                raise _error(
                    (label.line, label.start), f"{label.text} is drawn on {net}"
                )
            self.port_nets[(label.line, label.start)] = net
            self.design.export(self.unique(f"{net}_port"), net, straps[0])
            if id(owner) in self.label_keys:
                self.port_keys.setdefault(net, set()).add(self.label_keys[id(owner)])
            self.port_wires[(label.line, label.start)] = straps[0].name
            self.note(
                (label.line, label.start),
                f"{label.text}: port {net}, exporting the first strap of "
                f"{_drawn(owner)}",
            )

    # Orders -------------------------------------------------------------

    def _orders(self) -> None:
        p = self.picture
        self.tracks = self._tracks()
        self.joined = self._joined()
        bands = {b.name: b for b in p.bands}
        # A tap row touches the landings beyond its brackets, which its
        # rail is taken on to, and so what ends at them.
        obstacle_items = [
            _Item(
                self.obstacles[b.name],
                (b.lines[0], b.lines[-1]),
                (b.left, b.right),
                frozenset(glyphs.LAYERS),
                "",
                band=b.name,
                ends=frozenset(self.landed.get(b.name, ())),
            )
            for b in p.bands
        ]
        items = self.items
        pairs: dict[tuple[OrderDirection, str, str], tuple[Orderable, Orderable]] = {}
        # The layers each pair faces on; a row faces on all of them.
        facing: dict[tuple[OrderDirection, str, str], set[str] | None] = {}

        def add(
            direction: OrderDirection,
            a: Orderable,
            b: Orderable,
            layer: str | None = None,
        ) -> None:
            # Two vias that one column joins need no order: the column's wire
            # puts one below the other and joins their pads on its layer,
            # which an order would keep a spacing apart. Their other shapes
            # are still the proof's, which the orders of what they join, or
            # draw(), keep apart. (Two that a track joins stand on one line,
            # which orders only where they face on their other layers.)
            if (
                direction == "bottom_to_top"
                and frozenset((a.name, b.name)) in self.joined
            ):
                return
            key = (direction, a.name, b.name)
            pairs.setdefault(key, (a, b))
            # A track faces through its column's via, which may lack the
            # track's layer: an order on a layer one item lacks would
            # constrain nothing, so it separates every layer instead.
            shared = _layers(a) & _layers(b) & ({layer} if layer else set())
            if not shared:
                facing[key] = None
            elif key not in facing:
                facing[key] = set(shared)
            elif (known := facing[key]) is not None:
                known.update(shared)

        def faces(a: _Item, b: _Item, across: bool = True) -> bool:
            # Things that touch are one conductor; natively fixed x needs no
            # left-right order. Even one net's separate vias need spacing.
            if across and a.native and b.native:
                return False
            return not a.touches(b)

        def beside(a: _Item, b: _Item, layer: str) -> None:
            # `a` left of `b` on a line, on `layer`, where they face.
            if a.cols[1] >= b.cols[0] or not faces(a, b):
                return
            if self._one_track(a.ref, b.ref, layer):
                return
            # Rows of two frames on one line: their frames' places are
            # placement's.
            if a.band is not None and b.band is not None:
                return
            if a.band is not None or b.band is not None:
                o, other = (a, b) if a.band is not None else (b, a)
                assert o.band is not None
                edge = bands[o.band]
                if edge.left < other.cols[0] <= other.cols[1] < edge.right:
                    return
                self._beside_row(edge, other, "right" if o is a else "left")
            add("left_to_right", a.right_ref or a.ref, b.left_ref or b.ref, layer)

        # Left to right on each line, layer by layer, between neighbours.
        for line in range(len(p.lines)):
            present = [i for i in items if i.lines[0] <= line <= i.lines[1]]
            # The rows on the line: where frames stand side by side, a row of
            # each of them may.
            on = {b.name for b in p.bands if line in b.lines}
            outside = [o for o in obstacle_items if o.band in on]
            for layer in glyphs.LAYERS:
                row = [i for i in present if layer in i.layers]
                row += outside
                row.sort(key=lambda i: (i.cols[0], i.cols[1]))
                for a, b in zip(row, row[1:]):
                    beside(a, b, layer)
                # A row's neighbour on a side may stand within its brackets
                # or cross one, as a column over the row or a track that
                # feeds a column beyond it does: the row is then ordered
                # against the nearest item beyond its bracket there, past
                # them, as it is against a neighbour that stands there.
                for k, o in enumerate(row):
                    if o.band is None:
                        continue
                    after, before = row[k + 1 : k + 2], row[k - 1 : k] if k else []
                    if after and after[0].cols[0] <= o.cols[1]:
                        right = [i for i in row[k + 1 :] if i.cols[0] > o.cols[1]]
                        if right:
                            beside(o, right[0], layer)
                    if before and before[0].cols[1] >= o.cols[0]:
                        left = [i for i in row[:k] if i.cols[1] < o.cols[0]]
                        if left:
                            beside(max(left, key=lambda i: i.cols[1]), o, layer)
        # Bottom to top: each item and, on each of its layers, every item
        # that faces it in its columns on the nearest line above it where one
        # does. A row ends the scan at its last line, the first that the scan
        # meets: a track below it faces the row and what stands on that line,
        # such as an access at a label or a landing on its rail; and a row
        # below it faces, besides the row itself, which needs no order, what
        # stands on that line.
        everything = obstacle_items + [i for i in items if i.lines[0] == i.lines[1]]
        for x in everything:
            top = x.lines[0]
            for layer in x.layers:
                for line in range(top - 1, -1, -1):
                    found: list[_Item] = []
                    for y in everything:
                        if y is x or not (y.lines[0] <= line <= y.lines[1]):
                            continue
                        if y.cols[1] < x.cols[0] or y.cols[0] > x.cols[1]:
                            continue
                        # What stands on a row's line isn't below the row.
                        if y.band is not None and x.band is None:
                            if x.lines[0] in bands[y.band].lines:
                                continue
                        if x.band is not None and y.band is None:
                            if y.lines[0] in bands[x.band].lines:
                                continue
                        if (x.band is not None and y.band is not None) or (
                            (
                                layer in y.layers
                                or y.band is not None
                                or x.band is not None
                            )
                            and faces(x, y, across=False)
                        ):
                            found.append(y)
                    for y in found:
                        if x.band is not None and y.band is not None:
                            continue
                        low, high = x.ref, y.ref
                        # Two tracks that both rise to column vias face each
                        # other there: their m2 is what overlaps.
                        a, b = self._against(x), self._against(y)
                        if a is not x.ref and b is not y.ref:
                            low, high = a, b
                        if x.band is not None:
                            low = self._obstacle_for(x, y)
                            high = self._against(y)
                        if y.band is not None:
                            high = self._obstacle_for(y, x)
                            low = self._against(x)
                        add("bottom_to_top", low, high, layer)
                    if found:
                        break
        for key, (a, b) in sorted(pairs.items(), key=lambda kv: kv[0]):
            layers = facing.get(key)
            self.design.order(
                self.unique(f"order.{a.name}.{b.name}"),
                key[0],
                [a, b],
                layers=[_layer(layer) for layer in sorted(layers)] if layers else (),
            )

    def _one_track(self, a: Orderable, b: Orderable, layer: str) -> bool:
        """Whether ``a`` and ``b`` are landings on one collector's track and
        ``layer`` is the track's, where their pads are its metal."""
        one, two = self.track_landings.get(a.name), self.track_landings.get(b.name)
        return one is not None and one == two and one[1] == layer

    def _beside_row(self, band: Band, item: _Item, side: _Along) -> None:
        """Notes ``item``, ordered on ``side`` of row ``band``, where it has
        none of the row's own layers (`NativeRows.object_layers`): the order
        keeps it beyond the row's end at every size, though nothing of the
        row is on its layers, so that drawn within the row's brackets it
        might stand over the row; with what else is in its columns on that
        side (Expansion.beside_rows)."""
        own = self.native.object_layers.get(self.rows[band.name].obstacle)
        if own is None or item.layers & set(own):
            return
        line = max(item.lines[0], band.lines[0])
        beside = self.beside_rows.setdefault((item.cols, side), _Beside(line))
        beside.line = min(beside.line, line)
        beside.layers |= item.layers
        beside.nets.add(item.net)
        beside.rows[band.name] = min(beside.rows.get(band.name, line), line)

    def _held(self, cols: tuple[int, int], beside: _Beside) -> dict[str, int]:
        """The rows, by their first line, within whose brackets the column
        of ``beside`` (what is drawn in ``cols`` of its nets) stands on
        their lines, other than those it stands beside: what the picture
        draws there, ordered left to right on their lines, holds it within
        their ends, as a column drawn beside a narrower row that stands over
        a wider one is held, and the orders beside the first fail where they
        grow past the others. A column that nothing holds is moved out with
        the rows that it stands beside, as it is by rows of another frame,
        whose frames placement puts apart."""
        spans = [i.lines for i in self.items if i.cols == cols and i.net in beside.nets]
        frames = {b.frame for b in self.picture.bands if b.name in beside.rows}
        return {
            band.name: band.lines[0]
            for band in self.picture.bands
            if band.name not in beside.rows
            and band.frame in frames
            and band.left < cols[0] <= cols[1] < band.right
            and any(lo <= line <= hi for lo, hi in spans for line in band.lines)
        }

    def _joined(self) -> dict[frozenset[str], frozenset[str]]:
        """The pairs of vias that a run joins, from one to the other, a
        column or a track, and the layers of the runs that join them: two
        runs of different layers may join the same two vias."""
        found: dict[frozenset[str], frozenset[str]] = {}
        for run in self.picture.runs:
            if run.start is None or run.end is None:
                continue
            a, b = self.points.get(run.start), self.points.get(run.end)
            if isinstance(a, Via) and isinstance(b, Via):
                pair = frozenset((a.name, b.name))
                found[pair] = found.get(pair, frozenset()) | {run.layer}
        return found

    def _tracks(self) -> dict[Cell, int]:
        """Cells of runs and joints joined along one line: one track each."""
        track: dict[Cell, int] = {}
        for run in self.picture.runs:
            if not run.horizontal:
                continue
            ends = [c for c in (run.start, run.end) if c is not None]
            ids = {track[c] for c in (*run.cells, *ends) if c in track}
            new = min(ids) if ids else run.index
            for c in (*run.cells, *ends):
                track[c] = new
            for old in ids - {new}:
                for c, t in list(track.items()):
                    if t == old:
                        track[c] = new
        # A collector is one track, even where its labels split the line.
        for collector in self.collectors.values():
            own = {t.name for t in collector.taps} | {collector.spine.name}
            own |= {
                name
                for name, (owner, _) in self.track_landings.items()
                if owner == collector.name
            }
            cells = [c for c, point in self.points.items() if point.name in own]
            cells += [
                c
                for i, b in self.buses.items()
                if b is collector
                for c in self.picture.runs[i].cells
            ]
            ids = {track[c] for c in cells if c in track}
            if not ids:
                continue
            new = min(ids)
            for c in cells:
                track[c] = new
            for c, t in list(track.items()):
                if t in ids:
                    track[c] = new
        return track

    def _against(self, item: _Item) -> Orderable:
        """A track faces a row through its column via, if it rises to one:
        that is the part of it that must stay out of the row; its contacts'
        own vias are kept clear of native metal by their accesses."""
        if item.band is not None or item.cell is None:
            return item.ref
        track = self.tracks.get(item.cell)
        if track is None:
            return item.ref
        columns = [
            point
            for cell, point in sorted(self.points.items())
            if self.tracks.get(cell) == track
            and isinstance(point, Via)
            and glyphs.layer_index(point.bottom) >= 1
        ]
        return columns[0] if columns else item.ref

    def _obstacle_for(self, band_item: _Item, other: _Item) -> Orderable:
        """A tap row's rail for anything with m1 in it, else the row; a
        passive row, whose bound holds its terminals' metal and a resistor
        row's rail's, for anything."""
        assert band_item.band is not None
        rail = self.rail_obstacles.get(band_item.band)
        ref = self._against(other)
        passive = isinstance(self.rows[band_item.band].declaration, PassiveRow)
        if rail is None or passive:
            return band_item.ref
        has_m1 = (
            (isinstance(ref, Via) and ref.bottom == "m1")
            or (isinstance(ref, Junction) and ref.layer == "m1")
            or (isinstance(ref, Wire) and ref.layer == "m1")
            or isinstance(ref, Terminal)
        )
        return rail if has_m1 else band_item.ref

    # Symmetry -----------------------------------------------------------

    def _correspond(
        self, symmetry: Symmetry, index: int
    ) -> tuple[list[core.Correspondence], dict[str, str]]:
        """Pair each point with its image under ``symmetry``. Returns the
        correspondence, and what was checked: each element (a point, or a port
        on a paired net) with "" where its image matches, else why not."""
        p = self.picture
        flips_x = symmetry.transform in ("mirror_x", "half_turn")
        flips_y = symmetry.transform in ("mirror_y", "half_turn")
        twice_x = self._twice_x(symmetry) if flips_x else 0
        twice_y = self._twice_y(symmetry) if flips_y else 0
        first, last = self._within(symmetry)
        left, right = self._columns(symmetry)
        flipped: dict[glyphs.Arm, glyphs.Arm] = {
            "l": "r" if flips_x else "l",
            "r": "l" if flips_x else "r",
            "u": "d" if flips_y else "u",
            "d": "u" if flips_y else "d",
        }
        pairs: list[tuple[str, str]] = []
        checked: dict[str, str] = {}
        for cell, point in sorted(self.points.items()):
            if isinstance(point, Terminal) or not first <= cell[0] <= last:
                continue
            if not left <= cell[1] <= right:
                continue  # another frame's
            image = (
                twice_y - cell[0] if flips_y else cell[0],
                twice_x - cell[1] if flips_x else cell[1],
            )
            # An image beyond the frame's columns is none of the frame's.
            other = self.points.get(image) if left <= image[1] <= right else None
            if other is None or isinstance(other, Terminal):
                checked[point.name] = f"{point.name} has no image"
                self.checked_at[point.name] = cell
                continue
            if image < cell:
                continue  # met from the other side
            names = (point.name, other.name)
            self.checked_at.update({point.name: cell, other.name: image})
            net, mate = self._net_at(cell), self._net_at(image)
            if image == cell and symmetry.rename(net) != net:
                checked[point.name] = (
                    f"{point.name} ({net}) is its own image, "
                    f"but {net} pairs with {symmetry.rename(net)}"
                )
                continue
            if symmetry.rename(net) != mate:
                problem = f"{point.name} ({net}) faces {other.name} ({mate})"
                checked.update(dict.fromkeys(names, problem))
                continue
            # An arrow's image is an arrow to the mirrored edge; the lowering
            # pairs no boundary with anything else.
            side, mate_side = p.edges.get(cell), p.edges.get(image)
            mirrored = (
                transformed_side(side, symmetry.transform) == mate_side
                if side is not None
                else mate_side is None
            )
            # A point that is its own image is held on the axis, paired with
            # itself; but not an end at nothing, which only another image
            # holds (_ends_held).
            if mirrored and (image != cell or cell not in p.ends):
                pairs.append(names)
            # Points pair by place and net, which is what the correspondence
            # constrains. How each is drawn (a via or a bend, its arms and
            # layers, an end at nothing and which way its run goes out)
            # should mirror too; where it doesn't, that's reported.
            end, mate_end = p.ends.get(cell), p.ends.get(image)
            problem = ""
            if not mirrored or (
                (end is None) != (mate_end is None)
                or (end is not None and flipped[end] != mate_end)
            ):
                problem = f"{point.name} is drawn unlike its image {other.name}"
            if cell in p.nodes and image in p.nodes:
                node, mirror = p.nodes[cell], p.nodes[image]
                arms = {flipped[a]: layer for a, layer in node.arms.items()}
                if (node.via, node.landing, arms, set(node.layers)) != (
                    mirror.via,
                    mirror.landing,
                    dict(mirror.arms),
                    set(mirror.layers),
                ):
                    problem = f"{point.name} is drawn unlike its image {other.name}"
            checked.update(dict.fromkeys(names, problem))
        checked.update(self._ports(symmetry, flips_x, flips_y, twice_x, twice_y))
        if not pairs:
            return [], checked
        about = self._about(symmetry)
        if about is None:
            raise PictureError(
                f"{symmetry.transform}: no pair of native contacts gives its centre; "
                "state about=(row.net.sd, row.net.sd)"
            )
        return [
            core.Correspondence(
                f"{self.name}.{symmetry.transform}.{index}",
                tuple(pairs),
                about,
                symmetry.transform,
                ("y",) if self._free_y(symmetry) else (),
            )
        ], checked

    def _ends_held(
        self,
        symmetry: Sequence[Symmetry],
        images: Mapping[str, Sequence[tuple[int, str]]],
        checked: Sequence[Mapping[str, str]],
    ) -> None:
        """Each end at nothing is held where its image is, under one of the
        declarations at least, which the correspondence keeps and the
        lowering draws the end towards (``_holds``): raise for one that no
        image holds, or that an image behind it would draw back, and note
        each one's images."""
        cells = {point.name: cell for cell, point in self.points.items()}
        for cell, way in sorted(self.picture.ends.items()):
            point = self.points[cell]
            glyph = glyphs.END
            paired = [
                (i, other, self._holds(symmetry[i], cell, way, cells[other]))
                for i, other in images.get(point.name, [])
            ]
            held = [(i, other) for i, other, why in paired if not why]
            if _unheld.get():
                continue
            behind = [(i, other) for i, other, why in paired if why == _BEHIND]
            if behind:
                i, other = behind[0]
                raise _error(
                    cell,
                    f"{glyph}: its image {other} ({self.at(cells[other])}) under "
                    f"{symmetry[i].transform} {i} lies behind it, where the lowering "
                    "would draw it back towards its run's other end: an end's images "
                    "lie ahead of it, the way its run goes out",
                )
            if not held:
                reasons = [
                    self._unheld(cell, s, i, checked[i].get(point.name, ""))
                    for i, s in enumerate(symmetry)
                ]
                for i, other, why in paired:
                    reasons[i] = (
                        f"{symmetry[i].transform} {i}: its image {other} "
                        f"({self.at(cells[other])}) {why}"
                    )
                why = "; ".join(reasons) if reasons else "none is declared"
                raise _error(
                    cell,
                    f"{glyph}: a run ending at nothing needs a mirror image under a "
                    "symmetry declaration, which holds it where its image is, or must "
                    "end at something: a via, a bend, a label, a port or an arrow "
                    f"({why})",
                )
            where = [
                f"at the image of {other} ({self.at(cells[other])}) under "
                f"{symmetry[i].transform} {i}"
                for i, other in held
            ]
            wire = next(
                (
                    w.name
                    for i, w in self.wires.items()
                    if cell in self.picture.runs[i].cells
                ),
                "its run",
            )
            self.note(
                cell,
                f"{glyph} {point.name}: {wire} ends at nothing, held "
                + ", and ".join(where),
            )

    @staticmethod
    def _holds(symmetry: Symmetry, cell: Cell, way: glyphs.Arm, image: Cell) -> str:
        """Why the image at ``image`` under ``symmetry`` doesn't hold the end
        at nothing at ``cell``, whose run goes out ``way``, or "": it holds
        where the declaration reflects the end's run, so that the lowering
        draws the end towards it, and lies ahead of the end, the way its run
        goes out (_BEHIND where it doesn't)."""
        horizontal = way in "lr"
        axis = "x" if horizontal else "y"
        if symmetry.transform not in ("half_turn", "mirror_" + axis):
            run = "track" if horizontal else "column"
            return (
                f"doesn't hold it: {symmetry.transform} keeps {axis}, along its "
                f"{run}, and leaves its length to the lowering's tie-break"
            )
        k = 1 if horizontal else 0
        ahead = image[k] > cell[k] if way in "rd" else image[k] < cell[k]
        return "" if ahead else _BEHIND

    def _unheld(self, cell: Cell, symmetry: Symmetry, index: int, problem: str) -> str:
        """Why ``symmetry``, the declaration ``index``, doesn't hold the end
        at nothing at ``cell``."""
        first, last = self._within(symmetry)
        left, right = self._columns(symmetry)
        name = f"{symmetry.transform} {index}"
        if not first <= cell[0] <= last:
            return f"{name}: outside its lines"
        if not left <= cell[1] <= right:
            return f"{name}: outside its frame's columns"
        if problem:
            return f"{name}: {problem}"
        return f"{name}: on the axis, its own image, which holds nothing"

    def _free_y(self, symmetry: Symmetry) -> bool:
        """Whether the lowering keeps a declaration's centre across its lines
        wherever its pairs put it: one that turns top to bottom over channel
        lines only, no row's line among them, such as a half turn of a
        crossing's tracks, whose middle no contacts give. Its ``about``, if
        any, places only its centre across the columns."""
        if symmetry.transform == "mirror_x":
            return False
        first, last = self._within(symmetry)
        frame = self._frame(symmetry)
        return not any(
            first <= line <= last
            for band in self.picture.bands
            if frame is None or band.frame == frame
            for line in band.lines
        )

    def _net_at(self, cell: Cell) -> str:
        if cell in self.picture.nodes:
            return self.net_of_node(cell)
        if cell in self.picture.rail_edges:
            return self.picture.rails[cell]
        return self._free_net(cell)

    def _ports(
        self,
        symmetry: Symmetry,
        flips_x: bool,
        flips_y: bool,
        twice_x: int,
        twice_y: int,
    ) -> dict[str, str]:
        """Ports on the nets ``symmetry`` pairs, and whether a port of the
        paired net sits at each one's image."""
        first, last = self._within(symmetry)
        left, right = self._columns(symmetry)
        ports = [
            (lb, self.port_nets.get((lb.line, lb.start), lb.net))
            for lb in self.picture.labels
            if lb.kind == "port"
            and first <= lb.line <= last
            and left <= lb.start <= lb.end <= right
        ]
        checked: dict[str, str] = {}
        for port, net in ports:
            if symmetry.rename(net) == net:
                continue
            line = twice_y - port.line if flips_y else port.line
            start, end = (
                (twice_x - port.end, twice_x - port.start)
                if flips_x
                else (port.start, port.end)
            )
            found = any(
                other.line == line
                and mate == symmetry.rename(net)
                and other.start <= end
                and start <= other.end
                for other, mate in ports
            )
            key = self._port_key(port)
            self.checked_at[key] = (port.line, port.start)
            checked[key] = "" if found else f"{key} ({net}) has no image"
        return checked

    def _port_key(self, port: Label) -> str:
        """How the symmetry check's report names a port, which has no name:
        by the wire it exports, or where two would share that, by its cell."""
        ports = [lb for lb in self.picture.labels if lb.kind == "port"]
        by_wire = Counter(
            (lb.text, self.port_wires.get((lb.line, lb.start))) for lb in ports
        )
        wire = self.port_wires.get((port.line, port.start))
        if wire is not None and by_wire[(port.text, wire)] == 1:
            return f"port {port.text} on {wire}"
        return f"port {port.text} at {self.naming.cell((port.line, port.start))}"

    def _twice_x(self, symmetry: Symmetry) -> int:
        p = self.picture
        if symmetry.center is not None:
            col = p.column(symmetry.center)
            left, right = self._columns(symmetry)
            if not left <= col <= right:
                raise PictureError(
                    f"{symmetry}: its center, column {symmetry.center}, stands "
                    f"outside frame {symmetry.frame}'s columns"
                )
            return 2 * col
        twice = None
        for a, b in symmetry.pairs.items():
            if a in p.header.values() and b in p.header.values():
                value = p.column(a) + p.column(b)
                if twice is not None and twice != value:
                    raise PictureError(f"columns {a} and {b} disagree on the centre")
                twice = value
        if twice is None:
            raise PictureError(
                f"{symmetry.transform} needs a pair of named columns, or a center"
            )
        return twice

    def _twice_y(self, symmetry: Symmetry) -> int:
        return _twice_y(self.picture, symmetry, self._frame(symmetry))

    def _within(self, symmetry: Symmetry) -> tuple[int, int]:
        return _within(self.picture, symmetry)

    def _frame(self, symmetry: Symmetry) -> int | None:
        """The place of the frame that ``symmetry`` holds, or None."""
        return _frame_of(symmetry, self.native)

    def _columns(self, symmetry: Symmetry) -> tuple[int, int]:
        """The columns that ``symmetry`` holds (``_columns``)."""
        return _columns(self.picture, self._frame(symmetry))

    def _free_net(self, cell: Cell) -> str:
        for run in self.picture.runs_at(cell):
            return self.net_of_run(run)
        return ""

    def _contact(self, name: str) -> Terminal:
        parts = name.split(".")
        if len(parts) < 3 or not all(parts) or parts[-1] not in ("sd", "g"):
            raise PictureError(f"about: {name} isn't row.net.sd or row.net.g")
        row, net, kind = parts[0], ".".join(parts[1:-1]), parts[-1]
        key = (row, net, "gate" if kind == "g" else "sd")
        bundle = self.bundles.get(key)
        if bundle is None:
            raise PictureError(f"about: no drawn bundle {name}")
        return bundle.contacts[0]

    def _about(self, symmetry: Symmetry) -> tuple[str, str] | None:
        """Two native contacts that are each other's images: their midpoint is
        the centre of the correspondence."""
        frame = self._frame(symmetry)
        framed = {b.name: b.frame for b in self.picture.bands}
        if symmetry.about is not None:
            for name in symmetry.about:
                row = name.split(".")[0]
                if frame is not None and framed.get(row) != frame:
                    raise PictureError(
                        f"{symmetry}: about's {name} is no bundle of frame "
                        f"{symmetry.frame}'s rows"
                    )
            a, b = (self._contact(n) for n in symmetry.about)
            return (a.name, b.name)
        flips_x = symmetry.transform in ("mirror_x", "half_turn")
        for (band, net, kind), bundle in sorted(self.bundles.items()):
            if frame is not None and framed.get(band) != frame:
                continue  # another frame's
            mate_key = (symmetry.rename(band), symmetry.rename(net), kind)
            if mate_key == (band, net, kind) or mate_key not in self.bundles:
                continue
            if frame is not None and framed.get(mate_key[0]) != frame:
                continue
            mate = self.bundles[mate_key]
            if len(mate.contacts) != len(bundle.contacts):
                continue
            return (
                bundle.contacts[0].name,
                (mate.contacts[-1] if flips_x else mate.contacts[0]).name,
            )
        return None


def _layers(ref: Orderable) -> set[str]:
    """The layers an order's item has shapes on, as far as the picture
    knows; none for a row, a rail or a native terminal, which an order
    separates on every layer."""
    if isinstance(ref, Via):
        lo, hi = glyphs.layer_index(ref.bottom), glyphs.layer_index(ref.top)
        return set(glyphs.LAYERS[lo : hi + 1])
    if isinstance(ref, Junction | Wire):
        return {ref.layer}
    return set()


def _drawn_layers(layers: Collection[str]) -> str:
    """Layers as a picture draws them, bottom up: "m2/m3"."""
    return "/".join(sorted(layers, key=glyphs.layer_index))


def _row_names(lines: Mapping[str, int]) -> str:
    """Rows by a line of each, top down: "row pmos", "rows pmos, nmos"."""
    names = sorted(lines, key=lambda name: (lines[name], name))
    return ("row " if len(names) == 1 else "rows ") + ", ".join(names)


def _layer(layer: str) -> Layer:
    if layer not in ("m1", "m2", "m3", "m4", "m5", "m6"):
        raise PictureError(f"unknown layer {layer}")
    return layer


def _word(label: Label) -> str:
    """A bundle label as the contacts' listing names it: its word, and a
    diode connection's gate, without an arrow."""
    return label.text + (glyphs.DIODE + "g" if label.diode else "")
