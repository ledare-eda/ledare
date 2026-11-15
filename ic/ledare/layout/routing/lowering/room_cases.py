"""Write what the Python's lowering gives on the cases of room_of_test.py,
which the crate `passes`' tests hold the Rust's to (passes_tests.rs's
`room_cases`): the room of a failed lowering of the rows at their least,
the request of it built with the failure's orders and crossings and with
the layout's statements of orders in place of the graph's, the room that
it needs, the room of a stated order that the completion holds, and the
room's build of the rows with the completed order, and a conflict of the
rows' offsets alone, of a row named y and of one named otherwise, which
finds no room. Each request is built as room_of_test.py builds it, through
`Layout` and `lowered.request_of`, on the PDK that its case names. Then the
rooms that the pictures' drawings ask for, as the lowering's recording keeps
them: frames side by side, their room where a gap between them is too
narrow and the room that they need as placed (frames_test.py's), and rows
each the image of its own whose solve narrows its conflict
(tracing_test.py's).

Each case is a line: its name, the request's kind, the request as its
message's bytes in hex, then the Python's result as its message's bytes
in hex, or "bug" and the exception's class, and the count and the SHA-256
of its trace's events, one after another, each as the Rust program writes
it, as passes_tests.rs reads them.

Usage: room_cases <out.txt>"""

from __future__ import annotations

import hashlib
import sys
from collections.abc import Callable, Sequence
from dataclasses import replace

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Gap,
    Layout,
    NativeRows,
    auto,
    order,
    row,
    single_cuts,
    tap,
)
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowered import objects_of
from ic.ledare.layout.routing.lowering import (
    least_gaps,
    lower,
    lowering_pb2,
    messages,
    passes,
    recording,
    trace_pb2,
    tracing,
)
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.routing.lowering.open_orders import stated_orders
from ic.ledare.layout.routing.lowering.request import Request, RoomRequest
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import draw, expand, mirror_y, parse
from ic.ledare.layout.routing.pictures.frame_cases import CASES as FRAMES
from ic.ledare.layout.routing.pictures.frame_cases import PLACES
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import CommonCentroid
from ic.ledare.schematic.schematic import Netlist, ground, inout

# room_of_test.py's: x's m2 track w, 4 um wide, between two pins beyond the
# rows, which an order holds between the upper row and the lower, whose gap
# the rows pin at its least: too narrow for it.
GRAPH = core.Graph(
    (core.Pin("w0", "w0"), core.Pin("w1", "w1")),
    (core.Segment("w", "m2", "w0", "w1", "right"),),
    orders=(SpatialOrder("top_to_bottom", ("row.upper", "w", "row.lower")),),
    widths=(core.Width("wide", ("x",), 4000, ("m2",)),),
)
PINS = {
    "w0": Shape("m2", Rect(-12000, -8000, -8000, 12000), "x"),
    "w1": Shape("m2", Rect(8000, -8000, 12000, 12000), "x"),
}
# GRAPH without its order, which the layout states in its place.
UNORDERED = core.Graph(GRAPH.nodes, GRAPH.segments, widths=GRAPH.widths)
STATED = (
    order("w", "row.upper", "below"),
    order("w", "row.lower", "above"),
)
# x's m2 wire w from a's pin to the via n, and y's via v at v0, which the
# layout states w below on m2, and x's m3 track wide, 3 um wide, between
# the upper row and the lower, too narrow for it at their least.
HELD = core.Graph(
    (
        core.Pin("a", "a"),
        core.Pin("n0", "n0"),
        core.Via("n", "m1", "m2", "n0"),
        core.Pin("v0", "v0"),
        core.Via("v", "m1", "m2", "v0"),
        core.Pin("wide0", "wide0"),
        core.Pin("wide1", "wide1"),
    ),
    (
        core.Segment("w", "m2", "a", "n", "right"),
        core.Segment("wide", "m3", "wide0", "wide1", "right"),
    ),
    orders=(SpatialOrder("top_to_bottom", ("row.upper", "wide", "row.lower")),),
    widths=(core.Width("wide", ("x",), 3000, ("m3",)),),
)
HELD_PINS = {
    "a": Shape("m2", Rect(-2500, -10080, -1500, -9920), "x"),
    "n0": Shape("m2", Rect(3500, -10500, 4500, -9500), "x"),
    "v0": Shape("m2", Rect(-160, -9860, 160, -9540), "y"),
    "wide0": Shape("m3", Rect(-12000, -8000, -8000, 12000), "x"),
    "wide1": Shape("m3", Rect(8000, -8000, 12000, 12000), "x"),
}
HELD_STATED = (
    single_cuts(("x", "y"), why="the test's subject is the room, not the cuts"),
    order("w", "v", "below", layers="m2"),
)


