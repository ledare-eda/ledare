"""The passes of a lowering (decisions/authored_routing.md, "The lowering
decides every open choice inside one solve, ..."): `lower`, whose
single-cut pass finds the vias whose connections may be by one cut, whose
decide pass decides the open choices in the one solve, and whose draw pass
draws on the rows placed again there; `room`; and the room of a failed
lowering, a request of its own (`room_of`), which builds again the
constraints that it reads."""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, replace
from functools import partial
from types import MappingProxyType

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, Snapshot
from ic.ledare.layout.routing.graph import Graph, Node
from ic.ledare.layout.routing.lowering import assembly
from ic.ledare.layout.routing.lowering.least_gaps import lowest_room, reported
from ic.ledare.layout.routing.lowering.metric import (
    Conflict,
    ConstraintError,
    Room,
    WorkLimit,
)
from ic.ledare.layout.routing.lowering.open_orders import ordered, stated_orders
from ic.ledare.layout.routing.lowering.proofs import check_single_cuts
from ic.ledare.layout.routing.lowering.results import (
    Built,
    Crossed,
    CutChoice,
    Decided,
    DrawnGraph,
    Dried,
    Made,
    Relations,
)
from ic.ledare.layout.routing.lowering.row_places import placed_again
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


def apply_lowering(
    layout: Layout,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None = None,
    object_layers: Mapping[str, Sequence[str]] | None = None,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    *,
    widen: bool = True,
    alike: Sequence[Sequence[int]] = (),
) -> DrawnGraph:
    """Lowers ``graph`` on a snapshot of ``layout`` and applies what it drew
    to ``layout``: the caller's side of a lowering, for a caller that only
    lowers and applies. ``lower`` is the lowering, a pure function that
    draws nothing into the layout; this applies its result
    (``Layout.apply``), which a caller that tries lowerings, or reads one
    before applying it, does itself."""
    drawn = lower(
        layout.snapshot(),
        graph,
        pins,
        objects,
        object_layers,
        object_spaces,
        widen=widen,
        alike=alike,
    )
    layout.apply(drawn.routed)
    return drawn


def lower(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None = None,
    object_layers: Mapping[str, Sequence[str]] | None = None,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    *,
    widen: bool = True,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
) -> DrawnGraph:
    """Compile a selected segment graph against already placed native
    geometry, a snapshot of a layout (``Layout.snapshot``), drawing nothing
    into the layout: the result says what it drew (``DrawnGraph.routed``),
    which its caller applies (``Layout.apply``).

    Its shapes are drawn only where structure, window, order and modeled
    separation checks pass. Modeled separation is conservative; final DRC
    and LVS are still required.

    ``object_layers`` gives the layers that some of the ``objects`` stand
    for, such as a native row's own (``NativeRows.object_layers``): an order
    keeps an item's shapes from such an object as from shapes on those
    layers, by the rules' space between the two layers, else by a grid. An
    object without layers stands for every layer, and an order keeps every
    shape the largest space of the graph's layers from it. ``object_spaces``
    gives some objects a space of their own, by layer, which isn't a rule
    between layers, such as a capacitor row's bound, whose bottom plate
    keeps other metal of its layer the capacitor rules' space
    (``NativeRows.object_spaces``): an order keeps an item's shapes on such
    a layer at least that from the object. Zero gives a projection no
    margin, even on nonmetal layers. The proof keeps every shape that space
    from a MIM capacitor's bottom plate drawn before the routing, on other
    nets. On its descriptor's no-straddle layers a top plate instead needs a
    proof of disjointness, with no margin, or of enclosure by the whole
    shape, whatever its net.

    The vias' cuts, the gaps between native rows that ``Layout.place_rows``
    was given as at least a value (``at_least``, ``auto``) and the orders
    that a picture leaves open between two of its objects (``relations``,
    ``draw``'s) are decided in one solve with the coordinates
    (`_lower_cut_choices`), under the objective of
    decisions/authored_routing.md ("The lowering's objective is
    lexicographic: ..."); the rows are placed again where the solve put
    them, on the lowering's snapshot (``Snapshot.widened``), with what of
    ``pins`` and ``objects`` moves with a row moved with it, and each set of
    ``alike``, gaps by their place in ``NativeRows.adjacent``, held equal: a
    picture's gaps that its declarations keep each other's images
    (``draw``). The result reports the orders that the solve took
    (``DrawnGraph.orders``).

    Constraints that can't all hold raise ConstraintError with a conflict
    among them; on native rows, where they relate coordinates across the
    rows, with the room between the rows that they need too
    (``ConstraintError.room``): the least gaps at which they hold, which on
    rows whose gaps are free in the solve widen none of those, and where
    ``widen`` is False, the room with every gap free. The room is a request
    of its own (`room_of`), found when it is first asked for: the failed
    lowering with what its failure found, from which it builds again, without
    a solve, the constraints that it reads. Where frames of rows
    stand side by side (``Layout.place_frames``), the gaps between the
    frames and between each frame's rows that the layout lets widen are the
    one solve's too, with the frames' offsets across (decisions/
    authored_routing.md, "Frames side by side are placed in the one solve,
    ..."): what moves with a row moves across with its frame, every row's x
    kept within its frame, and the room gives the gaps between the frames
    beside each frame's rows'; the room holds each set of ``alike`` equal.
    """
    _current(snapshot, pins, objects or {})
    graph, used = stated_orders(snapshot, graph, objects or {})
    try:
        drawn = _lower_cut_choices(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
            relations=relations,
        )
    except ConstraintError as error:
        failed = _failed(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces,
            error,
            alike=alike,
            relations=relations,
            widen=widen,
        )
        if failed is None:
            raise
        raise failed from None
    return replace(drawn, routed=replace(drawn.routed, orders_found=used))


