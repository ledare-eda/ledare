"""A routing picture's statements of the techniques it draws, which
``expand`` checks against the picture and ``Layout.finish`` against the
drawn cell: ``shield(net, by=...)``, a net's columns flanked by a supply's or
ground's; ``clear(*rows)``, rows over which no other net's metal is drawn;
``spacing(a, b, times=k)``, nets' metal kept a distance from other nets',
which the lowering keeps (the routing IR's ``Spacing``); and ``width(nets,
nm)``, nets' wires drawn wider than their layers' least, on every metal
from m2 up or on those that ``layers=`` names, which the lowering draws
(the routing IR's ``Width``); and ``same_metal(*members, coverage=...)``,
the same metal over matched devices' gates, coverage "none" keeping all
metal off them, which the lowering holds (the routing IR's
``SameMetal``); and ``allow_unrelated_conductors(*members, why=...)``,
other nets' conductors allowed over the gates of a matched group that asks
for none, which the lowering then doesn't keep off them. See
docs/pictures.md, "Techniques".
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass, field, replace

from ledare.layout import layout as layout_lib
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.routing.pictures import glyphs
from ledare.layout.routing.pictures.contacts import at
from ledare.layout.routing.pictures.picture import (
    Band,
    Cell,
    Picture,
    PictureError,
    Run,
)
from ledare.layout.rows.declarations import Transistors
from ledare.layout.rows.native import NativeRows
from ledare.layout.tech import Tech
from ledare.layout.techniques import (
    Alike,
    AllowUnrelatedConductors,
    Cleared,
    CutChoices,
    LeastEnclosures,
    LeastEndCaps,
    LeastSpaces,
    LeastWidths,
    NoEndPads,
    NoMatchedEnclosures,
    NoNotchFill,
    Ordered,
    SameMetal,
    Shielded,
    Sided,
    SingleCuts,
    Spaced,
    Stated,
    TwoCuts,
    Widened,
    cleared_rows,
    least_spacing,
    stated_problem,
)

# The lowest layer that a spacing keeps apart: below it are the rows' own
# metal and a contact's stubs and straps, which the lowering can't move.
_SPACED = glyphs.layer_index("m2")

# The lowest layer whose vertical runs are columns: m1's are a contact's
# stubs and straps, and m2's steps between tracks.
_COLUMNS = glyphs.layer_index("m3")

# What the expansion joins into one conductor: a run, by its index; a via
# or a bend, by its cell; a native contact or a passive terminal, by its
# binding name; a tap row's or a resistor row's rail, as "rail:" and the
# row's name.
Key = int | Cell | str


def shield(net: str, *, by: str) -> Shielded:
    """``net``'s columns, each flanked on both sides by a column of ``by``,
    a supply or ground, over its lines, which lands on ``by``'s rails or is
    its port: ``Layout``'s ``shield``, refused with a PictureError."""
    try:
        return layout_lib.shield(net, by=by)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def clear(*rows: str) -> Cleared:
    """``rows``, next to each other, within whose brackets no metal of a
    net but theirs is drawn: ``Layout``'s ``clear``, refused with a
    PictureError."""
    try:
        return layout_lib.clear(*rows)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def spacing(a: str | Sequence[str], b: str | Sequence[str], *, times: int) -> Spaced:
    """The metal of nets ``a`` (a net, or nets) kept from that of nets
    ``b``, on each metal from m2 up, at least ``times`` that layer's least
    spacing apart, edge to edge, which the lowering keeps: ``Layout``'s
    ``spacing``, refused with a PictureError."""
    try:
        return layout_lib.spacing(a, b, times=times)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def single_cuts(nets: str | Sequence[str], *, why: str) -> SingleCuts:
    """The connections of nets ``nets`` (a net, or nets) kept at one cut
    where the lowering and the rows' gate heads would draw two, for
    ``why``, which the sign-off table names: ``Layout``'s ``single_cuts``,
    refused with a PictureError. A net's image under the picture's
    symmetry keeps single cuts too, so that the images stay alike."""
    try:
        return layout_lib.single_cuts(nets, why=why)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def least_widths(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
) -> LeastWidths:
    """Keep minimum metal widths in the named scope for ``why``."""
    try:
        return layout_lib.least_widths(nets, layers=layers, why=why)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def no_end_pads(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
    at: str | Sequence[str] = (),
) -> NoEndPads:
    """Omit route end pads in the named scope for ``why``, and the room that
    the lowering keeps for them; with ``at``, at the expansion's vias that
    it names alone, by their names."""
    try:
        return layout_lib.no_end_pads(nets, layers=layers, why=why, at=at)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def least_end_caps(nets: str | Sequence[str] = (), *, why: str) -> LeastEndCaps:
    """Keep the end caps of these gate nets' fingers at the least for
    ``why``."""
    try:
        return layout_lib.least_end_caps(nets, why=why)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def least_enclosures(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
) -> LeastEnclosures:
    """Keep the least metal enclosure of cuts in the named scope for
    ``why``."""
    try:
        return layout_lib.least_enclosures(nets, layers=layers, why=why)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def least_spaces(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
) -> LeastSpaces:
    """Let the pairs of different nets in the named scope stand at the
    least space for ``why``."""
    try:
        return layout_lib.least_spaces(nets, layers=layers, why=why)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def no_notch_fill(
    nets: str | Sequence[str] = (),
    *,
    layers: str | Sequence[str] = (),
    why: str,
) -> NoNotchFill:
    """Omit G13's same-net notch fill in the named scope for ``why``, and
    so the end pads that need it."""
    try:
        return layout_lib.no_notch_fill(nets, layers=layers, why=why)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def width(
    nets: str | Sequence[str], nm: int, *, layers: str | Iterable[str] | None = None
) -> Widened:
    """The wires of nets ``nets`` (a net, or nets), on each metal from m2
    up, or on the metals ``layers`` names (a metal, or a collection of
    metals, from m2 up; an empty one is refused, as it would read as the
    default), drawn ``nm`` wide rather than at their layers' least width, which the
    lowering draws, with arrays of cuts where they meet at a via; their
    wires on other metals keep their least: ``Layout``'s ``width``, refused
    with a PictureError."""
    try:
        return layout_lib.width(nets, nm, layers=layers)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def same_metal(*members: str, coverage: str) -> SameMetal:
    """The same metal over the gates of matched devices ``members``, a
    group of the schematic's that asks for it, by ``coverage``: "none", no
    metal of any net over any member's gate, which the lowering keeps its
    metal off; "equal", the same share of each member's gate area under
    each metal, which it places the columns and tracks that cross them
    for:
    ``Layout``'s ``same_metal``, refused with a PictureError."""
    try:
        return layout_lib.same_metal(*members, coverage=coverage)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def order(
    first: str, second: str, relation: str, *, layers: str | Sequence[str] = ()
) -> Ordered:
    """``first`` "left of", "right of", "below" or "above" ``second``, two of
    the picture's elements by their names (pictures.md, "How elements are
    named"), on ``layers``: an order that the picture leaves open, or a
    larger pad's side, stated, which the lowering's solve would otherwise
    take: ``Layout``'s ``order``, refused with a PictureError."""
    try:
        return layout_lib.order(first, second, relation, layers=layers)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


