"""Tests the lowering as a program (lower.py): in its process, on the
lowering's own requests, a first request that draws, one that decides and
its drawing request, a failed one, its room and the room that it needs, a
refusal and a descriptor whose grid isn't positive, each result the
library's, converted (`messages`), and a fault
and a work limit that an entry raises, and a conflict whose text can't be
written that a room's search meets, results too; its exit statuses, of a
request that doesn't decode, is of no kind or that its conversion refuses,
a graph that repeats a spacing's name among them (1), a wrong command line
(2), an entry that raises a bug's exception, a bare ValueError and a Rust
panic of an extension's among them, or whose result holds a factor that no
message may (3) and its own I/O (4); and runs of it as a program, through its runfiles:
its output the in-process result's bytes, a result that can't be written
whole leaving the last one there, and a stdout that can't be written
exiting 4, with nothing more on stderr."""

from __future__ import annotations

import contextlib
import functools
import io
import os
import resource
import signal
import subprocess
import tempfile
import unittest
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowered import objects_of
from ic.ledare.layout.routing.lowering import lower, lowering_pb2, messages, passes
from ic.ledare.layout.routing.lowering.metric import (
    Conflict,
    ConstraintError,
    Fault,
    OutOfBudget,
    Room,
    Row,
    Unwritable,
    WorkLimit,
)
from ic.ledare.layout.routing.lowering.request import Drawing, Request, RoomRequest
from ic.ledare.layout.routing.lowering.results import Drawn
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import fixture_goldens
from ic.ledare.layout.rows.facing import facing
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, ground, inout

# x's m2 track w, 4 um wide, between two pins beyond the rows, which an
# order holds between the upper row and the lower, whose gap the rows pin
# at its least: too narrow for it (as room_of_test's).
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


def _placed() -> tuple[Layout, NativeRows]:
    """M1 above M2, each a diode of two fingers, and vss's tap, on
    gf180mcuD, every gap pinned at its least."""
    pdk = pdks.load("gf180mcuD")
    device = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="y", g="y", s="vss", b="vss")
    block = netlist.build("rows", [inout("x"), inout("y"), ground("vss")])
    layout = Layout(block, pdk)
    native = layout.place_rows(
        row("M1", name="upper", sd="down"),
        row("M2", name="lower", sd="up"),
        tap("vss", name="vss"),
        gaps=[0, 0],
    )
    return layout, native


def _narrow(pins: dict[str, Shape] = PINS) -> Request:
    """The first request of the track too narrow between the rows."""
    layout, native = _placed()
    return lowered.request_of(
        layout.snapshot(), GRAPH, pins, objects_of(native), widen=False
    )


def _bare() -> Request:
    """The first request of x's track w alone, between its two pins, on no
    rows."""
    layout, _ = _placed()
    bare = Layout(layout.schematic, layout.pdk)
    return lowered.request_of(
        bare.snapshot(), core.Graph(GRAPH.nodes, GRAPH.segments), PINS
    )


@functools.cache
def _stacked() -> lowering_pb2.LoweringRequest:
    """The first request of the widths fixture stacked_pads, which draws."""
    (first, *_), _ = _asked("widths", "stacked_pads")
    return lowering_pb2.LoweringRequest(first=messages.message_of(first))


def _asked(family: str, name: str) -> tuple[list[Request], list[Drawing]]:
    """The first requests and the drawing requests that drawing the
    picture fixture ``name`` of ``family`` asks, on gf180mcuD, as its
    caller's side hands them to the program (`lowered.first`,
    `lowered.drawing`)."""
    (fixture,) = (f for f in fixture_goldens.fixtures(family) if f.name == name)
    firsts: list[Request] = []
    drawings: list[Drawing] = []
    first, drawing = lowered.first, lowered.drawing

    def asked(kept: list[Any], entry: Callable[[Any], Any]) -> Callable[[Any], Any]:
        def call(request: Any) -> Any:
            kept.append(request)
            return entry(request)

        return call

    with (
        mock.patch.object(lowered, "first", asked(firsts, first)),
        mock.patch.object(lowered, "drawing", asked(drawings, drawing)),
    ):
        fixture.drawn("gf180mcuD")
    return firsts, drawings


