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

import functools
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, replace
from types import MappingProxyType

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing.graph import Graph, Node, Via
from ic.ledare.layout.routing.lowering import assembly
from ic.ledare.layout.routing.lowering.graph_order import UNHELD
from ic.ledare.layout.routing.lowering.least_gaps import (
    lowest_room,
    reported,
    stated_alike,
)
from ic.ledare.layout.routing.lowering.metric import (
    ConstraintError,
    Room,
    Unwritable,
    WorkLimit,
)
from ic.ledare.layout.routing.lowering.open_orders import (
    held_as_drawn,
    held_orders,
    ordered,
    stated_orders,
)
from ic.ledare.layout.routing.lowering.proofs import check_single_cuts
from ic.ledare.layout.routing.lowering.request import Drawing, Request, RoomRequest
from ic.ledare.layout.routing.lowering.results import (
    Built,
    Clusters,
    Crossing,
    CutChoice,
    Decided,
    Decision,
    Discovery,
    Drawn,
    Dried,
    Found,
    Made,
    band_unheld,
)
from ic.ledare.layout.routing.lowering.row_places import moved_again
from ic.ledare.layout.routing.lowering.rows import Object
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
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk.pdk import Pdk


def _refusing[A, R](entry: Callable[[A], R]) -> Callable[[A], R]:
    """``entry``, one of the lowering's four, raising a conflict whose text
    can't be written (`Unwritable`), which no handler within the lowering
    goes on from, as the LayoutError in its words: the refusal that a
    request's result holds (messages.py's `failure_of`, lowering.proto's
    `Refused` of kind REQUEST), and of the class that its caller reads of
    that result, as of any other refusal of the request."""

    @functools.wraps(entry)
    def refusing(request: A) -> R:
        try:
            return entry(request)
        except Unwritable as error:
            raise LayoutError(str(error)) from error

    return refusing