def _failed(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    error: ConstraintError,
    *,
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    widen: bool,
) -> ConstraintError | None:
    """``error``, which the passes lowering ``graph`` raised with plain
    values, its conflict and what the room's request reads of their failure
    (``orders``, ``crossings``), as ``lower``, their caller, raises it: with
    the room between the native rows that the constraints need, a function
    of that request called when the room is first asked for (`room_of`), and
    where ``widen`` lets gaps widen, led by what can't hold whatever the gaps
    (``whatever_the_gaps``). None where ``lower`` raises ``error`` as it is:
    where it has no conflict, the rows aren't native, or the lowering failed
    before it made its constraints, which ``crossings`` None says. The
    request holds copies of the arguments that it reads, as the room is
    built later, after its caller may have changed or reused them."""
    native = snapshot.native_rows
    conflict, orders, crossings = error.conflict, error.orders, error.crossings
    if conflict is None or native is None or crossings is None:
        return None
    found = partial(
        room_of,
        snapshot,
        graph,
        MappingProxyType(dict(pins)),
        None if objects is None else MappingProxyType(dict(objects)),
        None
        if object_layers is None
        else MappingProxyType({n: tuple(ls) for n, ls in object_layers.items()}),
        None
        if object_spaces is None
        else MappingProxyType(
            {n: MappingProxyType(dict(s)) for n, s in object_spaces.items()}
        ),
        conflict,
        orders,
        crossings,
        alike=tuple(tuple(images) for images in alike),
        relations=relations,
    )
    failed = ConstraintError.of(conflict, found).with_traceback(error.__traceback__)
    failed.orders = orders
    failed.crossings = crossings
    if widen and native.any_free:
        failed = failed.whatever_the_gaps()
    return failed


def room_of(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    conflict: Conflict,
    orders: Sequence[SpatialOrder],
    crossings: Collection[Crossed],
    *,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
) -> Room | None:
    """The room between the native rows that ``conflict``, a failed
    lowering's of ``graph`` on ``snapshot``, needs (``ConstraintError.room``),
    a request of its own: the failed one, with the orders that it stated of
    those that a picture leaves open (``orders``) and the shapes that its
    discovery found to cross a matched band (``crossings``), from which it
    builds again, without a solve, the constraints that the room reads
    (`_room_made`), and the least gaps at which they hold (`reported`), each
    set of ``alike`` held equal. None where the rows aren't native, or the
    constraints couldn't be built."""
    native = snapshot.native_rows
    if native is None:
        return None
    found = _room_made(
        snapshot,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces,
        orders,
        crossings,
        alike,
        relations,
    )
    if found is None:
        return None
    return reported(found, native, conflict, alike)


