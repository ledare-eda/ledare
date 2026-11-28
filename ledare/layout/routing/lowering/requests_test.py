"""Tests the lowering's requests (`lowered.first`, `lowered.drawing`;
decisions/routing.md, "The lowering is a pure function from data to
data, ..."): the rows that a request holds, the lowering's own
(`lowered.rows_of`), field by field, as values that hold nothing of the
placement's, their objects records with the role and the net that the
graph's order read from their names before (`Object`); the records of the
blocks that rows of cells place, which reach the request's message as the
placement gave them (rows/matched_fixture.py); and lowered.py's encoding of
its requests, and messages.py's reading of a drawing request's message
whose alignment and frames' rows name no row. The first request's decision
built again and drawn, a drawing request's message edited as its records
could hold it otherwise, a decision's member that names no via, a lowering's report of its open
choices stated back (pins.py's `pinning`, recorded in
routing/testdata/pins_cases.txtpb), and the program's paths through its
public messages alone, are the drawing's lowering cases'
(draw/lowering_cases/requests_tests.rs, stated_tests.rs, paths_tests.rs;
proposals/layout_in_rust.md, step 17). The same on Ledare's cases on Stick
are the drawing's lowering cases' too (stick_requests_tests.rs), which the
cases' requests_test shares this test's checks with (request_checks.py)."""

from __future__ import annotations

import copy
import dataclasses
import threading
import unittest
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from contextvars import Context, copy_context
from typing import Any
from unittest import mock

from ledare import units
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    Snapshot,
)
from ledare.layout.routing import graph as core
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import DrawnGraph, objects_of
from ledare.layout.routing.lowering import (
    lowering_pb2,
    messages,
    request_checks,
)
from ledare.layout.routing.lowering.request import Drawing, Request
from ledare.layout.routing.lowering.request_checks import Lowering, on
from ledare.layout.routing.lowering.results import (
    Decision,
    Drawn,
)
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.rows import matched_fixture
from ledare.layout.stick.cases import case_drawing
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Block, Netlist, ground, inout

# x's m2 track w, 4 um wide, between two pins beyond the rows, which an
# order holds between the upper row and the lower: the rows' gap, auto,
# widens for it.
ROWS = core.Graph(
    (core.Pin("w0", "w0"), core.Pin("w1", "w1")),
    (core.Segment("w", "m2", "w0", "w1", "right"),),
    orders=(SpatialOrder("top_to_bottom", ("row.upper", "w", "row.lower")),),
    widths=(core.Width("wide", ("x",), 4000, ("m2",)),),
)
ROWS_PINS = {
    "w0": Shape("m2", Rect(-12000, -8000, -8000, 12000), "x"),
    "w1": Shape("m2", Rect(8000, -8000, 12000, 12000), "x"),
}


# x's m2 column w, 4 um wide, between two pins below and above the frames,
# which an order holds between the left frame's row and the right's: the
# frames' gap, auto, widens for it.
FRAMES = core.Graph(
    (core.Pin("w0", "w0"), core.Pin("w1", "w1")),
    (core.Segment("w", "m2", "w0", "w1", "up"),),
    orders=(SpatialOrder("left_to_right", ("row.left", "w", "row.right")),),
    widths=(core.Width("wide", ("x",), 4000, ("m2",)),),
)
FRAMES_PINS = {
    "w0": Shape("m2", Rect(-8000, -12000, 20000, -8000), "x"),
    "w1": Shape("m2", Rect(-8000, 16000, 20000, 20000), "x"),
}


def _block(pdk: pdks.Pdk) -> Block:
    """M1 and M2, each a diode of two fingers."""
    device = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="y", g="y", s="vss", b="vss")
    return netlist.build("requests", [inout("x"), inout("y"), ground("vss")])


