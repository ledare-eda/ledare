"""The passes of a lowering (decisions/authored_routing.md, "The lowering
decides every open choice inside one solve, ..."), in two requests: the
first (`first`), whose single-cut pass finds the vias whose connections may
be by one cut and whose decide pass decides the open choices in the one
solve, and which draws where the solve leaves every native row where it
stands, else returns its decision (`Decision`); and the drawing request
(`drawing`), whose draw pass draws on the rows placed again at the
decision's gaps; and the room of a failed lowering, a request of its own
(`room_of`), which builds again the constraints that it reads, and the room
that a request needs (`needed_room`). The requests are values (request.py),
and what they draw too (`Drawn`). Their caller's side, which builds the
requests from its snapshot, places the rows between the first and the
drawing, and builds its own types from what they drew, is
``routing.lowered``'s, apart from the lowering's library."""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, replace
from types import MappingProxyType

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph, Node
from ic.ledare.layout.routing.lowering import assembly
from ic.ledare.layout.routing.lowering.least_gaps import lowest_room, reported
from ic.ledare.layout.routing.lowering.metric import (
    ConstraintError,
    Room,
    WorkLimit,
)
from ic.ledare.layout.routing.lowering.open_orders import ordered, stated_orders
from ic.ledare.layout.routing.lowering.proofs import check_single_cuts
from ic.ledare.layout.routing.lowering.request import Drawing, Request, RoomRequest
from ic.ledare.layout.routing.lowering.results import (
    Built,
    Clusters,
    Crossed,
    CutChoice,
    Decided,
    Decision,
    Drawn,
    Dried,
    Made,
    Relations,
)
from ic.ledare.layout.routing.lowering.row_places import moved_again
from ic.ledare.layout.routing.lowering.via_choices import (
    coupled_groups,
    cut_choices,
    drew,
    every_way,
    mirror_groups,
    named_two_cuts,
    one_cut,
    room_targets,
    stated_vias,
)
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk.pdk import Pdk


def first(request: Request, *, relations: Relations | None = None) -> Drawn | Decision:
    """The lowering's first request (decisions/authored_routing.md, "The
    lowering is a pure function from data to data, ..."): its graph with the
    orders that the layout states (`stated_orders`), its single-cut pass and
    its decide pass (`_lower_cut_choices`), and the draw pass where the
    decide pass leaves every native row where it stands, or decides nothing,
    which then draws on the rows as ``request`` places them: that drawing, as
    plain values (`Drawn`), or else the decision (`Decision`), which the
    drawing request draws by (`drawing`) on the rows that its caller places at
    its gaps. Refuses pins and objects of the rows as they stood before a
    lowering placed them again (`_current`). Its rules are its own, built from
    the request's PDK descriptor (`_rules`), as each request's are; and the
    picture's ``relations``, a function of the caller's that step 10
    replaces, are no part of the request."""
    objects = request.objects or {}
    _current(request, request.pins, objects)
    tech = _rules(request)
    stated, used = stated_orders(request, request.graph, objects)
    found = _lower_cut_choices(
        request,
        stated,
        request.pins,
        request.objects,
        request.object_layers,
        object_spaces=request.object_spaces,
        alike=request.alike,
        relations=relations,
        tech=tech,
    )
    if isinstance(found, Decision):
        return found
    return replace(found, orders_found=used)


def drawing(request: Drawing) -> Drawn:
    """The lowering's drawing request (decisions/authored_routing.md, "The
    lowering is a pure function from data to data, ..."): the first request
    whole, its decision, and the native rows that its caller placed at the
    decision's gaps (``Snapshot.widened``), with the shapes drawn so far as
    they stand there. It draws the draw pass alone on those rows
    (`_draw_pass`), with what of the pins and objects moves with a row moved
    with it, every choice, order and finding as decided, as the same rows
    pinned and the same choices and orders stated draw, and solves nothing
    else: the orders that the layout states and the graph's nodes it finds
    again, which solve nothing. Refuses rows that stand elsewhere than the
    decision put them (`moved_again`). Its connections by one cut are
    checked against the single-cut pass's as the first request's are
    (`_drew`)."""
    given, decision = request.first, request.decision
    objects = given.objects or {}
    placed = replace(
        given,
        placed=replace(
            given.placed,
            native_rows=request.native_rows,
            shapes=request.shapes,
            extent=request.extent,
        ),
    )
    tech = _rules(given)
    stated, used = stated_orders(given, given.graph, objects)
    assert given.placed.native_rows is not None
    moved_pins, moved_objects = moved_again(
        given.placed.native_rows,
        request.native_rows,
        decision.offsets,
        given.pins,
        objects,
        given.circuit.name,
    )
    drawn = _draw_pass(
        placed,
        stated,
        moved_pins,
        moved_objects,
        given.object_layers,
        given.object_spaces,
        decision.chosen,
        decision.orders,
        decision.clusters,
        decision.crossings,
        [every_way(c) for c in decision.choices],
        given.alike,
        tech=tech,
    )
    drawn = _drew(
        placed,
        stated,
        drawn,
        {n.name: n for n in stated.nodes},
        decision.targets,
        decision.stated,
        tech=tech,
    )
    return replace(drawn, orders_found=used)