def _room_made(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    orders: Sequence[SpatialOrder],
    crossings: Collection[Crossed],
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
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
        snapshot,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces,
        alike,
        relations,
        crossings,
    )
    if found is None or not found[0].pinned:
        return None
    native = snapshot.native_rows
    if native is not None and native.frames and orders:
        # Frames side by side: the room counts the orders that the failed
        # lowering stated, which hold whatever the gaps.
        stated = replace(graph, orders=(*graph.orders, *orders))
        built = _built(
            snapshot,
            stated,
            pins,
            objects,
            object_layers,
            object_spaces,
            alike,
            crossings,
        )
        found = built or found
    return found


def _current(
    snapshot: Snapshot, pins: Mapping[str, Shape], objects: Mapping[str, Rect]
) -> None:
    """Refuse pins and objects of the layout's native rows as they stood
    before a lowering placed them again, wider: what was drawn on them would
    stand where the rows aren't."""
    native = snapshot.native_rows
    if native is None:
        return
    stale = [n for n, shape in pins.items() if native.pins.get(n, shape) != shape]
    stale += [n for n, rect in objects.items() if native.objects.get(n, rect) != rect]
    if stale:
        raise LayoutError(
            f"{snapshot.schematic.name}: {stale[0]} is where a native row stood before "
            "a lowering placed the rows again, wider: take the pins and objects "
            "from layout.native_rows, as the rows stand now"
        )


def room(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None = None,
    object_layers: Mapping[str, Sequence[str]] | None = None,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    *,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """The least gaps between the layout's native rows at which the
    constraints that lowering ``graph`` there would state hold, every row's
    order and x kept, each gap at least as placed and those that the layout
    pins held (see ``ConstraintError.room``), without solving them as
    placed; None where the rows aren't native, or they couldn't be found.
    It builds them as the room of a failed lowering on frames side by side
    does (`_built`, `room_of`), the crossings as the decide pass finds them.
    Each of ``alike``, gaps by their place in ``NativeRows.adjacent``, is
    held equal: the gaps that a picture's declarations keep each other's
    images, so that the rows stand as their images do."""
    native = snapshot.native_rows
    made = _built(snapshot, graph, pins, objects, object_layers, object_spaces, alike)
    if native is None or made is None:
        return None
    return lowest_room(*made, native, hold=True, alike=alike)


def _built(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]] = (),
    crossings: Collection[Crossed] | None = None,
) -> Made | None:
    """The constraints that lowering ``graph`` on ``snapshot`` would state
    on the rows as placed, every via one cut, for the room that they need
    (``assembly.lower``'s ``build_only``), the shapes that cross a matched band
    under equal coverage those that the discovery problem proves
    (`kept_off`): as a failed lowering found them there (``crossings``),
    else as the decide pass's finds them (`_discovery_crossings`), each set
    of ``alike`` held equal; None where they couldn't be made."""
    if crossings is None:
        crossings = _discovery_crossings(
            snapshot, graph, pins, objects, object_layers, object_spaces, alike
        )
        if crossings is None:
            return None
    built = _build(
        snapshot, graph, pins, objects, object_layers, object_spaces, alike, crossings
    )
    return None if built is None else built.made


def _discovery_crossings(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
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
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
        )
        _deciding(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            every=[every_way(c) for c in found.choices],
            alike=alike,
            relations=None,
            build_only=True,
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
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
    crossings: Collection[Crossed],
) -> Built | None:
    """What ``assembly.lower``'s ``build_only`` makes on ``snapshot`` on the
    rows as placed, every via one cut, with ``crossings`` (`_built`); None
    where it couldn't make it."""
    try:
        assembly.lower(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            build_only=True,
            crossings=crossings,
            alike=alike,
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
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    choices: Sequence[CutChoice],
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
) -> DrawnGraph:
    """``assembly.lower`` in two passes where it has choices of vias' cuts,
    gaps that the layout lets widen, or orders that a picture leaves open
    (``relations``): the first, with each choice's every way (`every_way`),
    decides them and what the discovery finds (`Decided`); the second draws on
    the rows placed again there, each choice, order and finding as decided, as
    the same rows pinned and the same choices and orders stated draw. Else the
    first draws."""
    every = [every_way(c) for c in choices]
    try:
        return _deciding(
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            every=every,
            alike=alike,
            relations=relations,
        )
    except Decided as decided:
        found = decided
    if found.gaps is not None:
        snapshot, pins, objects = placed_again(snapshot, found, pins, objects or {})
    drawn = assembly.lower(
        snapshot,
        replace(graph, orders=(*graph.orders, *found.orders)),
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        clustered=found.clusters,
        crossings=found.crossings,
        choices=[replace(c, options=(c.options[found.chosen[c.name]],)) for c in every],
        alike=alike,
        drawing=True,
    )
    return replace(
        drawn,
        orders=found.orders,
        routed=replace(
            drawn.routed, orders_chosen=tuple(ordered(o) for o in found.orders)
        ),
    )