def allow_unrelated_conductors(*members: str, why: str) -> AllowUnrelatedConductors:
    """Other nets' conductors allowed over the gates of matched devices
    ``members``, all of a group of the schematic's that asks for no
    unrelated conductors, for ``why``: the lowering doesn't keep other
    nets' routing off their gates, as it keeps it off every other such
    group's: ``Layout``'s ``allow_unrelated_conductors``, refused with a
    PictureError."""
    try:
        return layout_lib.allow_unrelated_conductors(*members, why=why)
    except layout_lib.LayoutError as error:
        raise PictureError(str(error)) from None


@dataclass(frozen=True)
class Verdict:
    """What the check of a statement against a picture found: what the
    statement asks of the picture, and each way the picture breaks it. For
    a spacing, also the layers where both of its sets are drawn, the orders
    that keep it there, each with its layers (``facing``), and once ``draw``
    has the layout's rules, the distance on each of those layers, in nm, and
    the PDK (``distances``, ``pdk``)."""

    statement: Stated
    asks: str
    problems: tuple[str, ...]
    layers: tuple[str, ...] = ()
    facing: tuple[str, ...] = ()
    distances: tuple[tuple[str, int], ...] = field(default=())
    pdk: str = ""

    def __str__(self) -> str:
        """As explain lists it."""
        if not self.problems:
            head = [f"{self.statement}: holds: {self.asks}"]
        else:
            head = [
                f"{self.statement}: doesn't hold: {self.asks}, but",
                *(f"  {p}" for p in self.problems),
            ]
        if self.distances:
            head.append(f"  {self.distance_text()}")
        head += [f"  {line}" for line in self.facing]
        return "\n".join(head)

    def distance_text(self) -> str:
        """``0.56 um on m2, 0.56 um on m3 (gf180mcuD)``, once measured."""
        if not self.distances:
            return ""
        each = ", ".join(f"{nm / 1000:g} um on {layer}" for layer, nm in self.distances)
        return f"{each} ({self.pdk})" if self.pdk else each

    def measured(self, tech: Tech) -> Verdict:
        """The verdict with its distances on each of its layers by ``tech``'s
        rules, for a spacing."""
        if not isinstance(self.statement, Spaced):
            return self
        times = self.statement.times
        distances = tuple(
            (layer, least_spacing(tech, layer, times))
            for layer in self.layers
            if tech.has(layer)
        )
        return replace(self, distances=distances, pdk=tech.name)

    def error(self) -> str:
        """As ``expand`` refuses it."""
        return f"{self.statement}: {'; '.join(self.problems)} ({self.asks})"


