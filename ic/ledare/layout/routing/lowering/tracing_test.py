"""The lowering's trace, written by its test-only hook (tracing.py), of the
Python library, which lowers the layouts' requests in this process here
(in_process.py): on a picture fixture, and on the landing fixture's track
with its rows too near, the room that they need, and image_gaps_test.py's
rows whose solve narrows its conflict, every kind of event and every
request occurs; the hook changes nothing that the lowering draws; each call names
its metric, after its native calls; a trace cut after any event decodes as
the events so far; a request through the package's export is traced; and on
metrics called directly, a minimum that the cache answers calls no solver, a
conflict carries its certificate, metrics that die keep their places, a
conflict asked directly is a call of its own, a native call is of the metric
whose rows it was given, a recording within another ends alone, and nothing
is traced outside a request; only the named import sites are rebound; and a
failure is of its own class's kind."""

from __future__ import annotations

import struct
import sys
import types
import unittest
from collections import Counter
from typing import Any, ClassVar
from unittest import mock

import numpy as np

from ic.ledare import units
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.layout import Layout, auto, row, tap
from ic.ledare.layout.routing import lowered, lowering
from ic.ledare.layout.routing.lowered import objects_of
from ic.ledare.layout.routing.lowering import (
    _cpsat,
    in_process,
    passes,
    trace_pb2,
    tracing,
)
from ic.ledare.layout.routing.lowering import metric as metric_module
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import (
    BoxDependent,
    ConstraintError,
    Fault,
    IntegerMetric,
    Row,
    Unanchored,
    Unwritable,
    _Arrays,
)
from ic.ledare.layout.routing.lowering.placing import Expr
from ic.ledare.layout.routing.lowering.results import Band, Crossing
from ic.ledare.layout.routing.pictures import (
    draw,
    expand,
    fixture_goldens,
    mirror_y,
    parse,
)
from ic.ledare.layout.routing.pictures.landing_cases import CASES
from ic.ledare.layout.rows.native import Gap
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import CommonCentroid
from ic.ledare.schematic.schematic import Netlist, ground, inout

# A fixture whose requests make every event of a lowering that draws: a
# drawing request after its first, minima of the room, and metrics that
# settling a decide pass's choices makes, which carry their work in.
_FIXTURES = (("frames", "top gaps=auto", "sky130A"),)

# The arrays that each of the native solver's entries takes (_cpsat.pyi).
_ARRAYS = {"solve": 15, "minimize": 10, "narrow": 7}