def _deciding(
    snapshot: Snapshot,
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
) -> DrawnGraph:
    """The decide pass of `_lower_decided`, whose discovery problem the
    room's crossings are found in too (`_discovery_crossings`):
    ``assembly.lower`` with each choice's every way (``every``, `every_way`),
    each via's pads bounded by all its rooms, and every gap free; with
    ``build_only``, it raises Built once its constraints are made."""
    return assembly.lower(
        snapshot,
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
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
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
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
            relations=relations,
        )
    except Dried as dried:
        first = dried.first
    else:  # pragma: no cover - assembly.lower raises Dried when dry
        raise AssertionError("a dry lowering drew")
    nodes = {n.name: n for n in graph.nodes}
    targets = room_targets(snapshot.tech, graph, nodes, pins, first, snapshot)
    stated = stated_vias(snapshot, graph, first, nodes, targets)
    free = coupled_groups(graph, nodes, mirror_groups(graph, targets))
    ones = [one_cut(v, targets[v]) for v in sorted(stated) if v in targets]
    targets = {v: cuts for v, cuts in targets.items() if v not in stated}
    groups = coupled_groups(graph, nodes, mirror_groups(graph, targets))
    choices = [*cut_choices(snapshot, graph, nodes, targets, groups, pins), *ones]
    choices = [replace(c, free=free[c.members[0][0]]) for c in choices]
    return _Choices(
        nodes,
        {v: frozenset(cuts) for v, cuts in targets.items()},
        frozenset(stated),
        choices,
    )


def _single_cut(
    snapshot: Snapshot,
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
) -> DrawnGraph:
    """The single-cut pass of `_choices_of`, ``assembly.lower`` with every via
    one cut and every gap free (``dry``), which raises Dried once it has
    solved; with ``build_only``, Built once its constraints are made, before
    any solve, with ``crossings``: those that the room of a failed lowering
    reads (`_single_room`)."""
    return assembly.lower(
        snapshot,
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
    )


def _single_room(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    object_spaces: Mapping[str, Mapping[str, int]] | None,
    alike: Sequence[Sequence[int]],
    relations: Relations | None,
    crossings: Collection[Crossed],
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
            snapshot,
            graph,
            pins,
            objects,
            object_layers,
            object_spaces=object_spaces,
            alike=alike,
            relations=relations,
            build_only=True,
            crossings=crossings,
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
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Rect] | None,
    object_layers: Mapping[str, Sequence[str]] | None,
    *,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
    alike: Sequence[Sequence[int]] = (),
    relations: Relations | None = None,
) -> DrawnGraph:
    """``assembly.lower``, with the vias' cuts and the rows' gaps decided in
    one solve with the coordinates (decisions/authored_routing.md, "The
    lowering makes room for a second cut at every via ..."). A first solve,
    with every via one cut, decides nothing but which vias the choices are
    about (`_choices_of`). The second solve chooses each group's cuts, and the
    relation of each order that a picture leaves open between two
    (``relations``), the fewest connections by one cut first, then the rows'
    span, then the rest, and the lowering draws on the rows placed again there
    with every choice as decided (`_lower_decided`). Every connection that its
    drawing leaves by one cut is one of those vias' or stated, which
    `check_single_cuts` holds. A solve that can't hold raises its error with
    what the room's request reads of its failure (`room_of`)."""
    found = _choices_of(
        snapshot,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        alike=alike,
        relations=relations,
    )
    drawn = _lower_decided(
        snapshot,
        graph,
        pins,
        objects,
        object_layers,
        object_spaces=object_spaces,
        choices=found.choices,
        alike=alike,
        relations=relations,
    )
    check_single_cuts(snapshot, drawn, found.nodes, found.targets, found.stated)
    return drew(snapshot, drawn, found.stated, named_two_cuts(snapshot, graph))
