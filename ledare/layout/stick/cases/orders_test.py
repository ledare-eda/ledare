# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the drawing step does with the orders that the lowering's solve may
take where the proof lacks separations, on the crossings' latch on Stick
(crossings_latch.stk; stick_blocks.md, 7e5): it lowers once, raising a lack
that the lowering leaves without sending another request; a stated order
takes the place of the solve's, and one of another scope stands beside it;
the orders that the lowering took are the layout's reported choices; two
vias that one column joins have no order, so that their tracks stand nearer
than their pads on the column's layer would let them; and a column lands on
its contacts through a run whose metal meets its layer's least area.

Every test draws the latch through the drawing program (`Fixture.drawn`,
`Fixture.edited`, `TestEdits`), using `lower_stand_in` to inspect or inject
the lowering program's requests and results without mocking Python `lowered`.

Usage: orders_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
    --draw=<rlocation>
"""

from __future__ import annotations

import dataclasses
import sys
import tempfile
import unittest
from collections import Counter
from collections.abc import Callable, Sequence
from pathlib import Path

from ledare.layout import statements_pb2
from ledare.layout.drawers import diagram_drawer
from ledare.layout.drawers.diagram_edits import TestEdits, drawn_with_test_edits
from ledare.layout.geometry import Rect
from ledare.layout.routing import graph as core
from ledare.layout.routing import graph_messages
from ledare.layout.routing.lowering import lower_stand_in, lowering_pb2, messages
from ledare.layout.routing.lowering.failures import Unseparated
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.lowering.results import Lack, Unproven
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements import Ordered
from ledare.layout.statements_messages import message_of, statement_of_message
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.expansion import expansion_pb2
from third_party.python import sharded_unittest

Change = Callable[[expansion_pb2.Expanded], None]

# Two vias of the latch's graph, on q's pin column at its two tracks.
_LOW, _HIGH = "q_pin@low", "q_pin@high"
_RELATIONS = {"left_to_right": "left of", "bottom_to_top": "below"}

# Stand-in script for `lower` that records every `LoweringRequest` written to
# stdin into `<record_dir>/<n>.request.binpb` and returns a pre-serialised
# `Result` file on stdout.
_FIXED_RESULT_SCRIPT = """import pathlib, sys
record_dir = pathlib.Path(sys.argv[1])
result_path = pathlib.Path(sys.argv[2])
record_dir.mkdir(parents=True, exist_ok=True)
n = len(list(record_dir.glob("*.request.binpb")))
(record_dir / f"{n}.request.binpb").write_bytes(sys.stdin.buffer.read())
sys.stdout.buffer.write(result_path.read_bytes())
"""


def _union_area(rects: Sequence[Rect]) -> int:
    """The area of the union of `rects`, each point once: the cells of the
    grid of their edges that one of them covers, summed. An oracle apart
    from the crate `geometry`'s sweep, which geometry.py's `union_area`
    called until F-2 deleted it."""
    xs = sorted({x for r in rects for x in (r.x0, r.x1)})
    ys = sorted({y for r in rects for y in (r.y0, r.y1)})
    return sum(
        (x1 - x0) * (y1 - y0)
        for x0, x1 in zip(xs, xs[1:])
        for y0, y1 in zip(ys, ys[1:])
        if any(r.x0 <= x0 and x1 <= r.x1 and r.y0 <= y0 and y1 <= r.y1 for r in rects)
    )


def _program(
    change: Change | None = None, pdk: str = "gf180mcuD"
) -> diagram_drawer.DrawnLayout:
    """The latch drawn on ``pdk`` by the drawing program, its expansion as
    ``change`` changes it."""
    fixture = fixture_goldens.case("crossings", "latch")
    if change is None:
        return fixture.drawn(pdk)

    def expanded(found: expansion_pb2.Expanded) -> expansion_pb2.Expanded:
        change(found)
        return found

    return fixture.edited(pdk, TestEdits(expanded=expanded))


def _drawer_with_stand_in(
    fixture: fixture_goldens.Fixture, files: Path, wrapper: Path
) -> diagram_drawer.DiagramLayout:
    """`fixture`'s drawer with its drawing program wrapped to resolve `lower`
    from the stand-in runfiles directory `files`."""
    programs = fixture_goldens.programs()
    assert programs.draw is not None
    wrapped = lower_stand_in.wrap_draw(wrapper, draw_bin=programs.draw, files=files)
    return dataclasses.replace(
        fixture.layout(), programs=dataclasses.replace(programs, draw=wrapped)
    )


def _points(drawing: diagram_drawer.DrawnLayout) -> dict[str, tuple[int, int]]:
    """Where the lowering put each of the graph's points, by name."""
    return {name: (x, y) for name, x, y in drawing.lowered.points}


