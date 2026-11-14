"""The caller's side of the routing lowering (decisions/authored_routing.md,
"The lowering is a pure function from data to data, ..."): `lower`, which
builds the lowering's requests from a snapshot of the layout (`request_of`,
its rows by `rows_of`), places the native rows again between the first
request and the drawing (``Snapshot.widened``), builds its own types from
what they drew (`DrawnGraph`, ``Routed``) and raises a failed lowering's
error with the room as a function of the room's request (`_failed`);
`apply_lowering`, which applies what it drew to the layout; and `room`. The
lowering's library (``lowering``) reads its requests alone, and imports
none of this module, layout.py, techniques.py or the rows' placement."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field
from functools import partial
from types import MappingProxyType

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.layout import Layout, Routed, Snapshot
from ic.ledare.layout.routing.graph import AccessBound, Graph
from ic.ledare.layout.routing.lowering import passes
from ic.ledare.layout.routing.lowering.metric import ConstraintError, Room
from ic.ledare.layout.routing.lowering.request import (
    Circuit,
    Drawing,
    Placed,
    Request,
    RoomRequest,
    Rule,
)
from ic.ledare.layout.routing.lowering.results import Decision, Discovery, Drawn
from ic.ledare.layout.routing.lowering.rows import (
    Contact,
    Frame,
    Object,
    Role,
    Row,
    Rows,
)
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.rows.native import NativeContact, NativeRows
from ic.ledare.pdk import pdk_pb2

# The rule by which the requests that this side builds complete the orders
# that the graph leaves open (`Request.completion`): the IR's.
# ic/framework_tests's soundness test lowers the blocks' layouts under the
# rule reversed by patching it here (`unittest.mock.patch.object`), on the
# caller's side, so that the lowering reads its request alone.
RULE: Rule = "rule"


@dataclass(frozen=True)
class DrawnGraph:
    """What a lowering drew, in its caller's types (`lower`): a request's
    `Drawn` with the rows that it drew on and, for `Layout.apply`, the
    caller's snapshot (`Routed`), which the caller builds (`_drawn_graph`)."""

    points: tuple[tuple[str, int, int], ...]
    shapes: tuple[tuple[str, Shape], ...]
    constraints: int
    runs: tuple[tuple[str, tuple[str, ...]], ...] = ()
    access_bounds: tuple[AccessBound, ...] = ()
    # The native rows that the lowering drew on: those of the caller's
    # snapshot, placed again wider where the first request decided gaps
    # (Snapshot.widened), which the caller puts here (_drawn_graph).
    native: NativeRows | None = None
    # The orders that the graph leaves open, as the lowering's solve stated
    # or chose them by the IR's rule, which the separation proof needed.
    orders: tuple[SpatialOrder, ...] = ()
    # What the lowering's discovery problem found: the groups of vias whose
    # cuts its solve chose together, and each pass's orders' candidates and
    # the arrays' rule's selection (`Discovery`).
    discovery: Discovery = field(default_factory=Discovery)
    # What it drew, which its caller applies to the layout (Layout.apply):
    # with the snapshot that it drew on, so no part of what the lowering
    # drew to compare (its shapes and points are).
    routed: Routed = field(kw_only=True, compare=False, repr=False)


def apply_lowering(
    layout: Layout,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None = None,
    *,
    widen: bool = True,
) -> DrawnGraph:
    """Lowers ``graph`` on a snapshot of ``layout`` and applies what it drew
    to ``layout``: the caller's side of a lowering, for a caller that only
    lowers and applies. ``lower`` draws nothing into the layout; this
    applies its result (``Layout.apply``), which a caller that tries
    lowerings, or reads one before applying it, does itself."""
    drawn = lower(layout.snapshot(), graph, pins, objects, widen=widen)
    layout.apply(drawn.routed)
    return drawn