@dataclass(frozen=True)
class _Row:
    """A row as the rows' `facing` reads one (rows/facing.py's `_PlacedRow`)."""

    name: str
    offset: int
    envelope: Rect
    clearance: int = 0


@dataclass(frozen=True)
class _Frame:
    """A frame as the rows' `facing` reads one (rows/facing.py's `_Placed`)."""

    rows: tuple[_Row, ...]
    shapes: tuple[Shape, ...]
    owners: Mapping[Shape, str]
    edges: Mapping[Shape, tuple[tuple[str, int], tuple[str, int]]]


@contextlib.contextmanager
def _guarded(seconds: int) -> Iterator[None]:
    """Fail what it holds where it gives no answer within ``seconds``, as
    a lowering that loops would never."""

    def unanswered(signum: int, frame: object) -> None:
        raise AssertionError(f"no answer within {seconds} s")

    previous = signal.signal(signal.SIGALRM, unanswered)
    signal.alarm(seconds)
    try:
        yield
    finally:
        signal.alarm(0)
        signal.signal(signal.SIGALRM, previous)


def _panic() -> BaseException:
    """A Rust panic of an extension's, pyo3's PanicException, forced: the
    rows' `facing` on a shape as far right as 64 bits reach, whose sum with
    the space past them overflows, which the lowering refuses before it
    calls `facing` (`row_places._within_reach`)."""
    tech = Tech(Pdk(pdks.load("gf180mcuD").descriptor))
    frames = []
    for name, x0 in (("left", 2**63 - 201), ("right", 1000)):
        shape = Shape("m1", Rect(x0, 0, x0 + 100, 100), name)
        frames.append(_Frame((_Row(name, 0, shape.rect),), (shape,), {shape: name}, {}))
    try:
        facing(tech, frames[:1], frames[1])
    except BaseException as error:
        if not lower.panicked(error):
            raise
        return error
    raise AssertionError("the rows' facing took a sum past 64 bits")