def _placed(
    gaps: Sequence[Gap] = (0, 0),
    pdk_name: str = "gf180mcuD",
    upper: str = "upper",
) -> tuple[Layout, NativeRows]:
    """M1 above M2, each a diode of two fingers, and vss's tap, on
    ``pdk_name``, every gap at ``gaps``, pinned at its least by default
    (room_of_test.py's `_placed`)."""
    pdk = pdks.load(pdk_name)
    device = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="y", g="y", s="vss", b="vss")
    block = netlist.build("rows", [inout("x"), inout("y"), ground("vss")])
    layout = Layout(block, pdk)
    native = layout.place_rows(
        row("M1", name=upper, sd="down"),
        row("M2", name="lower", sd="up"),
        tap("vss", name="vss"),
        gaps=list(gaps),
    )
    return layout, native


def _failure(request: Request) -> ConstraintError:
    """The first request's failure."""
    try:
        passes.first(request)
    except ConstraintError as error:
        return error
    raise AssertionError("the first request holds")


def _line(name: str, kind: str, message: lowering_pb2.LoweringRequest) -> str:
    """The case's line: the request, and what the Python's program gives of
    it, with its trace's events."""
    events = []
    with tracing.recording() as traces:
        try:
            result = lower.lowered(message).SerializeToString().hex()
        except Exception as error:  # noqa: BLE001 - a bug's, kept as one.
            result = f"bug:{type(error).__name__}"
        events = [e for t in traces for e in t.events]
    digest = hashlib.sha256()
    for e in events:
        digest.update(_as_the_rust_writes(e).SerializeToString())
    return (
        f"{name} {kind} {message.SerializeToString().hex()} {result} "
        f"{len(events)} {digest.hexdigest()}"
    )


def _as_the_rust_writes(event: trace_pb2.Event) -> trace_pb2.Event:
    """``event`` as the Rust program writes it: a metric call's failure of
    a conflict, of no kind held, without its message, which the failures'
    formatter renders from its fields (traces.rs; compare.py renders the
    Rust's before it compares)."""
    kind = event.WhichOneof("kind")
    if kind not in ("solve", "minimum", "anchored", "conflict"):
        return event
    call = getattr(event, kind)
    failure = call.failure
    if not (
        call.WhichOneof("result") == "failure"
        and failure.kind == trace_pb2.Failure.CONSTRAINT
        and failure.HasField("conflict")
        and not failure.held
    ):
        return event
    copied = trace_pb2.Event()
    copied.CopyFrom(event)
    getattr(copied, kind).failure.ClearField("message")
    return copied


def _room(request: Request, error: ConstraintError) -> lowering_pb2.LoweringRequest:
    assert error.conflict is not None and error.crossings is not None
    room = RoomRequest(request, error.conflict, error.orders, error.crossings)
    return lowering_pb2.LoweringRequest(room=messages.message_of(room))


def _recorded(name: str, flow: Callable[[], None]) -> list[str]:
    """The lines of the rooms that ``flow``'s lowerings ask for, each named
    ``name`` and its place among the requests that they make."""
    with recording.recording() as kept:
        flow()
    return [
        _line(f"{name}.{i}", kind, message)
        for i, message in enumerate(kept)
        if (kind := message.WhichOneof("request")) in ("room", "needed_room")
    ]


