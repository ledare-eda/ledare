"""The caller's side of the routing lowering (decisions/routing.md,
"The lowering is a pure function from data to data, ..."): `lower`, which
builds the lowering's requests from a snapshot of the layout (`request_of`,
its rows by `rows_of`), places the native rows again between the first
request and the drawing (``Snapshot.widened``), builds its own types from
what they drew (`DrawnGraph`, ``Routed``) and raises a failed lowering's
error with the room as a function of the room's request (`_failed`);
`apply_lowering`, which applies what it drew to the layout; and `room`.

Each request runs the lowering's program (`program:lower`,
routing/lowering/program/lower.rs) as a process of its own, as every caller
of the lowering runs it (lowering.md, "Lowering a request"): `first`,
`drawing`, `room_of` and `needed_room` each encode their request
(lowering.proto's `LoweringRequest`), hand it to the program on stdin
(`result_of`) and decode the result that it writes on stdout, raising a
failure of the class that the lowering raised, with its fields
(`messages.error_of_message`).
Within one unhooked native-row transaction, the drawing reuses a private
copy of the first request's encoding, validating every new drawing field.
Public entry, request-builder or encoder hooks keep their fresh conversion path.
Dispatch to a replaced entry discards reuse for the rest of the transaction,
even if the hook restores itself before forwarding to the original entry.
The program is Ledare's, a deterministic function of its request, run from
the runfiles, not block code, which runs no process (decisions/blocks.md,
"Strict scope, enforced by the build"). Where it writes no result, it
raises `ProgramError`, or OSError where the program's own I/O failed; a
request that the messages can't carry, which the program refuses as
malformed, whose message's enum can't hold a word of it or whose whole
number passes the 64 bits of its message, is refused in the messages' words
(`LayoutError`). The lowering's records and messages (routing/lowering)
import none of this module, layout.py, techniques.py or the rows'
placement.

The program solves at a build's limits unless its flags give others
(decisions/routing.md, "Budget the metric solve's work in CP-SAT's
deterministic time and its conflicts, ..."), never a field of a request,
and every result names the limits that it was solved at, which this side
surfaces on what it gives (`DrawnGraph.limits`) and raises (`limits_of`).
Nothing here gives the program a flag: `result_of` runs it on a request
alone, at a build's limits, and every function here that hands a request
to the program does so through `result_of`, or through a runner that its
caller gives (``run``, `lower_with`), which block code, that runs no
process, can't make give flags. A tool or a test raises a limit through the
drawing program's own flags (draw/draw_arguments.rs's `LIMITS`), which no
build's line carries, so that no build, and no block's code, can raise a
limit."""

from __future__ import annotations

import functools
import signal
import subprocess
from collections.abc import Callable, Mapping, Sequence
from contextvars import ContextVar
from dataclasses import dataclass, field, replace
from functools import partial
from pathlib import Path
from types import MappingProxyType

from google.protobuf.message import DecodeError
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout, Routed, Snapshot
from ledare.layout.routing.graph import AccessBound, Graph
from ledare.layout.routing.graph_messages import Unheld
from ledare.layout.routing.lowering import lowering_pb2, messages
from ledare.layout.routing.lowering.metric import (
    ConstraintError,
    Room,
    name_limits,
    named_like,
)
from ledare.layout.routing.lowering.metric import limits_of as limits_of
from ledare.layout.routing.lowering.request import (
    Circuit,
    Drawing,
    Placed,
    Request,
    RoomRequest,
    Rule,
)
from ledare.layout.routing.lowering.results import (
    Choices,
    DecidedLevels,
    Decision,
    Discovery,
    Drawn,
    Limits,
    Objective,
    Work,
)
from ledare.layout.routing.lowering.rows import (
    Contact,
    Frame,
    Object,
    Role,
    Row,
    Rows,
)
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.rows.native import NativeContact, NativeRows
from ledare.pdk import pdk_pb2

# The rule by which the requests that this side builds complete the orders
# that the graph leaves open (`Request.completion`): the IR's.
# framework_tests's soundness test lowers the blocks' layouts under the
# rule reversed by patching it here (`unittest.mock.patch.object`), on the
# caller's side, so that the lowering reads its request alone.
RULE: Rule = "rule"

# The lowering's program, by its place in the runfiles.
_PROGRAM = "_main/ledare/layout/routing/lowering/program/lower"

# The program's exit statuses where it wrote no result: a request that it
# refuses as malformed, and its own I/O that failed (lower.rs).
_MALFORMED = 1
_IO = 4