def room_of(room: RoomRequest, *, relations: Relations | None = None) -> Room | None:
    """The room between the native rows that a failed lowering's conflict
    needs (``ConstraintError.room``), a request of its own (`RoomRequest`):
    the failed first request, with the orders that it stated of those that a
    picture leaves open and the shapes that its discovery found to cross a
    matched band, from which it builds again, without a solve, the
    constraints that the room reads (`_room_made`), of the request's graph
    with the orders that the layout states (`stated_orders`), as the failed
    lowering lowered it, and the least gaps at which they hold (`reported`),
    each set of the request's ``alike`` held equal. None where the rows
    aren't native, or the constraints couldn't be built. The picture's
    ``relations`` are the caller's, as for the first request (`first`)."""
    request = room.request
    native = request.placed.native_rows
    if native is None:
        return None
    tech = _rules(request)
    stated, _ = stated_orders(request, request.graph, request.objects or {})
    found = _room_made(
        request,
        stated,
        request.pins,
        request.objects,
        request.object_layers,
        request.object_spaces,
        room.orders,
        room.crossings,
        request.alike,
        relations,
        tech=tech,
    )
    if found is None:
        return None
    return reported(found, native, room.conflict, request.alike)


def _room_made(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    orders: Sequence[SpatialOrder],
    crossings: Collection[Crossed],
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    *,
    tech: Tech,
) -> Made | None:
    """The constraints that the room of a failed lowering of ``graph`` reads
    (`room_of`), built again without a solve: the single-cut pass's on the
    rows as given, every via one cut and every gap free, as that pass makes
    them before its solve (`_single_room`), with ``crossings``, which a
    statement of equal coverage reads; and where frames stand side by side
    and the failed lowering stated ``orders``, those that lowering ``graph``
    with them would state on the rows as placed (`_built`), which hold
    whatever the gaps, or the single-cut pass's where those couldn't be
    made. None where the single-cut pass's couldn't be, or pin no row."""
    # The room at one cut: the single-cut pass's constraints, at which one
    # cut at every via holds, and so the solve, whose choices hold one cut
    # among their options until they bind the pads.
    found = _single_room(
        request,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces,
        alike,
        relations,
        crossings,
        tech=tech,
    )
    if found is None or not found[0].pinned:
        return None
    native = request.placed.native_rows
    if native is not None and native.frames and orders:
        # Frames side by side: the room counts the orders that the failed
        # lowering stated, which hold whatever the gaps.
        stated = replace(graph, orders=(*graph.orders, *orders))
        built = _built(
            request,
            stated,
            pins,
            objects,
            object_layers,
            object_spaces,
            alike,
            crossings,
            tech=tech,
        )
        found = built or found
    return found


def _current(
    request: Request, pins: Mapping[str, Shape], objects: Mapping[str, Rect]
) -> None:
    """Refuse pins and objects of the layout's native rows as they stood
    before a lowering placed them again, wider: what was drawn on them would
    stand where the rows aren't."""
    native = request.placed.native_rows
    if native is None:
        return
    stale = [n for n, shape in pins.items() if native.pins.get(n, shape) != shape]
    stale += [n for n, rect in objects.items() if native.objects.get(n, rect) != rect]
    if stale:
        raise LayoutError(
            f"{request.circuit.name}: {stale[0]} is where a native row stood before "
            "a lowering placed the rows again, wider: take the pins and objects "
            "from layout.native_rows, as the rows stand now"
        )


def _rules(request: Request) -> Tech:
    """The rules that ``request`` reads: a `Tech` of its own, built from its
    PDK descriptor, never its caller's (decisions/authored_routing.md, "The
    lowering is a pure function from data to data, ..."). A layout's own
    options, as the rows' least figures (`Tech.least_rows`), are its
    placement's, which the lowering reads none of."""
    return Tech(Pdk(request.rules))