def lower(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None = None,
    *,
    widen: bool = True,
) -> DrawnGraph:
    """Compile a selected segment graph against already placed native
    geometry, a snapshot of a layout (``Layout.snapshot``), drawing nothing
    into the layout: the result says what it drew (``DrawnGraph.routed``),
    which its caller applies (``Layout.apply``).

    Its shapes are drawn only where structure, window, order and modeled
    separation checks pass. Modeled separation is conservative; final DRC
    and LVS are still required.

    ``objects`` are records (`Object`), by name, the native rows' as
    `objects_of` gives them. An object's ``layers`` are those that it stands
    for, such as a native row's own (``NativeRows.object_layers``): an order
    keeps an item's shapes from such an object as from shapes on those
    layers, by the rules' space between the two layers, else by a grid. An
    object without layers stands for every layer, and an order keeps every
    shape the largest space of the graph's layers from it. Its ``spaces``
    are a space of its own, by layer, which isn't a rule between layers,
    such as a capacitor row's bound's, whose bottom plate keeps other metal
    of its layer the capacitor rules' space (``NativeRows.object_spaces``):
    an order keeps an item's shapes on such a layer at least that from the
    object. Zero gives a projection no margin, even on nonmetal layers. The proof keeps every shape that space
    from a MIM capacitor's bottom plate drawn before the routing, on other
    nets. On its descriptor's no-straddle layers a top plate instead needs a
    proof of disjointness, with no margin, or of enclosure by the whole
    shape, whatever its net.

    The vias' cuts, the gaps between native rows that ``Layout.place_rows``
    was given as at least a value (``at_least``, ``auto``) and the orders
    that the graph leaves open between two of its objects, whatever its
    client, by the IR's rule, are decided in one solve with the
    coordinates, the first request's (`passes.first`),
    under the objective of decisions/authored_routing.md ("The lowering's
    objective is lexicographic: ..."), each set of gaps that the layout's
    statements hold equal (`Alike`) held so, as ``draw`` states
    those that a picture's declarations keep each other's images. Where the
    solve puts
    the rows elsewhere than they stand, the first request returns its
    decision, and ``lower``, the caller's side, places the rows again where
    the solve put them, on its snapshot, not in the layout
    (``Snapshot.widened``), and asks the drawing request (`passes.drawing`)
    to draw on them, with what of ``pins`` and ``objects`` moves with a row
    moved with it: the result's rows and snapshot are those that it placed
    (``DrawnGraph.native``, ``Routed.snapshot``). The result reports the
    orders that the solve took (``DrawnGraph.orders``).

    Constraints that can't all hold raise ConstraintError with a conflict
    among them; on native rows, where they relate coordinates across the
    rows, with the room between the rows that they need too
    (``ConstraintError.room``): the least gaps at which they hold, which on
    rows whose gaps are free in the solve widen none of those, and where
    ``widen`` is False, the room with every gap free. The room is a request
    of its own (`passes.room_of`), found when it is first asked for: the
    failed lowering with what its failure found, from which it builds again,
    without a solve, the constraints that it reads. Where frames of rows
    stand side by side (``Layout.place_frames``), the gaps between the
    frames and between each frame's rows that the layout lets widen are the
    one solve's too, with the frames' offsets across (decisions/
    authored_routing.md, "Frames side by side are placed in the one solve,
    ..."): what moves with a row moves across with its frame, every row's x
    kept within its frame, and the room gives the gaps between the frames
    beside each frame's rows'; the room holds each set of gaps that the
    statements hold equal so.
    """
    request = request_of(snapshot, graph, pins, objects, widen=widen)
    try:
        found = passes.first(request)
        if isinstance(found, Drawn):
            return _drawn_graph(found, snapshot)
        # The rows placed again where the solve put them, on the snapshot,
        # by the caller, as the rows' placement is the caller's; the drawing
        # request draws on them.
        placed = snapshot.widened(found.gaps, found.apart)
        drawn = passes.drawing(_drawing_of(request, found, placed))
        return _drawn_graph(drawn, placed)
    except ConstraintError as error:
        failed = _failed(request, error)
        if failed is None:
            raise
        raise failed from None