def _stating(*stated: Ordered) -> Change:
    """The expansion with ``stated`` stated besides its own statements."""

    def change(expanded: expansion_pb2.Expanded) -> None:
        expanded.statements.extend(message_of(s) for s in stated)

    return change


def _free_gaps(declared: Declarations) -> Declarations:
    """``declared`` with every gap of its single frame free (`at_least=0`)."""
    (frame,) = declared.frames
    count = len(frame.gaps)
    del frame.gaps[:]
    for _ in range(count):
        frame.gaps.add(at_least=0)
    return declared


def _stated(taken: SpatialOrder, layers: Sequence[str] | None = None) -> Ordered:
    """``taken`` as a layout states it (`Ordered`), on ``layers`` where
    given."""
    first, second = taken.items
    return Ordered(
        first,
        second,
        _RELATIONS[taken.direction],
        tuple(taken.layers if layers is None else layers),
    )


# Exact located refusal raised when stating the reverse of the latch's first
# solved order on gf180mcuD.
_REVERSED_ORDER_REFUSAL = (
    "contradictory geometry constraints: these 3 can't all hold, as they "
    "add up to 0 >= 2.97 um:\n"
    "  left_to_right(vdd, qb_pin): row.vdd (crossings_latch.stk:41:17) left of "
    "qb_pin/high-top (crossings_latch.stk:32:17): qb_pin@high.x >= 1.125 "
    "um\n"
    "  orders[0]: high.qb/qb_step-qb_pin (crossings_latch.stk:37:61) "
    "left of q_pin@high (crossings_latch.stk:37:46) on m2, keeping the "
    "room of qb_pin@high's end pad on m2, which no_end_pads('qb', "
    "layers='m2', at='qb_pin@high', why=...) would release, 0.31 um "
    "apart on m2 by Ledare's relaxed space, which allow_min_space(...) "
    "would let stand at the least: q_pin@high.x >= qb_pin@high.x + 0.72 "
    "um\n"
    "  left_to_right(q_pin, vdd): q_pin/high-top (crossings_latch.stk:26:17) "
    "left of row.vdd (crossings_latch.stk:41:17): q_pin@high.x <= -1.125 "
    "um\n"
    "Where the diagram writes them:\n"
    "crossings_latch.stk:41:17: row.vdd: the bound of `vdd`, as the rows "
    "place it\n"
    '                vdd := rail(net("vdd"), vdd_pin),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "crossings_latch.stk:32:17: qb_pin/high-top: a piece of `qb_pin`\n"
    '                qb_pin := column(net("qb"), to = ["top", '
    '"bottom"]),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "crossings_latch.stk:37:61: high.qb/qb_step-qb_pin: a piece of the "
    'wire of "qb" on `high`\n'
    '                high := track(wire(net("q"), q_pin, end()), '
    'wire(net("qb"), qb_step, qb_pin)),\n'
    "                                                            ^^^^^^^^"
    "^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "crossings_latch.stk:37:46: q_pin@high: the via where `q_pin` joins "
    'the wire of "q" on `high`\n'
    '                high := track(wire(net("q"), q_pin, end()), '
    'wire(net("qb"), qb_step, qb_pin)),\n'
    "                                             ^^^^^\n"
    "crossings_latch.stk:26:17: q_pin/high-top: a piece of `q_pin`\n"
    '                q_pin := column(net("q"), to = ["top", "bottom"]),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^"
)