class LowerTest(unittest.TestCase):
    def run_lower(self, data: bytes, *args: str) -> tuple[int, bytes | None, str]:
        """``lower.main`` on ``data`` as the request's file, or on ``args``
        where given: its status, the result's bytes where it wrote them, and
        what it said on stderr."""
        with tempfile.TemporaryDirectory() as directory:
            request = Path(directory, "request.binpb")
            request.write_bytes(data)
            result = Path(directory, "result.binpb")
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                status = lower.main(list(args) or [str(request), str(result)])
            written = result.read_bytes() if result.exists() else None
        return status, written, said.getvalue()

    def assert_lowers(
        self, request: lowering_pb2.LoweringRequest, expected: lowering_pb2.Result
    ) -> None:
        status, written, said = self.run_lower(request.SerializeToString())
        self.assertEqual((status, said), (0, ""))
        assert written is not None
        self.assertEqual(lowering_pb2.Result.FromString(written), expected)

    def test_a_first_request_that_draws_and_one_that_decides(self) -> None:
        # stacked_pads draws at its first request; the square decides, and
        # its drawing request draws by the decision.
        for name, decides in (("stacked_pads", False), ("square", True)):
            firsts, drawings = _asked("widths", name)
            with self.subTest(fixture=name):
                self.assertTrue(firsts)
                self.assertEqual(bool(drawings), decides)
                for request in firsts:
                    found = passes.first(request)
                    expected = lowering_pb2.Result()
                    if isinstance(found, Drawn):
                        expected.drawn.CopyFrom(messages.message_of(found))
                    else:
                        expected.decision.CopyFrom(messages.message_of(found))
                    self.assert_lowers(
                        lowering_pb2.LoweringRequest(
                            first=messages.message_of(request)
                        ),
                        expected,
                    )
                for drawing in drawings:
                    drawn = messages.message_of(passes.drawing(drawing))
                    self.assert_lowers(
                        lowering_pb2.LoweringRequest(
                            drawing=messages.message_of(drawing)
                        ),
                        lowering_pb2.Result(drawn=drawn),
                    )

    def test_a_failure_its_room_and_the_room_that_it_needs(self) -> None:
        request = _narrow()
        with self.assertRaises(ConstraintError) as raised:
            passes.first(request)
        error = raised.exception
        self.assert_lowers(
            lowering_pb2.LoweringRequest(first=messages.message_of(request)),
            lowering_pb2.Result(failure=messages.failure_of(error)),
        )
        assert error.conflict is not None and error.crossings is not None
        room = RoomRequest(request, error.conflict, error.orders, error.crossings)
        found = passes.room_of(room)
        assert found is not None
        self.assert_lowers(
            lowering_pb2.LoweringRequest(room=messages.message_of(room)),
            lowering_pb2.Result(room=messages.message_of(found)),
        )
        needed = passes.needed_room(request)
        assert needed is not None
        self.assert_lowers(
            lowering_pb2.LoweringRequest(needed_room=messages.message_of(request)),
            lowering_pb2.Result(room=messages.message_of(needed)),
        )
        # Rows that aren't native need no room: none (None).
        bare = _bare()
        self.assertIsNone(passes.needed_room(bare))
        self.assert_lowers(
            lowering_pb2.LoweringRequest(needed_room=messages.message_of(bare)),
            lowering_pb2.Result(no_room=True),
        )

    def test_a_refusal_of_the_request_is_its_result(self) -> None:
        request = _narrow({"w0": PINS["w0"]})
        self.assert_lowers(
            lowering_pb2.LoweringRequest(first=messages.message_of(request)),
            lowering_pb2.Result(
                failure=lowering_pb2.Failure(
                    refused=lowering_pb2.Refused(
                        kind=lowering_pb2.Refused.REQUEST,
                        text="w1: unknown terminal w1",
                    )
                )
            ),
        )

    def test_a_grid_that_isnt_positive_is_refused(self) -> None:
        # A descriptor's grid of 0, by which the rules divided at the first
        # length that they snapped, and of 5 nm below 0, at which graph_rows'
        # `least_length` could grow a run's length for ever: refused, the
        # rules' error, as each entry builds its rules, before anything reads
        # them, each within a guard; and a grid of 1 nm, the least that is
        # positive, read.
        request = messages.message_of(_narrow())
        for grid in (0, -5):
            request.rules.grid_nm = grid
            refused = lowering_pb2.Result(
                failure=lowering_pb2.Failure(
                    invalid=lowering_pb2.Invalid(
                        kind=lowering_pb2.Invalid.TECH_ERROR,
                        text=f"gf180mcuD's descriptor gives a grid of {grid} nm, "
                        "which isn't positive",
                    )
                )
            )
            for message in (
                lowering_pb2.LoweringRequest(first=request),
                lowering_pb2.LoweringRequest(needed_room=request),
            ):
                with (
                    self.subTest(grid=grid, entry=message.WhichOneof("request")),
                    _guarded(60),
                ):
                    self.assert_lowers(message, refused)
        request.rules.grid_nm = 1
        self.assertEqual(passes._rules(messages.request_of_message(request)).grid, 1)

    def test_a_fault_and_a_work_limit_are_results(self) -> None:
        # Failures that no small request reaches, raised by the entry as
        # the lowering raises them: each a result, exit 0.
        request = lowering_pb2.LoweringRequest(first=messages.message_of(_narrow()))
        for error in (
            Fault("the metric solver failed: x: a fault of the solver"),
            WorkLimit("the metric solve of x reached its work limit"),
            OutOfBudget("the metric solve exceeded its budget"),
        ):
            with (
                self.subTest(error=type(error).__name__),
                mock.patch.object(passes, "first", side_effect=error),
            ):
                self.assert_lowers(
                    request, lowering_pb2.Result(failure=messages.failure_of(error))
                )

    def test_a_conflict_whose_text_cant_be_written_is_the_refusal(self) -> None:
        # Met where the room of a failed lowering searches for its gaps, or
        # the room that a request needs, or that room's discovery of the
        # crossings, whose single-cut pass solves: the refusal in its words,
        # exit 0, where its text raised a bare OverflowError before, exit 3
        # (room_of_test.py's `UnwritableTest` meets it on a chain that can't
        # hold).
        said = (
            "a conflict's factors add up to an excess past a float's range in "
            "um, in which its text says it"
        )
        refused = lowering_pb2.Result(
            failure=lowering_pb2.Failure(
                refused=lowering_pb2.Refused(
                    kind=lowering_pb2.Refused.REQUEST, text=said
                )
            )
        )
        request = _narrow()
        with self.assertRaises(ConstraintError) as raised:
            passes.first(request)
        error = raised.exception
        assert error.conflict is not None and error.crossings is not None
        room = RoomRequest(request, error.conflict, error.orders, error.crossings)
        for name, message, where in (
            (
                "room",
                lowering_pb2.LoweringRequest(room=messages.message_of(room)),
                "reported",
            ),
            (
                "needed",
                lowering_pb2.LoweringRequest(needed_room=messages.message_of(request)),
                "lowest_room",
            ),
            (
                "crossings",
                lowering_pb2.LoweringRequest(needed_room=messages.message_of(request)),
                "_choices_of",
            ),
        ):
            with (
                self.subTest(name),
                mock.patch.object(passes, where, side_effect=Unwritable(said)),
            ):
                self.assert_lowers(message, refused)

    def test_a_malformed_request_is_refused_before_it_lowers(self) -> None:
        unset = lowering_pb2.LoweringRequest(first=lowering_pb2.Request())
        spaced = lowering_pb2.LoweringRequest(first=messages.message_of(_narrow()))
        for _ in range(2):
            spaced.first.graph.spacings.add(name="apart", a=["x"], b=["y"], times=1)
        for data, said in (
            (b"\xff", "can't decode"),
            (b"", "its kind (first, drawing, room or needed_room) is unset"),
            (unset.SerializeToString(), "is malformed: request.rules: unset"),
            (
                spaced.SerializeToString(),
                "request.graph: graph.spacings: the name 'apart' repeats",
            ),
        ):
            with self.subTest(said=said):
                status, written, stderr = self.run_lower(data)
                self.assertEqual((status, written), (1, None))
                self.assertIn(said, stderr)

    def test_its_exit_statuses(self) -> None:
        request = lowering_pb2.LoweringRequest(first=messages.message_of(_narrow()))
        data = request.SerializeToString()
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(lower.main(["only-one"]), 2)
        # A bug's exception, a bare ValueError among them, and a Rust panic
        # of an extension's, pyo3's PanicException, which derives from
        # BaseException: its traceback, and no result.
        for bug in (AssertionError("a bug"), ValueError("too many values"), _panic()):
            with (
                self.subTest(bug=type(bug).__name__),
                mock.patch.object(passes, "first", side_effect=bug),
            ):
                status, written, said = self.run_lower(data)
                self.assertEqual((status, written), (3, None))
                self.assertIn(f"{type(bug).__name__}: {bug}", said)
                self.assertIn("Traceback", said)
        # A result that holds what no message may, a conflict's factor of
        # more than 4300 digits, a room's or a failure's (a held kind's, whose
        # text doesn't write it): no result.
        huge = Conflict((Row((("p.y", 1),), 1, None, "p"),), 5, (10**4300,), 1)
        for entry in (
            mock.Mock(return_value=Room(None, conflict=huge)),
            mock.Mock(side_effect=ConstraintError("unheld", huge)),
        ):
            with (
                self.subTest(entry=entry),
                mock.patch.object(passes, "first", entry),
            ):
                status, written, said = self.run_lower(data)
                self.assertEqual((status, written), (3, None))
                self.assertIn(
                    "a conflict's factor 0: more than the 4300 digits that a factor "
                    "may have",
                    said,
                )
        # Its own I/O: a request that isn't there, a result it can't write.
        with tempfile.TemporaryDirectory() as directory:
            missing = str(Path(directory, "missing.binpb"))
            status, written, said = self.run_lower(data, missing, "-")
            self.assertEqual(status, 4)
            self.assertIn("can't read", said)
            source = Path(directory, "request.binpb")
            source.write_bytes(data)
            status, _, said = self.run_lower(data, str(source), directory)
            self.assertEqual(status, 4)
            self.assertIn("can't write", said)

    def program(
        self,
        directory: str,
        result: str,
        request: lowering_pb2.LoweringRequest | None = None,
        **given: Any,
    ) -> subprocess.CompletedProcess[bytes]:
        """The program run on ``request``, by default the first request of
        stacked_pads, written to ``directory``, which is where it runs,
        writing its result to ``result``."""
        files = runfiles.Create()
        assert files is not None
        program = files.Rlocation(
            "_main/ic/ledare/layout/routing/lowering/lower_python"
        )
        assert program is not None
        asked = _stacked() if request is None else request
        Path(directory, "request.binpb").write_bytes(asked.SerializeToString())
        return subprocess.run(
            [program, "request.binpb", result],
            cwd=directory,
            env={**os.environ, **files.EnvVars(), "BUILD_WORKING_DIRECTORY": directory},
            check=False,
            **given,
        )

    def test_it_runs_as_a_program(self) -> None:
        _, expected, _ = self.run_lower(_stacked().SerializeToString())
        with tempfile.TemporaryDirectory() as directory:
            ran = self.program(directory, "-", capture_output=True)
        # Its stderr holds what the native solver logs as it loads, alone.
        self.assertEqual(ran.returncode, 0, ran.stderr.decode())
        self.assertNotIn(b"Traceback", ran.stderr)
        self.assertEqual(ran.stdout, expected)

    def test_a_result_that_cant_be_written_whole_leaves_the_last(self) -> None:
        # Files of 32 bytes at most, which the result is longer than: the
        # write fails, and the last result stays, with nothing beside it.
        def limited() -> None:
            resource.setrlimit(resource.RLIMIT_FSIZE, (32, 32))

        with tempfile.TemporaryDirectory() as directory:
            Path(directory, "result.binpb").write_bytes(b"the last result")
            ran = self.program(
                directory, "result.binpb", capture_output=True, preexec_fn=limited
            )
            self.assertEqual(ran.returncode, 4, ran.stderr.decode())
            self.assertIn(b"can't write result.binpb", ran.stderr)
            self.assertEqual(
                Path(directory, "result.binpb").read_bytes(), b"the last result"
            )
            self.assertEqual(
                sorted(p.name for p in Path(directory).iterdir()),
                ["request.binpb", "result.binpb"],
            )

    def test_stdout_that_cant_be_written_is_its_own_io(self) -> None:
        # A full device, and a pipe whose reader has gone: 4, with nothing
        # else on stderr, as the interpreter's flush at exit would say. The
        # result, no room, is two bytes, which stdout's buffer holds until
        # it is flushed.
        small = lowering_pb2.LoweringRequest(needed_room=messages.message_of(_bare()))
        with tempfile.TemporaryDirectory() as directory:
            with open("/dev/full", "wb") as full:
                ran = self.program(
                    directory, "-", small, stdout=full, stderr=subprocess.PIPE
                )
            read, write = os.pipe()
            os.close(read)
            try:
                gone = self.program(
                    directory, "-", small, stdout=write, stderr=subprocess.PIPE
                )
            finally:
                os.close(write)
        for case, run in (("full", ran), ("pipe", gone)):
            with self.subTest(stdout=case):
                self.assertEqual(run.returncode, 4, run.stderr.decode())
                self.assertIn(b"can't write -", run.stderr)
                self.assertNotIn(b"Exception ignored", run.stderr)


if __name__ == "__main__":
    unittest.main()
