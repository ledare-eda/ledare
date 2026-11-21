"""What the drawing step does with the orders that the lowering's solve may
take where the proof lacks separations, on the crossings' latch on Stick
(crossings_latch.stk), as the pictures' expansion_test and contacts_test
hold their pictures (stick_blocks.md, 7e5): it lowers once, raising a lack
that the lowering leaves and a conflict located at the diagram's places,
its lead kept where no gaps would do; a stated order takes the place of
the solve's, and one of another scope stands beside it; the orders that
the lowering took are the layout's choices; two vias that one column
joins have no order, so that their tracks stand nearer than their pads on
the column's layer would let them; and a column lands on its contacts
through a run whose metal meets its layer's least area.

Usage: orders_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import re
import sys
import unittest
from collections import Counter
from collections.abc import Sequence
from unittest import mock

from ledare.layout.geometry import Rect, union_area
from ledare.layout.layout import Ordered, order
from ledare.layout.routing import Lack, Unproven, lowered
from ledare.layout.routing import graph as core
from ledare.layout.routing.lowering.failures import Unseparated
from ledare.layout.routing.lowering.metric import Conflict, ConstraintError, Room, Row
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.statements_messages import message_of
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.case_drawing import Change, Drawing, drawn
from ledare.layout.stick.expansion import expansion_pb2
from tools.python import sharded_unittest

# Two vias of the latch's graph, on q's pin column at its two tracks.
_LOW, _HIGH = "q_pin@low", "q_pin@high"
_RELATIONS = {"left_to_right": "left of", "bottom_to_top": "below"}


def _latch(change: Change | None = None) -> Drawing:
    """The latch drawn on gf180mcuD, its expansion as ``change`` changes it."""
    return drawn("crossings", "latch", "gf180mcuD", change=change)


def _stating(*stated: Ordered) -> Change:
    """The expansion with ``stated`` stated besides its own statements."""

    def change(expanded: expansion_pb2.Expanded) -> None:
        expanded.statements.extend(message_of(s) for s in stated)

    return change


def _stated(taken: SpatialOrder, layers: Sequence[str] | None = None) -> Ordered:
    """``taken`` as a layout states it (`order`), on ``layers`` where
    given."""
    first, second = taken.items
    return order(
        first,
        second,
        _RELATIONS[taken.direction],
        layers=tuple(taken.layers if layers is None else layers),
    )


def _conflict(*orders: SpatialOrder) -> ConstraintError:
    """An infeasible lowering whose conflict holds a constraint of each of
    ``orders``, with the reason that the lowering gives it."""
    rows = tuple(
        Row(
            ((f"{o.items[1]}.y", 1), (f"{o.items[0]}.y", -1)),
            1,
            None,
            f"{o.labelled(0)}: {o.items[0]} below {o.items[1]}",
            o.items,
        )
        for o in orders
    )
    return ConstraintError.of(Conflict(rows, 5, None, len(rows), ""))


_COMPLETED = SpatialOrder(
    "bottom_to_top", (_LOW, _HIGH), f"completed: {_LOW} below {_HIGH}", layers=("m2",)
)


class OrderOptionsTest(unittest.TestCase):
    """Of two objects that the proof lacks apart, the lowering's solve takes
    one relation, and the drawing step lowers once: a stated order takes
    the place of the solve's. The relations that the IR's rule offers are
    the crate `open_orders`' tests'."""

    def lowerings(self, error: Exception) -> list[int]:
        """Patch the lowering to raise ``error``; returns the count of
        lowerings, in a list."""
        calls = [0]

        def lower(*_: object, **__: object) -> None:
            calls[0] += 1
            raise error

        patcher = mock.patch.object(lowered, "lower", lower)
        patcher.start()
        self.addCleanup(patcher.stop)
        return calls

    def test_a_stated_order_takes_the_place_of_the_solves(self) -> None:
        # Of two objects that the proof lacks apart, the solve takes one
        # relation. Stated, the same draws the same, the solve holding it
        # at its side among the open orders; the reverse, which the contacts
        # rule out here, is refused, the conflict naming it.
        first = _latch()
        taken = next(o for o in first.lowered.orders if o.layers)
        pair = set(taken.items)
        again = _latch(_stating(_stated(taken)))
        self.assertEqual(
            [o for o in again.lowered.orders if set(o.items) == pair],
            [o for o in first.lowered.orders if set(o.items) == pair],
        )
        self.assertEqual(Counter(again.lowered.shapes), Counter(first.lowered.shapes))
        relation = _RELATIONS[taken.direction]
        low, high = taken.items
        other = order(high, low, relation, layers=taken.layers)
        with self.assertRaisesRegex(
            ConstraintError, f"{re.escape(high)} .* {relation}"
        ):
            _latch(_stating(other))

    def test_a_stated_order_of_another_scope_stands_on_its_own(self) -> None:
        # An order that the solve took on several layers, stated on fewer,
        # on more or on every layer: the solve takes the pair's order as
        # open, its own relation on its own layers, and the statement holds
        # beside it on the statement's, never forcing the pair's choice on
        # layers that it doesn't name, nor kept apart on fewer than it
        # names.
        first = _latch()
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
                again = _latch(_stating(_stated(taken, layers)))
                self.assertEqual(
                    scoped(again.lowered.orders),
                    scoped(first.lowered.orders)
                    | {(taken.direction, taken.items, frozenset(layers))},
                )

    def test_a_lack_left_over_is_an_error_never_a_loop(self) -> None:
        # The lowering's proof lacks two apart that its solve couldn't
        # order: the drawing step raises it, lowering once.
        lack = Unproven(
            Unseparated(_LOW, "m2", "", _HIGH, "m2", ""),
            [Lack(_LOW, "m2", _HIGH, "m2")],
        )
        calls = self.lowerings(lack)
        with self.assertRaises(Unproven):
            _latch()
        self.assertEqual(calls, [1])

    def test_a_conflict_is_reported_located_without_lowering_again(self) -> None:
        calls = self.lowerings(_conflict(_COMPLETED))
        with self.assertRaises(ConstraintError) as raised:
            _latch()
        self.assertEqual(calls, [1])
        self.assertIn(f"below {_HIGH} (crossings_latch.stk:", str(raised.exception))

    def test_a_conflict_whatever_the_gaps_keeps_its_lead_located(self) -> None:
        # A lowering that fails whatever the gaps between the rows, as
        # `lower` reports it where the rows' gaps may widen and its room
        # says that no gaps would do (`ConstraintError.whatever_the_gaps`):
        # the drawing step names its objects where the diagram writes them,
        # and keeps its lead.
        failed = _conflict(_COMPLETED)
        assert failed.conflict is not None
        room = Room(None, conflict=failed.conflict)
        self.lowerings(ConstraintError.of(failed.conflict, room).whatever_the_gaps())
        with self.assertRaises(ConstraintError) as raised:
            _latch()
        message = str(raised.exception)
        self.assertTrue(
            message.startswith(
                "contradictory geometry constraints, whatever the gaps between the "
                "rows, every row's order and x kept: "
            ),
            message,
        )
        self.assertIn(f"below {_HIGH} (crossings_latch.stk:", message)


class CompletionTest(unittest.TestCase):
    def test_the_drawing_lowers_once_and_its_orders_taken_are_the_layouts(
        self,
    ) -> None:
        # Once: the orders that the lowering took, of those that the graph
        # leaves open, are the layout's choices (`Layout.lowered_choices`),
        # as a block's author pins them.
        with mock.patch.object(lowered, "lower", wraps=lowered.lower) as lower:
            drawing = _latch()
        self.assertEqual(lower.call_count, 1)
        self.assertTrue(drawing.lowered.orders)
        self.assertEqual(
            {o.order for c in drawing.layout.lowered_choices for o in c.orders},
            {_stated(o) for o in drawing.lowered.orders},
        )


class ColumnTest(unittest.TestCase):
    def test_two_vias_that_one_column_joins_have_no_order(self) -> None:
        # The column's wire puts one below the other and joins their m3
        # pads, so no order keeps them apart, and the tracks stand nearer
        # than two m3 pads a space apart: qb's left column's vias at the
        # latch's two tracks, as its mirror image, q's right column's.
        drawing = _latch()
        vias = {n.name for n in drawing.graph.nodes if isinstance(n, core.Via)}
        joined = [
            (s.start, s.end)
            for s in drawing.graph.segments
            if s.layer == "m3" and s.start in vias and s.end in vias
        ]
        self.assertTrue(joined)
        ordered = {frozenset(o.items) for o in drawing.graph.orders}
        self.assertFalse(ordered & {frozenset(j) for j in joined})
        at = drawing.points()
        tech = drawing.layout.tech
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
                drawing = drawn("crossings", "latch", pdk)
                at = drawing.points()
                tech = drawing.layout.tech
                for row in ("pmos", "nmos"):
                    column, image = f"q_pin@t_{row}", f"qb_pin@t_{row}"
                    (contact,) = [
                        n.name
                        for n in drawing.graph.nodes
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
                        union_area([*pads.values(), *run]), tech.area("m2")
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