def request_of(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None = None,
    *,
    widen: bool = True,
) -> Request:
    """The lowering's first request (`Request`) from the caller's
    ``snapshot`` and its arguments, each mutable one copied: its mappings
    read-only copies, its sequences tuples, the schematic's module and the
    PDK's descriptor copies of their messages, and the native rows the
    lowering's own values (`rows_of`), so that nothing that the caller
    holds, or changes later, reaches the lowering
    (decisions/authored_routing.md, "The lowering is a pure function from
    data to data, ..."); and the completion's rule, this module's (`RULE`)."""
    rules = pdk_pb2.Pdk()
    rules.CopyFrom(snapshot.pdk.descriptor)
    module = circuit_pb2.Module()
    module.CopyFrom(snapshot.schematic.module)
    return Request(
        rules=rules,
        circuit=Circuit(
            snapshot.schematic.name,
            module,
            MappingProxyType(dict(snapshot.schematic.edges)),
        ),
        stated=tuple(snapshot.stated),
        placed=Placed(
            shapes=tuple(snapshot.shapes),
            extent=snapshot.extent,
            abutting=frozenset(snapshot.abutting),
            pin_positions=MappingProxyType(dict(snapshot.pin_positions)),
            matched_terminals=frozenset(snapshot.matched_terminals),
            frozen=snapshot.frozen,
            native_rows=None
            if snapshot.native_rows is None
            else rows_of(snapshot.native_rows),
        ),
        graph=graph,
        pins=MappingProxyType(dict(pins)),
        objects=None if objects is None else MappingProxyType(dict(objects)),
        widen=widen,
        completion=RULE,
    )


def _drawing_of(request: Request, decision: Decision, placed: Snapshot) -> Drawing:
    """The drawing request (`Drawing`) of the first ``request`` and its
    ``decision``, on ``placed``, the caller's snapshot with the rows placed
    again at the decision's gaps: its rows, and the shapes drawn so far
    there and their extent."""
    assert placed.native_rows is not None
    return Drawing(
        request,
        decision,
        rows_of(placed.native_rows),
        tuple(placed.shapes),
        placed.extent,
    )


def rows_of(native: NativeRows) -> Rows:
    """The lowering's own rows (`Rows`) from the rows' placement's
    ``native``: each field that the lowering reads, as values that hold
    nothing of ``native``'s, its mappings read-only copies, its sequences
    tuples of frozen values (the placement's plans and declarations, which
    the caller may change, stay behind)."""

    def contact(c: NativeContact) -> Contact:
        return Contact(c.name, c.shape, c.region, c.kind, c.up, c.matched)

    return Rows(
        rows=tuple(
            Row(
                r.declaration.name,
                r.offset,
                r.envelope,
                r.frame,
                None if r.rail is None else contact(r.rail),
                tuple(contact(c) for c in r.contacts),
                r.clearance,
            )
            for r in native.rows
        ),
        frames=tuple(
            Frame(
                f.name, tuple(f.rows), f.offset, f.envelope, f.extent, tuple(f.shapes)
            )
            for f in native.frames
        ),
        pins=MappingProxyType(dict(native.pins)),
        objects=MappingProxyType(objects_of(native)),
        anchors=MappingProxyType(dict(native.anchors)),
        owners=MappingProxyType(dict(native.owners)),
        edges=MappingProxyType(dict(native.edges)),
        reaches=tuple(native.reaches),
        stepped=tuple(native.stepped),
        least=tuple(native.least),
        stated=tuple(native.stated),
        frame_gaps=tuple(native.frame_gaps),
        align=native.align,
        shapes=tuple(native.shapes),
    )