def _track(pdk: pdks.Pdk, gaps: tuple[Gap, ...]) -> tuple[Layout, Any, Any]:
    """The landing fixture's track on rows at ``gaps``, as room_test.py
    places them: the layout, its rows and its expansion, not drawn."""
    case = CASES["track"]
    layout = Layout(case.block(pdk), pdk)
    native = layout.place_rows(
        row("M1 | M1", name="upper", sd="down"),
        row("M5 M0 | M0 M5", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=gaps,
    )
    expansion = expand(case.routing(), native, name="track", symmetry=case.symmetry)
    return layout, native, expansion


# image_gaps_test.py's rows, each the image of its own, a to b's gap free
# and its image's, c to d, pinned where a to b's two tracks can't fit: its
# solve finds the rows infeasible and narrows them to a conflict.
_IMAGE_GAPS = """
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


def _image_gaps(pdk: pdks.Pdk) -> None:
    """image_gaps_test.py's pair, c to d pinned at 600 nm, which fails."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(8), l=core.min_length_nm, fingers=8)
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
    expansion = expand(parse(_IMAGE_GAPS), native, name="image_gaps", symmetry=symmetry)
    try:
        draw(layout, expansion, native)
    except ConstraintError as error:
        str(error)
    else:
        raise AssertionError("the image gaps drew")


def _kinds(traces: list[trace_pb2.Trace]) -> Counter[str]:
    found: Counter[str] = Counter()
    for trace in traces:
        for event in trace.events:
            kind = str(event.WhichOneof("kind"))
            found[f"native.{event.native.entry}" if kind == "native" else kind] += 1
    return found


def _work(bits: int) -> float:
    (value,) = struct.unpack("<d", struct.pack("<Q", bits))
    return value


class TracingTest(unittest.TestCase):
    traces: ClassVar[list[trace_pb2.Trace]] = []

    @classmethod
    def setUpClass(cls) -> None:
        pdk = pdks.load("sky130A")
        with in_process.python_lowering(), tracing.recording() as traces:
            for family, name, pdk_name in _FIXTURES:
                (fixture,) = (
                    f for f in fixture_goldens.fixtures(family) if f.name == name
                )
                fixture.drawn(pdk_name)
            # Rows too near: the first request fails, and its room, asked
            # for by the message, is a request of its own; and the room that
            # the rows as placed need.
            layout, native, expansion = _track(pdk, (0, 0))
            try:
                draw(layout, expansion, native)
            except ConstraintError as error:
                str(error)
            else:
                raise AssertionError("the track drew on rows too near")
            layout, native, expansion = _track(pdk, (0, 0))
            lowered.room(
                layout.snapshot(), expansion.graph, native.pins, objects_of(native)
            )
            # Rows whose solve narrows its conflict.
            _image_gaps(pdk)
        cls.traces = traces

    def test_every_kind_of_event_and_every_request_occurs(self) -> None:
        kinds = _kinds(self.traces)
        for kind in (
            "assembled",
            "discovered",
            "model",
            "solve",
            "minimum",
            "anchored",
            "native.solve",
            "native.minimize",
            "native.narrow",
            "drawn",
        ):
            self.assertIn(kind, kinds)
        self.assertEqual({t.entry for t in self.traces}, set(tracing.ENTRIES))

    def test_the_hook_changes_nothing_that_the_lowering_draws(self) -> None:
        family, name, pdk_name = _FIXTURES[0]
        (fixture,) = (f for f in fixture_goldens.fixtures(family) if f.name == name)
        with in_process.python_lowering():
            with tracing.recording() as traces:
                traced = fixture.entry(pdk_name)
            self.assertTrue(traces)
            self.assertEqual(traced, fixture.entry(pdk_name))

    def test_each_call_names_its_metric_after_its_native_calls(self) -> None:
        for trace in self.traces:
            models = 0
            natives: list[trace_pb2.Native] = []
            for event in trace.events:
                kind = event.WhichOneof("kind")
                if kind == "model":
                    self.assertFalse(natives)
                    models += 1
                elif kind == "native":
                    native = event.native
                    self.assertEqual(len(native.arrays), _ARRAYS[native.entry])
                    self.assertTrue(all(len(a) == 32 for a in native.arrays))
                    natives.append(native)
                elif kind in ("solve", "minimum", "anchored", "conflict"):
                    place = getattr(event, kind).metric
                    self.assertLess(place, models)
                    self.assertTrue(all(n.metric == place for n in natives))
                    natives = []
                else:
                    self.assertFalse(natives)
            self.assertFalse(natives)

    def test_a_metric_that_settling_makes_carries_its_work_in(self) -> None:
        works = [
            _work(e.model.work)
            for t in self.traces
            for e in t.events
            if e.WhichOneof("kind") == "model"
        ]
        self.assertTrue(all(w >= 0 for w in works))
        self.assertTrue(any(w > 0 for w in works))

    def test_a_failed_solve_carries_its_conflict(self) -> None:
        failed = [
            e.solve.failure
            for t in self.traces
            for e in t.events
            if e.WhichOneof("kind") == "solve" and e.solve.HasField("failure")
        ]
        self.assertTrue(failed)
        self.assertTrue(all(f.kind == trace_pb2.Failure.CONSTRAINT for f in failed))
        self.assertTrue(any(f.conflict.rows for f in failed))

    def test_a_trace_cut_after_any_event_decodes_as_the_events_so_far(
        self,
    ) -> None:
        trace = max(self.traces, key=lambda t: len(t.events))
        written = trace_pb2.Trace(entry=trace.entry).SerializeToString()
        for n, event in enumerate(trace.events):
            written += trace_pb2.Trace(events=[event]).SerializeToString()
            if n % 50 and n != len(trace.events) - 1:
                continue
            cut = trace_pb2.Trace.FromString(written)
            self.assertEqual(cut.entry, trace.entry)
            self.assertEqual(list(cut.events), list(trace.events[: n + 1]))
        self.assertEqual(trace_pb2.Trace.FromString(written), trace)


class DirectTest(unittest.TestCase):
    """Metrics called directly, within a request of the test's own."""

    def test_a_minimum_that_the_cache_answers_calls_no_solver(self) -> None:
        rows = [Row((("x", 1),), 3, None, "x past 3"), Row((("$zero", 1),), 0, 0, "o")]
        with tracing.recording() as traces, tracing.requesting("first"):
            metric = IntegerMetric(["$zero", "x"], rows)
            self.assertEqual(metric.minimum({"x": 1}), 3)
            self.assertEqual(metric.minimum({"x": 1}), 3)
            self.assertTrue(metric.anchored({"x": 3}))
        (trace,) = traces
        kinds = [e.WhichOneof("kind") for e in trace.events]
        self.assertEqual(
            kinds, ["model", "native", "minimum", "minimum", "native", "anchored"]
        )
        model, _, first, again, _, anchored = trace.events
        self.assertEqual(list(model.model.variables), ["$zero", "x"])
        self.assertEqual(model.model.rows[0].reason, "x past 3")
        self.assertFalse(model.model.rows[0].HasField("upper"))
        self.assertEqual(model.model.rows[1].upper, 0)
        self.assertEqual((first.minimum.least, again.minimum.least), (3, 3))
        self.assertTrue(anchored.anchored.anchored)

    def test_a_metric_that_settling_makes_carries_its_work_in_called_or_not(
        self,
    ) -> None:
        # A choice that settling replaces by its option, and a sum that
        # keeps a metric after it: settle builds one, which carries in the
        # work of the solve's, whether or not anything calls it after.
        def settled(called: bool) -> tuple[list[float], float]:
            with tracing.recording() as traces, tracing.requesting("first"):
                c = Constraints(grid=5)
                c.add("$zero", "a", 0, "a from the origin")
                c.add("$zero", "b", 0, "b from the origin")
                c.summed((("a", 1), ("b", 1)), 10, "a and b together")
                c.one_of(
                    "apart",
                    [
                        [("a", "b", 5, "b right of a", ())],
                        [("b", "a", 5, "a right of b", ())],
                    ],
                    "a and b apart",
                    (),
                    100,
                )
                c.settle(c.solve())
                assert c.metric is not None
                carried = c.metric.work
                if called:
                    c.bound("a", "b")
            (trace,) = traces
            works = [
                _work(e.model.work)
                for e in trace.events
                if e.WhichOneof("kind") == "model"
            ]
            return works, carried

        for called in (False, True):
            with self.subTest(called=called):
                works, carried = settled(called)
                self.assertGreater(carried, 0)
                self.assertEqual(works, [0.0, carried])

    def test_a_value_past_64_bits_is_traced_in_decimal(self) -> None:
        # Two differences in a row from the origin, b at their sum: past half
        # the box, so `lowest` asks whether a point within it has b there,
        # which it hasn't, a BoxDependent, with the hook as without it; the
        # anchored value b is written in its coefficient where it fits 64
        # bits, and in decimal where it passes them.
        most = 2**63 - 1

        def lowest(distance: int) -> None:
            c = Constraints(1)
            c.add("$zero", "a", distance, "first")
            c.add("a", "b", distance, "second")
            c.lowest(["b"])

        for distance, written in (
            (most // 2, trace_pb2.Term(variable="b", coefficient=most - 1)),
            (most, trace_pb2.Term(variable="b", wide=str(2 * most))),
        ):
            with self.subTest(distance=distance):
                with self.assertRaises(BoxDependent):
                    lowest(distance)
                with tracing.recording() as traces, tracing.requesting("first"):
                    with self.assertRaises(BoxDependent):
                        lowest(distance)
                (trace,) = traces
                (anchored,) = [
                    e.anchored for e in trace.events if e.HasField("anchored")
                ]
                self.assertEqual(list(anchored.values), [written])
        for offset, written in (
            (most, trace_pb2.Expression(variable="x", offset=most)),
            (most + 1, trace_pb2.Expression(variable="x", wide=str(most + 1))),
            (-most - 1, trace_pb2.Expression(variable="x", offset=-most - 1)),
            (-most - 2, trace_pb2.Expression(variable="x", wide=str(-most - 2))),
        ):
            self.assertEqual(tracing._expression(Expr("x", offset)), written)

    def test_a_conflict_carries_its_certificate(self) -> None:
        rows = [
            Row((("x", 1),), 5, None, "x past 5"),
            Row((("x", -1),), -2, None, "x before 2"),
            Row((("$zero", 1),), 0, 0, "o"),
        ]
        with tracing.recording() as traces, tracing.requesting("first"):
            metric = IntegerMetric(["$zero", "x"], rows)
            with self.assertRaises(ConstraintError):
                metric.solve({"x": 1})
        (trace,) = traces
        kinds = [
            e.native.entry if e.WhichOneof("kind") == "native" else e.WhichOneof("kind")
            for e in trace.events
        ]
        self.assertEqual(kinds, ["model", "solve", "narrow", "solve"])
        failure = trace.events[-1].solve.failure
        self.assertEqual(failure.kind, trace_pb2.Failure.CONSTRAINT)
        self.assertEqual(
            [r.reason for r in failure.conflict.rows], ["x past 5", "x before 2"]
        )
        self.assertEqual(list(failure.conflict.factors.factors), ["1", "1"])
        self.assertTrue(failure.message.startswith("contradictory geometry"))

    def test_metrics_that_die_keep_their_places(self) -> None:
        # Each metric is held for the request, so that a later one never
        # takes a dead one's place.
        rows = [Row((("x", 1),), 3, None, "x past 3")]
        with tracing.recording() as traces, tracing.requesting("first"):
            for _ in range(12):
                IntegerMetric(["x"], rows).minimum({"x": 1})
        (trace,) = traces
        places = {
            kind: [
                getattr(e, kind).metric
                for e in trace.events
                if e.WhichOneof("kind") == kind
            ]
            for kind in ("minimum", "native")
        }
        self.assertEqual(
            places, {"minimum": list(range(12)), "native": list(range(12))}
        )

    def test_a_conflict_asked_directly_is_a_call_of_its_own(self) -> None:
        rows = [
            Row((("x", 1),), 5, None, "x past 5"),
            Row((("x", -1),), -2, None, "x before 2"),
        ]
        with tracing.recording() as traces, tracing.requesting("first"):
            IntegerMetric(["x"], rows).conflict()
        (trace,) = traces
        kinds = [e.WhichOneof("kind") for e in trace.events]
        self.assertEqual(kinds, ["model", "native", "conflict"])
        native, called = trace.events[1].native, trace.events[2].conflict
        self.assertEqual((native.entry, native.metric, called.metric), ("narrow", 0, 0))
        self.assertEqual(
            [r.reason for r in called.conflict.rows], ["x past 5", "x before 2"]
        )

    def test_a_native_call_is_of_the_metric_whose_rows_it_was_given(self) -> None:
        # Called directly: of the older metric, whose rows it was given; of
        # rows of no metric's, of the one built last.
        rows = [Row((("x", 1),), 1, None, "x past 1")]
        with tracing.recording() as traces, tracing.requesting("first"):
            older = IntegerMetric(["x"], rows)
            IntegerMetric(["x"], rows)
            _cpsat.minimize(
                *older._arrays.rows(),
                np.array([0], dtype=np.int32),
                np.array([1], dtype=np.int64),
                np.zeros(0, dtype=np.int64),
                1.0,
            )
            _cpsat.narrow(*_Arrays.of(rows, ["x"]).rows(), 1.0)
        (trace,) = traces
        natives = [e.native for e in trace.events if e.WhichOneof("kind") == "native"]
        self.assertEqual(
            [(n.entry, n.metric) for n in natives], [("minimize", 0), ("narrow", 1)]
        )

    def test_a_request_through_the_packages_export_is_traced(self) -> None:
        self.assertIs(lowering.first, passes.first)
        family, name, pdk_name = _FIXTURES[0]
        (fixture,) = (f for f in fixture_goldens.fixtures(family) if f.name == name)
        requests: list[Any] = []
        asked = lowered.first

        def first(request: Any) -> Any:
            requests.append(request)
            return asked(request)

        with mock.patch.object(lowered, "first", first):
            fixture.drawn(pdk_name)
        with tracing.recording() as traces:
            lowering.first(requests[0])
        self.assertEqual([t.entry for t in traces], ["first"])
        self.assertTrue(traces[0].events)

    def test_only_the_named_import_sites_are_rebound(self) -> None:
        # The defining module and a site that imports it by name hold the
        # wrapper; a module that saved the original otherwise keeps it.
        def original() -> None:
            pass

        def wrapper() -> None:
            pass

        modules = {n: types.ModuleType(n) for n in ("defining", "site", "unrelated")}
        for module in modules.values():
            module.f = original  # ty: ignore[unresolved-attribute]
        with mock.patch.dict(sys.modules, modules):
            tracing._rebind(modules["defining"], "f", wrapper, ("site",))
        held = {n: getattr(m, "f") for n, m in modules.items()}
        self.assertEqual(
            held, {"defining": wrapper, "site": wrapper, "unrelated": original}
        )
        self.assertIs(lowering.first, passes.first)

    def test_a_failure_is_of_its_own_classs_kind_not_its_bases(self) -> None:
        kinds = {
            name: tracing.failure_message(error).kind
            for name, error in (
                ("constraint", ConstraintError("unheld")),
                ("unanchored", Unanchored(["a.x"])),
                ("box", BoxDependent(["a.x"])),
                ("budget", metric_module._out_of_budget()),
                ("limit", metric_module._work_limit("a")),
                ("fault", Fault("a fault")),
                ("layout", LayoutError("a refusal")),
                ("unwritable", Unwritable("a refusal that ends the lowering")),
                ("other", ValueError("not the lowering's")),
            )
        }
        failure = trace_pb2.Failure
        self.assertEqual(
            kinds,
            {
                "constraint": failure.CONSTRAINT,
                "unanchored": failure.UNANCHORED,
                "box": failure.BOX_DEPENDENT,
                "budget": failure.OUT_OF_BUDGET,
                "limit": failure.WORK_LIMIT,
                "fault": failure.FAULT,
                "layout": failure.LAYOUT,
                "unwritable": failure.LAYOUT,
                "other": failure.OTHER,
            },
        )

    def test_a_recording_within_another_ends_alone(self) -> None:
        rows = [Row((("x", 1),), 3, None, "x past 3")]
        with tracing.recording() as outer:
            with tracing.recording() as inner:
                pass
            with tracing.requesting("first"):
                IntegerMetric(["x"], rows).minimum({"x": 1})
        self.assertEqual(inner, [])
        self.assertEqual(len(outer), 1)

    def test_nothing_is_traced_outside_a_request(self) -> None:
        rows = [Row((("$zero", 1),), 0, 0, "o")]
        with tracing.recording() as traces:
            IntegerMetric(["$zero"], rows).solve({})
        self.assertEqual(traces, [])
        IntegerMetric(["$zero"], rows).solve({})


class CrossingTest(unittest.TestCase):
    def test_a_bands_bottom_or_top_past_64_bits_is_written_in_decimal(self) -> None:
        # A crossing's band holds its bottom and top exact, as the keep-off
        # finds them; the trace writes each in its sint64 where it fits 64
        # bits, else in decimal, the sint64 then 0, as the Rust's does
        # (traces_tests.rs's case of the same crossings, by their bytes).
        def crossing(y0: int, y1: int) -> trace_pb2.Crossing:
            band = Band("e", "$row.r", y0, y1, "$zero")
            return tracing._crossing_message(Crossing("col", "m2", band))

        most = 2**63 - 1
        past = crossing(most - 807, most + 193)
        self.assertEqual((past.y0, past.wide_y0), (most - 807, ""))
        self.assertEqual((past.y1, past.wide_y1), (0, str(most + 193)))
        low = crossing(-most - 2, 5)
        self.assertEqual((low.y0, low.wide_y0, low.y1), (0, str(-most - 2), 5))
        held = crossing(most - 807, most - 7)
        self.assertEqual((held.wide_y0, held.wide_y1), ("", ""))
        self.assertEqual(
            held.SerializeToString(),
            trace_pb2.Crossing(
                owner="col",
                layer="m2",
                statement="e",
                row="$row.r",
                y0=most - 807,
                y1=most - 7,
                frame="$zero",
            ).SerializeToString(),
        )


if __name__ == "__main__":
    unittest.main()