# frames_test.py's: O's via right of WIDE's second stage's ground rail, as
# its picture draws it.
RIGHT_OF_THE_RAIL = tuple(
    order(rail, "via.O+9.rz+1", "left of", layers="m1")
    for rail in ("native.ground2.rail", "ground2.landing")
)


def _frames_room() -> None:
    """WIDE's second gap between frames pinned at 0, too narrow for O's via
    (frames_test.py's `test_the_error_gives_the_room_between_the_frames`),
    drawn, which fails and asks for its room."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(FRAMES["wide"].block(pdk), pdk)
    layout.state(*RIGHT_OF_THE_RAIL)
    native = PLACES["wide"](layout, [2260, 0])
    picture = parse(FRAMES["wide"].texts["gf180mcuD"])
    try:
        draw(layout, expand(picture, native, name="wide"), native)
    except ConstraintError:
        return
    raise AssertionError("the frames drew")


def _frames_needed() -> None:
    """The room that WIDE's frames need as placed (frames_test.py's
    `test_a_frames_room_holds_gaps_of_a_frame_equal`)."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(FRAMES["wide"].block(pdk), pdk)
    native = FRAMES["wide"].place(layout)
    expansion = expand(parse(FRAMES["wide"].texts["gf180mcuD"]), native, name="wide")
    lowered.room(layout.snapshot(), expansion.graph, native.pins, objects_of(native))


# tracing_test.py's (image_gaps_test.py's) rows, each the image of its own,
# a to b's gap free and its image's, c to d, pinned where a to b's two
# tracks can't fit: its solve finds the rows infeasible and narrows them to
# a conflict.
IMAGE_GAPS = """
a       [                               ]          # M1 M1 M1 M1
           o1.sd↓ ━━━━━━━━━━━━━━ o1.sd↓ •━━━━━━•
           vss.sd↓ ━━━━━━━━━━━━ vss.sd↓        ║
b       [                               ]      ║   # M2 M2 M2 M2
vss     [───────────── vss ─────────────]      ║
c       [                               ]      ║   # M2 M2 M2 M2
                                               ║
           o1.sd↑ ━━━━━━━━━━━━━━ o1.sd↑ •━━━━━━•
d       [                               ]          # M1 M1 M1 M1
"""


def _image_gaps() -> None:
    """tracing_test.py's pair on sky130A, c to d pinned at 600 nm, drawn,
    which fails and asks for its room."""
    pdk = pdks.load("sky130A")
    devices = pdk.device_class("core")
    device = devices.nmos(w=units.um(8), l=devices.min_length_nm, fingers=8)
    netlist = Netlist()
    netlist.add("M1", device, d="o1", g="i", s="vss", b="vss")
    netlist.add("M2", device, d="o2", g="i", s="vss", b="vss")
    netlist.add_intents(CommonCentroid(members=("M1", "M2")))
    block = netlist.build(
        "image_gaps", [inout("o1"), inout("o2"), inout("i"), ground("vss")]
    )
    layout = Layout(block, pdk)
    native = layout.place_rows(
        row("M1 M1 M1 M1", name="a", sd="down"),
        row("M2 M2 M2 M2", name="b", sd="up"),
        tap("vss", name="vss"),
        row("M2 M2 M2 M2", name="c", sd="down"),
        row("M1 M1 M1 M1", name="d", sd="up"),
        gaps=(auto, auto, auto, 600),
    )
    symmetry = (mirror_y(a="d", b="c", within=("a", "d")),)
    expansion = expand(parse(IMAGE_GAPS), native, name="image_gaps", symmetry=symmetry)
    try:
        draw(layout, expansion, native)
    except ConstraintError:
        return
    raise AssertionError("the image gaps drew")