@dataclass(frozen=True)
class Traced:
    """What a picture draws, as the expansion traced it: each run's net by
    its index, and each via's or bend's by its cell; what its labels and
    annotations join besides runs and vias (a collector's runs to its
    contacts, an access's via to its contact, a strap's contact to a rail
    or to another contact, a landing to its rail); and each net's ports, by
    what they export."""

    picture: Picture
    native: NativeRows
    run_nets: Mapping[int, str]
    node_nets: Mapping[Cell, str]
    joins: Sequence[tuple[Key, Key]]
    ports: Mapping[str, Collection[Key]]
    # The orders generated, and the net of each item that they order, by
    # its name: what keeps a spacing where its nets face.
    orders: Sequence[SpatialOrder] = ()
    item_nets: Mapping[str, str] = field(default_factory=dict)
    # Each symmetry declaration, as a block writes it, with the nets that
    # it renames into each other; and the statement that sizes each net: a
    # width's images are to be as wide, on the same layers.
    renames: Sequence[tuple[str, Mapping[str, str]]] = ()
    widths: Mapping[str, Widened] = field(default_factory=dict)
    # The nets that keep single cuts, each with its statement: a net's
    # images are to keep them too.
    single: Mapping[str, SingleCuts] = field(default_factory=dict)


def check(traced: Traced, statement: Stated) -> Verdict:
    """Whether the picture draws ``statement``'s technique (pictures.md,
    "Techniques")."""
    wrong = stated_problem(statement)
    if wrong:
        raise PictureError(wrong)
    if isinstance(statement, Shielded):
        return _shield(traced, statement)
    if isinstance(statement, Spaced):
        return _spacing(traced, statement)
    if isinstance(statement, Widened):
        return _width(traced, statement)
    if isinstance(statement, SameMetal):
        return _same_metal(traced, statement)
    if isinstance(statement, SingleCuts):
        return _single_cuts(traced, statement)
    if isinstance(statement, Ordered):
        # The lowering states it among the graph's orders, where the
        # picture leaves the order open, and the constraints, as the
        # lowering states them, refuse it where the picture or the contacts
        # contradict it.
        return Verdict(
            statement,
            f"{statement.first} {statement.relation} {statement.second}"
            + (f" on {', '.join(statement.layers)}" if statement.layers else ""),
            (),
        )
    if isinstance(statement, AllowUnrelatedConductors):
        # It holds in any picture: it asks the lowering for less.
        return Verdict(
            statement,
            f"other nets' conductors allowed over {_listed(list(statement.members))}'s "
            f"gates, as {statement.why}",
            (),
        )
    if isinstance(
        statement,
        (
            LeastWidths,
            NoEndPads,
            NoNotchFill,
            LeastEndCaps,
            LeastEnclosures,
            LeastSpaces,
        ),
    ):
        return _relaxation(statement)
    if isinstance(statement, NoMatchedEnclosures):
        raise PictureError(
            f"{statement}: a block states its matched devices' least enclosures "
            "in its parameters, before the rows that draw by them, not in a "
            "picture, which the rows stand under"
        )
    if isinstance(statement, Sided):
        raise PictureError(
            f"{statement}: a block states its vias' pads' sides with Layout.state, "
            "by the names of the routing objects that the picture expands into, "
            "not in a picture, which states techniques that it draws"
        )
    if isinstance(statement, (TwoCuts, CutChoices)):
        raise PictureError(
            f"{statement}: a block states its vias' cuts with Layout.state, by "
            "the names of the routing objects that the picture expands into, "
            "not in a picture, which states techniques that it draws"
        )
    if isinstance(statement, Alike):
        raise PictureError(
            f"{statement}: a picture holds gaps equal by its declarations, "
            "whose images draw states so, not by a statement of its own"
        )
    return _clear(traced, statement)