def needed_room(request: Request) -> Room | None:
    """The least gaps between the native rows of ``request`` at which the
    constraints that lowering its graph there would state hold, every row's
    order and x kept, each gap at least as placed and those that the layout
    pins held (see ``ConstraintError.room``), without solving them as
    placed; None where the rows aren't native, or they couldn't be found.
    It builds them as the room of a failed lowering on frames side by side
    does (`_built`, `room_of`), the crossings as the decide pass finds them.
    Each of the request's ``alike``, gaps by their place in
    ``Rows.adjacent``, is held equal: the gaps that a picture's
    declarations keep each other's images, so that the rows stand as their
    images do. Its caller's side is ``lowered.room``."""
    native = request.placed.native_rows
    tech = _rules(request)
    made = _built(
        request,
        request.graph,
        request.pins,
        request.objects,
        request.object_layers,
        request.object_spaces,
        request.alike,
        tech=tech,
    )
    if native is None or made is None:
        return None
    return lowest_room(*made, native, hold=True, alike=request.alike)


def _built(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]] = (),
    crossings: Collection[Crossed] | None = None,
    *,
    tech: Tech,
) -> Made | None:
    """The constraints that lowering ``graph`` on ``request`` would state
    on the rows as placed, every via one cut, for the room that they need
    (``assembly.lower``'s ``build_only``), the shapes that cross a matched band
    under equal coverage those that the discovery problem proves
    (`kept_off`): as a failed lowering found them there (``crossings``),
    else as the decide pass's finds them (`_discovery_crossings`), each set
    of ``alike`` held equal; None where they couldn't be made."""
    if crossings is None:
        crossings = _discovery_crossings(
            request,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces,
            alike,
            tech=tech,
        )
        if crossings is None:
            return None
    built = _build(
        request,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces,
        alike,
        crossings,
        tech=tech,
    )
    return None if built is None else built.made


def _discovery_crossings(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
    *,
    tech: Tech,
) -> frozenset[Crossed] | None:
    """The shapes that cross a matched band under equal coverage as the
    lowering of ``graph`` finds them in its discovery problem (`kept_off`):
    the decide pass's, of the single-cut pass's choices (`_choices_of`),
    each with every way of its cuts (`_deciding`), built rather than
    solved; where the single-cut pass fails, as it found them, which its
    error's room reads (`_lower_cut_choices`). None where they couldn't be
    found."""
    try:
        found = _choices_of(
            request,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
            tech=tech,
        )
        _deciding(
            request,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            every=[every_way(c) for c in found.choices],
            alike=alike,
            relations=None,
            build_only=True,
            tech=tech,
        )
    except Built as built:
        return built.crossings
    except ConstraintError as error:
        return error.crossings
    except WorkLimit:
        raise
    except LayoutError:
        return None
    else:  # pragma: no cover - assembly.lower raises Built when build_only
        raise AssertionError("a decide pass that builds only drew")


def _build(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
    crossings: Collection[Crossed],
    *,
    tech: Tech,
) -> Built | None:
    """What ``assembly.lower``'s ``build_only`` makes on ``request``, on the
    rows as placed, every via one cut, with ``crossings`` (`_built`); None
    where it couldn't make it."""
    try:
        assembly.lower(
            request,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            build_only=True,
            crossings=crossings,
            alike=alike,
            tech=tech,
        )
    except Built as built:
        return built
    except WorkLimit:
        raise
    except LayoutError:
        return None
    else:  # pragma: no cover - assembly.lower raises Built when build_only
        raise AssertionError("a lowering that builds only drew")


def _lower_decided(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    choices: Sequence[CutChoice],
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    tech: Tech,
) -> Drawn | Decided:
    """``assembly.lower`` in two passes where it has choices of vias' cuts,
    gaps that the layout lets widen, or orders that a picture leaves open
    (``relations``): the first, with each choice's every way (`every_way`),
    decides them and what the discovery finds (`Decided`); where it leaves
    every row where it stands, the second draws on the rows, each choice,
    order and finding as decided, as the same rows pinned and the same
    choices and orders stated draw (`_draw_pass`), and else the decision is
    returned, for the drawing request (`drawing`). Where nothing is open,
    the first draws."""
    every = [every_way(c) for c in choices]
    try:
        return _deciding(
            request,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            every=every,
            alike=alike,
            relations=relations,
            tech=tech,
        )
    except Decided as decided:
        found = decided
    if found.gaps is not None:
        return found
    return _draw_pass(
        request,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces,
        found.chosen,
        found.orders,
        found.clusters,
        found.crossings,
        every,
        alike,
        tech=tech,
    )


