"""Tests the caller's side's runs of the lowering's program (lowered.py), on
a program that stands in for it, which reads its request and writes what
each case gives: a result that doesn't decode, one that its messages refuse
and one of no kind are the program's fault (`ProgramError`), with words that
say what was wrong, and the lowering's own failure is raised in its own
class; a malformed request's refusal is a LayoutError in its words, the
program's own I/O an OSError, and any other exit status, a panic's among
them, or a signal, a ProgramError with what the program said. And on the
program itself, each of the graph's names that the lowering asks to be
unique, repeated, refused as malformed in the conversion's words, and an
empty name or one with a $ prefix in the lowering's own; and a graph's
record built by hand with a word that its message's enum doesn't hold,
refused as the request is encoded, in the message's words, and any other
error of the encoding's escaping as it is; and each whole number of the
request's past the 64 bits of its message refused as it is encoded, in
words that name the field and its bound, and taken at them. And the limits
that the program solves at: none given on a build's path, a tool's as the
program's flags, and named by a drawing and a failure as their results
named them, a result that names none the program's fault."""

from __future__ import annotations

import inspect
import os
import signal
import stat
import subprocess
import tempfile
import unittest
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import replace
from pathlib import Path
from typing import Any
from unittest import mock

from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.routing import graph as core
from ledare.layout.routing import lower as exported_lower
from ledare.layout.routing import lowered, segment_cases
from ledare.layout.routing.lowering import lowering_pb2, messages
from ledare.layout.routing.lowering.failures import Spent
from ledare.layout.routing.lowering.metric import (
    Conflict,
    Fault,
    Row,
)
from ledare.layout.routing.lowering.request import Drawing, Request, RoomRequest
from ledare.layout.routing.lowering.results import (
    Band,
    Choices,
    Clusters,
    Crossing,
    Decision,
    Drawn,
    GapTaken,
    Limits,
    Objective,
    OrderTaken,
    PassWork,
    RoomTaken,
    RoomVia,
    Work,
)
from ledare.layout.routing.lowering.rows import Object, Rows
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.rows.placed import AtLeast
from ledare.layout.statements import Ordered
from ledare.pdk import pdk as pdks

# A build's limits as a result names them: 10 units and 100,000 conflicts a
# solve and 110 units a metric (decisions/routing.md, "Budget the
# metric solve's work in CP-SAT's deterministic time and its conflicts,
# ...").
_BUILDS = lowering_pb2.Limits(work=10.0, conflicts=100_000, budget=110.0)


def _request() -> Request:
    """A first request: the transition's graph on its resistors."""
    prepared = segment_cases.prepare(pdks.load("gf180mcuD"), "transition")
    return lowered.request_of(
        prepared.layout.snapshot(),
        segment_cases.program("transition"),
        prepared.pins,
        prepared.objects,
    )


def _word(word: object) -> Any:
    """``word`` for a field whose annotation doesn't hold it, as a graph's
    record built by hand may hold one."""
    return word


@contextmanager
def _program(out: bytes, status: int = 0, said: str = "") -> Iterator[None]:
    """The caller's side's program, within it, one that reads its request
    and writes ``out`` on stdout and ``said`` on stderr, then exits
    ``status``, or, below 0, ends by that signal."""
    with tempfile.TemporaryDirectory() as directory:
        Path(directory, "out").write_bytes(out)
        Path(directory, "said").write_text(said)
        ending = f"kill -{-status} $$" if status < 0 else f"exit {status}"
        script = Path(directory, "program")
        script.write_text(
            "#!/bin/sh\n"
            "cat > /dev/null\n"
            f'cat "{directory}/out"\n'
            f'cat "{directory}/said" >&2\n'
            f"{ending}\n"
        )
        script.chmod(script.stat().st_mode | stat.S_IXUSR)
        with mock.patch.object(lowered, "_program", return_value=os.fspath(script)):
            yield


class _Taken(Exception):
    """Stops a request where the program would be given it."""


def _rect(value: int) -> Rect:
    """A rectangle whose right edge is ``value``, above 0, or whose left
    edge is, below it."""
    return Rect(0, 0, value, 100) if value > 0 else Rect(value, 0, 0, 100)


def _edge(value: int) -> str:
    return "x1" if value > 0 else "x0"


def _a_rects(place: str) -> bool:
    """Whether the place that a refusal names is a rectangle's edge, which
    no `Rect` holds past 64 bits: refused where it would be made
    (OverflowError, geometry_test.py), never in a request."""
    return ".rect." in place or ".extent." in place


def _graph(request: Request, **edit: object) -> Request:
    return replace(request, graph=replace(request.graph, **edit))


def _placed(request: Request, **edit: object) -> Request:
    return replace(request, placed=replace(request.placed, **edit))


def _with_object(request: Request, o: Object) -> Request:
    return replace(request, objects={**(request.objects or {}), "far": o})


def _far(message: lowering_pb2.Request) -> Any:
    return next(o for o in message.objects.objects if o.name == "far")


def _pin(message: lowering_pb2.Request) -> Any:
    return next(p.shape for p in message.pins if p.name == "R0.a")