def _relaxation(
    statement: LeastWidths
    | NoEndPads
    | NoNotchFill
    | LeastEndCaps
    | LeastEnclosures
    | LeastSpaces,
) -> Verdict:
    """What a statement that keeps G13's minimum asks: on a PDK that gives
    G13's figure, the least width of the metal lines in its scope, or no
    end pads at their cuts, or none that needs a same-net fill, or its
    gates' end caps or its cuts' enclosures at the least, as its reason
    says. It holds in any picture:
    G13 finishes the cell after the picture is drawn, and a PDK without
    the figure draws neither."""
    nets = f"{_listed(list(statement.nets))}'s" if statement.nets else "every net's"
    layers = _listed(list(statement.layers)) if statement.layers else "every layer"
    if isinstance(statement, LeastWidths):
        asks = (
            f"{nets} metal lines on {layers} kept at their least width, not "
            f"widened by G13, as {statement.why}"
        )
    elif isinstance(statement, NoEndPads):
        asks = (
            f"{nets} cuts at the ends of narrow lines on {layers} left without "
            f"G13's end pads, as {statement.why}"
        )
    elif isinstance(statement, NoNotchFill):
        asks = (
            f"{nets} end pads on {layers} that would leave a notch beside more "
            f"of their net left out, not filled by G13, as {statement.why}"
        )
    elif isinstance(statement, LeastEndCaps):
        asks = (
            f"{nets} gates' end caps kept at the least, not lengthened by G13, "
            f"as {statement.why}"
        )
    elif isinstance(statement, LeastEnclosures):
        asks = (
            f"{nets} cuts on {layers} kept at their metal's least enclosure, "
            f"not relaxed by G13, as {statement.why}"
        )
    else:
        asks = (
            f"{nets} metal on {layers} allowed the least space from other "
            f"nets', not drawn at the relaxed space, as {statement.why}"
        )
    return Verdict(statement, asks, ())


def _single_cuts(traced: Traced, statement: SingleCuts) -> Verdict:
    """Single cuts hold in a picture if each net's image under a symmetry
    declaration keeps them too, so that the images stay alike: the
    lowering and the rows draw them, and the picture has no cuts to
    check. A PictureError for a statement of vias (`at`), which a block's
    parameters make, not its picture: the lowering checks those vias and
    their images."""
    if statement.at:
        raise PictureError(
            f"{statement}: a picture states nets' single cuts whole; the vias "
            "that keep one cut are stated in the block's parameters "
            '(lowering.md, "Single cuts")'
        )
    nets = list(statement.nets)
    asks = (
        f"{_listed(nets)}'s connections at one cut where the lowering and the "
        f"rows' heads would draw two, as {statement.why}"
    )
    problems: list[str] = []
    for declaration, pairs in traced.renames:
        for net in nets:
            image = pairs.get(net) or next(
                (a for a, b in pairs.items() if b == net), net
            )
            if image == net or image in traced.single:
                continue
            state = replace(statement, nets=tuple(sorted({net, image})))
            problems.append(
                f"{net}'s image under {declaration}, {image}, keeps two cuts: "
                f"state it too, {state}"
            )
    return Verdict(statement, asks, tuple(problems))


# Shields --------------------------------------------------------------------