def objects_of(native: NativeRows) -> dict[str, Object]:
    """The objects of the rows' placement's ``native`` as the lowering's
    records (`Object`), by name: each row's bound, its rail, its contacts'
    supports and its boxes of one net's metal, as the placement names them
    (`NativeRow.obstacle`, `NativeContact.obstacle`, `NativeRow.metal`),
    with the row that holds it (``NativeRows.anchors``), its role there and
    its net, a contact's its metal's, and with the layers that it stands for
    and its spaces of its own (``NativeRows.object_layers``,
    ``object_spaces``)."""
    kinds: dict[str, tuple[Role, str]] = {}
    for r in native.rows:
        kinds[r.obstacle] = ("bound", "")
        if r.rail is not None:
            kinds[r.rail.obstacle] = ("rail", r.rail.shape.net)
        for c in r.contacts:
            kinds[c.obstacle] = ("support", c.shape.net)
        for name, net in r.metal:
            kinds[name] = ("metal", net)
    found: dict[str, Object] = {}
    for name, rect in native.objects.items():
        role, net = kinds.get(name, (None, ""))
        found[name] = Object(
            rect,
            tuple(native.object_layers.get(name, ())),
            native.object_spaces.get(name, {}),
            native.anchors.get(name, ""),
            role,
            net,
        )
    return found


def _drawn_graph(drawn: Drawn, snapshot: Snapshot) -> DrawnGraph:
    """What a request ``drawn`` drew on the rows of the caller's ``snapshot``,
    in the caller's own types: the drawing with the rows that it drew on
    (``DrawnGraph.native``), and what the caller applies to the layout with
    the snapshot (``Routed``, `Layout.apply`)."""
    return DrawnGraph(
        drawn.points,
        drawn.shapes,
        drawn.constraints,
        drawn.runs,
        drawn.access_bounds,
        snapshot.native_rows,
        drawn.orders,
        drawn.discovery,
        routed=Routed(
            snapshot,
            tuple(shape for _, shape in drawn.shapes),
            drawn.pins,
            drawn.to_edges,
            drawn.meeting,
            drawn.kept,
            drawn.cuts_kept,
            drawn.cuts_chosen,
            drawn.orders_chosen,
            drawn.vias_found,
            drawn.named_cuts,
            drawn.orders_found,
        ),
    )


def _failed(request: Request, error: ConstraintError) -> ConstraintError | None:
    """``error``, which a request of the lowering raised with plain values,
    its conflict and what the room's request reads of its failure
    (``orders``, ``crossings``), as ``lower``, their caller, raises it: with
    the room between the native rows that the constraints need, a function
    of that request (`RoomRequest`) called when the room is first asked for
    (`passes.room_of`), and where the request lets gaps widen (``widen``),
    led by what can't hold whatever the gaps (``whatever_the_gaps``). None
    where ``lower`` raises ``error`` as it is: where it has no conflict, the
    rows aren't native, or the lowering failed before it made its
    constraints, which ``crossings`` None says. The room's request holds the
    first request, whose inputs are copies (`request_of`), as the room is
    built later, after its caller may have changed or reused them."""
    native = request.placed.native_rows
    conflict, orders, crossings = error.conflict, error.orders, error.crossings
    if conflict is None or native is None or crossings is None:
        return None
    found = partial(
        passes.room_of,
        RoomRequest(request, conflict, tuple(orders), frozenset(crossings)),
    )
    failed = ConstraintError.of(conflict, found).with_traceback(error.__traceback__)
    failed.orders = orders
    failed.crossings = crossings
    if request.widen and native.any_free:
        failed = failed.whatever_the_gaps()
    return failed


def room(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None = None,
) -> Room | None:
    """The least gaps between the layout's native rows at which the
    constraints that lowering ``graph`` there would state hold, every row's
    order and x kept, each gap at least as placed and those that the layout
    pins held (see ``ConstraintError.room``), without solving them as
    placed; None where the rows aren't native, or they couldn't be found:
    the room that the lowering finds of the request (`passes.needed_room`)
    that this builds from ``snapshot`` and the arguments (`request_of`).
    Each set of gaps that the layout's statements hold equal (`Alike`) is
    held so: the gaps that a picture's declarations keep each other's
    images, so that the rows stand as their images do."""
    return passes.needed_room(request_of(snapshot, graph, pins, objects))