# Each whole number of a request that its caller gives, which its message
# holds in 64 bits: the field's name as a refusal says it, of the value; the
# request with the value there; and the value as the request's message
# holds it.
_WHOLE_NUMBERS: tuple[
    tuple[
        Callable[[int], str],
        Callable[[Request, int], Request],
        Callable[[lowering_pb2.Request], int],
    ],
    ...,
] = (
    (
        lambda v: "graph.segments[0].width",
        lambda r, v: _graph(
            r, segments=(replace(r.graph.segments[0], width=v), *r.graph.segments[1:])
        ),
        lambda m: m.graph.segments[0].width,
    ),
    (
        lambda v: "graph.spacings[0].times",
        lambda r, v: _graph(
            r, spacings=(core.Spacing("apart", ("link",), ("vss",), v),)
        ),
        lambda m: m.graph.spacings[0].times,
    ),
    (
        lambda v: "graph.widths[0].nm",
        lambda r, v: _graph(r, widths=(core.Width("wide", ("link",), v),)),
        lambda m: m.graph.widths[0].nm,
    ),
    (
        lambda v: f"pins['R0.a'].rect.{_edge(v)}",
        lambda r, v: replace(
            r,
            pins={**r.pins, "R0.a": Shape("m1", _rect(v), r.pins["R0.a"].net)},
        ),
        lambda m: getattr(_pin(m).rect, "x1" if _pin(m).rect.x1 > 100 else "x0"),
    ),
    (
        lambda v: f"objects['far'].rect.{_edge(v)}",
        lambda r, v: _with_object(r, Object(_rect(v))),
        lambda m: getattr(_far(m).rect, "x1" if _far(m).rect.x1 > 100 else "x0"),
    ),
    (
        lambda v: "objects['far'].spaces['m1']",
        lambda r, v: _with_object(r, Object(Rect(0, 0, 100, 100), ("m1",), {"m1": v})),
        lambda m: _far(m).spaces[0].nm,
    ),
    (
        lambda v: "placed.shapes[0].rect." + _edge(v),
        lambda r, v: _placed(
            r, shapes=(Shape("m1", _rect(v), "vss"), *r.placed.shapes)
        ),
        lambda m: getattr(
            m.placed.shapes[0].rect, "x1" if m.placed.shapes[0].rect.x1 > 100 else "x0"
        ),
    ),
    (
        lambda v: "placed.extent." + _edge(v),
        lambda r, v: _placed(r, extent=_rect(v)),
        lambda m: getattr(m.placed.extent, "x1" if m.placed.extent.x1 > 100 else "x0"),
    ),
    (
        lambda v: "placed.pin_positions['link']",
        lambda r, v: _placed(r, pin_positions={"link": v}),
        lambda m: m.placed.pin_positions[0].at,
    ),
)


def _given(request: Request) -> lowering_pb2.Request:
    """The first request's message that the program would be given of
    ``request``, stopped there."""
    return _asked(lowered.first, request).first