@_refusing
def first(request: Request) -> Drawn | Decision:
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
    the request's PDK descriptor (`_rules`), as each request's are. Its
    single-cut and decide passes complete the orders that the graph leaves
    open, whatever its client, by the rule that the request names, the IR's
    unless a test perturbs it (`Request.completion`, `open_orders.RULES`),
    and its draw pass draws the orders that they took (decisions/
    authored_routing.md, "A picture's layout completes its orders in the
    lowering's solve, ...")."""
    objects = request.objects or {}
    _current(request, request.pins, objects)
    _unreserved(request.graph, objects)
    tech = _rules(request)
    stated, used = stated_orders(request, request.graph, objects)
    found = _lower_cut_choices(
        request,
        stated,
        request.pins,
        request.objects,
        alike=stated_alike(request.placed.native_rows, request.stated),
        tech=tech,
    )
    if isinstance(found, Decision):
        return found
    return replace(found, orders_found=used)


@_refusing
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
    decision put them (`moved_again`), and a member of the decision's
    choices that names no via of the graph (`_members_checked`). Its
    connections by one cut are checked against the single-cut pass's as the
    first request's are (`_drew`)."""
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
    _members_checked(given.graph, decision.choices, given.circuit.name)
    drawn = _draw_pass(
        placed,
        stated,
        moved_pins,
        moved_objects,
        decision.chosen,
        decision.orders,
        decision.clusters,
        decision.crossings,
        [every_way(c) for c in decision.choices],
        stated_alike(given.placed.native_rows, given.stated),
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
    return replace(drawn, orders_found=used, discovery=decision.discovery)


def _members_checked(graph: Graph, choices: Sequence[CutChoice], name: str) -> None:
    """Refuse, for the cell ``name``, a member of a decision's ``choices``
    that names no via of ``graph``, before the draw pass reads it as one, by
    its place among the graph's nodes and by its pads (`choose_cuts`,
    `chosen_footprints`), where it raised a KeyError: a choice that no first
    request of the graph makes. A member that names a via, whatever its
    cuts, and a via of no member or of several, the draw pass reads."""
    vias = {n.name for n in graph.nodes if isinstance(n, Via)}
    for c in choices:
        for via, _ in c.members:
            if via not in vias:
                raise LayoutError(
                    f"{name}: the decision's choice {c.name!r} has member {via!r}, "
                    "which names no via of the graph"
                )


@_refusing
def room_of(room: RoomRequest) -> Room | None:
    """The room between the native rows that a failed lowering's conflict
    needs (``ConstraintError.room``), a request of its own (`RoomRequest`):
    the failed first request, with the orders that it stated of those that a
    picture leaves open and the shapes that its discovery found to cross a
    matched band, from which it builds again, without a solve, the
    constraints that the room reads (`_room_made`), of the request's graph
    with the orders that the layout states (`stated_orders`), as the failed
    lowering lowered it, and the least gaps at which they hold (`reported`),
    each set of gaps that the request's statements hold equal (`Alike`)
    held so. None where the rows aren't native, or the constraints couldn't
    be built. Its single-cut pass is ``completing``, as the first request's
    is (`first`), but completes none of the orders that the graph leaves
    open: it holds the orders that the layout states out of its discovery,
    as that pass does, and states each after it as the draw pass holds it
    (`_single_room`)."""
    request = room.request
    native = request.placed.native_rows
    if native is None:
        return None
    _unreserved(request.graph, request.objects or {})
    tech = _rules(request)
    alike = stated_alike(native, request.stated)
    stated, _ = stated_orders(request, request.graph, request.objects or {})
    found = _room_made(
        request,
        stated,
        request.pins,
        request.objects,
        room.orders,
        room.crossings,
        alike,
        tech=tech,
    )
    if found is None:
        return None
    return reported(found, native, room.conflict, alike)


def _room_made(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    orders: Sequence[SpatialOrder],
    crossings: Collection[Crossing],
    alike: Sequence[Sequence[int]],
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
        alike,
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
            alike,
            crossings,
            tech=tech,
        )
        found = built or found
    return found


def _current(
    request: Request, pins: Mapping[str, Shape], objects: Mapping[str, Object]
) -> None:
    """Refuse pins and objects of the layout's native rows as they stood
    before a lowering placed them again, wider: what was drawn on them would
    stand where the rows aren't."""
    native = request.placed.native_rows
    if native is None:
        return
    stale = [n for n, shape in pins.items() if native.pins.get(n, shape) != shape]
    own = native.objects
    stale += [n for n, o in objects.items() if n in own and own[n].rect != o.rect]
    if stale:
        raise LayoutError(
            f"{request.circuit.name}: {stale[0]} is where a native row stood before "
            "a lowering placed the rows again, wider: take the pins and objects "
            "from layout.native_rows, as the rows stand now"
        )


def _unreserved(graph: Graph, objects: Mapping[str, Object]) -> None:
    """Refuse a node, a segment or an object named `UNHELD`, the lowering's
    own name for the shapes drawn before the routing that no object holds:
    the owners of shapes, of lacks and of the cuts that an array holds
    apart are names, one namespace with it (decisions/authored_routing.md,
    "A picture's layout completes its orders in the lowering's solve,
    ...")."""
    for kind, names in (
        ("node", [n.name for n in graph.nodes]),
        ("segment", [s.name for s in graph.segments]),
        ("object", list(objects)),
    ):
        if UNHELD in names:
            raise LayoutError(
                f"{kind} {UNHELD!r}: the name is the lowering's own, for the "
                "shapes drawn before the routing that no object holds; name it "
                "otherwise"
            )


def _rules(request: Request) -> Tech:
    """The rules that ``request`` reads: a `Tech` of its own, built from its
    PDK descriptor, never its caller's (decisions/authored_routing.md, "The
    lowering is a pure function from data to data, ..."). A layout's own
    options, as the rows' least figures (`Tech.least_rows`), are its
    placement's, which the lowering reads none of. Refuses a descriptor
    whose grid isn't positive, as the rules' error, before anything reads
    them: no PDK has one, and no length snaps to a grid of 0
    (decisions/authored_routing.md, "The lowering's requests and its
    results ... are messages ...")."""
    tech = Tech(Pdk(request.rules))
    if tech.grid <= 0:
        raise TechError(
            f"{tech.name}'s descriptor gives a grid of {tech.grid} nm, which isn't "
            "positive"
        )
    return tech


@_refusing
def needed_room(request: Request) -> Room | None:
    """The least gaps between the native rows of ``request`` at which the
    constraints that lowering its graph there would state hold, every row's
    order and x kept, each gap at least as placed and those that the layout
    pins held (see ``ConstraintError.room``), without solving them as
    placed; None where the rows aren't native, or they couldn't be found.
    It builds them as the room of a failed lowering on frames side by side
    does (`_built`, `room_of`), the crossings as the decide pass finds them.
    Each set of gaps that the request's statements hold equal (`Alike`) is
    held so: the gaps that a picture's declarations keep each other's
    images, so that the rows stand as their images do. Its caller's side is
    ``lowered.room``."""
    native = request.placed.native_rows
    tech = _rules(request)
    alike = stated_alike(native, request.stated)
    made = _built(
        request,
        request.graph,
        request.pins,
        request.objects,
        alike,
        tech=tech,
    )
    if native is None or made is None:
        return None
    return lowest_room(*made, native, hold=True, alike=alike)


def _built(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    alike: Sequence[Sequence[int]] = (),
    crossings: Collection[Crossing] | None = None,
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
        alike,
        crossings,
        tech=tech,
    )
    return None if built is None else built.made


def _discovery_crossings(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    alike: Sequence[Sequence[int]],
    *,
    tech: Tech,
) -> frozenset[Crossing] | None:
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
            alike=alike,
            completing=False,
            tech=tech,
        )
        _deciding(
            request,
            graph,
            pins,
            objects,
            every=[every_way(c) for c in found.choices],
            alike=alike,
            completing=False,
            build_only=True,
            tech=tech,
        )
    except Built as built:
        return built.crossings
    except ConstraintError as error:
        return error.crossings
    except (WorkLimit, Unwritable):
        raise
    except LayoutError:
        return None
    else:  # pragma: no cover - assembly.lower raises Built when build_only
        raise AssertionError("a decide pass that builds only drew")


def _build(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    alike: Sequence[Sequence[int]],
    crossings: Collection[Crossing],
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
            build_only=True,
            crossings=crossings,
            alike=alike,
            tech=tech,
        )
    except Built as built:
        return built
    except (WorkLimit, Unwritable):
        raise
    except LayoutError:
        return None
    else:  # pragma: no cover - assembly.lower raises Built when build_only
        raise AssertionError("a lowering that builds only drew")


def _lower_decided(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    *,
    choices: Sequence[CutChoice],
    alike: Sequence[Sequence[int]],
    tech: Tech,
) -> Drawn | Decided:
    """``assembly.lower`` in two passes where it has choices of vias' cuts,
    gaps that the layout lets widen, or orders that the graph leaves open,
    which it completes: the first, with each choice's every way (`every_way`),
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
            every=every,
            alike=alike,
            completing=True,
            tech=tech,
        )
    except Decided as decided:
        found = decided
    if found.gaps is not None:
        return found
    drawn = _draw_pass(
        request,
        graph,
        pins,
        objects,
        found.chosen,
        found.orders,
        found.clusters,
        found.crossings,
        every,
        alike,
        tech=tech,
    )
    return replace(drawn, discovery=Discovery().then(found.found))


def _draw_pass(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    chosen: Mapping[str, int],
    orders: Sequence[SpatialOrder],
    clusters: Clusters,
    crossings: Collection[Crossing],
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
    objects: Mapping[str, Object] | None,
    *,
    every: Sequence[CutChoice],
    alike: Sequence[Sequence[int]],
    completing: bool,
    build_only: bool = False,
    tech: Tech,
) -> Drawn:
    """The decide pass of `_lower_decided`, whose discovery problem the
    room's crossings are found in too (`_discovery_crossings`):
    ``assembly.lower`` with each choice's every way (``every``, `every_way`),
    each via's pads bounded by all its rooms, and every gap free, completing
    the graph's open orders where ``completing``, as the first request's
    does and the crossings' doesn't; with ``build_only``, it raises Built
    once its constraints are made."""
    return assembly.lower(
        request,
        graph,
        pins,
        objects,
        build_only=build_only,
        choices=every,
        free_gaps=True,
        alike=alike,
        completing=completing,
        tech=tech,
    )


@dataclass(frozen=True)
class _Choices:
    """What the single-cut pass gives a lowering's solve (`_choices_of`):
    the graph's nodes by name; the vias whose cut a connection has alone,
    with those cuts, but at the vias that statements of single cuts name
    (``stated``); the choices of those vias' cuts; and what the pass found
    in its discovery problem (``found``)."""

    nodes: Mapping[str, Node]
    targets: Mapping[str, frozenset[str]]
    stated: frozenset[str]
    choices: list[CutChoice]
    found: Found

    @property
    def discovery(self) -> Discovery:
        """What the pass found (`Discovery`): each choice's vias, sorted,
        once, in the order found, and its own finding."""
        groups = (tuple(sorted(v for v, _ in c.members)) for c in self.choices)
        return Discovery(tuple(dict.fromkeys(groups))).then(self.found)


def _choices_of(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    *,
    alike: Sequence[Sequence[int]] = (),
    completing: bool,
    tech: Tech,
) -> _Choices:
    """The single-cut pass of `_lower_cut_choices`, every via one cut and
    every gap free, which decides nothing: the vias whose cut a connection
    has alone by the rooms (`room_targets`), each group of them, images or
    a crossing's (`mirror_groups`, `coupled_groups`), a choice of its cuts
    (`cut_choices`), and each that the block states one cut at
    (`stated_vias`) one of one cut (`one_cut`), each with its group
    without statements. Where ``completing``, as in the first request and
    not in the crossings' discovery (`_discovery_crossings`), it states the
    orders that the graph leaves open that it needn't choose
    (`_open_orders`), and its drawing may lack a separation, which the
    solve's orders complete; else a lack is the graph's (`Unproven`)."""
    try:
        _single_cut(
            request,
            graph,
            pins,
            objects,
            alike=alike,
            completing=completing,
            tech=tech,
        )
    except Dried as dried:
        first, found = dried.first, dried.found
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
        found,
    )


def _single_cut(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    *,
    alike: Sequence[Sequence[int]],
    completing: bool,
    build_only: bool = False,
    crossings: Collection[Crossing] | None = None,
    holding: Sequence[SpatialOrder] | None = None,
    tech: Tech,
) -> Drawn:
    """The single-cut pass of `_choices_of`, ``assembly.lower`` with every via
    one cut and every gap free (``dry``), completing the graph's open orders
    where ``completing``, which raises Dried once it has solved; with
    ``build_only``, Built once its constraints are made, before any solve,
    with ``crossings``: those that the room of a failed lowering reads
    (`_single_room`). There, completing, it raises Built after its
    completion, with the orders by which its solve would hold those that
    the layout states, where ``holding`` is None, and else before, with
    ``holding`` stated."""
    return assembly.lower(
        request,
        graph,
        pins,
        objects,
        build_only=build_only,
        dry=True,
        crossings=crossings,
        free_gaps=True,
        alike=alike,
        completing=completing,
        holding=holding,
        tech=tech,
    )


def _single_room(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    alike: Sequence[Sequence[int]],
    crossings: Collection[Crossing],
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
    that the single-cut pass solved but its choices: those that it made
    before its completion, the orders that the layout states held out of
    its discovery, and each of those as the draw pass holds it after the
    completion (`held_as_drawn`): by the completion's relation where it is
    the same order, its pair, side and layers alike, which keeps a wire's
    own shapes apart and not its ends' pads, else on its own. The
    completion's relations are found by building on through it
    (`Opened.held`). Where the completion itself fails, each stated order
    on its own. None where they couldn't be made."""
    holding: tuple[SpatialOrder, ...]
    try:
        _single_cut(
            request,
            graph,
            pins,
            objects,
            alike=alike,
            completing=True,
            build_only=True,
            crossings=crossings,
            tech=tech,
        )
    except Built as found:
        holding = held_as_drawn(found.held)
    except (WorkLimit, Unwritable):
        raise
    except LayoutError:
        holding = held_orders(request, graph)
    else:  # pragma: no cover - assembly.lower raises Built when build_only
        raise AssertionError("a single-cut pass that builds only drew")
    try:
        _single_cut(
            request,
            graph,
            pins,
            objects,
            alike=alike,
            completing=True,
            build_only=True,
            crossings=crossings,
            holding=holding,
            tech=tech,
        )
    except Built as built:
        return built.made
    except (WorkLimit, Unwritable):
        raise
    except LayoutError:
        return None
    else:  # pragma: no cover - assembly.lower raises Built when build_only
        raise AssertionError("a single-cut pass that builds only drew")


def _lower_cut_choices(
    request: Request,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None,
    *,
    alike: Sequence[Sequence[int]] = (),
    tech: Tech,
) -> Drawn | Decision:
    """``assembly.lower``, with the vias' cuts and the rows' gaps decided in
    one solve with the coordinates (decisions/authored_routing.md, "The
    lowering makes room for a second cut at every via ..."). A first solve,
    with every via one cut, decides nothing but which vias the choices are
    about (`_choices_of`). The second solve chooses each group's cuts, and the
    relation of each order that the graph leaves open between two, which
    both complete, the fewest connections by one cut first, then the rows'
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
        alike=alike,
        completing=True,
        tech=tech,
    )
    drawn = _lower_decided(
        request,
        graph,
        pins,
        objects,
        choices=found.choices,
        alike=alike,
        tech=tech,
    )
    if isinstance(drawn, Decided):
        return _decision(drawn, found)
    drawn = replace(drawn, discovery=found.discovery.then(*drawn.discovery.passes))
    return _drew(
        request, graph, drawn, found.nodes, found.targets, found.stated, tech=tech
    )


def _decision(decided: Decided, found: _Choices) -> Decision:
    """What the decide pass ``decided`` and the single-cut pass ``found``
    give the drawing request, as values (`Decision`): each mapping a
    read-only copy, each sequence a tuple; refused where a crossing's band
    passes the 64 bits in which the decision's message holds it
    (`band_unheld`)."""
    assert decided.gaps is not None
    past = band_unheld(decided.crossings)
    if past:
        raise LayoutError(past)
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
        discovery=found.discovery.then(decided.found),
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