# Exact located refusal raised when stating `q_pin@high below q_pin@low` on m2
# on the latch with pinned gaps (`crossings_latch.stk`, gf180mcuD).
_ORDINARY_CONFLICT_REFUSAL = (
    "contradictory geometry constraints: these 2 can't all hold, as they "
    "add up to 0 >= 1.12 um:\n"
    "  orders[0]: q_pin@high (crossings_latch.stk:37:46) below q_pin@low "
    "(crossings_latch.stk:40:45) on m2: q_pin@low.y >= q_pin@high.y + "
    "0.56 um\n"
    "  top_to_bottom(high, low): high.q/q_pin-right (crossings_latch.stk:37:31) "
    "above low.q/q_pin-q_step (crossings_latch.stk:40:30) on m2: "
    "q_pin@high.y >= q_pin@low.y + 0.56 um\n"
    "Where the diagram writes them:\n"
    "crossings_latch.stk:37:46: q_pin@high: the via where `q_pin` joins "
    'the wire of "q" on `high`\n'
    '                high := track(wire(net("q"), q_pin, end()), '
    'wire(net("qb"), qb_step, qb_pin)),\n'
    "                                             ^^^^^\n"
    "crossings_latch.stk:40:45: q_pin@low: the via where `q_pin` joins "
    'the wire of "q" on `low`\n'
    '                low := track(wire(net("q"), q_pin, q_step), '
    'wire(net("qb"), end(), qb_pin)),\n'
    "                                            ^^^^^\n"
    "crossings_latch.stk:40:30: low.q/q_pin-q_step: a piece of the wire "
    'of "q" on `low`\n'
    '                low := track(wire(net("q"), q_pin, q_step), '
    'wire(net("qb"), end(), qb_pin)),\n'
    "                             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "crossings_latch.stk:37:31: high.q/q_pin-right: a piece of the wire "
    'of "q" on `high`\n'
    '                high := track(wire(net("q"), q_pin, end()), '
    'wire(net("qb"), qb_step, qb_pin)),\n'
    "                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "More room between the rows wouldn't let them all hold: whatever the "
    "gaps, every row's order and x kept: these 3 can't all hold, as they "
    "add up to 0 >= 1.74 um:\n"
    "  orders[0]: q_pin@high (crossings_latch.stk:37:46) below q_pin@low "
    "(crossings_latch.stk:40:45) on m2: q_pin@low.y >= q_pin@high.y + "
    "0.56 um\n"
    "  top_to_bottom(t_high, low): t_high.qb/qb_left-qb_step "
    "(crossings_latch.stk:38:33) above low.q/q_pin-q_step "
    "(crossings_latch.stk:40:30) on m2, 0.31 um apart on m2 by Ledare's "
    "relaxed space, which allow_min_space(...) would let stand at the "
    "least: qb_left@t_high.y >= q_pin@low.y + 0.59 um\n"
    "  top_to_bottom(high, t_high): high.q/q_pin-right "
    "(crossings_latch.stk:37:31) above t_high.qb/qb_left-qb_step "
    "(crossings_latch.stk:38:33) on m2, 0.31 um apart on m2 by Ledare's "
    "relaxed space, which allow_min_space(...) would let stand at the "
    "least: q_pin@high.y >= qb_left@t_high.y + 0.59 um"
)

# Exact located refusal raised for the same conflict when the latch's row gaps
# are free (`at_least=0`), leading with "whatever the gaps".
_FREE_GAPS_CONFLICT_REFUSAL = (
    "contradictory geometry constraints, whatever the gaps between the "
    "rows, every row's order and x kept: these 2 can't all hold, as they "
    "add up to 0 >= 1.12 um:\n"
    "  top_to_bottom(high, low): high.q/q_pin-right (crossings_latch.stk:37:31) "
    "above low.q/q_pin-q_step (crossings_latch.stk:40:30) on m2: "
    "q_pin@high.y >= q_pin@low.y + 0.56 um\n"
    "  orders[0]: q_pin@high (crossings_latch.stk:37:46) below q_pin@low "
    "(crossings_latch.stk:40:45) on m2: q_pin@low.y >= q_pin@high.y + "
    "0.56 um\n"
    "Where the diagram writes them:\n"
    "crossings_latch.stk:40:30: low.q/q_pin-q_step: a piece of the wire "
    'of "q" on `low`\n'
    '                low := track(wire(net("q"), q_pin, q_step), '
    'wire(net("qb"), end(), qb_pin)),\n'
    "                             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "crossings_latch.stk:37:31: high.q/q_pin-right: a piece of the wire "
    'of "q" on `high`\n'
    '                high := track(wire(net("q"), q_pin, end()), '
    'wire(net("qb"), qb_step, qb_pin)),\n'
    "                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    "crossings_latch.stk:37:46: q_pin@high: the via where `q_pin` joins "
    'the wire of "q" on `high`\n'
    '                high := track(wire(net("q"), q_pin, end()), '
    'wire(net("qb"), qb_step, qb_pin)),\n'
    "                                             ^^^^^\n"
    "crossings_latch.stk:40:45: q_pin@low: the via where `q_pin` joins "
    'the wire of "q" on `low`\n'
    '                low := track(wire(net("q"), q_pin, q_step), '
    'wire(net("qb"), end(), qb_pin)),\n'
    "                                            ^^^^^"
)