def _shield(traced: Traced, statement: Shielded) -> Verdict:
    p = traced.picture
    net, by = statement.net, statement.by
    victims = [
        run
        for run in p.runs
        if not run.horizontal
        and glyphs.layer_index(run.layer) >= _COLUMNS
        and traced.run_nets.get(run.index) == net
    ]
    if not victims:
        asks = f"{net}'s columns, its vertical runs on m3 or above, flanked by {by}'s"
        return Verdict(statement, asks, (f"{net} has no column",))
    columns = _columns(victims)
    spans = [_span(column) for column in columns]
    one = len(spans) == 1
    asks = (
        f"{net}'s {'column' if one else 'columns'} at {_listed(spans)} flanked "
        f"along each line by {by}'s metal of {'its' if one else 'their'} layer, "
        f"nearest on both sides, landing on {by}'s rails or being its port, with no "
        f"other net's column over {'it' if one else 'one'} or between them on a "
        "neighbouring layer"
    )
    metal = _metal(traced)
    width = max(col for _, col in metal) + 1
    landed = _landed(traced, by)
    problems: list[str] = []
    for column in columns:
        layer = column[0].layer
        k = glyphs.layer_index(layer)
        near = {glyphs.LAYERS[j] for j in (k - 1, k + 1) if 0 <= j < len(glyphs.LAYERS)}
        cells = sorted(
            {
                c
                for run in column
                for c in (run.start, *run.cells, run.end)
                if c is not None
            }
        )
        for cell in cells:
            over = [
                (other, n)
                for other, n, _, vertical in metal.get(cell, ())
                if vertical and other in near and n not in (net, by)
            ]
            if over:
                other, n = over[0]
                where = "over" if glyphs.layer_index(other) > k else "under"
                problems.append(
                    f"{net}'s column at {at(cell)} has {_whose(n)} {other} column "
                    f"{where} it"
                )
                break
        for side, step in (("left", -1), ("right", 1)):
            for cell in cells:
                found, between = _beside(metal, cell, step, layer, net, by, near, width)
                if found is None:
                    problem = f"has no {by} column on its {side}"
                elif found[0] != by:
                    problem = (
                        f"has {_whose(found[0])} {layer} nearest on its {side}, at "
                        f"{at(found[1])}, not a {by} column"
                    )
                elif found[2] not in landed:
                    problem = (
                        f"has {by}'s {layer} on its {side}, at {at(found[1])}, "
                        f"which lands on no {by} rail and isn't {by}'s port"
                    )
                elif between is not None:
                    other, n, there = between
                    problem = (
                        f"has {_whose(n)} {other} column between it and its {by} "
                        f"column on its {side}, at {at(there)}"
                    )
                else:
                    continue
                # One problem a side for each column: its first, from the top.
                problems.append(f"{net}'s column at {at(cell)} {problem}")
                break
    return Verdict(statement, asks, tuple(problems))


# What a picture draws in a cell: its layer, net and conductor (a run's
# index, or a via's or bend's cell), and whether it is a vertical run.
_Metal = tuple[str, str, int | Cell, bool]


def _metal(traced: Traced) -> dict[Cell, list[_Metal]]:
    """The metal in each cell: runs (both of a crossing), vias, on every
    layer from their lowest to their highest, and bends. A rail is m1, which
    no column is on or beside."""
    found: dict[Cell, list[_Metal]] = {}
    for run in traced.picture.runs:
        net = traced.run_nets.get(run.index, "")
        for cell in run.cells:
            found.setdefault(cell, []).append(
                (run.layer, net, run.index, not run.horizontal)
            )
    for cell, node in traced.picture.nodes.items():
        net = traced.node_nets.get(cell, "")
        held = [glyphs.layer_index(layer) for layer in node.layers]
        layers = glyphs.LAYERS[min(held) : max(held) + 1] if node.via else node.layers
        for layer in layers:
            found.setdefault(cell, []).append((layer, net, cell, False))
    return found


def _beside(
    metal: Mapping[Cell, Sequence[_Metal]],
    cell: Cell,
    step: int,
    layer: str,
    net: str,
    by: str,
    near: Collection[str],
    width: int,
) -> tuple[tuple[str, Cell, int | Cell] | None, tuple[str, str, Cell] | None]:
    """The nearest metal of ``layer`` along ``cell``'s line, ``step``
    columns at a time, that isn't ``net``'s: its net, its cell and its
    conductor, or None; and the first column of another net than ``net``
    and ``by`` on a layer of ``near`` before it, by its layer, net and cell,
    or None."""
    line, col = cell
    between: tuple[str, str, Cell] | None = None
    col += step
    while 0 <= col < width:
        here = metal.get((line, col), ())
        for found, other, conductor, _ in here:
            if found == layer and other != net:
                return (other, (line, col), conductor), between
        if between is None:
            between = next(
                (
                    (found, other, (line, col))
                    for found, other, _, vertical in here
                    if vertical and found in near and other not in (net, by)
                ),
                None,
            )
        col += step
    return None, between