def _asked(
    entry: Callable[[Any], object], request: object
) -> lowering_pb2.LoweringRequest:
    """The message that ``entry`` would give the program of ``request``,
    stopped there."""
    given: list[lowering_pb2.LoweringRequest] = []

    def taken(message: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
        given.append(message)
        raise _Taken

    with mock.patch.object(lowered, "result_of", taken):
        try:
            entry(request)
        except _Taken:
            pass
    (message,) = given
    return message


def _decision(**edit: object) -> Decision:
    """A decision of nothing, edited."""
    nothing = Decision(
        chosen={},
        row_offsets={},
        frame_offsets={},
        gaps=(),
        orders=(),
        apart=(),
        clusters=Clusters(),
        crossings=frozenset(),
        choices=(),
        targets={},
        stated=frozenset(),
    )
    return replace(nothing, **edit)


def _rows(**edit: object) -> Rows:
    """Native rows of nothing, edited."""
    nothing = Rows(
        rows=(),
        frames=(),
        pins={},
        objects={},
        anchors={},
        owners={},
        edges={},
        reaches=(),
        stepped=(),
        least=(),
        stated=(),
        frame_gaps=(),
        align=None,
        shapes=(),
    )
    return replace(nothing, **edit)


def _drawing(request: Request, **edit: object) -> Drawing:
    """A drawing request of ``request``, of nothing decided, edited."""
    nothing = Drawing(request, _decision(), _rows(), (), None)
    return replace(nothing, **edit)


def _room(request: Request, **edit: object) -> RoomRequest:
    """The room's request of ``request``, a conflict of one row, edited."""
    row = Row((("a.x", 1),), 0, None, "a at the origin")
    nothing = RoomRequest(request, Conflict((row,), 5, (1,), 0), (), frozenset())
    return replace(nothing, **edit)


# Each kind of field that holds a str which the caller gives: its name, the
# request with the str there and what a refusal says before the str, and the
# str as the request's message holds it.
_TEXTS: tuple[
    tuple[
        str,
        Callable[[Request, str], tuple[Request, str]],
        Callable[[lowering_pb2.Request], str],
    ],
    ...,
] = (
    (
        "a graph's name",
        lambda r, t: (
            _graph(
                r,
                segments=(replace(r.graph.segments[0], name=t), *r.graph.segments[1:]),
            ),
            "graph.segments[0].name: ",
        ),
        lambda m: m.graph.segments[0].name,
    ),
    (
        "a graph's net",
        lambda r, t: (
            _graph(r, spacings=(core.Spacing("apart", (t,), ("vss",), 40),)),
            "graph.spacings[0].a[0]: ",
        ),
        lambda m: m.graph.spacings[0].a[0],
    ),
    (
        "a graph's layer",
        lambda r, t: (
            _graph(r, nodes=(*r.graph.nodes, core.Junction("j", t))),
            f"graph.nodes[{len(r.graph.nodes)}].layer: ",
        ),
        lambda m: m.graph.nodes[-1].junction.layer,
    ),
    (
        "a graph's label",
        lambda r, t: (
            _graph(r, spacings=(core.Spacing("apart", ("link",), ("vss",), 40, t),)),
            "graph.spacings[0].label: ",
        ),
        lambda m: m.graph.spacings[0].label,
    ),
    (
        "a pin's key",
        lambda r, t: (replace(r, pins={**r.pins, t: r.pins["R0.a"]}), "pins: the key "),
        lambda m: m.pins[-1].name,
    ),
    (
        "a pin's layer",
        lambda r, t: (
            replace(r, pins={**r.pins, "R0.a": r.pins["R0.a"].replace(layer=t)}),
            "pins['R0.a'].layer: ",
        ),
        lambda m: _pin(m).layer,
    ),
    (
        "a pin's net",
        lambda r, t: (
            replace(r, pins={**r.pins, "R0.a": r.pins["R0.a"].replace(net=t)}),
            "pins['R0.a'].net: ",
        ),
        lambda m: _pin(m).net,
    ),
    (
        "an object's key",
        lambda r, t: (
            replace(r, objects={**(r.objects or {}), t: Object(Rect(0, 0, 100, 100))}),
            "objects: the key ",
        ),
        lambda m: m.objects.objects[-1].name,
    ),
    (
        "an object's layer",
        lambda r, t: (
            _with_object(r, Object(Rect(0, 0, 100, 100), (t,))),
            "objects['far'].layers[0]: ",
        ),
        lambda m: _far(m).layers[0],
    ),
    (
        "an object's net",
        lambda r, t: (
            _with_object(r, Object(Rect(0, 0, 100, 100), net=t)),
            "objects['far'].net: ",
        ),
        lambda m: _far(m).net,
    ),
    (
        "an object's row",
        lambda r, t: (
            _with_object(r, Object(Rect(0, 0, 100, 100), row=t)),
            "objects['far'].row: ",
        ),
        lambda m: _far(m).row,
    ),
    (
        "an object's space's layer",
        lambda r, t: (
            _with_object(r, Object(Rect(0, 0, 100, 100), ("m1",), {t: 100})),
            "objects['far'].spaces: the key ",
        ),
        lambda m: _far(m).spaces[0].layer,
    ),
)


# Each value of a request that its message sets past the first request's
# graph, pins and objects, by the entry that is given it: whether it is a
# whole number or a str; what a refusal says before the value; the entry;
# its request with the value there; and the value as the message that the
# program would be given holds it.
_PATHS: tuple[
    tuple[
        type,
        str,
        Callable[[Any], object],
        Callable[[Request, Any], object],
        Callable[[lowering_pb2.LoweringRequest], object],
    ],
    ...,
] = (
    (
        str,
        "placed.pin_positions: the key ",
        lowered.first,
        lambda r, v: _placed(r, pin_positions={v: 0}),
        lambda m: m.first.placed.pin_positions[0].port,
    ),
    (
        str,
        "placed.shapes[0].layer: ",
        lowered.first,
        lambda r, v: _placed(
            r, shapes=(r.placed.shapes[0].replace(layer=v), *r.placed.shapes[1:])
        ),
        lambda m: m.first.placed.shapes[0].layer,
    ),
    (
        str,
        "placed.shapes[0].net: ",
        lowered.needed_room,
        lambda r, v: _placed(
            r, shapes=(r.placed.shapes[0].replace(net=v), *r.placed.shapes[1:])
        ),
        lambda m: m.needed_room.placed.shapes[0].net,
    ),
    (
        str,
        "placed.native_rows.anchors: the key ",
        lowered.first,
        lambda r, v: _placed(r, native_rows=_rows(anchors={v: "row"})),
        lambda m: m.first.placed.native_rows.anchors[0].name,
    ),
    (
        str,
        "circuit.name: ",
        lowered.first,
        lambda r, v: replace(r, circuit=replace(r.circuit, name=v)),
        lambda m: m.first.circuit.name,
    ),
    (
        int,
        "drawing.shapes[0].rect.x1: ",
        lowered.drawing,
        lambda r, v: _drawing(r, shapes=(Shape("m1", Rect(0, 0, v, 100), "vss"),)),
        lambda m: m.drawing.shapes[0].rect.x1,
    ),
    (
        str,
        "drawing.shapes[0].net: ",
        lowered.drawing,
        lambda r, v: _drawing(r, shapes=(Shape("m1", Rect(0, 0, 100, 100), v),)),
        lambda m: m.drawing.shapes[0].net,
    ),
    (
        int,
        "drawing.extent.x1: ",
        lowered.drawing,
        lambda r, v: _drawing(r, extent=Rect(0, 0, v, 100)),
        lambda m: m.drawing.extent.x1,
    ),
    (
        int,
        "drawing.decision.row_offsets['a']: ",
        lowered.drawing,
        lambda r, v: _drawing(r, decision=_decision(row_offsets={"a": v})),
        lambda m: m.drawing.decision.row_offsets[0].offset,
    ),
    (
        int,
        "drawing.decision.frame_offsets['f']: ",
        lowered.drawing,
        lambda r, v: _drawing(r, decision=_decision(frame_offsets={"f": v})),
        lambda m: m.drawing.decision.frame_offsets[0].offset,
    ),
    (
        int,
        "drawing.native_rows.least[0]: ",
        lowered.drawing,
        lambda r, v: _drawing(r, native_rows=_rows(least=(v,))),
        lambda m: m.drawing.native_rows.least[0],
    ),
    (
        int,
        "room.conflict.rows[0].lower: ",
        lowered.room_of,
        lambda r, v: _room(
            r, conflict=Conflict((Row((("a.x", 1),), v, None, "a"),), 5, (1,), 0)
        ),
        lambda m: m.room.conflict.rows[0].lower,
    ),
    (
        str,
        "room.conflict.rows[0].reason: ",
        lowered.room_of,
        lambda r, v: _room(
            r, conflict=Conflict((Row((("a.x", 1),), 0, None, v),), 5, (1,), 0)
        ),
        lambda m: m.room.conflict.rows[0].reason,
    ),
    (
        str,
        "room.orders[0].items[0]: ",
        lowered.room_of,
        lambda r, v: _room(r, orders=(SpatialOrder("left_to_right", (v, "b")),)),
        lambda m: m.room.orders[0].items[0],
    ),
    (
        int,
        "room.crossings member 0.band.y1: ",
        lowered.room_of,
        lambda r, v: _room(
            r,
            crossings=frozenset({Crossing("w", "m2", Band("same", "pair", 0, v, ""))}),
        ),
        lambda m: m.room.crossings[0].band.y1,
    ),
)


@contextmanager
def _flags() -> Iterator[list[list[str]]]:
    """The program's arguments before its paths, ``-`` and ``-``, of each
    request that the caller's side runs it on within it, in turn."""
    run = subprocess.run
    given: list[list[str]] = []

    def recorded(argv: list[str], **options: Any) -> subprocess.CompletedProcess[bytes]:
        given.append(list(argv[1:-2]))
        return run(argv, **options)

    with mock.patch.object(lowered.subprocess, "run", recorded):
        yield given


class LimitsTest(unittest.TestCase):
    """The limits that the program solves at: a build's on every path of
    this module's, which gives it no flag, and so no path that block code
    can import takes limits (a tool's are the drawing program's own
    flags, which draw_test holds); named by what a lowering gives
    (`DrawnGraph.limits`) and raises (`limits_of`)."""

    def test_no_function_here_takes_limits(self) -> None:
        # Every function that the module defines, `lower`, which the
        # routing package exports, and `apply_lowering` among them, takes
        # no parameter of limits, so that block code, which can import
        # this module, can't hand the program any: a request reaches it
        # through `result_of`, given no flag, or a runner that its caller
        # gives. One that kept a ``limits`` parameter, as `apply_lowering`
        # did, would be named here.
        taking = [
            name
            for name, value in vars(lowered).items()
            if inspect.isfunction(value)
            and value.__module__ == lowered.__name__
            and any("limit" in p for p in inspect.signature(value).parameters)
        ]
        self.assertEqual(taking, [])
        self.assertIn("apply_lowering", vars(lowered))

    def test_a_builds_path_gives_the_program_no_limits(self) -> None:
        # The routing package's `lower`, through which a diagram's or a
        # script's drawing lowers: it
        # gives the program no flag for the transition's one request (it has
        # no native rows, so its first request draws), so that the program
        # solves at a build's, which the drawing names. A path that gave a build's
        # limits as flags would draw the same, its flags not none.
        self.assertIs(exported_lower, lowered.lower)
        fixture = segment_cases.prepare(pdks.load("gf180mcuD"), "transition")
        with _flags() as given:
            drawn = exported_lower(
                fixture.layout.snapshot(),
                segment_cases.program("transition"),
                fixture.pins,
                fixture.objects,
            )
        self.assertEqual(given, [[]])
        self.assertEqual(drawn.limits, messages.limits_of_message(_BUILDS))


class LoweredTest(unittest.TestCase):
    request: Request

    @classmethod
    def setUpClass(cls) -> None:
        cls.request = _request()

    def test_a_drawing_gives_its_objective_and_its_work(self) -> None:
        # What the program's result says of a drawing's objective's levels
        # and of its passes' work reaches what the caller's side gives, each
        # value its own, so that two read in each other's places show; the
        # work outside the drawing's equality, as a lowering with its choices
        # stated spends otherwise and draws the same, the levels within it.
        objective = Objective(1, 2, 3, None, 5, -6, 7)
        work = Work((PassWork("decide", (Spent("solve", 1, 0.5),), 0.5),), 0.5)
        drawn = Drawn((), (), 0, objective=objective, work=work)
        result = lowering_pb2.Result(drawn=messages.message_of(drawn), limits=_BUILDS)
        # The transition has no native rows, so its first request draws.
        fixture = segment_cases.prepare(pdks.load("gf180mcuD"), "transition")
        with _program(result.SerializeToString()):
            given = lowered.lower(
                fixture.layout.snapshot(),
                segment_cases.program("transition"),
                fixture.pins,
                fixture.objects,
            )
        self.assertEqual((given.objective, given.work), (objective, work))
        self.assertEqual(given, replace(given, work=Work()))
        self.assertNotEqual(given, replace(given, objective=Objective()))

    def test_a_drawing_gives_its_choices_to_its_caller_and_to_the_layout(
        self,
    ) -> None:
        # What the program's result says of a drawing's choices' values
        # reaches what the caller's side gives, and what it applies to the
        # layout (`Routed`), within the drawing's equality, as two drawings
        # that took other values drew otherwise.
        via = RoomVia("v", "x", frozenset({"via1"}))
        choices = Choices(
            rooms=(RoomTaken("v", (via,), "y", "auto", "v", False),),
            orders=(OrderTaken(Ordered("p", "q", "left of", ("m1",)), True, False),),
            gaps=(GapTaken("a", "b", "", 300, AtLeast(0)),),
        )
        drawn = Drawn((), (), 0, choices=choices)
        result = lowering_pb2.Result(drawn=messages.message_of(drawn), limits=_BUILDS)
        fixture = segment_cases.prepare(pdks.load("gf180mcuD"), "transition")
        with _program(result.SerializeToString()):
            given = lowered.lower(
                fixture.layout.snapshot(),
                segment_cases.program("transition"),
                fixture.pins,
                fixture.objects,
            )
        self.assertEqual((given.choices, given.routed.choices), (choices, choices))
        self.assertNotEqual(given, replace(given, choices=Choices()))

    def test_a_result_that_doesnt_decode_is_the_programs_fault(self) -> None:
        with (
            _program(b"\xff"),
            self.assertRaisesRegex(
                lowered.ProgramError,
                "^the lowering wrote a result that doesn't decode: ",
            ),
        ):
            lowered.first(self.request)

    def test_a_result_that_its_messages_refuse_is_the_programs_fault(self) -> None:
        # A drawing with nothing of what a drawing holds, and a failure of
        # no kind, each in the conversion's words, which come before the
        # limits that neither names, in the message's order; and no room
        # that names no limits, as every result of the program's names them.
        for result, words in (
            (lowering_pb2.Result(drawn=lowering_pb2.Drawn()), "drawn.discovery: unset"),
            (
                lowering_pb2.Result(failure=lowering_pb2.Failure()),
                "failure: its failure is unset",
            ),
            (lowering_pb2.Result(no_room=True), "result.limits: unset"),
        ):
            with (
                self.subTest(words=words),
                _program(result.SerializeToString()),
                self.assertRaises(lowered.ProgramError) as raised,
            ):
                lowered.first(self.request)
            self.assertEqual(
                str(raised.exception),
                f"the lowering wrote a result that its messages refuse: {words}",
            )

    def test_a_result_of_no_kind_or_of_another_kind_is_the_programs_fault(
        self,
    ) -> None:
        for result, words in (
            (lowering_pb2.Result(), "the lowering wrote a result of no kind"),
            (
                lowering_pb2.Result(no_room=True, limits=_BUILDS),
                "the first request gave no room",
            ),
        ):
            with (
                self.subTest(words=words),
                _program(result.SerializeToString()),
                self.assertRaises(lowered.ProgramError) as raised,
            ):
                lowered.first(self.request)
            self.assertEqual(str(raised.exception), words)

    def test_the_lowerings_failure_is_raised_in_its_own_class(self) -> None:
        # A refusal and a fault, as the lowering raised them, which the
        # result holds: neither is the program's fault. Each names the
        # limits that its result names (`limits_of`), which the error that
        # no result raised doesn't.
        named = Limits(20.0, 200_000, 220.0)
        for error in (LayoutError("a refusal"), Fault("a fault of the solver")):
            result = lowering_pb2.Result(
                failure=messages.failure_of(error), limits=messages.message_of(named)
            )
            with (
                self.subTest(error=type(error).__name__),
                _program(result.SerializeToString()),
                self.assertRaises(LayoutError) as raised,
            ):
                lowered.first(self.request)
            self.assertIs(type(raised.exception), type(error))
            self.assertEqual(str(raised.exception), str(error))
            self.assertEqual(lowered.limits_of(raised.exception), named)
            self.assertIsNone(lowered.limits_of(error))

    def test_each_exit_status_without_a_result(self) -> None:
        malformed = "lower: - is malformed: request.graph: unset"
        for status, said, kind, words in (
            # A malformed request's refusal, its last line, after what
            # OR-Tools writes where it finds itself in a test.
            (
                1,
                f"I0000 a probe's line\n{malformed}\n",
                LayoutError,
                "request.graph: unset",
            ),
            # Exit 1 without the refusal's line isn't one.
            (1, "a line of its own\n", lowered.ProgramError, "a line of its own"),
            (2, "usage: lower ...\n", lowered.ProgramError, "usage: lower ..."),
            (
                3,
                "thread 'main' panicked\n",
                lowered.ProgramError,
                "thread 'main' panicked",
            ),
            (4, "lower: can't write -\n", OSError, "lower: can't write -"),
            # A status that the program doesn't give, saying nothing.
            (7, "", lowered.ProgramError, "the lowering exited 7"),
        ):
            with (
                self.subTest(status=status, said=said),
                _program(b"", status, said),
                self.assertRaises(Exception) as raised,
            ):
                lowered.first(self.request)
            self.assertIs(type(raised.exception), kind)
            self.assertEqual(str(raised.exception), words)

    def test_a_graph_that_repeats_a_name_is_refused_in_the_conversions_words(
        self,
    ) -> None:
        # The program, its own: a name that the graph repeats where the
        # lowering asks for unique ones is malformed, refused before the
        # lowering reads it (lowering.md, "Lowering a request"); an empty
        # name or one with a $ prefix, which the conversion takes, the
        # lowering refuses in its own words.
        graph = self.request.graph
        a, b = graph.nodes[:2]
        rise = graph.segments[0]
        spacing = core.Spacing("apart", ("link",), ("vss",), 2)
        width = core.Width("wide", ("link",), 600)
        metal = core.SameMetal("off", ("R0", "R1"), "none")
        pair = core.Correspondence("c", ((a.name, b.name),), (a.name, b.name))
        access = core.NativeAccess("acc", a.name, "a_lift", "up")
        held = core.Within("in", rise.name, "R0")
        near = core.Distance("near", rise.name, "a_lift", 340)
        for edit, words in (
            ({"nodes": (*graph.nodes, a)}, "nodes and segments: the name 'a'"),
            (
                {"segments": (*graph.segments, rise)},
                f"nodes and segments: the name {rise.name!r}",
            ),
            (
                {"segments": (replace(rise, name=a.name), *graph.segments[1:])},
                "nodes and segments: the name 'a'",
            ),
            ({"correspondences": (pair, pair)}, "correspondences: the name 'c'"),
            ({"accesses": (access, access)}, "accesses: the name 'acc'"),
            ({"spacings": (spacing, spacing)}, "spacings: the name 'apart'"),
            ({"widths": (width, width)}, "widths: the name 'wide'"),
            ({"same_metals": (metal, metal)}, "same_metals: the name 'off'"),
            ({"withins": (held, held)}, "withins: the name 'in'"),
            ({"distances": (near, near)}, "distances: the name 'near'"),
            (
                {"spacings": (replace(spacing, name=""),)},
                "spacing '': spacings need unique, nonempty names without a $ prefix",
            ),
            (
                {"segments": (replace(rise, name="$rise"), *graph.segments[1:])},
                "graph objects need unique, nonempty names without a $ prefix",
            ),
        ):
            repeats = "the name" in words
            expected = (
                f"request.graph: graph.{words} repeats, where the lowering asks for "
                "unique names"
                if repeats
                else words
            )
            with (
                self.subTest(edit=sorted(edit)),
                self.assertRaises(LayoutError) as raised,
            ):
                lowered.first(replace(self.request, graph=replace(graph, **edit)))
            self.assertIs(type(raised.exception), LayoutError)
            self.assertEqual(str(raised.exception), expected)

    def test_a_record_that_its_message_cant_hold_is_refused_in_its_words(
        self,
    ) -> None:
        # A graph's record built by hand with a word that its message's enum
        # doesn't hold, refused as the caller's side encodes the request, a
        # LayoutError in the message's words, before the program runs: a
        # same metal's coverage, typed str, and six words that contradict
        # their fields' annotations, none of which a lowering of the records
        # could draw; and two that it could, which are a restriction of the
        # input (decisions/routing.md, "The lowering's requests and
        # its results, ... are messages ...").
        graph = self.request.graph
        a, b = graph.nodes[:2]
        rise = graph.segments[0]
        pair = core.Correspondence("c", ((a.name, b.name),), (a.name, b.name))
        for edit, words in (
            (
                {"same_metals": (core.SameMetal("off", ("R0", "R1"), "half"),)},
                "coverage 'half': not one of none, equal",
            ),
            (
                {
                    "segments": (
                        replace(rise, direction=_word("diagonal")),
                        *graph.segments[1:],
                    )
                },
                "segment direction 'diagonal': not one of right, left, up, down",
            ),
            (
                {"nodes": (*graph.nodes, core.Boundary("e", "m3", _word("middle")))},
                "boundary side 'middle': not one of top, bottom, left, right",
            ),
            (
                {"orders": (SpatialOrder(_word("right_to_left"), (a.name, b.name)),)},
                "order direction 'right_to_left': not one of left_to_right, "
                "bottom_to_top, top_to_bottom",
            ),
            (
                {
                    "accesses": (
                        core.NativeAccess("acc", a.name, "a_lift", _word("sideways")),
                    )
                },
                "access side 'sideways': not one of up, down",
            ),
            (
                {"correspondences": (replace(pair, transform=_word("twist")),)},
                "transform 'twist': not one of mirror_x, mirror_y, half_turn",
            ),
            (
                {"withins": (core.Within("in", rise.name, "R0", _word("middle")),)},
                "within end 'middle': not one of neither, left, right",
            ),
            # The two that a lowering of the records could draw.
            (
                {"correspondences": (replace(pair, free=(_word("z"),)),)},
                "free axis 'z': not one of x, y",
            ),
            (
                {"nodes": (replace(a, native_area=_word("maybe")), *graph.nodes[1:])},
                "pin a: native_area 'maybe'",
            ),
        ):
            with (
                self.subTest(words=words),
                mock.patch.object(lowered, "_program", side_effect=AssertionError),
                self.assertRaises(LayoutError) as raised,
            ):
                lowered.first(replace(self.request, graph=replace(graph, **edit)))
            self.assertIs(type(raised.exception), LayoutError)
            self.assertEqual(str(raised.exception), words)

    def test_another_error_of_the_encodings_escapes_as_it_is(self) -> None:
        # Only a word that its enum doesn't hold is the request's refusal:
        # any other error that encoding raises, a fault of its own, escapes.
        fault = ValueError("an encoding's fault")
        with (
            mock.patch.object(messages, "message_of", side_effect=fault),
            mock.patch.object(lowered, "_program", side_effect=AssertionError),
            self.assertRaises(ValueError) as raised,
        ):
            lowered.first(self.request)
        self.assertIs(raised.exception, fault)

    def test_a_whole_number_past_64_bits_is_refused_where_it_is_encoded(
        self,
    ) -> None:
        # Each whole number of the request that its caller gives, which its
        # message holds in 64 bits: refused a step past them on either side,
        # a LayoutError that names the field and its bound, before the
        # program runs; taken at them, as the request that the program is
        # given holds it.
        most, least = 2**63 - 1, -(2**63)
        for name, edit, read in _WHOLE_NUMBERS:
            for value, refused in (
                (most, False),
                (most + 1, True),
                (least, False),
                (least - 1, True),
            ):
                with self.subTest(field=name, value=value):
                    if refused and _a_rects(name(value)):
                        with self.assertRaises(OverflowError):
                            edit(self.request, value)
                        continue
                    request = edit(self.request, value)
                    if refused:
                        bound = "past" if value > 0 else "below"
                        with (
                            mock.patch.object(
                                lowered, "_program", side_effect=AssertionError
                            ),
                            self.assertRaises(LayoutError) as raised,
                        ):
                            lowered.first(request)
                        self.assertIs(type(raised.exception), LayoutError)
                        self.assertEqual(
                            str(raised.exception),
                            f"{name(value)}: {value}, {bound} the 64 bits in which "
                            "its message holds it",
                        )
                        continue
                    given: list[lowering_pb2.LoweringRequest] = []

                    def taken(
                        message: lowering_pb2.LoweringRequest,
                        given: list[lowering_pb2.LoweringRequest] = given,
                    ) -> lowering_pb2.Result:
                        given.append(message)
                        raise _Taken

                    with (
                        mock.patch.object(lowered, "result_of", taken),
                        self.assertRaises(_Taken),
                    ):
                        lowered.first(request)
                    (message,) = given
                    self.assertEqual(read(message.first), value)

    def test_a_str_that_isnt_utf_8_is_refused_where_it_is_encoded(self) -> None:
        # A lone surrogate, which no message's string holds, in each kind of
        # field that the caller gives, a graph's name, net, layer or label,
        # a pin's key, layer or net, and an object's key, layer, net, row or
        # space's layer: refused, a LayoutError that names the field, before
        # the program runs. A str of any other code point, beyond the basic
        # plane too, is taken, as the request that the program is given
        # holds it.
        for kind, edit, read in _TEXTS:
            for text, refused in (("x\ud800", True), ("x\u00e9\U0001d538", False)):
                with self.subTest(kind=kind, text=ascii(text)):
                    request, field = edit(self.request, text)
                    if refused:
                        with (
                            mock.patch.object(
                                lowered, "_program", side_effect=AssertionError
                            ),
                            self.assertRaises(LayoutError) as raised,
                        ):
                            lowered.first(request)
                        self.assertIs(type(raised.exception), LayoutError)
                        self.assertEqual(
                            str(raised.exception), f"{field}{text!r}, which isn't UTF-8"
                        )
                    else:
                        self.assertEqual(read(_given(request)), text)

    def test_a_word_that_the_requests_records_cant_hold_is_refused(self) -> None:
        # An object's role outside its annotation's words, a shape's source
        # that is none of cell.proto's, typed int, and a pair or a landing of
        # other than two names: each refused where the request is encoded, a
        # LayoutError in the message's words, and the neighbour that the
        # message holds taken.
        sources = cell_pb2.Shape.Source
        most = max(sources.values())
        known = ", ".join(sources.keys())
        graph = self.request.graph
        a, b = graph.nodes[:2]
        lift = graph.nodes[2]
        pair = core.Correspondence("c", ((a.name, b.name),), (a.name, b.name))
        pin = self.request.pins["R0.a"]
        for words, refused, taken in (
            (
                "object 'far': role 'wall': not one of None, 'bound', 'rail', "
                "'metal', 'support'",
                _with_object(
                    self.request, Object(Rect(0, 0, 100, 100), role=_word("wall"))
                ),
                _with_object(
                    self.request, Object(Rect(0, 0, 100, 100), role="support")
                ),
            ),
            (
                f"shape source {most + 1}: not one of {known}",
                replace(
                    self.request,
                    pins={**self.request.pins, "R0.a": pin.replace(source=most + 1)},
                ),
                replace(
                    self.request,
                    pins={**self.request.pins, "R0.a": pin.replace(source=most)},
                ),
            ),
            (
                f"pair ({a.name!r}, {b.name!r}, 'x'): not two names",
                _graph(
                    self.request,
                    correspondences=(
                        replace(pair, pairs=(_word((a.name, b.name, "x")),)),
                    ),
                ),
                _graph(self.request, correspondences=(pair,)),
            ),
            (
                f"pair ({a.name!r},): not two names",
                _graph(
                    self.request,
                    correspondences=(replace(pair, about=_word((a.name,))),),
                ),
                _graph(self.request, correspondences=(pair,)),
            ),
            (
                f"via {lift.name}: on ('x',): not two names",
                _graph(
                    self.request,
                    nodes=(
                        *graph.nodes[:2],
                        replace(lift, on=_word(("x",))),
                        *graph.nodes[3:],
                    ),
                ),
                _graph(
                    self.request,
                    nodes=(
                        *graph.nodes[:2],
                        replace(lift, on=("x", "y")),
                        *graph.nodes[3:],
                    ),
                ),
            ),
        ):
            with self.subTest(words=words):
                with (
                    mock.patch.object(lowered, "_program", side_effect=AssertionError),
                    self.assertRaises(LayoutError) as raised,
                ):
                    lowered.first(refused)
                self.assertIs(type(raised.exception), LayoutError)
                self.assertEqual(str(raised.exception), words)
                _given(taken)

    def test_each_entrys_values_past_their_messages_are_refused(self) -> None:
        # Past the first request's graph, pins and objects, each place of a
        # request's that its message sets, by the entry that is given it: a
        # first request's placed geometry, native rows and schematic's name,
        # the room that a request needs, a drawing request's shapes, extent,
        # decision and rows, and a room's conflict, orders and crossings: a
        # whole number a step past 64 bits and a lone surrogate refused,
        # before the program runs, in words that name the place; the
        # neighbours within, taken.
        values: dict[type, tuple[tuple[object, bool], ...]] = {
            int: ((2**63 - 1, False), (2**63, True)),
            str: (("x\u00e9\U0001d538", False), ("x\ud800", True)),
        }
        for kind, words, entry, edit, read in _PATHS:
            for value, refused in values[kind]:
                with self.subTest(place=words, value=ascii(value)):
                    if refused and _a_rects(words):
                        with self.assertRaises(OverflowError):
                            edit(self.request, value)
                        continue
                    given = edit(self.request, value)
                    if not refused:
                        self.assertEqual(read(_asked(entry, given)), value)
                        continue
                    with (
                        mock.patch.object(
                            lowered, "_program", side_effect=AssertionError
                        ),
                        self.assertRaises(LayoutError) as raised,
                    ):
                        entry(given)
                    self.assertIs(type(raised.exception), LayoutError)
                    said = (
                        f"{value}, past the 64 bits in which its message holds it"
                        if kind is int
                        else f"{value!r}, which isn't UTF-8"
                    )
                    self.assertEqual(str(raised.exception), words + said)

    def test_a_conflicts_factors_are_taken_past_64_bits(self) -> None:
        # A room's conflict's factors, which its message holds in decimal,
        # as wide as they are.
        row = Row((("a.x", 1),), 0, None, "a")
        room = _room(self.request, conflict=Conflict((row,), 5, (2**70,), 0))
        message = _asked(lowered.room_of, room)
        self.assertEqual(list(message.room.conflict.factors.factors), [str(2**70)])

    def test_a_signal_that_ends_the_program_is_its_fault(self) -> None:
        with (
            _program(b"", -signal.SIGABRT, "an abort\n"),
            self.assertRaises(lowered.ProgramError) as raised,
        ):
            lowered.first(self.request)
        self.assertEqual(
            str(raised.exception), "the lowering was stopped by SIGABRT: an abort"
        )


if __name__ == "__main__":
    unittest.main()