class OrderOptionsTest(unittest.TestCase):
    """Of two objects that the proof lacks apart, the lowering's solve takes
    one relation, and the drawing step lowers once: a stated order takes
    the place of the solve's. The relations that the IR's rule offers are
    the crate `open_orders`' tests'."""

    def test_a_stated_order_takes_the_place_of_the_solves(self) -> None:
        # Of two objects that the proof lacks apart, the solve takes one
        # relation. Stated, the same draws the same, the solve holding it
        # at its side among the open orders; the reverse, which the contacts
        # rule out here, is refused, the conflict naming it.
        first = _program()
        taken = next(o for o in first.lowered.orders if o.layers)
        pair = set(taken.items)
        again = _program(_stating(_stated(taken)))
        self.assertEqual(
            [o for o in again.lowered.orders if set(o.items) == pair],
            [o for o in first.lowered.orders if set(o.items) == pair],
        )
        self.assertEqual(Counter(again.lowered.shapes), Counter(first.lowered.shapes))
        relation = _RELATIONS[taken.direction]
        low, high = taken.items
        other = Ordered(high, low, relation, tuple(taken.layers))
        with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
            _program(_stating(other))
        self.assertIsInstance(caught.exception.lowering, ConstraintError)
        self.assertEqual(str(caught.exception), _REVERSED_ORDER_REFUSAL)

    def test_a_stated_order_of_another_scope_stands_on_its_own(self) -> None:
        # An order that the solve took on several layers, stated on fewer,
        # on more or on every layer: the solve takes the pair's order as
        # open, its own relation on its own layers, and the statement holds
        # beside it on the statement's, never forcing the pair's choice on
        # layers that it doesn't name, nor kept apart on fewer than it
        # names.
        first = _program()
        taken = next(o for o in first.lowered.orders if len(o.layers) > 1)
        pair = set(taken.items)

        def scoped(orders: Sequence[SpatialOrder]) -> set[tuple[object, ...]]:
            return {
                (o.direction, o.items, frozenset(o.layers))
                for o in orders
                if set(o.items) == pair
            }

        for layers in (taken.layers[:1], (*taken.layers, "m4"), ()):
            with self.subTest(layers=layers):
                again = _program(_stating(_stated(taken, layers)))
                self.assertEqual(
                    scoped(again.lowered.orders),
                    scoped(first.lowered.orders)
                    | {(taken.direction, taken.items, frozenset(layers))},
                )

    def test_a_lack_left_over_is_an_error_never_a_loop(self) -> None:
        # A first request whose result is `Unproven` refuses the drawing
        # directly, located at the diagram's places, without sending another
        # request to `lower`.
        lack = Unproven(
            Unseparated(_LOW, "m2", "", _HIGH, "m2", ""),
            [Lack(_LOW, "m2", _HIGH, "m2")],
        )
        result = lowering_pb2.Result(
            failure=messages.failure_of(lack),
            limits=lowering_pb2.Limits(
                work=10.0, conflicts=100_000, budget=110.0, workers=1
            ),
        )
        fixture = fixture_goldens.case("crossings", "latch")
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            record_dir = work / "recorded"
            result_path = work / "result.binpb"
            result_path.write_bytes(result.SerializeToString())
            script = work / "stand_in.py"
            script.write_text(_FIXED_RESULT_SCRIPT)
            files = work / "runfiles"
            lower_stand_in.write_launcher(
                files, [sys.executable, script, record_dir, result_path]
            )
            drawer = _drawer_with_stand_in(fixture, files, work / "draw.sh")
            with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
                drawer.drawn(fixture.on("gf180mcuD"), fixture.pdk("gf180mcuD"))
            requests = lower_stand_in.recorded_requests(record_dir)
        self.assertEqual([r.WhichOneof("request") for r in requests], ["first"])
        self.assertIsInstance(caught.exception.lowering, Unproven)
        assert isinstance(caught.exception.lowering, Unproven)
        self.assertEqual(
            messages.failure_of(caught.exception.lowering),
            messages.failure_of(lack),
        )
        said = str(caught.exception)
        self.assertIn(f"{_LOW} (crossings_latch.stk:", said)
        self.assertIn(f"{_HIGH} (crossings_latch.stk:", said)

    def test_a_conflict_is_reported_located_without_lowering_again(self) -> None:
        # Ordering q_pin@high below q_pin@low contradicts the vertical column
        # between them: the drawing program reports the conflict located at the
        # diagram's places without lowering again.
        fixture = fixture_goldens.case("crossings", "latch")
        reversed_vias = Ordered(_HIGH, _LOW, "below", ("m2",))
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            files = work / "runfiles"
            record_dir = work / "recorded"
            lower_stand_in.proxy(files, record_dir)
            drawer = _drawer_with_stand_in(fixture, files, work / "draw.sh")
            with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
                drawn_with_test_edits(
                    drawer,
                    fixture.on("gf180mcuD"),
                    fixture.pdk("gf180mcuD"),
                    TestEdits(
                        expanded=lambda e: (
                            _stating(reversed_vias)(e),
                            e,
                        )[1]
                    ),
                )
            requests = lower_stand_in.recorded_requests(record_dir)
        self.assertEqual([r.WhichOneof("request") for r in requests], ["first", "room"])
        self.assertIsInstance(caught.exception.lowering, ConstraintError)
        self.assertEqual(str(caught.exception), _ORDINARY_CONFLICT_REFUSAL)

    def test_a_conflict_whatever_the_gaps_keeps_its_lead_located(self) -> None:
        # The same y-conflict on free gaps: no gaps between the rows let
        # q_pin@high stand below q_pin@low, so the drawing program leads with
        # the "whatever the gaps" lead and locates the latch's operands.
        fixture = fixture_goldens.case("crossings", "latch")
        reversed_vias = Ordered(_HIGH, _LOW, "below", ("m2",))
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            files = work / "runfiles"
            record_dir = work / "recorded"
            lower_stand_in.proxy(files, record_dir)
            drawer = _drawer_with_stand_in(fixture, files, work / "draw.sh")
            with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
                drawn_with_test_edits(
                    drawer,
                    fixture.on("gf180mcuD"),
                    fixture.pdk("gf180mcuD"),
                    TestEdits(
                        declarations=_free_gaps,
                        expanded=lambda e: (
                            _stating(reversed_vias)(e),
                            e,
                        )[1],
                    ),
                )
            requests = lower_stand_in.recorded_requests(record_dir)
        self.assertEqual([r.WhichOneof("request") for r in requests], ["first", "room"])
        self.assertIsInstance(caught.exception.lowering, ConstraintError)
        self.assertEqual(str(caught.exception), _FREE_GAPS_CONFLICT_REFUSAL)