def main(argv: list[str]) -> None:
    (out,) = argv
    lines: list[str] = []
    # The rows at their least: the first request's failure, its room, and
    # the room that the request needs.
    layout, native = _placed()
    request = lowered.request_of(
        layout.snapshot(), GRAPH, PINS, objects_of(native), widen=False
    )
    error = _failure(request)
    lines.append(_line("narrow", "room", _room(request, error)))
    needed = lowering_pb2.LoweringRequest(needed_room=messages.message_of(request))
    lines.append(_line("narrow", "needed_room", needed))
    # The layout's statements of orders in place of the graph's.
    layout, native = _placed()
    layout.state(*STATED)
    request = lowered.request_of(
        layout.snapshot(), UNORDERED, PINS, objects_of(native), widen=False
    )
    lines.append(_line("stated", "room", _room(request, _failure(request))))
    # A stated order that the completion holds, on sky130A, and the room of
    # the rows built again with the completed order, as the draw pass that
    # holds at the room's gaps completed it.
    layout, native = _placed(pdk_name="sky130A")
    layout.state(*HELD_STATED)
    request = lowered.request_of(
        layout.snapshot(), HELD, HELD_PINS, objects_of(native), widen=False
    )
    error = _failure(request)
    lines.append(_line("held", "room", _room(request, error)))
    assert error.conflict is not None and error.crossings is not None
    room = passes.room_of(
        RoomRequest(request, error.conflict, error.orders, error.crossings)
    )
    assert room is not None and room.gaps is not None
    at, placed = _placed(tuple(g.least for g in room.gaps), "sky130A")
    at.state(*HELD_STATED)
    drawn = lowered.lower(
        at.snapshot(), HELD, HELD_PINS, objects_of(placed), widen=False
    )
    completed = tuple(o for o in drawn.orders if set(o.items) == {"w", "v"})
    stated, _ = stated_orders(request, HELD, request.objects or {})
    built = replace(
        request,
        graph=core.Graph(
            stated.nodes,
            stated.segments,
            (*stated.orders, *completed),
            widths=stated.widths,
        ),
    )
    made = passes._built(
        built,
        built.graph,
        built.pins,
        built.objects,
        (),
        frozenset(),
        tech=Tech(Pdk(built.rules)),
    )
    assert made is not None and built.placed.native_rows is not None
    found = least_gaps.lowest_room(*made, built.placed.native_rows)
    result = (
        "none"
        if found is None
        else lowering_pb2.Result(room=messages.message_of(found))
        .SerializeToString()
        .hex()
    )
    message = lowering_pb2.LoweringRequest(first=messages.message_of(built))
    lines.append(
        f"held_completed built {message.SerializeToString().hex()} {result} 0 -"
    )
    # A conflict of the rows' offsets alone: the lower row's bound ordered
    # above the upper row's, every gap free, of a row named upper and of
    # one named y.
    for upper in ("upper", "y"):
        layout, native = _placed((auto, auto), upper=upper)
        graph = core.Graph(
            GRAPH.nodes,
            GRAPH.segments,
            orders=(
                SpatialOrder(
                    "top_to_bottom", ("row.lower", "row." + upper), name="crossed"
                ),
            ),
        )
        request = lowered.request_of(layout.snapshot(), graph, PINS, objects_of(native))
        error = _failure(request)
        assert error.conflict is not None
        room = RoomRequest(request, error.conflict, error.orders, frozenset())
        message = lowering_pb2.LoweringRequest(room=messages.message_of(room))
        lines.append(_line(f"crossed_{upper}", "room", message))
    # The rooms that the pictures' drawings ask for: frames side by side,
    # their room where a gap between them is too narrow and the room that
    # they need as placed, and rows each the image of its own whose solve
    # narrows its conflict.
    lines += _recorded("frames", _frames_room)
    lines += _recorded("frames_needed", _frames_needed)
    lines += _recorded("image_gaps", _image_gaps)
    with open(out, "w") as f:
        f.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main(sys.argv[1:])