def _rows(gap: int | None = None) -> tuple[Layout, NativeRows]:
    """M1 above M2 and vss's tap on gf180mcuD, M1's gap to M2 pinned at
    ``gap`` nm, or auto where None."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(_block(pdk), pdk)
    native = layout.place_declarations(
        case_drawing.declarations(
            case_drawing.transistors("upper", "M1", sd="down"),
            case_drawing.transistors("lower", "M2", sd="up"),
            case_drawing.taps("vss", "vss"),
            gaps=[case_drawing.least() if gap is None else gap, 0],
        )
    )
    return layout, native


def _frames() -> tuple[Layout, NativeRows]:
    """M1 and its tap in a frame left of M2 and its, on gf180mcuD, the gap
    between the frames auto."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(_block(pdk), pdk)
    native = layout.place_declarations(
        case_drawing.frames(
            case_drawing.frame(
                "one",
                case_drawing.transistors("left", "M1", sd="down"),
                case_drawing.taps("lt", "vss"),
            ),
            case_drawing.frame(
                "two",
                case_drawing.transistors("right", "M2", sd="down"),
                case_drawing.taps("rt", "vss"),
            ),
            gaps=[case_drawing.least()],
            align="top",
        )
    )
    return layout, native


def _capacitors() -> NativeRows:
    """A MIM capacitor's row above a diode's and vss's tap on gf180mcuD:
    rows whose capacitor's plates have spaces of their own
    (`object_spaces`)."""
    pdk = pdks.load("gf180mcuD")
    netlist = Netlist()
    mim = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
    netlist.add("C1", mim, a="x", b="vss")
    device = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    block = netlist.build("capacitor", [inout("x"), ground("vss")])
    layout = Layout(block, pdk)
    return layout.place_declarations(
        case_drawing.declarations(
            case_drawing.capacitors("cc", "C1", contacts="left"),
            case_drawing.transistors("diode", "M1", sd="down"),
            case_drawing.taps("vss", "vss"),
        )
    )


class DrawingMessageTest(unittest.TestCase):
    """A drawing request's message read by messages.py and written again is
    itself, where its records hold entries of no row: the frames'
    alignment's entries after the frames, and a frame's row list's inner
    entry. That the program reads each and draws the same column is the
    drawing's lowering cases' (draw/lowering_cases/paths_tests.rs); this is
    the Python's own reading, which goes with lowered.py
    (proposals/layout_in_rust.md, step 17)."""

    def test_alignment_tail_and_inner_frame_entries_survive_the_messages(
        self,
    ) -> None:
        layout, native = _frames()
        objects = {
            n: dataclasses.replace(o, layers=()) for n, o in objects_of(native).items()
        }
        snapshot = layout.snapshot()
        request = lowered.request_of(snapshot, FRAMES, FRAMES_PINS, objects)
        decision = lowered.first(request)
        assert isinstance(decision, Decision)
        placed = snapshot.widened(decision.gaps, decision.apart)
        assert placed.native_rows is not None
        written = messages.message_of(
            Drawing(
                request,
                decision,
                lowered.rows_of(placed.native_rows),
                tuple(placed.shapes),
                placed.extent,
            )
        )
        for edit in ("alignment tail", "inner entry"):
            with self.subTest(edit):
                message = copy.deepcopy(written)
                for rows in (message.first.placed.native_rows, message.native_rows):
                    if edit == "alignment tail":
                        rows.ClearField("align")
                        rows.align.rows.rows.extend(("lt", "rt", "gone"))
                    else:
                        rows.frames[0].rows.insert(1, "gone")
                decoded = messages.drawing_of_message(message)
                self.assertEqual(messages.message_of(decoded), message)


class RowsOfTest(request_checks.RowsOfChecks):
    """The lowering's rows (`lowered.rows_of`) on a stack of rows, on frames
    side by side and on a capacitor's row; on Ledare's cases, the cases'
    requests_test's (ledare/layout/stick/cases)."""

    def natives(self) -> dict[str, NativeRows]:
        return {
            "rows": _rows()[1],
            "frames": _frames()[1],
            "capacitors": _capacitors(),
            "matched": matched_fixture.placed(Tech(pdks.load("gf180mcuD"))),
        }


