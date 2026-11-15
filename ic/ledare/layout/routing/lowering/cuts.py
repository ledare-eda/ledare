"""The realization's cuts: each via's first cut, as many as fit within the
shapes that it lands on, after the solve, and the cuts of the first vias
above a matched device's metal, enclosed as the PDK asks
(`contact_cuts`, `matched_vias`)."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, replace
from itertools import combinations

from ic.ledare.layout.cell import Pin as CellPin
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.connectivity import facing_gap
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect, covered
from ic.ledare.layout.routing.graph import Graph, Node, Pin, Via
from ic.ledare.layout.routing.lowering import cut_room
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint, wide_space
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.spacings import SpacesAsked, asked
from ic.ledare.layout.statements import Shielded, unshielded_columns
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk_pb2


def matched_vias(
    request: Request,
    graph: Graph,
    nodes: Mapping[str, Node],
    pins: Mapping[str, Shape],
    *,
    tech: Tech,
) -> tuple[dict[str, dict[str, dict[str, int]]], dict[str, list[Rect]]]:
    """The first vias above a matched device's metal: by name, how far each
    one's first cut's conductors must enclose that cut on every side, by the
    cut's name and the conductor's (`primitives.via`'s `around`); and by
    pin, where the cut of each that stands at the pin must stand within it,
    about the pin's point. They are, where the PDK gives figures for a
    matched device's cuts (`Tech.matched_enclosure`):

    - the vias whose lowest metal the routing joins to a matched device's
      strap or head on its layer (`_joined_vias`), as the matched cuts'
      check reads its first vias: the landings of the accesses from it,
      wherever the solve stands them, on the strap or past its end, the
      vias on the routing's metal that leaves it, and those on a tap's
      rail that the routing joins it to, which the rows draw tall enough
      (rows/native.rs's `rail_width`), each pad drawn by the figure, as a
      strap is narrower than a cut and the figure each side;
    - the vias at a pin of a matched device's metal, a resistor's terminal,
      which stand on it wherever they are (`Rows.matched`, and
      `Layout._matched_terminals` for those that `Layout.resistors` drew,
      whose heads `passives.matched_heads` widens): the pad
      above drawn by the figure, the cut kept within the pin's metal by it,
      which the rows draw large enough, so that the metal encloses it and
      the pad below stays one cut's, as do the orders that keep two such
      vias apart.

    Refused where a cut of no size or less, or the figure below 0, leaves
    the square within the pin or its room empty, where `Rect` would raise
    ValueError."""
    native = request.placed.native_rows
    # The pins of a matched device's metal: the native rows' that they mark
    # so, and the heads of the matched resistors that `Layout.resistors`
    # drew.
    heads = request.placed.matched_terminals
    drawn = frozenset(name for name, shape in pins.items() if shape in heads)
    matched = (native.matched if native is not None else frozenset()) | drawn
    if not matched:
        return {}, {}

    def on_matched(name: str | None) -> bool:
        pin = nodes.get(name) if name is not None else None
        return isinstance(pin, Pin) and pin.source in matched

    # Every via that stands on the metal that the routing joins to a
    # matched device's on its layer: an access's landing on it, wherever
    # the solve stands it, a via on the routing's metal that leaves it, and
    # one on a rail that the routing joins it to.
    layers = frozenset(
        c.shape.layer
        for r in (native.rows if native is not None else ())
        for c in r.contacts
        if c.matched
    ) | {pins[name].layer for name in drawn}
    landings = _joined_vias(graph, nodes, matched, layers)
    found: dict[str, dict[str, dict[str, int]]] = {}
    within: dict[str, list[Rect]] = {}
    for via in graph.nodes:
        if not isinstance(via, Via):
            continue
        at_pin = on_matched(via.at)
        if via.name not in landings and not at_pin:
            continue
        cut = tech.stack(via.bottom, via.top)[0]
        figures = {
            layer: tech.matched_enclosure(layer, cut.name)
            for layer in (via.bottom, cut.above)
        }
        if not any(figures.values()):
            continue
        if at_pin and via.at is not None:
            below = tech.snap_up(figures.pop(via.bottom))
            if below:
                # Refused where the square or its room would be empty, as
                # `Rect` raises ValueError, a request's descriptor that the
                # decoding takes.
                size = cut.size_nm
                if size <= 0:
                    raise LayoutError(
                        f"{via.name}: its {cut.name} cut {size} nm wide, which no "
                        "square holds"
                    )
                if size + 2 * below <= 0:
                    raise LayoutError(
                        f"{via.name}: its {cut.name} cut held within its pin by "
                        f"{below} nm on every side, the PDK's figure for a matched "
                        f"device's cuts by {via.bottom}, which leaves no room"
                    )
                square = Rect.centered(0, 0, size, size)
                within.setdefault(via.at, []).append(square.grown(below))
        found[via.name] = {cut.name: figures}
    return found, within


def _joined_vias(
    graph: Graph,
    nodes: Mapping[str, Node],
    sources: frozenset[str],
    layers: frozenset[str],
) -> frozenset[str]:
    """The vias of `graph` whose bottom's metal, on one of `layers`, joins
    a pin of one of `sources`, native metal, on its layer: through the
    segments on that layer, the accesses' escapes, the vias at a pin or on
    a track, and the pins of one native metal."""
    links: dict[str, set[str]] = defaultdict(set)

    def link(a: str, b: str) -> None:
        links[a].add(b)
        links[b].add(a)

    for segment in graph.segments:
        if segment.layer in layers:
            link(segment.start, segment.end)
    for access in graph.accesses:
        landing = nodes.get(access.landing)
        if isinstance(landing, Via) and landing.bottom in layers:
            link(access.pin, access.landing)
    by_source: dict[str, list[str]] = defaultdict(list)
    for node in graph.nodes:
        if isinstance(node, Pin):
            by_source[node.source].append(node.name)
        elif isinstance(node, Via) and node.bottom in layers:
            if node.at is not None:
                link(node.name, node.at)
            for end in node.on or ():
                link(node.name, end)
    for names in by_source.values():
        for name in names[1:]:
            link(names[0], name)
    frontier = [n for source in sources for n in by_source.get(source, ())]
    reached: set[str] = set()
    while frontier:
        name = frontier.pop()
        if name in reached:
            continue
        reached.add(name)
        node = nodes.get(name)
        # A via joins its bottom's metal, not the layers above it.
        if isinstance(node, Via) and node.bottom not in layers:
            continue
        frontier += links.get(name, set()) - reached
    return frozenset(
        name
        for name in reached
        if isinstance(node := nodes.get(name), Via) and node.bottom in layers
    )


@dataclass(frozen=True)
class _Contact:
    """A contact's via, as `contact_cuts` fills it: its one cut, of the
    cut layer `cut`, on its net, and the shapes that the cut lands on, of
    the conductor below and the conductor above; and, for the first via
    above a matched device's metal, how far each must enclose every cut on
    every side (`around`, below and above), else 0."""

    single: Footprint
    cut: pdk_pb2.Cut
    rect: Rect
    net: str
    lows: tuple[Rect, ...]
    highs: tuple[Rect, ...]
    enclosures: cut_room.Enclosures
    around: tuple[int, int] = (0, 0)
    layers: tuple[str, str] = ("", "")


def contact_cuts(
    tech: Tech,
    graph: Graph,
    nets: Mapping[str, str],
    footprints: Sequence[Footprint],
    base_shapes: Sequence[Shape],
    at: Callable[[Footprint], Shape],
    around: Mapping[str, Mapping[str, Mapping[str, int]]] | None = None,
    spaced: SpacesAsked | None = None,
    shields: Sequence[Shielded] = (),
) -> list[Footprint]:
    """``footprints`` with each via's first cut, between its bottom layer
    and the next, as many cuts as fit (``cut_room.places``) within the
    shapes of its net that its one cut lands on, as the solve placed them,
    of each layer: below, the native metal that the rows drew, for a
    contact's via, an access's landing, which must land on it, and the
    wires and the via's pad; above, the segment that it joins and the via's
    pad. Each keeps the layer's space from every cut drawn before the
    lowering and every one cut that the lowering drew. Where fewer than two
    fit, or a landing's cut lands on no native metal, its one cut stays
    where it was. The vias whose cuts the solve chose two are drawn two
    cuts already, which this leaves.

    The first via above a matched device's metal (``around``,
    `matched_vias`) holds every cut that it fills to the PDK's figure on
    every side, by each conductor, as its one cut's pads do: its cuts stand
    on its one cut's line across a shape narrower than a cut and the figure
    each side, and the metal that encloses them is drawn on each layer, the
    least rectangle around them and the one cut's pad, where it keeps from
    every other net's shape there the space that the separation proof holds
    between their nets' shapes, a spacing's or the drawn space among them
    (`_space`, ``spaced``); where it doesn't, the cuts furthest from the one
    cut go, until it does or one is left, which stays where it was. Metal of
    one net that comes nearer such a
    rectangle than the layer's space, or the wide metal's, which the
    separation proof doesn't cover, is joined to it (`_joined`); a matched
    via whose metal it would join across less than the layer's least
    width, or whose joins would leave a gap of their own beside its net's
    metal, keeps its one cut (`_unjoined`), as one whose metal comes too
    near another net's does. The whole drawing, every via's cuts, its metal
    and the joins, keeps the layout's ``shields`` as the shapes kept them
    (`_Shields`), where the vias without whose additions their check finds
    less, or all where none is, lose their furthest cuts until it does.

    Nothing reads the graph's order. Contacts' vias of one net whose cuts
    land on one shape below and one above, two gates' accesses on one head
    under one track, share it: each fills its side of the line halfway
    between their cuts, along the axis on which they stand further apart,
    less half the layer's space, so that their cuts keep it across the
    line; and two vias whose cuts would still come nearer than the space,
    as nothing here foresees, both keep their one cut. The cuts of a via
    that isn't matched add no metal, so what the separation proof keeps
    apart stays apart; their space from other cuts is held here, where
    they are drawn, as a place that the solve chose may leave no room that
    a proof would find."""
    around = around or {}
    base: dict[str, list[Shape]] = {}
    for shape in base_shapes:
        base.setdefault(shape.layer, []).append(shape)
    routed: dict[str, list[Footprint]] = {}
    for f in footprints:
        routed.setdefault(f.layer, []).append(f)
    contacts: list[_Contact] = []
    landings = {a.landing for a in graph.accesses}
    for via in graph.nodes:
        if not isinstance(via, Via):
            continue
        contact = _contact(tech, via, nets, routed, base, at, around, landings)
        if contact is not None:
            contacts.append(contact)
    filled = _fitting_cuts(tech, contacts, base, routed, at)
    # Two vias' cuts nearer than the space, which the line halfway between
    # vias that share their shapes, and metal's space between vias of two
    # nets, keep apart: both keep their one cut, as neither comes first.
    for n in _clashing(contacts, filled):
        del filled[n]
    # The metal that encloses a matched via's cuts by the figure, on each
    # layer, where it keeps the layer's space from every other net's shape;
    # else the cuts furthest from the one cut go, those as far alike, so
    # that mirror images stay mirror images.
    metal = _matched_metal(tech, contacts, filled, base, routed, at, spaced)
    # Two nets' such metal nearer each other than the space: both keep their
    # one cut, as neither comes first.
    for n in _apart(tech, contacts, metal, spaced):
        del filled[n]
        del metal[n]
    # A via whose metal its net's metal would leave a gap beside, which no
    # join closes, keeps its one cut; again until none does, as the metal
    # that one leaves out may have covered another's gap.
    # And the whole drawing, every via's cuts, its metal and the joins,
    # keeps the shields as the shapes kept them: else the vias whose
    # additions the shields' check needs to find more lose their furthest
    # cuts, all of them, as none comes first, until it finds no more.
    shielding = _Shields(tech, shields, base_shapes, footprints, at)
    while True:
        while refused := _unjoined(tech, metal, base, routed, at):
            for n in refused:
                del filled[n]
                del metal[n]
        out = _drawing(tech, footprints, contacts, filled, metal, base, at)
        added = shielding.added(out)
        if not added:
            return out
        needed = {
            i
            for i in filled
            if shielding.added(
                _drawing(
                    tech,
                    footprints,
                    contacts,
                    {j: cuts for j, cuts in filled.items() if j != i},
                    {j: shapes for j, shapes in metal.items() if j != i},
                    base,
                    at,
                )
            )
            < added
        }
        for i in sorted(needed or filled):
            _shrink(contacts[i], i, filled, metal)


def _drawing(
    tech: Tech,
    footprints: Sequence[Footprint],
    contacts: Sequence[_Contact],
    filled: Mapping[int, list[Rect]],
    metal: Mapping[int, list[Shape]],
    base: Mapping[str, Sequence[Shape]],
    at: Callable[[Footprint], Shape],
) -> list[Footprint]:
    """What `contact_cuts` draws of ``footprints`` with the cuts of
    ``filled`` and the matched metal of ``metal``: each via's cuts, its
    metal, and the joins of that metal to its net's (`_joined`)."""
    out, added = _cuts_drawn(footprints, contacts, filled, metal)
    out += added
    out += _joined(tech, [at(f) for f in added], base, out, at)
    return out


def _shrink(
    contact: _Contact,
    i: int,
    filled: dict[int, list[Rect]],
    metal: dict[int, list[Shape]],
) -> None:
    """Contact ``i``'s cuts of ``filled`` without those furthest from its
    one cut, those as far alike, its metal around those left, and without
    the contact where one cut is left (`contact_cuts`)."""
    cuts = filled[i]
    furthest = max(_squared_distance(q, contact.rect) for q in cuts)
    cuts = [q for q in cuts if _squared_distance(q, contact.rect) < furthest]
    if len(cuts) < 2:
        del filled[i]
        metal.pop(i, None)
        return
    filled[i] = cuts
    if i in metal:
        metal[i] = _enclosing(contact, cuts)


def _enclosing(contact: _Contact, cuts: Sequence[Rect]) -> list[Shape]:
    """The metal that encloses a matched ``contact``'s ``cuts`` and its one
    cut by the PDK's figure, on each layer that it gives one."""
    return [
        Shape(layer, Rect.bounding([*cuts, contact.rect]).grown(least), contact.net)
        for layer, least in zip(contact.layers, contact.around, strict=True)
        if least
    ]


def _cuts_drawn(
    footprints: Sequence[Footprint],
    contacts: Sequence[_Contact],
    filled: Mapping[int, list[Rect]],
    metal: Mapping[int, list[Shape]],
) -> tuple[list[Footprint], list[Footprint]]:
    """``footprints`` with each contact's one cut of ``filled`` replaced by
    its cuts, where the solve placed them; and the metal that encloses each
    matched contact's cuts (``metal``), as footprints of its via
    (`contact_cuts`)."""
    placed = {
        id(contacts[i].single): [
            replace(
                contacts[i].single,
                x0=Expr("$zero", r.x0),
                y0=Expr("$zero", r.y0),
                x1=Expr("$zero", r.x1),
                y1=Expr("$zero", r.y1),
            )
            for r in cuts
        ]
        for i, cuts in filled.items()
    }
    out = [g for f in footprints for g in placed.get(id(f), [f])]
    added = [
        Footprint(
            contacts[i].single.owner,
            shape.layer,
            shape.net,
            Expr("$zero", shape.rect.x0),
            Expr("$zero", shape.rect.y0),
            Expr("$zero", shape.rect.x1),
            Expr("$zero", shape.rect.y1),
            frozenset(),
        )
        for i, shapes in sorted(metal.items())
        for shape in shapes
    ]
    return out, added


def _contact(
    tech: Tech,
    via: Via,
    nets: Mapping[str, str],
    routed: Mapping[str, list[Footprint]],
    base: Mapping[str, list[Shape]],
    at: Callable[[Footprint], Shape],
    around: Mapping[str, Mapping[str, Mapping[str, int]]],
    landings: Collection[str],
) -> _Contact | None:
    """``via``'s first cut as `contact_cuts` fills it (`_Contact`): its one
    cut, the shapes of its net that it lands on below and above, each on its
    one cut's line where a matched via's figure holds it, and how far each
    must enclose its cuts; None where it has no one cut of its own, or an
    access's landing lands on no native metal of its net."""
    cut = tech.stack(via.bottom, via.top)[0]
    net = nets[via.name]
    own = [f for f in routed.get(cut.name, ()) if f.owner == via.name]
    if len(own) != 1:
        return None
    (single,) = own
    r = at(single).rect
    if via.name in landings and not any(
        s.net == net and s.rect.overlaps(r) for s in base.get(via.bottom, ())
    ):
        return None

    def landed(layer: str) -> tuple[Rect, ...]:
        routes = [at(f).rect for f in routed.get(layer, ()) if f.net == net]
        native = [s.rect for s in base.get(layer, ()) if s.net == net]
        return tuple(sorted({d for d in [*routes, *native] if d.overlaps(r)}))

    figures = around.get(via.name, {}).get(cut.name, {})
    least = (
        tech.snap_up(figures.get(via.bottom, 0)),
        tech.snap_up(figures.get(cut.above, 0)),
    )
    below = _sides_and_ends(tech, via.bottom, cut.name)
    above = _sides_and_ends(tech, cut.above, cut.name)
    lows, highs = landed(via.bottom), landed(cut.above)
    if least[0]:
        below = (max(below[0], least[0]), max(below[1], least[0]))
        lows = _on_line(lows, r, least[0])
    if least[1]:
        above = (max(above[0], least[1]), max(above[1], least[1]))
        highs = _on_line(highs, r, least[1])
    return _Contact(
        single,
        cut,
        r,
        net,
        lows,
        highs,
        cut_room.Enclosures(below=below, above=above),
        least,
        (via.bottom, cut.above),
    )


def _fitting_cuts(
    tech: Tech,
    contacts: Sequence[_Contact],
    base: Mapping[str, list[Shape]],
    routed: Mapping[str, list[Footprint]],
    at: Callable[[Footprint], Shape],
) -> dict[int, list[Rect]]:
    """The cuts of each of ``contacts`` where two or more fit, by its place
    in ``contacts`` (`contact_cuts`): within its shapes below and above,
    each the cut layer's space from every other cut, and on its side of the
    line halfway between it and the contacts that share its shapes; refused
    where a pitch below 0 leaves nothing of the shapes grown by it, as
    `cut_room.places` refuses cuts at a pitch that isn't positive."""
    filled: dict[int, list[Rect]] = {}
    for i, c in enumerate(contacts):
        size, space = c.cut.size_nm, c.cut.space_nm
        # The shapes grown by the pitch: refused where a pitch below 0
        # leaves nothing of them, as the cuts would stand on each other.
        box = Rect.bounding([*c.lows, *c.highs])
        if min(box.width, box.height) + 2 * (size + space) <= 0:
            raise LayoutError(cut_room.stacked(size, space))
        near = box.grown(size + space)
        others = [
            d
            for d in [
                *(s.rect for s in base.get(c.cut.name, ())),
                *(at(f).rect for f in routed.get(c.cut.name, ()) if f is not c.single),
            ]
            if d.overlaps(near)
        ]
        sharing = [
            o.rect
            for o in contacts
            if o is not c
            and o.net == c.net
            and o.cut.name == c.cut.name
            and set(o.lows) & set(c.lows)
            and set(o.highs) & set(c.highs)
        ]
        found = cut_room.places(
            c.lows,
            c.highs,
            others,
            size,
            space,
            c.enclosures,
            tech.grid,
            c.rect,
            _halfway(tech, c.rect, sharing, size, space),
            c.cut.array_space_nm,
            c.cut.array_cuts,
        )
        if len(found) >= 2:
            filled[i] = [Rect(x, y, x + size, y + size) for x, y in found]
    return filled


def _clashing(
    contacts: Sequence[_Contact], filled: Mapping[int, list[Rect]]
) -> set[int]:
    """The contacts of ``filled`` whose cuts stand nearer another's than the
    space, which both keep one cut, as neither comes first (`contact_cuts`)."""
    return {
        n
        for i, j in combinations(sorted(filled), 2)
        if contacts[i].cut.name == contacts[j].cut.name
        and any(
            not cut_room.clear(
                (a.x0, a.y0), [b], contacts[i].cut.size_nm, contacts[i].cut.space_nm
            )
            for a in filled[i]
            for b in filled[j]
        )
        for n in (i, j)
    }


def _matched_metal(
    tech: Tech,
    contacts: Sequence[_Contact],
    filled: dict[int, list[Rect]],
    base: Mapping[str, list[Shape]],
    routed: Mapping[str, list[Footprint]],
    at: Callable[[Footprint], Shape],
    spaced: SpacesAsked | None = None,
) -> dict[int, list[Shape]]:
    """The metal that encloses each matched contact's cuts of ``filled`` by
    the PDK's figure, on each layer, where it keeps from every other net's
    shape the space that the proof holds between them (`_space`); else
    ``filled`` with the cuts furthest from its
    one cut dropped, those as far alike, until it does, and without the
    contact where one cut is left (`contact_cuts`)."""
    metal: dict[int, list[Shape]] = {}
    for i in sorted(filled):
        c = contacts[i]
        if not any(c.around):
            continue
        cuts = list(filled[i])
        drawn: list[Shape] = []
        while len(cuts) >= 2:
            drawn = _enclosing(c, cuts)
            if all(
                _keeps_space(tech, shape, base, routed, at, spaced) for shape in drawn
            ):
                break
            furthest = max(_squared_distance(q, c.rect) for q in cuts)
            cuts = [q for q in cuts if _squared_distance(q, c.rect) < furthest]
        if len(cuts) < 2:
            del filled[i]
            continue
        filled[i] = cuts
        metal[i] = drawn
    return metal


class _Shields:
    """The shields that the layout states (``shields``), as their check
    reads them (`unshielded_columns`) on the shapes drawn before the
    lowering and by it: what `contact_cuts` draws, the cuts, the metal and
    the joins together, as the check reads columns from them all, may add
    no problem to what that check finds without them, which it reads once,
    where the shields are stated. As what it draws is never a
    shield's landing, every shape of a shield's net is taken as landed, so
    that a landing elsewhere hides no problem that it adds."""

    def __init__(
        self,
        tech: Tech,
        shields: Sequence[Shielded],
        base: Sequence[Shape],
        footprints: Sequence[Footprint],
        at: Callable[[Footprint], Shape],
    ) -> None:
        self._tech = tech
        self._shields = shields
        self._base = base
        self._footprints = footprints
        self._at = at
        self._found: set[str] | None = None

    def _check(self, drawing: Sequence[Footprint]) -> set[str]:
        """What the shields' check finds with ``drawing`` drawn, every
        shape of a shield's net landed."""
        shapes = [*self._base, *(self._at(f) for f in drawing)]
        by = {s.by for s in self._shields}
        pins = [CellPin(s.net, s.layer, s.rect) for s in shapes if s.net in by]
        return set(unshielded_columns(self._tech, shapes, pins, self._shields))

    def added(self, drawing: Sequence[Footprint]) -> set[str]:
        """What the shields' check finds with ``drawing`` drawn in place
        of the footprints that it doesn't find with them."""
        if not self._shields:
            return set()
        if self._found is None:
            self._found = self._check(self._footprints)
        return self._check(drawing) - self._found


def _apart(
    tech: Tech,
    contacts: Sequence[_Contact],
    metal: Mapping[int, list[Shape]],
    spaced: SpacesAsked | None = None,
) -> set[int]:
    """The matched contacts whose metal stands nearer another net's than the
    space that the proof holds between them (`_space`), which both keep one
    cut, as neither comes first (`contact_cuts`)."""
    return {
        n
        for i, j in combinations(sorted(metal), 2)
        if contacts[i].net != contacts[j].net
        and any(
            a.layer == b.layer
            and _gap(a.rect, b.rect) < _space(tech, spaced, a, b.net, b.rect)
            for a in metal[i]
            for b in metal[j]
        )
        for n in (i, j)
    }


def _on_line(shapes: Sequence[Rect], cut: Rect, least: int) -> tuple[Rect, ...]:
    """`shapes`, each narrower across than `cut` and `least` each side made
    exactly that wide about `cut`'s middle there, so that the cuts placed
    within it by `least` stand on `cut`'s line: what a matched via's cuts
    may fill, the metal around them drawn where it isn't."""
    out: set[Rect] = set()
    need = cut.width + 2 * least
    for r in shapes:
        x0, x1, y0, y1 = r.x0, r.x1, r.y0, r.y1
        if r.width < need:
            x0, x1 = cut.x0 - least, cut.x1 + least
        if r.height < need:
            y0, y1 = cut.y0 - least, cut.y1 + least
        out.add(Rect(x0, y0, x1, y1))
    return tuple(sorted(out))


def _squared_distance(a: Rect, b: Rect) -> int:
    """The square of the distance between the centres of `a` and `b`,
    doubled."""
    return (a.x0 + a.x1 - b.x0 - b.x1) ** 2 + (a.y0 + a.y1 - b.y0 - b.y1) ** 2


def _gap(a: Rect, b: Rect) -> int:
    """How far apart `a` and `b` stand, along x or along y, whichever is
    further: 0 where they touch or overlap. At most the distance between
    them, so that a space held by it holds."""
    return max(0, b.x0 - a.x1, a.x0 - b.x1, b.y0 - a.y1, a.y0 - b.y1)


def _keeps_space(
    tech: Tech,
    shape: Shape,
    base: Mapping[str, Sequence[Shape]],
    routed: Mapping[str, Sequence[Footprint]],
    at: Callable[[Footprint], Shape],
    spaced: SpacesAsked | None = None,
) -> bool:
    """Whether `shape` keeps the space that the proof holds between their
    nets' shapes (`_space`) from every shape of another net on its layer,
    drawn before the lowering or by it."""
    layer = shape.layer
    others = [
        *((s.net, s.rect) for s in base.get(layer, ()) if s.net != shape.net),
        *((f.net, at(f).rect) for f in routed.get(layer, ()) if f.net != shape.net),
    ]
    return all(
        _gap(shape.rect, o) >= _space(tech, spaced, shape, net, o) for net, o in others
    )


def _space(
    tech: Tech, spaced: SpacesAsked | None, shape: Shape, net: str, other: Rect
) -> int:
    """The space that the separation proof holds between ``shape`` and a
    shape of ``net`` at ``other`` on its layer: the layer's, or the wide
    metal's, or what a spacing statement asks between the two nets, or the
    layout's drawn space between two nets where no `least_spaces` statement
    covers them (`spacings.asked`), the largest
    (decisions/authored_routing.md, "A matched device's first vias, ...").
    The other shape's width past the 64 bits in which the rules take it, as
    a shape of a net that the routing doesn't draw there may be, is refused
    before they take it (`placing.wide_space`)."""
    layer, rect = shape.layer, shape.rect
    return max(
        tech.space(layer),
        wide_space(
            tech,
            layer,
            min(other.width, other.height),
            f"the space of {shape.net}'s matched {layer} from {net}'s {other}",
        ),
        tech.wide_space(layer, min(rect.width, rect.height)),
        asked(spaced, layer, shape.net, net),
    )


def _bridges(tech: Tech, shape: Shape, mine: Sequence[Rect]) -> tuple[list[Rect], bool]:
    """The metal that joins ``shape`` to each of ``mine``, metal of its net
    on its layer, that faces it along x or along y across a gap under the
    layer's space, or the wide metal's, which that metal doesn't cover
    already: the gap, within their common extent across it; and whether one
    of them would be narrower across than the layer's least width, a width
    violation, which none is drawn."""
    a, layer = shape.rect, shape.layer
    least = tech.width(layer)
    bridges: list[Rect] = []
    narrow = False
    for b in mine:
        found = facing_gap(a, b, _gap_space(tech, layer, a, b))
        if found is None or covered(
            found.strip, [m for m in (a, *mine) if m.overlaps(found.strip)]
        ):
            continue
        if found.across < least:
            narrow = True
        else:
            bridges.append(found.strip)
    return bridges, narrow


def _gap_space(tech: Tech, layer: str, a: Rect, b: Rect) -> int:
    """The space that `a` and `b` on `layer` keep, the layer's or, where
    either is wide metal, the wide metal's."""
    return max(
        tech.space(layer),
        tech.wide_space(layer, min(a.width, a.height)),
        tech.wide_space(layer, min(b.width, b.height)),
    )


def _own_net(
    shape: Shape,
    base: Mapping[str, Sequence[Shape]],
    footprints: Sequence[Footprint],
    at: Callable[[Footprint], Shape],
) -> list[Rect]:
    """The metal of ``shape``'s net on its layer, drawn before the lowering
    (``base``) or by it (``footprints``, as ``at`` draws them)."""
    return [
        *(s.rect for s in base.get(shape.layer, ()) if s.net == shape.net),
        *(
            at(f).rect
            for f in footprints
            if f.layer == shape.layer and f.net == shape.net
        ),
    ]


def _unjoined(
    tech: Tech,
    metal: Mapping[int, list[Shape]],
    base: Mapping[str, Sequence[Shape]],
    routed: Mapping[str, Sequence[Footprint]],
    at: Callable[[Footprint], Shape],
) -> set[int]:
    """The matched contacts, by their place in `contact_cuts`' list, beside
    whose metal (``metal``) the metal of its net, drawn before the lowering
    (``base``), by it (``routed``, as ``at`` draws it) or another contact's,
    would leave a gap that `_joined` doesn't close: one whose common extent
    across is under the layer's least width, which no join as narrow
    closes, or one between a join and metal of the net, which isn't joined
    in turn."""
    refused: set[int] = set()
    for i, shapes in sorted(metal.items()):
        for shape in shapes:
            others = [
                *_own_net(shape, base, routed.get(shape.layer, ()), at),
                *(
                    m.rect
                    for j, more in metal.items()
                    if j != i
                    for m in more
                    if m.layer == shape.layer and m.net == shape.net
                ),
            ]
            bridges, narrow = _bridges(tech, shape, others)
            if narrow or _beside(tech, shape.layer, bridges, [shape.rect, *others]):
                refused.add(i)
    return refused


def _beside(
    tech: Tech, layer: str, bridges: Sequence[Rect], metal: Sequence[Rect]
) -> bool:
    """Whether one of ``bridges`` faces one of ``metal``, of its net on
    ``layer``, across a gap under the space that neither covers."""
    drawn = [*metal, *bridges]
    for bridge in bridges:
        for other in metal:
            found = facing_gap(bridge, other, _gap_space(tech, layer, bridge, other))
            if found is not None and not covered(
                found.strip, [d for d in drawn if d.overlaps(found.strip)]
            ):
                return True
    return False


def _joined(
    tech: Tech,
    added: Sequence[Shape],
    base: Mapping[str, Sequence[Shape]],
    footprints: Sequence[Footprint],
    at: Callable[[Footprint], Shape],
) -> list[Footprint]:
    """Metal that joins each of `added` to every shape of its net on its
    layer that stands nearer it than the layer's space, or the wide
    metal's, along x or along y, across what they share of the other axis,
    where the net's metal doesn't cover that gap already and it is at least
    the layer's least width (`_bridges`): a notch
    that DRC would find, which nothing of another net can stand in, as it
    would be nearer than the space to both. A join as narrow would be a
    width violation; `contact_cuts` keeps the cuts that would need one at
    one (`_unjoined`)."""
    joins: dict[tuple[str, Rect], Footprint] = {}
    for shape in added:
        bridges, _ = _bridges(tech, shape, _own_net(shape, base, footprints, at))
        for bridge in bridges:
            joins[shape.layer, bridge] = Footprint(
                "$matched_join",
                shape.layer,
                shape.net,
                Expr("$zero", bridge.x0),
                Expr("$zero", bridge.y0),
                Expr("$zero", bridge.x1),
                Expr("$zero", bridge.y1),
                frozenset(),
            )
    return [joins[key] for key in sorted(joins)]


def _halfway(
    tech: Tech, rect: Rect, sharing: Sequence[Rect], size: int, space: int
) -> cut_room.Range | None:
    """Where the corners of the cuts of a contact's via whose one cut is
    `rect` may stand, on its side of the line halfway between it and each
    of `sharing`, the one cuts of the contacts' vias that share its shapes,
    along the axis on which they stand further apart (x where equal), less
    half the layer's `space`, so that two vias' cuts keep it across the
    line; rounded away from the line to the grid. None without `sharing`."""
    if not sharing:
        return None
    # Far beyond any layout, on the grid, as `cut_room.places` asks.
    big = tech.snap_down(1 << 60)
    x0, y0, x1, y1 = -big, -big, big, big
    for o in sharing:
        dx = abs(o.x0 + o.x1 - rect.x0 - rect.x1)
        dy = abs(o.y0 + o.y1 - rect.y0 - rect.y1)
        if dx >= dy:
            # Four times the line, from the two cuts' edges.
            line = rect.x0 + rect.x1 + o.x0 + o.x1
            if o.x0 > rect.x0:
                x1 = min(x1, tech.snap_down((line - 2 * space) // 4) - size)
            else:
                x0 = max(x0, tech.snap_up(-((-line - 2 * space) // 4)))
        else:
            line = rect.y0 + rect.y1 + o.y0 + o.y1
            if o.y0 > rect.y0:
                y1 = min(y1, tech.snap_down((line - 2 * space) // 4) - size)
            else:
                y0 = max(y0, tech.snap_up(-((-line - 2 * space) // 4)))
    return x0, y0, x1, y1


def _sides_and_ends(tech: Tech, layer: str, cut: str) -> tuple[int, int]:
    """How far ``layer`` must enclose ``cut``, on its sides and its ends."""
    enclosure = tech.enclosure(layer, cut)
    return enclosure.sides, enclosure.ends