# How a request reaches the lowering's program and its result comes back:
# `result_of`, at a build's limits, or a runner that a caller gives
# (`lower_with`).
Run = Callable[[lowering_pb2.LoweringRequest], lowering_pb2.Result]


@dataclass
class _FirstEncoding:
    """One transaction's owned request and private first-message copy."""

    request: Request
    message: lowering_pb2.Request | None = None
    reusable: bool = True


_ENCODING: ContextVar[_FirstEncoding | None] = ContextVar(
    "routing_first_encoding", default=None
)

# What the program says before a malformed request's refusal, its request
# read from stdin.
_REFUSES = "lower: - is malformed: "


class ProgramError(RuntimeError):
    """The lowering's program ended without a result, which a bug's panic
    (exit 3, with its message), a wrong command line (2), an exit status
    that it doesn't give or a signal, as an abort of the solver's, makes;
    or it wrote what is no result: bytes that don't decode, a result that
    its messages refuse or of no kind, or one of another kind than its
    request asks."""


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
    # The limits that its requests were solved at, which their results name:
    # a build's, but where a caller's runner asked for others; None
    # only where no lowering made it, as a test's own. They are of the
    # solve, not of what it drew, so two drawings alike compare equal
    # whatever their limits.
    limits: Limits | None = field(default=None, kw_only=True, compare=False)
    # Its objective's levels at what it drew (`Objective`), each as
    # decisions/routing.md defines it ("The lowering's objective is
    # lexicographic: ..."); none counted where no lowering made it, as a
    # test's own.
    objective: Objective = field(default_factory=Objective, kw_only=True)
    # Its decide pass's levels of the objective at that pass's point, the
    # wire length and the bounded edges' reach (`DecidedLevels`), which its
    # own are meant to be; None where nothing was open and the decide pass
    # drew, or where no lowering made it, as a test's own. Of the solve, not
    # of what it drew, so two drawings alike compare equal whatever they
    # are, as a lowering with every choice stated decides nothing and draws
    # the same.
    decided: DecidedLevels | None = field(default=None, kw_only=True, compare=False)
    # Its decide pass's point of each node, by name, as `points` gives its
    # own, which it draws (docs/proposals/done/lowering_objective.md, "The
    # invariant"); none where nothing was open and the decide pass drew, or
    # where no lowering made it. Of the solve, as `decided` is.
    decided_points: tuple[tuple[str, int, int], ...] = field(
        default=(), kw_only=True, compare=False
    )
    # The CP-SAT work of the passes that drew it, the first request's
    # before the drawing request's (`Work`): of the solve, not of what it
    # drew, so two drawings alike compare equal whatever their work, as a
    # lowering with its choices stated spends otherwise and draws the same.
    work: Work = field(default_factory=Work, kw_only=True, compare=False)
    # Each open choice's value as it drew it, by the graph's and the rows'
    # names (`Choices`), for a client to pin by the statement that
    # lowering.md gives for its kind ("The lowering's choices and their
    # statements"); none where no lowering made it, as a test's own.
    choices: Choices = field(default_factory=Choices, kw_only=True)
    # The rooms of the end pads that it kept, each with its via, which it
    # drew none of (decisions/routing.md, "The lowering keeps the
    # room of the end pad ..."): G13 draws the pads, in `Layout.finish`.
    end_rooms: tuple[tuple[str, Shape], ...] = field(default=(), kw_only=True)
    # The raw lowering `Drawn` record that produced this `DrawnGraph`, kept
    # without affecting equality so tooling (such as `layout_view`) can
    # serialize it without running the lowering a second time.
    drawn: Drawn | None = field(default=None, kw_only=True, compare=False, repr=False)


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
    lowerings, or reads one before applying it, does itself. At a build's
    limits, as ``lower`` lowers. A lowering that fails leaves the layout as
    it was given, its statements, its rows, its shapes and its records; a
    step that writes more than the lowering, as a stick diagram's drawing,
    draws all of it on a copy of the layout (``Layout.transaction``)."""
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
    coordinates, the first request's (`first`),
    under the objective of decisions/routing.md ("The lowering's
    objective is lexicographic: ..."), each set of gaps that the layout's
    statements hold equal (`Alike`) held so, as the drawing step states
    those that a diagram's symmetry statements keep each other's images.
    Where the solve puts the rows elsewhere than they stand, the first request returns its
    decision, and ``lower``, the caller's side, places the rows again where
    the solve put them, on its snapshot, not in the layout
    (``Snapshot.widened``), and asks the drawing request (`drawing`)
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
    of its own (`room_of`), found when it is first asked for: the
    failed lowering with what its failure found, from which it builds again,
    without a solve, the constraints that it reads. Where frames of rows
    stand side by side (``Layout.place_frames``), the gaps between the
    frames and between each frame's rows that the layout lets widen are the
    one solve's too, with the frames' offsets across (decisions/
    routing.md, "Frames side by side are placed in the one solve,
    ..."): what moves with a row moves across with its frame, every row's x
    kept within its frame, and the room gives the gaps between the frames
    beside each frame's rows'; the room holds each set of gaps that the
    statements hold equal so.

    It solves at a build's limits, which the result names
    (``DrawnGraph.limits``), and so does a failure that it raises
    (`limits_of`).
    """
    return lower_with(snapshot, graph, pins, objects, widen=widen, run=None)