class RecordsTest(unittest.TestCase):
    """The records of the blocks that rows of cells place (rows/matched.rs)
    through the lowering's request: `lowered.rows_of` takes them, and the
    request's message carries them as the placement's result gave them, and
    back."""

    def test_the_request_carries_the_placements_records(self) -> None:
        # host's three groups and three cells' channels, in a request whose
        # rows are the matched placement's: its message's rows hold them as
        # the placement's own message does, field for field, and they come
        # back from it as the lowering's rows took them.
        native = matched_fixture.placed(Tech(pdks.load("gf180mcuD")))
        assert native.placed is not None
        given = native.placed.rows
        self.assertEqual(len(given.matched_groups), 3)
        self.assertEqual(len(given.placed_channels), 3)
        layout, rows = _rows()
        request = lowered.request_of(
            layout.snapshot(), ROWS, ROWS_PINS, objects_of(rows)
        )
        request = dataclasses.replace(
            request,
            placed=dataclasses.replace(
                request.placed, native_rows=lowered.rows_of(native)
            ),
        )
        written = messages.message_of(request).placed.native_rows
        self.assertEqual(list(written.matched_groups), list(given.matched_groups))
        self.assertEqual(list(written.placed_channels), list(given.placed_channels))
        back = messages.request_of_message(messages.message_of(request))
        assert back.placed.native_rows is not None
        self.assertEqual(back.placed.native_rows.matched_groups, native.matched_groups)
        self.assertEqual(
            back.placed.native_rows.placed_channels, native.placed_channels
        )