class CompletionTest(unittest.TestCase):
    def test_the_drawing_lowers_once_and_its_orders_taken_are_the_layouts(
        self,
    ) -> None:
        # Once: the latch sends a single `first` request to `lower`, and the
        # nonempty completed-order set returned directly by `lower` matches
        # `--drawn`, `--drawn`'s choices, and `--choices`.
        fixture = fixture_goldens.case("crossings", "latch")
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            files = work / "runfiles"
            record_dir = work / "recorded"
            lower_stand_in.proxy(files, record_dir)
            drawer = _drawer_with_stand_in(fixture, files, work / "draw.sh")
            drawing = drawer.drawn(fixture.on("gf180mcuD"), fixture.pdk("gf180mcuD"))
            requests = lower_stand_in.recorded_requests(record_dir)
            ((_, raw_result),) = lower_stand_in.recorded_drawn(record_dir)
        self.assertEqual([r.WhichOneof("request") for r in requests], ["first"])
        raw_drawn = messages.drawn_of_message(raw_result.drawn)
        self.assertTrue(raw_drawn.orders)
        expected = [_stated(o) for o in raw_drawn.orders]
        self.assertEqual(len(set(expected)), len(expected))
        self.assertEqual(
            Counter(_stated(o) for o in drawing.lowered.orders),
            Counter(expected),
        )
        self.assertEqual(
            Counter(o.order for o in drawing.lowered.choices.orders),
            Counter(expected),
        )
        (choices,) = drawing.choices
        reported = [
            statement_of_message(statements_pb2.Statement(ordered=o.taken.order))
            for o in choices.orders
        ]
        self.assertEqual([o.order for o in drawing.lowered.choices.orders], reported)
        self.assertEqual(Counter(reported), Counter(expected))