def _landed(traced: Traced, net: str) -> set[int | Cell]:
    """The runs (by index), vias and bends (by cell) of the conductors that
    land on a rail of ``net``'s tap row, through a landing or through
    contacts strapped to the rail, or that are ``net``'s port: what the
    picture's runs, vias, labels and annotations join, through metal."""
    p = traced.picture
    parent: dict[Key, Key] = {}

    def find(k: Key) -> Key:
        parent.setdefault(k, k)
        while parent[k] != k:
            parent[k] = parent[parent[k]]
            k = parent[k]
        return k

    for run in p.runs:
        for node in (run.start, run.end):
            if node is not None:
                parent[find(run.index)] = find(node)
    for a, b in traced.joins:
        parent[find(a)] = find(b)
    # A tap row's rail, or a resistor row's, whose tap is their body's.
    roots = {
        find(f"rail:{r.declaration.name}")
        for r in traced.native.rows
        if r.rail is not None and r.rail.shape.net == net
    }
    roots |= {find(k) for k in traced.ports.get(net, ())}
    every: list[int | Cell] = [*range(len(p.runs)), *p.nodes]
    return {k for k in every if find(k) in roots}


def _whose(net: str) -> str:
    return f"{net}'s" if net else "a net-less"


# Spacing ---------------------------------------------------------------------


def _spacing(traced: Traced, statement: Spaced) -> Verdict:
    """A spacing holds in a picture if both of its sets are drawn on one
    metal from m2 up, where the lowering keeps them apart: the picture has
    no distances to check. The orders between their items say where they
    face."""
    sides = (statement.a, statement.b)
    upper = glyphs.LAYERS[_SPACED:]
    drawn: list[set[str]] = [set(), set()]
    for metal in _metal(traced).values():
        for layer, net, _, _ in metal:
            for k, nets in enumerate(sides):
                if net in nets and layer in upper:
                    drawn[k].add(layer)
    layers = tuple(layer for layer in upper if layer in drawn[0] & drawn[1])
    a, b = (_listed(list(nets)) for nets in sides)
    asks = (
        f"{a}'s metal and {b}'s, on each layer from m2 up where both are drawn"
        + (f" ({', '.join(layers)})" if layers else "")
        + f", at least {statement.times} times the layer's least spacing apart"
    )
    problems = [
        f"{_listed(list(nets))} {'has' if len(nets) == 1 else 'have'} no metal "
        "on m2 or above"
        for k, nets in enumerate(sides)
        if not drawn[k]
    ]
    if not problems and not layers:
        problems.append(
            f"{a} and {b} are drawn on no layer alike ({a} on "
            f"{', '.join(sorted(drawn[0]))}, {b} on {', '.join(sorted(drawn[1]))}), "
            "so nothing is kept apart"
        )
    facing: dict[str, list[str]] = {}
    for order in traced.orders:
        nets = [traced.item_nets.get(item, "") for item in order.items]
        if len(nets) != 2 or not (
            (nets[0] in sides[0] and nets[1] in sides[1])
            or (nets[0] in sides[1] and nets[1] in sides[0])
        ):
            continue
        on = [layer for layer in order.layers if layer in layers] or (
            [] if order.layers else ["every layer"]
        )
        word = "below" if order.direction == "bottom_to_top" else "left of"
        for layer in on:
            facing.setdefault(layer, []).append(
                f"{order.items[0]} {word} {order.items[1]}"
            )
    lines = tuple(
        f"facing on {layer}: {'; '.join(pairs)}"
        for layer, pairs in sorted(
            facing.items(), key=lambda kv: (kv[0] == "every layer", kv[0])
        )
    )
    return Verdict(statement, asks, tuple(problems), layers, lines)


# Widths ----------------------------------------------------------------------