class EncodingTest(unittest.TestCase):
    """Reuse belongs to one unhooked lowering, with public entries intact."""

    given: Lowering
    first_result: lowering_pb2.Result
    drawing_result: lowering_pb2.Result
    direct: Drawing
    placed: Snapshot
    expected: tuple[bytes, bytes]

    @classmethod
    def setUpClass(cls) -> None:
        layout, native = _rows()
        cls.given = on(layout, native, ROWS, ROWS_PINS)
        request = lowered.request_of(
            cls.given.snapshot, cls.given.graph, cls.given.pins, cls.given.objects
        )
        first = lowering_pb2.LoweringRequest(first=messages.message_of(request))
        cls.first_result = lowered.result_of(first)
        decision = messages.decision_of_message(cls.first_result.decision)
        placed = cls.given.snapshot.widened(decision.gaps, decision.apart)
        cls.placed = placed
        assert placed.native_rows is not None
        cls.direct = Drawing(
            request,
            decision,
            lowered.rows_of(placed.native_rows),
            tuple(placed.shapes),
            placed.extent,
        )
        drawing = lowering_pb2.LoweringRequest(drawing=messages.message_of(cls.direct))
        cls.drawing_result = lowered.result_of(drawing)
        assert cls.drawing_result.WhichOneof("result") == "drawn"
        cls.expected = (first.SerializeToString(), drawing.SerializeToString())

    def setUp(self) -> None:
        self.handed: list[lowering_pb2.LoweringRequest] = []

    def reply(self, request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
        self.handed.append(
            lowering_pb2.LoweringRequest.FromString(request.SerializeToString())
        )
        result = (
            self.first_result
            if request.WhichOneof("request") == "first"
            else self.drawing_result
        )
        return lowering_pb2.Result.FromString(result.SerializeToString())

    def lower(
        self, run: lowered.Run | None = None, given: Lowering | None = None
    ) -> DrawnGraph:
        given = self.given if given is None else given
        return lowered.lower_with(
            given.snapshot,
            given.graph,
            given.pins,
            given.objects,
            run=self.reply if run is None else run,
        )

    def encodes(self, call: Callable[[], object]) -> int:
        with mock.patch.object(
            messages, "_request_message", wraps=messages._request_message
        ) as encode:
            call()
        return encode.call_count

    def test_one_first_encoding_preserves_both_complete_payloads(self) -> None:
        self.assertEqual(self.encodes(self.lower), 1)
        self.assertEqual(
            tuple(m.SerializeToString() for m in self.handed), self.expected
        )

    def test_public_direct_entries_and_conversions_are_fresh(self) -> None:
        def direct() -> None:
            for _ in range(2):
                lowered.first(self.direct.first, self.reply)
                lowered.drawing(self.direct, self.reply)
                messages.message_of(self.direct)

        self.assertEqual(self.encodes(direct), 6)
        self.assertEqual(
            tuple(m.SerializeToString() for m in self.handed), self.expected * 2
        )
        request = dataclasses.replace(
            self.direct.first, pins={"bad": Shape("m1", Rect(0, 0, 1, 100), "x\ud800")}
        )
        with self.assertRaisesRegex(LayoutError, "pins.*bad.*net"):
            lowered.drawing(dataclasses.replace(self.direct, first=request), self.reply)

    def test_public_recording_hooks_keep_the_fresh_path_and_call_order(self) -> None:
        with (
            mock.patch.object(lowered, "first", wraps=lowered.first) as first,
            mock.patch.object(lowered, "drawing", wraps=lowered.drawing) as drawing,
        ):
            self.assertEqual(self.encodes(self.lower), 2)
        first.assert_called_once()
        drawing.assert_called_once()
        self.assertIs(drawing.call_args.args[0].first, first.call_args.args[0])
        self.assertEqual(
            tuple(m.SerializeToString() for m in self.handed), self.expected
        )

    def test_a_hook_can_mutate_the_owned_request_after_first(self) -> None:
        first = lowered.first

        def hooked(
            request: Request, run: lowered.Run | None = None
        ) -> Drawn | Decision:
            found = first(request, run)
            request.rules.Clear()
            request.circuit.module.Clear()
            # A hook may even replace a frozen field outside its public API.
            object.__setattr__(request, "widen", not request.widen)
            return found

        with mock.patch.object(lowered, "first", hooked):
            self.assertEqual(self.encodes(self.lower), 2)
        before, after = self.handed
        self.assertTrue(before.first.rules.ByteSize())
        self.assertFalse(after.drawing.first.rules.ByteSize())
        self.assertFalse(after.drawing.first.circuit.module.ByteSize())
        self.assertNotEqual(before.first.widen, after.drawing.first.widen)

    def test_a_substituted_first_and_a_skipped_first_encode_fall_back(self) -> None:
        first = lowered.first

        def substituted(
            request: Request, run: lowered.Run | None = None
        ) -> Drawn | Decision:
            return first(dataclasses.replace(request, widen=not request.widen), run)

        with mock.patch.object(lowered, "first", substituted):
            self.assertEqual(self.encodes(self.lower), 2)
        self.assertNotEqual(
            self.handed[0].first.widen, self.handed[1].drawing.first.widen
        )
        self.handed.clear()
        with mock.patch.object(lowered, "first", return_value=self.direct.decision):
            self.assertEqual(self.encodes(self.lower), 1)
        self.assertEqual([m.WhichOneof("request") for m in self.handed], ["drawing"])

    def test_a_request_builder_hook_keeps_its_exposed_request_fresh(self) -> None:
        builder = lowered.request_of
        for restores_itself in (False, True):
            with self.subTest(restores_itself=restores_itself):
                exposed: list[Request] = []

                def build(*args: Any, **kwargs: Any) -> Request:
                    request = builder(*args, **kwargs)
                    exposed.append(request)
                    if restores_itself:
                        patch.stop()
                    return request

                def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
                    result = self.reply(request)
                    if request.WhichOneof("request") == "first":
                        exposed[0].rules.Clear()
                    return result

                self.handed.clear()
                patch = mock.patch.object(lowered, "request_of", build)
                patch.start()
                try:
                    self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
                finally:
                    patch.stop()
                self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())

    def test_a_public_encoder_hook_keeps_its_exposed_request_fresh(self) -> None:
        encode = messages.message_of
        exposed: list[Request] = []

        def encoding(value: Any) -> Any:
            if isinstance(value, Request):
                exposed.append(value)
            return encode(value)

        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            result = self.reply(request)
            if request.WhichOneof("request") == "first":
                exposed[0].rules.Clear()
            return result

        with mock.patch.object(messages, "message_of", encoding):
            self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
        self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())

    def test_runner_mutation_cannot_poison_the_retained_message(self) -> None:
        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            result = self.reply(request)
            if request.WhichOneof("request") == "first":
                request.first.Clear()
            return result

        self.assertEqual(self.encodes(lambda: self.lower(run)), 1)
        self.assertEqual(
            tuple(m.SerializeToString() for m in self.handed), self.expected
        )

    def test_a_late_drawing_hook_disables_reuse_even_if_it_restores_itself(
        self,
    ) -> None:
        drawing = lowered.drawing
        factory = lowered._drawing_of
        widened = Snapshot.widened
        for installed_at in ("runner", "placement", "construction"):
            for restores_itself in (False, True):
                with self.subTest(at=installed_at, restores_itself=restores_itself):
                    calls: list[Drawing] = []

                    def hooked(
                        request: Drawing, run: lowered.Run | None = None
                    ) -> Drawn:
                        calls.append(request)
                        if restores_itself:
                            patch.stop()
                        request.first.rules.Clear()
                        return drawing(request, run)

                    patch = mock.patch.object(lowered, "drawing", hooked)

                    def run(
                        request: lowering_pb2.LoweringRequest,
                    ) -> lowering_pb2.Result:
                        result = self.reply(request)
                        if (
                            installed_at == "runner"
                            and request.WhichOneof("request") == "first"
                        ):
                            patch.start()
                        return result

                    def place(
                        snapshot: Snapshot, *args: Any, **kwargs: Any
                    ) -> Snapshot:
                        placed = widened(snapshot, *args, **kwargs)
                        if installed_at == "placement":
                            patch.start()
                        return placed

                    def construct(
                        request: Request, decision: Decision, snapshot: Snapshot
                    ) -> Drawing:
                        result = factory(request, decision, snapshot)
                        if installed_at == "construction":
                            patch.start()
                        return result

                    self.handed.clear()
                    try:
                        with (
                            mock.patch.object(Snapshot, "widened", place),
                            mock.patch.object(lowered, "_drawing_of", construct),
                        ):
                            self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
                    finally:
                        patch.stop()
                    self.assertEqual(len(calls), 1)
                    self.assertTrue(self.handed[0].first.rules.ByteSize())
                    self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())

    def test_drawing_construction_cannot_restore_discarded_reuse(self) -> None:
        drawing = lowered.drawing
        factory = lowered._drawing_of

        def hooked(request: Drawing, run: lowered.Run | None = None) -> Drawn:
            return drawing(request, run)

        patch = mock.patch.object(lowered, "drawing", hooked)

        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            result = self.reply(request)
            if request.WhichOneof("request") == "first":
                patch.start()
            return result

        def construct(
            request: Request, decision: Decision, snapshot: Snapshot
        ) -> Drawing:
            # An entry replaced after first already disables reuse, even if
            # construction restores it before the drawing dispatch checks it.
            patch.stop()
            request.rules.Clear()
            return factory(request, decision, snapshot)

        try:
            with mock.patch.object(lowered, "_drawing_of", construct):
                self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
        finally:
            patch.stop()
        self.assertTrue(self.handed[0].first.rules.ByteSize())
        self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())

    def test_a_self_restoring_first_hook_keeps_later_mutations_fresh(self) -> None:
        first = lowered.first

        def hooked(
            request: Request, run: lowered.Run | None = None
        ) -> Drawn | Decision:
            patch.stop()
            found = first(request, run)
            request.rules.Clear()
            return found

        patch = mock.patch.object(lowered, "first", hooked)
        with patch:
            self.assertEqual(self.encodes(self.lower), 2)
        self.assertTrue(self.handed[0].first.rules.ByteSize())
        self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())
        self.assertEqual(self.encodes(self.lower), 1)

    def test_nested_calls_and_errors_do_not_restore_invalidated_reuse(self) -> None:
        drawing = lowered.drawing
        for fails in (False, True):
            with self.subTest(fails=fails):

                def hooked(request: Drawing, run: lowered.Run | None = None) -> Drawn:
                    patch.stop()
                    # The nested unhooked call may reuse its own encoding, but
                    # must restore the outer call's disabled scope on return.
                    self.lower()
                    request.first.rules.Clear()
                    if fails:
                        raise RuntimeError("hook stopped")
                    return drawing(request, run)

                patch = mock.patch.object(lowered, "drawing", hooked)

                def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
                    result = self.reply(request)
                    if request.WhichOneof("request") == "first":
                        patch.start()
                    return result

                def lower() -> None:
                    if fails:
                        with self.assertRaisesRegex(RuntimeError, "hook stopped"):
                            self.lower(run)
                    else:
                        self.lower(run)

                self.handed.clear()
                try:
                    self.assertEqual(self.encodes(lower), 2 if fails else 3)
                finally:
                    patch.stop()
                if not fails:
                    self.assertFalse(self.handed[-1].drawing.first.rules.ByteSize())
                self.assertIsNone(lowered._ENCODING.get())
                self.assertEqual(self.encodes(self.lower), 1)
                self.assertEqual(
                    self.encodes(lambda: lowered.drawing(self.direct, self.reply)), 1
                )

    def test_a_copied_context_cannot_restore_discarded_reuse(self) -> None:
        drawing = lowered.drawing
        copied: list[Context] = []

        def hooked(request: Drawing, run: lowered.Run | None = None) -> Drawn:
            patch.stop()
            request.first.rules.Clear()
            # This copy predates invalidation. It must see the same disabled
            # transaction even after the public entry has been restored.
            return copied[0].run(drawing, request, run)

        patch = mock.patch.object(lowered, "drawing", hooked)

        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            result = self.reply(request)
            if request.WhichOneof("request") == "first":
                copied.append(copy_context())
                patch.start()
            return result

        try:
            self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
        finally:
            patch.stop()
        self.assertTrue(self.handed[0].first.rules.ByteSize())
        self.assertFalse(self.handed[1].drawing.first.rules.ByteSize())
        self.assertEqual(self.encodes(self.lower), 1)

    def test_every_new_drawing_field_is_still_validated(self) -> None:
        # A shape by its net, which isn't UTF-8, as no `Rect` holds an edge
        # past 64 bits; and the extent none refuses, as it is a `Rect`.
        bad = Shape("m1", Rect(0, 0, 100, 100), "x\ud800")
        edits: tuple[tuple[str, Callable[[Drawing], Drawing]], ...] = (
            (
                "decision.row_offsets",
                lambda d: dataclasses.replace(
                    d,
                    decision=dataclasses.replace(
                        d.decision, row_offsets={"upper": 2**63}
                    ),
                ),
            ),
            (
                "native_rows.least",
                lambda d: dataclasses.replace(
                    d, native_rows=dataclasses.replace(d.native_rows, least=(2**63,))
                ),
            ),
            (
                "shapes",
                lambda d: dataclasses.replace(d, shapes=(bad,)),
            ),
        )
        factory = lowered._drawing_of
        for field, edit in edits:
            with self.subTest(field=field):

                def changed(
                    request: Request, decision: Decision, snapshot: Snapshot
                ) -> Drawing:
                    return edit(factory(request, decision, snapshot))

                with (
                    mock.patch.object(lowered, "_drawing_of", changed),
                    mock.patch.object(
                        messages, "_request_message", wraps=messages._request_message
                    ) as encode,
                ):
                    with self.assertRaisesRegex(LayoutError, "drawing." + field):
                        self.lower()
                self.assertEqual(encode.call_count, 1)

    def test_separate_and_failed_calls_leave_direct_drawing_fresh(self) -> None:
        self.assertEqual(self.encodes(lambda: (self.lower(), self.lower())), 2)
        for kind in ("first", "drawing"):

            def fails(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
                if request.WhichOneof("request") == kind:
                    raise RuntimeError("runner stopped")
                return self.reply(request)

            with self.assertRaisesRegex(RuntimeError, "runner stopped"):
                self.lower(fails)
            self.assertEqual(
                self.encodes(lambda: lowered.drawing(self.direct, self.reply)), 1
            )
            self.assertEqual(self.encodes(self.lower), 1)

    def test_nested_lowering_restores_the_outer_encoding(self) -> None:
        def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
            if request.WhichOneof("request") == "first":
                self.lower()
            return self.reply(request)

        self.assertEqual(self.encodes(lambda: self.lower(run)), 2)
        self.assertEqual(
            [m.WhichOneof("request") for m in self.handed],
            ["first", "drawing", "first", "drawing"],
        )

    def test_concurrent_lowerings_keep_their_own_complete_first(self) -> None:
        barrier = threading.Barrier(2)

        def one(width: int) -> tuple[bytes, bytes]:
            held: list[lowering_pb2.LoweringRequest] = []
            given = dataclasses.replace(
                self.given,
                graph=dataclasses.replace(
                    ROWS, widths=(dataclasses.replace(ROWS.widths[0], nm=width),)
                ),
            )

            def run(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
                held.append(
                    lowering_pb2.LoweringRequest.FromString(request.SerializeToString())
                )
                if request.WhichOneof("request") == "first":
                    barrier.wait(timeout=10)
                return self.reply(request)

            self.lower(run, given)
            first, drawing = held
            return (
                first.first.SerializeToString(),
                drawing.drawing.first.SerializeToString(),
            )

        def both() -> None:
            # Place native rows before starting threads; this checks context
            # isolation with Python work on one CPU, not parallel native solves.
            with (
                mock.patch.object(Snapshot, "widened", return_value=self.placed),
                ThreadPoolExecutor(max_workers=2) as pool,
            ):
                a, b = tuple(pool.map(one, (4000, 5000)))
            self.assertEqual(a[0], a[1])
            self.assertEqual(b[0], b[1])
            self.assertNotEqual(a[0], b[0])

        self.assertEqual(self.encodes(both), 2)


if __name__ == "__main__":
    unittest.main()