class ColumnTest(unittest.TestCase):
    def test_two_vias_that_one_column_joins_have_no_order(self) -> None:
        # The column's wire puts one below the other and joins their m3
        # pads, so no order keeps them apart, and the tracks stand nearer
        # than two m3 pads a space apart: qb's left column's vias at the
        # latch's two tracks, as its mirror image, q's right column's.
        drawing = _program()
        graph = graph_messages.graph_of_message(drawing.expanded.graph)
        vias = {n.name for n in graph.nodes if isinstance(n, core.Via)}
        joined = [
            (s.start, s.end)
            for s in graph.segments
            if s.layer == "m3" and s.start in vias and s.end in vias
        ]
        self.assertTrue(joined)
        ordered = {frozenset(o.items) for o in graph.orders}
        self.assertFalse(ordered & {frozenset(j) for j in joined})
        at = _points(drawing)
        tech = drawing.tech
        for column in ("qb_left", "q_right"):
            with self.subTest(column=column):
                low, high = f"{column}@t_low", f"{column}@t_high"
                self.assertIn((low, high), joined)
                pads = {
                    s.layer: s.rect.height
                    for o, s in drawing.lowered.shapes
                    if o == low
                }
                apart = at[high][1] - at[low][1]
                self.assertGreaterEqual(apart, pads["m2"] + tech.space("m2"))
                self.assertLess(apart, pads["m3"] + tech.space("m3"))


class PadsTest(unittest.TestCase):
    def test_the_latchs_columns_land_on_their_contacts_as_near_as_the_latch_lets(
        self,
    ) -> None:
        # q's pin column lands on its rows' q contacts through an m2 run
        # from its via to the contact's via: the two pads and the wire
        # between them meet m2's least area, and the column's pad alone
        # does, so that no wire of m2's area alone holds the column off its
        # contacts; qb's column stands at its mirror image across the axis.
        # And it stands as near its contacts as the latch lets it: on
        # sky130A its pad at the low track stands m3's least space from
        # vdd's landing on its rail on the axis (`vdd_pin@vdd`), which holds
        # it there; on gf180mcuD no other net's metal stands at its layer's
        # least space from the column, and neither its orders against the
        # rows nor those against qb's column hold it (without them it stands
        # where it does), so the drawing's distance from its contacts,
        # 0.44 um, is held as the latch draws it, which a needless
        # separation would change.
        for pdk, beside in (("gf180mcuD", 440), ("sky130A", None)):
            with self.subTest(pdk=pdk):
                drawing = _program(pdk=pdk)
                graph = graph_messages.graph_of_message(drawing.expanded.graph)
                at = _points(drawing)
                tech = drawing.tech
                for row in ("pmos", "nmos"):
                    column, image = f"q_pin@t_{row}", f"qb_pin@t_{row}"
                    (contact,) = [
                        n.name
                        for n in graph.nodes
                        if n.name.startswith(f"t_{row}.q/{row}.q.sd.")
                        and n.name.endswith(".via")
                    ]
                    self.assertEqual(at[image][0], -at[column][0])
                    shapes = [
                        (o, s.rect)
                        for o, s in drawing.lowered.shapes
                        if s.layer == "m2" and s.net == "q"
                    ]
                    pads = {o: r for o, r in shapes if o in (column, contact)}
                    (x, y), (end, _) = at[column], at[contact]
                    run = [
                        r
                        for o, r in shapes
                        if o not in pads
                        and r.contains(Rect(min(x, end), y, max(x, end), y + 1))
                    ]
                    self.assertEqual(len(pads), 2)
                    self.assertGreaterEqual(
                        _union_area([*pads.values(), *run]), tech.area("m2")
                    )
                    self.assertGreaterEqual(pads[column].area, tech.area("m2"))
                    if beside is not None:
                        self.assertEqual(at[contact][0] - x, beside)
                if beside is None:
                    (pad,) = [
                        s.rect
                        for o, s in drawing.lowered.shapes
                        if o == "q_pin@low" and s.layer == "m3"
                    ]
                    (landing,) = [
                        s.rect
                        for o, s in drawing.lowered.shapes
                        if o == "vdd_pin@vdd" and s.layer == "m3"
                    ]
                    self.assertTrue(landing.y0 < pad.y1 and pad.y0 < landing.y1)
                    self.assertEqual(landing.x0 - pad.x1, tech.space("m3"))


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