def _width(traced: Traced, statement: Widened) -> Verdict:
    """A width holds in a picture if each of its nets is drawn on a metal
    from m2 up, which the lowering draws that wide (the picture has no
    widths to check), and if each net's image under a symmetry declaration,
    drawn there too, is as wide on the same layers, so that the images stay
    alike. The layers that it names are metals that a picture draws from m2
    up, on which a net may have runs or only its vias' pads, as a landing's
    below a sized column, which the lowering sizes as the arrays that the
    sized wires meeting them hold: the picture doesn't show a via's pads,
    so finish checks that the cell has metal of each net on each."""
    upper = glyphs.LAYERS[_SPACED:]
    drawn: dict[str, set[str]] = {}
    for metal in _metal(traced).values():
        for layer, net, _, _ in metal:
            if layer in upper:
                drawn.setdefault(net, set()).add(layer)
    # Each net's runs' layers, which a width that names its layers sizes.
    wired: dict[str, set[str]] = {}
    for run in traced.picture.runs:
        if run.layer in upper:
            wired.setdefault(traced.run_nets.get(run.index, ""), set()).add(run.layer)
    nets = list(statement.nets)
    named = statement.layers
    nm = f"{statement.nm / 1000:g} um wide"
    if named:
        asks = (
            f"{_listed(nets)}'s wires on {', '.join(named)} {nm}, on their other "
            "layers at the least, with arrays of cuts where two such wires meet "
            "at a via"
        )
        held = sorted(
            {layer for net in nets for layer in wired.get(net, ()) if layer in named}
        )
    else:
        held = sorted({layer for net in nets for layer in drawn.get(net, ())})
        asks = (
            f"{_listed(nets)}'s wires on each layer from m2 up"
            + (f" ({', '.join(held)})" if held else "")
            + f" {nm}, with arrays of cuts where they meet at a via"
        )
    problems: list[str] = []
    wrong = [k for k in named if k not in upper]
    if wrong:
        problems.append(
            f"{' and '.join(wrong)} {'is' if len(wrong) == 1 else 'are'} no metal "
            f"that a width sizes, which are {', '.join(upper)}"
        )
    for net in nets:
        if net not in drawn:
            problems.append(f"{net} has no metal on m2 or above, which it would size")
    alike = f"{statement.nm / 1000:g} um wide" + (
        f" on {', '.join(named)}" if named else ""
    )
    for declaration, pairs in traced.renames:
        for net in nets:
            image = pairs.get(net) or next(
                (a for a, b in pairs.items() if b == net), net
            )
            if image == net or image not in drawn:
                continue
            other = traced.widths.get(image)
            if (
                other is not None
                and other.nm == statement.nm
                and other.layers == statement.layers
            ):
                continue
            if other is None:
                now = "at its layers' least width"
            else:
                now = f"{other.nm / 1000:g} um wide" + (
                    f" on {', '.join(other.layers)}" if other.layers else ""
                )
            state = replace(statement, nets=tuple(sorted({net, image})))
            problems.append(
                f"{net}'s image under {declaration}, {image}, is drawn {now}: "
                f"state it {alike} too, {state}"
            )
    return Verdict(statement, asks, tuple(problems), tuple(held))


# The same metal over matched devices' gates ---------------------------------


def _same_metal(traced: Traced, statement: SameMetal) -> Verdict:
    """The same metal holds in a picture if each member is a device of its
    rows of transistors: the picture shows no gate, nor where along a row a
    column crosses it, so the lowering keeps its metal off the members'
    gates, or with equal coverage places the columns and tracks that cross
    their rows so that each member's share under each metal is the same,
    and finish checks the cell. What the picture draws within those rows'
    brackets, which the lowering keeps off the gates or places over them,
    is listed."""
    p, native = traced.picture, traced.native
    bands = {band.name: band for band in p.bands}
    held: dict[str, list[str]] = {}
    for r in native.rows:
        declaration = r.declaration
        if not isinstance(declaration, Transistors):
            continue
        devices = {*declaration.left, *(declaration.right or ())}
        for member in statement.members:
            if member in devices:
                held.setdefault(member, []).append(declaration.name)
    rows = list(dict.fromkeys(name for names in held.values() for name in names))
    members = _listed(list(statement.members))
    where = f", in {_listed(rows)}," if rows else ""
    asks = (
        f"no metal of any net over the gates of {members}{where} which the "
        "lowering keeps its metal off"
        if statement.coverage == "none"
        else f"the same share of the gates of {members}{where} under each metal, "
        "which the lowering places the columns and tracks across them for"
    )
    problems = [
        f"{member} is in no row of transistors"
        for member in statement.members
        if member not in held
    ]
    within: list[str] = []
    for name in rows:
        band = bands.get(name)
        if band is None:
            continue

        def inside(cell: Cell, band: Band = band) -> bool:
            return band.lines[0] <= cell[0] <= band.lines[-1] and (
                band.left < cell[1] < band.right
            )

        found: list[str] = []
        for run in p.runs:
            cells = [c for c in run.cells if inside(c)]
            if cells:
                net = traced.run_nets.get(run.index, "")
                kind = "run" if run.horizontal else "column"
                found.append(f"{_whose(net)} {run.layer} {kind} at {at(cells[0])}")
        for cell, node in sorted(p.nodes.items()):
            if inside(cell):
                net = traced.node_nets.get(cell, "")
                kind = "landing" if node.landing else "via" if node.via else "bend"
                found.append(f"{_whose(net)} {kind} at {at(cell)}")
        if found:
            within.append(f"within {name}'s brackets: {'; '.join(found)}")
    return Verdict(statement, asks, tuple(problems), facing=tuple(within))