def lower_with(
    snapshot: Snapshot,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None = None,
    *,
    run: Run | None,
    widen: bool = True,
) -> DrawnGraph:
    """`lower`, each of its requests, the room's among them, handed to the
    program by ``run``, by `result_of` where None."""
    reuse = _entries_unchanged()
    request = request_of(snapshot, graph, pins, objects, widen=widen)
    token = _ENCODING.set(
        _FirstEncoding(request)
        if request.placed.native_rows is not None and reuse
        else None
    )
    try:
        _discard_hooked_encoding()
        found = first(request, run)
        if isinstance(found, Drawn):
            return _drawn_graph(found, snapshot)
        _discard_hooked_encoding()
        # The rows placed again where the solve put them, on the snapshot,
        # by the caller, as the rows' placement is the caller's; the drawing
        # request draws on them.
        placed = snapshot.widened(found.gaps, found.apart)
        to_draw = _drawing_of(request, found, placed)
        _discard_hooked_encoding()
        drawn = drawing(to_draw, run)
        return _drawn_graph(drawn, placed)
    except ConstraintError as error:
        failed = _failed(request, error, run)
        if failed is None:
            raise
        raise failed from None
    finally:
        _ENCODING.reset(token)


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
    (decisions/routing.md, "The lowering is a pure function from
    data to data, ..."); and the completion's rule, this module's (`RULE`).
    Of a subcell's own drawing (`Snapshot.ports`), the module's ports are the
    part's, the nets that cross its cut, which its exports may pin, at no
    edge of the block's; its netlist and intents stay whole, as the pairs'
    checks read the whole circuit; and the request says that it is a cut's
    (`Circuit.cut`), whose statement of the same metal may name part of a
    matched group."""
    rules = pdk_pb2.Pdk()
    rules.CopyFrom(snapshot.pdk.descriptor)
    module = circuit_pb2.Module()
    module.CopyFrom(snapshot.schematic.module)
    edges = dict(snapshot.schematic.edges)
    if snapshot.ports is not None:
        ports = {p.name: p for p in snapshot.schematic.module.ports}
        del module.ports[:]
        for name in snapshot.ports:
            port = module.ports.add()
            if name in ports:
                port.CopyFrom(ports[name])
                port.ClearField("edge")
            else:
                port.name = name
        edges = {}
    return Request(
        rules=rules,
        circuit=Circuit(
            snapshot.schematic.name,
            module,
            MappingProxyType(edges),
            snapshot.ports is not None,
        ),
        stated=tuple(snapshot.stated),
        placed=Placed(
            shapes=tuple(snapshot.shapes),
            extent=snapshot.extent,
            abutting=frozenset(snapshot.abutting),
            pin_positions=MappingProxyType(dict(snapshot.pin_positions)),
            # Only `Layout.resistors`, since deleted, drew matched terminals
            # of its own; the native rows carry theirs (`native_rows`), and
            # the request's field is left for the lowering's change that
            # removes it.
            matched_terminals=frozenset(),
            frozen=snapshot.frozen,
            native_rows=None
            if snapshot.native_rows is None
            else rows_of(snapshot.native_rows, snapshot.cell_shapes()),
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
        rows_of(placed.native_rows, placed.cell_shapes()),
        tuple(placed.shapes),
        placed.extent,
    )


def rows_of(native: NativeRows, cells: Sequence[tuple[Shape, str]] = ()) -> Rows:
    """The lowering's own rows (`Rows`) from the rows' placement's
    ``native``: each field that the lowering reads, as values that hold
    nothing of ``native``'s, its mappings read-only copies, its sequences
    tuples of frozen values (the placement's plans and declarations, which
    the caller may change, stay behind). ``cells`` are the shapes of the
    cells that its rows of cells placed, each with its row
    (`Snapshot.cell_shapes`), which the placement leaves out of its own:
    they join the rows' shapes, each owned by its row, so that the
    lowering moves a cell's metal with its pins wherever a pass moves the
    rows. The records of the blocks that the rows of cells place, their
    matched groups and channels, are frozen values, taken as they are."""
    owners = dict(native.owners)
    for shape, row in cells:
        owners.setdefault(shape, row)

    def contact(c: NativeContact) -> Contact:
        return Contact(
            c.name, c.shape, c.region, c.kind, c.up, c.matched, c.upright, c.no_cuts
        )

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
        owners=MappingProxyType(owners),
        edges=MappingProxyType(dict(native.edges)),
        reaches=tuple(native.reaches),
        stepped=tuple(native.stepped),
        least=tuple(native.least),
        stated=tuple(native.stated),
        frame_gaps=tuple(native.frame_gaps),
        align=native.align,
        shapes=(*native.shapes, *(s for s, _ in cells)),
        matched_groups=native.matched_groups,
        placed_channels=native.placed_channels,
    )


def objects_of(native: NativeRows) -> dict[str, Object]:
    """The objects of the rows' placement's ``native`` as the lowering's
    records (`Object`), by name: each row's bound, its rail, its contacts'
    supports and its boxes of one net's metal, as the placement names them
    (`NativeRow.obstacle`, `NativeContact.obstacle`, `NativeRow.metal`),
    with the row that holds it (``NativeRows.anchors``), its role there and
    its net, a contact's its metal's, and with the layers that it stands for
    and its spaces of its own (``NativeRows.object_layers``,
    ``object_spaces``), or none (``NativeRows.no_layers``), and of a row of
    cells' bound the seam's spaces between layers and its cells' boxes
    (``object_crosses``, ``object_cells``)."""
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
            name in native.no_layers,
            native.object_crosses.get(name, ()),
            native.object_cells.get(name, ()),
        )
    return found


def _drawn_graph(drawn: Drawn, snapshot: Snapshot) -> DrawnGraph:
    """What a request ``drawn`` drew on the rows of the caller's ``snapshot``,
    in the caller's own types: the drawing with the rows that it drew on
    (``DrawnGraph.native``), at the limits that its result named, with its
    objective's levels and its decide pass's, its passes' work and its
    choices' values, and what the caller applies to the layout with the
    snapshot (``Routed``, `Layout.apply`), its choices' values among it."""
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
            drawn.vias_found,
            drawn.named_cuts,
            drawn.orders_found,
            choices=drawn.choices,
            end_rooms=tuple(shape for _, shape in drawn.end_rooms),
        ),
        limits=drawn.limits,
        objective=drawn.objective,
        decided=drawn.decided,
        decided_points=drawn.decided_points,
        work=drawn.work,
        choices=drawn.choices,
        end_rooms=drawn.end_rooms,
        drawn=drawn,
    )