def _draw_pass(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    chosen: Mapping[str, int],
    orders: Sequence[SpatialOrder],
    clusters: Clusters,
    crossings: Collection[Crossed],
    every: Sequence[CutChoice],
    alike: Sequence[Sequence[int]],
    *,
    tech: Tech,
) -> Drawn:
    """The draw pass of `_lower_decided` and `drawing`: ``assembly.lower``
    on ``request``'s rows, pinned, with each choice of ``every`` (each
    choice's every way) at its option that the decide pass ``chosen``, the
    ``orders`` that it took stated, and what its discovery found
    (``clusters``, ``crossings``); the result with those orders."""
    drawn = assembly.lower(
        request,
        replace(graph, orders=(*graph.orders, *orders)),
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        clustered=clusters,
        crossings=crossings,
        choices=[replace(c, options=(c.options[chosen[c.name]],)) for c in every],
        alike=alike,
        drawing=True,
        tech=tech,
    )
    return replace(
        drawn,
        orders=tuple(orders),
        orders_chosen=tuple(ordered(o) for o in orders),
    )


def _deciding(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    every: Sequence[CutChoice],
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    build_only: bool = False,
    tech: Tech,
) -> Drawn:
    """The decide pass of `_lower_decided`, whose discovery problem the
    room's crossings are found in too (`_discovery_crossings`):
    ``assembly.lower`` with each choice's every way (``every``, `every_way`),
    each via's pads bounded by all its rooms, and every gap free; with
    ``build_only``, it raises Built once its constraints are made."""
    return assembly.lower(
        request,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        build_only=build_only,
        choices=every,
        free_gaps=True,
        alike=alike,
        relations=relations,
        tech=tech,
    )


@dataclass(frozen=True)
class _Choices:
    """What the single-cut pass gives a lowering's solve (`_choices_of`):
    the graph's nodes by name; the vias whose cut a connection has alone,
    with those cuts, but at the vias that statements of single cuts name
    (``stated``); and the choices of those vias' cuts."""

    nodes: Mapping[str, Node]
    targets: Mapping[str, frozenset[str]]
    stated: frozenset[str]
    choices: list[CutChoice]


def _choices_of(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
    tech: Tech,
) -> _Choices:
    """The single-cut pass of `_lower_cut_choices`, every via one cut and
    every gap free, which decides nothing: the vias whose cut a connection
    has alone by the rooms (`room_targets`), each group of them, images or
    a crossing's (`mirror_groups`, `coupled_groups`), a choice of its cuts
    (`cut_choices`), and each that the block states one cut at
    (`stated_vias`) one of one cut (`one_cut`), each with its group
    without statements. With ``relations``, it states the orders of a
    picture's that it needn't choose (`_open_orders`), and its drawing may
    lack a separation, which the solve's orders complete; without, a lack is
    the graph's (`Unproven`)."""
    try:
        _single_cut(
            request,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
            relations=relations,
            tech=tech,
        )
    except Dried as dried:
        first = dried.first
    else:  # pragma: no cover - assembly.lower raises Dried when dry
        raise AssertionError("a dry lowering drew")
    nodes = {n.name: n for n in graph.nodes}
    targets = room_targets(tech, graph, nodes, pins, first, request)
    stated = stated_vias(request, graph, first, nodes, targets)
    free = coupled_groups(graph, nodes, mirror_groups(graph, targets))
    ones = [one_cut(v, targets[v]) for v in sorted(stated) if v in targets]
    targets = {v: cuts for v, cuts in targets.items() if v not in stated}
    groups = coupled_groups(graph, nodes, mirror_groups(graph, targets))
    choices = [
        *cut_choices(request, graph, nodes, targets, groups, pins, tech=tech),
        *ones,
    ]
    choices = [replace(c, free=free[c.members[0][0]]) for c in choices]
    return _Choices(
        nodes,
        {v: frozenset(cuts) for v, cuts in targets.items()},
        frozenset(stated),
        choices,
    )