# Rows kept clear ------------------------------------------------------------


def _clear(traced: Traced, statement: Cleared) -> Verdict:
    p, native = traced.picture, traced.native
    rows = [r.declaration for r in native.rows]
    held = cleared_rows(statement, rows)
    if isinstance(held, str):
        # The message names the statement first, which the error does too.
        problem = held.removeprefix(f"{statement}: ")
        return Verdict(statement, "rows next to each other, kept clear", (problem,))
    first, last = held
    bands = {band.name: band for band in p.bands}
    named = [bands[r.name] for r in rows[first : last + 1]]
    transistors = [
        bands[r.name] for r in rows[first : last + 1] if isinstance(r, Transistors)
    ]
    top, bottom = named[0].lines[0], named[-1].lines[-1]
    left = min(b.left for b in transistors)
    right = max(b.right for b in transistors)
    own: set[str] = set()
    for r in native.rows[first : last + 1]:
        own |= r.nets
    where = _brackets(named)
    lines = f"L{top + 1}" + (f"–{bottom + 1}" if bottom > top else "")
    asks = (
        f"{where}, {lines}C{left + 2}–{right}, hold the metal of "
        f"{_listed(sorted(own))} only, the rows' devices' terminals and bulks and "
        "their taps' nets"
    )

    def within(cell: Cell) -> bool:
        return top <= cell[0] <= bottom and left < cell[1] < right

    def what(net: str, kind: str) -> str:
        return f"{net}'s {kind}" if net else f"{kind} of no net"

    problems: list[str] = []
    for run in p.runs:
        net = traced.run_nets.get(run.index, "")
        inside = [c for c in run.cells if within(c)]
        if net not in own and inside:
            kind = f"{run.layer} {'run' if run.horizontal else 'column'}"
            problems.append(f"{what(net, kind)} at {at(inside[0])} is within {where}")
    for cell, node in sorted(p.nodes.items()):
        net = traced.node_nets.get(cell, "")
        if net not in own and within(cell):
            kind = (
                "landing"
                if node.landing
                else "via"
                if node.via
                else f"{node.layers[0]} bend"
            )
            problems.append(f"{what(net, kind)} at {at(cell)} is within {where}")
    return Verdict(statement, asks, tuple(problems))


def _brackets(bands: Sequence[Band]) -> str:
    """``pair's brackets``, or ``the brackets of latch and pair and the
    lines between them``."""
    if len(bands) == 1:
        return f"{bands[0].name}'s brackets"
    return (
        f"the brackets of {_listed([b.name for b in bands])} and the lines between them"
    )


# Naming ---------------------------------------------------------------------


def _columns(runs: Sequence[Run]) -> list[list[Run]]:
    """``runs``, vertical, as columns: runs of one layer joined end to end
    through vias in one column of the text, from the left and the top."""
    columns: list[list[Run]] = []
    for run in sorted(runs, key=lambda r: (r.first[1], r.first[0])):
        last = columns[-1][-1] if columns else None
        if (
            last is not None
            and last.first[1] == run.first[1]
            and last.layer == run.layer
            and last.end is not None
            and last.end == run.start
        ):
            columns[-1].append(run)
        else:
            columns.append([run])
    return columns


def _span(column: Sequence[Run]) -> str:
    """A column by its lines and its column in the text: ``L2–35C73``."""
    first = (column[0].start or column[0].first)[0]
    last = (column[-1].end or column[-1].last)[0]
    return f"L{first + 1}–{last + 1}C{column[0].first[1] + 1}"


def _listed(things: Sequence[str]) -> str:
    if len(things) <= 1:
        return "".join(things)
    return f"{', '.join(things[:-1])} and {things[-1]}"