def _failed(
    request: Request, error: ConstraintError, run: Run | None
) -> ConstraintError | None:
    """``error``, which a request of the lowering that ``run`` handed the
    program raised with plain values, its conflict and what the room's
    request reads of its failure (``orders``, ``crossings``), as ``lower``,
    their caller, raises it: with the room between the native rows that the
    constraints need, a function of that request (`RoomRequest`), handed
    the program by the same ``run``, so at the same limits, called when the
    room is first asked for (`room_of`), and where the request lets gaps
    widen (``widen``), led by what can't hold whatever the gaps
    (``whatever_the_gaps``), naming the limits that ``error``'s result named
    (`limits_of`). None where ``lower`` raises ``error`` as it is: where it
    has no conflict, the rows aren't native, or the lowering failed before
    it made its constraints, which ``crossings`` None says. The room's
    request holds the first request, whose inputs are copies
    (`request_of`), as the room is built later, after its caller may have
    changed or reused them."""
    native = request.placed.native_rows
    conflict, orders, crossings = error.conflict, error.orders, error.crossings
    if conflict is None or native is None or crossings is None:
        return None
    found = partial(
        room_of,
        RoomRequest(request, conflict, tuple(orders), frozenset(crossings)),
        run,
    )
    failed = ConstraintError.of(conflict, found).with_traceback(error.__traceback__)
    failed.orders = orders
    failed.crossings = crossings
    failed = named_like(failed, error)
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
    the room that the lowering finds of the request (`needed_room`)
    that this builds from ``snapshot`` and the arguments (`request_of`).
    Each set of gaps that the layout's statements hold equal (`Alike`) is
    held so: the gaps that a picture's declarations keep each other's
    images, so that the rows stand as their images do."""
    return needed_room(request_of(snapshot, graph, pins, objects))


def first(request: Request, run: Run | None = None) -> Drawn | Decision:
    """What the program gives of the first ``request`` (a
    `LoweringRequest`'s ``first``), handed it by ``run``, by `result_of`
    where None: what it drew, with the limits that its result names
    (``Drawn.limits``), or its decision where the solve moves the native
    rows; its failure raised."""
    message = lowering_pb2.LoweringRequest(
        first=_held(lambda: messages.message_of(request))
    )
    current = _ENCODING.get()
    if (
        current is not None
        and current.reusable
        and current.request is request
        and _entries_unchanged()
    ):
        # The runner may mutate its message. Retain a private copy of what
        # the normal first encoder read, before handing the runner anything.
        current.message = lowering_pb2.Request()
        current.message.CopyFrom(message.first)
    found = _lowered(message, run)
    if not isinstance(found, (Drawn, Decision)):
        raise ProgramError(f"the first request gave {_kind(found)}")
    return found


def drawing(request: Drawing, run: Run | None = None) -> Drawn:
    """What the program draws of the drawing ``request`` (``drawing``),
    handed it by ``run``, by `result_of` where None, with the limits that
    its result names (``Drawn.limits``); its failure raised."""
    current = _ENCODING.get()
    saved = None if current is None else current.message
    if (
        current is not None
        and current.reusable
        and current.request is request.first
        and saved is not None
        and _entries_unchanged()
    ):
        encoded = _held(lambda: messages.drawing_with_first(request, saved))
    else:
        encoded = _held(lambda: messages.message_of(request))
    message = lowering_pb2.LoweringRequest(drawing=encoded)
    found = _lowered(message, run)
    if not isinstance(found, Drawn):
        raise ProgramError(f"the drawing request gave {_kind(found)}")
    return found


_FIRST = first
_DRAWING = drawing
_REQUEST_OF = request_of
_MESSAGE_OF = messages.message_of


def _entries_unchanged() -> bool:
    # Public hooks may replace or mutate the domain request, or skip its
    # first encoding. Keep their fresh conversion path, including when a
    # hook is installed between stages. The builder must own the request.
    return (
        first is _FIRST
        and drawing is _DRAWING
        and request_of is _REQUEST_OF
        and messages.message_of is _MESSAGE_OF
    )


def _discard_hooked_encoding() -> None:
    """Disable reuse before handing a request to a replaced public entry.

    A hook may restore itself before forwarding, or across a nested lowering.
    Mark the retained state itself so a previously copied context also sees
    the invalidation, and original first cannot repopulate it. Check before
    dispatch and around drawing construction, whose callbacks may install or
    restore an entry too.
    """
    current = _ENCODING.get()
    if current is not None and current.reusable and not _entries_unchanged():
        current.reusable = False
        current.message = None


def room_of(request: RoomRequest, run: Run | None = None) -> Room | None:
    """The room of the failed lowering that ``request`` holds, as the
    program finds it (``room``), handed it by ``run``, by `result_of` where
    None, or None; its failure raised."""
    message = lowering_pb2.LoweringRequest(
        room=_held(lambda: messages.message_of(request))
    )
    return _room(_lowered(message, run))


def needed_room(request: Request, run: Run | None = None) -> Room | None:
    """The room that the first ``request`` needs, as the program finds it
    (``needed_room``), handed it by ``run``, by `result_of` where None, or
    None; its failure raised."""
    message = lowering_pb2.LoweringRequest(
        needed_room=_held(lambda: messages.message_of(request))
    )
    return _room(_lowered(message, run))


def _held[M](encode: Callable[[], M]) -> M:
    """A request as its message, which ``encode`` makes: refused, as a
    request that the messages can't carry, where its message's enum can't
    hold a word of it (`graph_messages.Unheld`), a LayoutError in the
    message's words, as the program refuses a malformed request
    (`result_of`). A whole number past the 64 bits of its message, or a
    str that doesn't encode to UTF-8, is the encoding's own LayoutError
    (`graph_messages.held`); any other error of the encoding's escapes as it
    is."""
    try:
        return encode()
    except Unheld as error:
        raise LayoutError(str(error)) from None


def result_of(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
    """The program's result of ``request``, run as a process of its own,
    the request on its stdin and the result on its stdout, given no flag,
    so at a build's limits (`result_of_ran`)."""
    ran = subprocess.run(
        [program(), "-", "-"],
        input=request.SerializeToString(),
        capture_output=True,
        check=False,
    )
    return result_of_ran(ran)


def result_of_ran(ran: subprocess.CompletedProcess[bytes]) -> lowering_pb2.Result:
    """The program's result as its run, ``ran``, ended: its stdout. Where
    it wrote none: a request that it refused as malformed is a LayoutError
    in its words; its own I/O that failed, an OSError; anything else, a
    bug's panic among them, a ProgramError with what it said, as a wrong
    command line (exit 2). Bytes that don't decode as a result are a
    ProgramError too."""
    said = ran.stderr.decode(errors="replace").removesuffix("\n")
    if ran.returncode < 0:
        raise ProgramError(
            f"the lowering was stopped by {_signal(-ran.returncode)}: {said}"
        )
    # Its refusal is its last line, after any that OR-Tools writes where it
    # finds itself in a test.
    last = said.rpartition("\n")[2]
    if ran.returncode == _MALFORMED and last.startswith(_REFUSES):
        raise LayoutError(last.removeprefix(_REFUSES))
    if ran.returncode == _IO:
        raise OSError(said)
    if ran.returncode:
        raise ProgramError(said or f"the lowering exited {ran.returncode}")
    try:
        return lowering_pb2.Result.FromString(ran.stdout)
    except DecodeError as error:
        raise ProgramError(
            f"the lowering wrote a result that doesn't decode: {error}"
        ) from None


def program() -> str:
    """The lowering's program's path, in the runfiles."""
    return _program()


@functools.cache
def _program() -> str:
    """The lowering's program in the runfiles."""
    files = runfiles.Create()
    path = files.Rlocation(_PROGRAM) if files is not None else None
    if path is None or not Path(path).exists():
        raise ProgramError(
            f"the lowering's program ({_PROGRAM}) is not in the runfiles; "
            "depend on //ledare/layout/routing"
        )
    return path


def _signal(number: int) -> str:
    """The signal's name, or its number where it has none."""
    try:
        return signal.Signals(number).name
    except ValueError:
        return f"signal {number}"


def _lowered(
    request: lowering_pb2.LoweringRequest, run: Run | None
) -> Drawn | Decision | Room | None:
    """What the program's result of ``request``, handed it by ``run``, by
    `result_of` where None, holds, a drawing with the limits that the result
    names (``Drawn.limits``), its failure raised as the lowering raised it,
    naming them (`limits_of`); a ProgramError where the result is none that
    its messages hold, which the conversion refuses or of no kind, or one
    that names no limits."""
    # `result_of` looked up as it is called, as a test or a recorder of the
    # requests stands in for it there (recording.py).
    result = (run or result_of)(request)
    which = result.WhichOneof("result")
    found: Drawn | Decision | Room | None = None
    failure: ValueError | None = None
    # Read in the message's order, as the messages refuse the first that
    # they meet: what the result holds, then its limits.
    try:
        if which == "drawn":
            found = messages.drawn_of_message(result.drawn)
        elif which == "decision":
            found = messages.decision_of_message(result.decision)
        elif which == "room":
            found = messages.room_of_message(result.room)
        elif which == "failure":
            failure = messages.error_of_message(result.failure)
        elif which != "no_room":
            raise ProgramError("the lowering wrote a result of no kind")
        named = messages.result_limits(result)
    except ValueError as error:
        raise ProgramError(
            f"the lowering wrote a result that its messages refuse: {error}"
        ) from None
    if failure is not None:
        # The lowering's own failure, of its own class, apart from what the
        # program's result can't hold, naming the limits that it met it at.
        name_limits(failure, named)
        raise failure
    if isinstance(found, Drawn):
        return replace(found, limits=named)
    return found


def _room(found: Drawn | Decision | Room | None) -> Room | None:
    if found is not None and not isinstance(found, Room):
        raise ProgramError(f"the room's request gave {_kind(found)}")
    return found


def _kind(found: Drawn | Decision | Room | None) -> str:
    return "no room" if found is None else f"a {type(found).__name__}"