def _single_cut(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    build_only: bool = False,
    crossings: Collection[Crossed] | None = None,
    tech: Tech,
) -> Drawn:
    """The single-cut pass of `_choices_of`, ``assembly.lower`` with every via
    one cut and every gap free (``dry``), which raises Dried once it has
    solved; with ``build_only``, Built once its constraints are made, before
    any solve, with ``crossings``: those that the room of a failed lowering
    reads (`_single_room`)."""
    return assembly.lower(
        request,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        build_only=build_only,
        dry=True,
        crossings=crossings,
        free_gaps=True,
        alike=alike,
        relations=relations,
        tech=tech,
    )


def _single_room(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    crossings: Collection[Crossed],
    *,
    tech: Tech,
) -> Made | None:
    """The single-cut pass's constraints, which the room that a failed
    lowering reports reads (`_room_made`), built again, as the pass makes
    them before its solve, with ``crossings``, the shapes that cross a
    matched band under equal coverage as the failed lowering's discovery
    found them: the room at one cut, as designed, but for the crossings,
    which the discovery problem gives (decisions/authored_routing.md, "The
    lowering's input, the IR and the statements, ..."), the decide pass's
    where it or the draw pass failed. A statement of equal coverage alone
    reads them (`kept_off`), so that without one these are the constraints
    that the single-cut pass solved. None where they couldn't be made."""
    try:
        _single_cut(
            request,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
            relations=relations,
            build_only=True,
            crossings=crossings,
            tech=tech,
        )
    except Built as built:
        return built.made
    except WorkLimit:
        raise
    except LayoutError:
        return None
    else:  # pragma: no cover - assembly.lower raises Built when build_only
        raise AssertionError("a single-cut pass that builds only drew")


def _lower_cut_choices(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
    tech: Tech,
) -> Drawn | Decision:
    """``assembly.lower``, with the vias' cuts and the rows' gaps decided in
    one solve with the coordinates (decisions/authored_routing.md, "The
    lowering makes room for a second cut at every via ..."). A first solve,
    with every via one cut, decides nothing but which vias the choices are
    about (`_choices_of`). The second solve chooses each group's cuts, and the
    relation of each order that a picture leaves open between two
    (``relations``), the fewest connections by one cut first, then the rows'
    span, then the rest (`_lower_decided`); the lowering draws with every
    choice as decided where the solve leaves every row where it stands, and
    else returns the decision, with the single-cut pass's choices, for the
    drawing request (`Decision`, `drawing`). Every connection that a drawing
    leaves by one cut is one of those vias' or stated, which
    `check_single_cuts` holds (`_drew`). A solve that can't hold raises its
    error with what the room's request reads of its failure (`room_of`)."""
    found = _choices_of(
        request,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        alike=alike,
        relations=relations,
        tech=tech,
    )
    drawn = _lower_decided(
        request,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        choices=found.choices,
        alike=alike,
        relations=relations,
        tech=tech,
    )
    if isinstance(drawn, Decided):
        return _decision(drawn, found)
    return _drew(
        request, graph, drawn, found.nodes, found.targets, found.stated, tech=tech
    )


def _decision(decided: Decided, found: _Choices) -> Decision:
    """What the decide pass ``decided`` and the single-cut pass ``found``
    give the drawing request, as values (`Decision`): each mapping a
    read-only copy, each sequence a tuple."""
    assert decided.gaps is not None
    clusters = decided.clusters
    return Decision(
        chosen=MappingProxyType(dict(decided.chosen)),
        offsets=MappingProxyType(dict(decided.offsets)),
        gaps=tuple(decided.gaps),
        orders=tuple(decided.orders),
        apart=tuple(decided.apart),
        clusters=replace(
            clusters,
            gaps=MappingProxyType(dict(clusters.gaps)),
            before=MappingProxyType(dict(clusters.before)),
        ),
        crossings=frozenset(decided.crossings),
        choices=tuple(found.choices),
        targets=MappingProxyType(dict(found.targets)),
        stated=frozenset(found.stated),
    )


def _drew(
    request: Request,
    graph: Graph,
    drawn: Drawn,
    nodes: Mapping[str, Node],
    targets: Mapping[str, frozenset[str]],
    stated: frozenset[str],
    *,
    tech: Tech,
) -> Drawn:
    """``drawn``, a lowering of ``graph`` on ``request`` that drew, its
    connections by one cut held to the single-cut pass's (``targets``) and
    those that statements of single cuts name (``stated``,
    `check_single_cuts`), with what statements of single and of two cuts
    name found (`drew`)."""
    check_single_cuts(request, drawn, nodes, targets, stated, tech=tech)
    return drew(tech, drawn, stated, named_two_cuts(request, graph))
