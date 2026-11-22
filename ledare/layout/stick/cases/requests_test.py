"""The lowering's requests on Ledare's cases on Stick, as requests_test held
the pictures' named fixtures (stick_blocks.md, 7f), beside the invariants'
tests: the completion's rule as the request names it; a first request's
decision, built again, drawing what `lower` draws, its fields filled, its
arrays' selection and its discovery as its passes found them; a first
request that draws, reporting both passes; a lowering's report of its open
choices stated back drawing the same, its orders, rooms and gaps, a pad's
side by its key, each key once, and a group of three vias of one cut split
by a statement of single cuts into a choice each; the program's paths
through its messages alone, a selection of small arrays and a stated order of a pair of them;
and the lowering's rows of the cases' placements (`lowered.rows_of`).
routing/lowering's requests_test holds the requests on graphs and rows of
its own, with the checks that both share (request_checks.py).

Usage: requests_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import dataclasses
import itertools
import sys
from typing import Any
from unittest import mock

from ledare.layout.geometry import Rect
from ledare.layout.layout import NativeRows, no_end_pads, order, side
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.routing.lowering import request_checks
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.lowering.request_checks import Lowering
from ledare.layout.routing.lowering.results import (
    Clusters,
    Decision,
    Drawn,
    SideTaken,
)
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements import Ordered
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.case_drawing import Placing, drawn
from tools.python import sharded_unittest


def _at(*gaps: int) -> Placing:
    """The rows' gaps pinned at ``gaps``, top to bottom, in nm."""

    def placing(declared: Declarations) -> None:
        (frame,) = declared.frames
        del frame.gaps[:]
        for gap in gaps:
            frame.gaps.add(nm=gap)

    return placing


def _case(family: str, name: str, pdk: str, placing: Placing | None = None) -> Lowering:
    """What the drawing step lowers of the case ``name`` of ``family`` on
    ``pdk`` (`lowered.lower`'s arguments), its rows' declarations as
    ``placing`` changes them."""
    calls: list[Lowering] = []
    lower = lowered.lower

    def lowering(
        snapshot: Any, graph: Any, pins: Any, objects: Any = None, **kwargs: Any
    ) -> DrawnGraph:
        calls.append(Lowering(snapshot, graph, pins, objects))
        return lower(snapshot, graph, pins, objects, **kwargs)

    with mock.patch.object(lowered, "lower", lowering):
        drawn(family, name, pdk, placing=placing)
    (call,) = calls
    return call


def _lowered(given: Lowering) -> DrawnGraph:
    return lowered.lower(given.snapshot, given.graph, given.pins, given.objects)


# The square widths' four landings on the two rails, vss_pin's and
# vss_col's, each a 2 x 2 array of cuts.
_SQUARE = ("vss_pin@taps", "vss_col@taps", "vss_pin@taps2", "vss_col@taps2")


def _selection(vias: tuple[str, ...]) -> Clusters:
    """``vias`` held apart pairwise on via2 by the arrays' rule, each tight
    on via1 and via2, with those layers' gaps: V*.2b's 360 nm space, and
    the 400 nm joining reach plus the 5 nm grid step."""
    layers = ("via1", "via2")
    return Clusters(
        pairs=frozenset(
            ("via2", frozenset(pair)) for pair in itertools.combinations(vias, 2)
        ),
        gaps={layer: (360, 405) for layer in layers},
        tight=frozenset((v, layer) for v in vias for layer in layers),
    )


class RequestsTest(request_checks.DecisionChecks):
    def test_the_completion_takes_the_rule_that_the_request_names(self) -> None:
        # The landings' track on gf180mcuD, whose completion offers
        # relations: the caller's side names the IR's rule in its request
        # (`lowered.RULE`), or the rule reversed where a test patches it, as
        # the soundness test does, and the program lowers the request under
        # it.
        given = _case("landings", "track", "gf180mcuD")
        arguments = (given.snapshot, given.graph, given.pins, given.objects)
        for rule in ("rule", "reversed"):
            with self.subTest(rule=rule):
                with mock.patch.object(lowered, "RULE", rule):
                    request = lowered.request_of(*arguments)
                self.assertEqual(request.completion, rule)
                self.assertIsInstance(lowered.first(request), (Drawn, Decision))

    def test_a_cases_decision_with_completed_orders_draws_its_cell(self) -> None:
        # The frames' top with auto gaps on gf180mcuD: the cuts chosen of
        # the single-cut pass's choices and targets, the orders that the
        # completion took, its own, the arrays' gaps and the gaps between
        # the frames, each filled; and what the discovery found, the groups
        # and the orders' candidates of both passes.
        decision = self.assert_drawn_by_the_decision(
            _case("frames", "top gaps=auto", "gf180mcuD")
        )
        for field in ("chosen", "choices", "targets", "orders", "apart"):
            with self.subTest(field=field):
                self.assertTrue(getattr(decision, field))
        self.assertTrue(any(o.own for o in decision.orders))
        self.assertTrue(decision.clusters.gaps)
        found = decision.discovery
        self.assertTrue(found.groups)
        self.assertEqual([f.candidates is not None for f in found.passes], [True, True])

    def test_a_cases_decision_with_the_arrays_selection_draws_its_cell(
        self,
    ) -> None:
        # The widths' square on gf180mcuD: the pairs of vias that the arrays'
        # rule holds apart, and those held tight, filled. What the discovery
        # found: the single-cut pass's orders' candidates, then the decide
        # pass's selection and candidates; the selection holds the four
        # landings' vias apart pairwise on via2, each held tight on via1 and
        # via2, with those two layers' gaps.
        decision = self.assert_drawn_by_the_decision(
            _case("widths", "square", "gf180mcuD")
        )
        clusters = decision.clusters
        for field in ("pairs", "gaps", "tight"):
            with self.subTest(field=field):
                self.assertTrue(getattr(clusters, field))
        found = decision.discovery.passes
        self.assertEqual(
            [(f.clusters is not None, f.candidates is not None) for f in found],
            [(False, True), (True, True)],
        )
        self.assertEqual(found[1].clusters, _selection(_SQUARE))

    def test_a_lowerings_discovery_is_what_its_passes_found(self) -> None:
        # The widths' neighbours on gf180mcuD, which its first request
        # decides, as that decision and `lower` hold it: the single-cut
        # pass's groups, the gate's via and its column's alone and the
        # collector's sixteen vias together, in the order found; each pass's
        # orders' candidates, none forced, each pair of objects with four
        # relations, the same in both passes; and the decide pass's
        # selection, the two landings held apart on via2 and tight on via1,
        # with those two layers' gaps. The rooms of the end pads, which add
        # candidates of their own, are released: the test's subject is the
        # report (decisions/routing.md, "The lowering keeps the room of the
        # end pad ...").
        given = _case("widths", "neighbours", "gf180mcuD")
        released = no_end_pads(why="the test's subject is the discovery's report")
        given = dataclasses.replace(given, snapshot=given.snapshot.state(released))
        arguments = (given.snapshot, given.graph, given.pins, given.objects)
        first = lowered.first(lowered.request_of(*arguments))
        assert isinstance(first, Decision)
        found = first.discovery
        self.assertEqual(lowered.lower(*arguments).discovery, found)
        collector = tuple(sorted(f"t_out.out/sw.out.sd.{i}.via" for i in range(1, 17)))
        self.assertEqual(
            found.groups,
            (("t_g.g/sw.g.gate.0.via",), ("g_pin@t_g",), collector),
        )
        single, decide = found.passes
        self.assertEqual((single.pass_, decide.pass_), ("single_cut", "decide"))
        assert single.candidates is not None and decide.candidates is not None
        self.assertEqual(single.candidates, decide.candidates)
        self.assertEqual(single.candidates.forced, ())
        self.assertTrue(single.candidates.pairs)
        self.assertTrue(all(len(p) == 4 for p in single.candidates.pairs))
        landings = ("vss_pin@taps", "vss_pin@taps2")
        self.assertEqual(
            decide.clusters,
            Clusters(
                pairs=frozenset({("via2", frozenset(landings))}),
                gaps={layer: (360, 405) for layer in ("via1", "via2")},
                tight=frozenset((v, "via1") for v in landings),
            ),
        )

    def test_a_first_request_that_draws_reports_both_passes(self) -> None:
        # The widths' stacked pads on gf180mcuD, which its first request
        # draws: what the discovery found, the single-cut pass's orders'
        # candidates, then the decide pass's selection, its one pair of vias
        # held apart on via2, and candidates.
        given = _case("widths", "stacked_pads", "gf180mcuD")
        request = lowered.request_of(
            given.snapshot, given.graph, given.pins, given.objects
        )
        first = lowered.first(request)
        assert isinstance(first, Drawn)
        found = first.discovery.passes
        self.assertEqual(
            [(f.clusters is not None, f.candidates is not None) for f in found],
            [(False, True), (True, True)],
        )
        selection = found[1].clusters
        assert selection is not None
        self.assertEqual(
            selection.pairs,
            frozenset({("via2", frozenset({"vss_pin@taps", "out_pin@t_out"}))}),
        )


class StatedBackTest(request_checks.StatedBackChecks):
    def test_a_cases_orders_rooms_and_gaps_stated_back_draw_the_same(self) -> None:
        # The frames' top with auto gaps on gf180mcuD, whose first request
        # decides, and the widths' neighbours: every order that its
        # completion took, open, and every room, the solve's.
        for family, name in (("frames", "top gaps=auto"), ("widths", "neighbours")):
            with self.subTest(f"{family} {name}"):
                derived, _ = self.assert_stated_back(_case(family, name, "gf180mcuD"))
                self.assertTrue(derived.choices.orders)
                self.assertTrue(all(o.open for o in derived.choices.orders))

    def test_a_pads_side_is_reported_by_its_key_and_its_statement_holds_it(
        self,
    ) -> None:
        # The dummy switches' stepped case on sky130A: y's access via
        # t_y.y/sw.y.sd.4.via's pads and a's t_a.a/sw.a.sd.2.via's come near
        # each other on m1 and on via1, a choice of the decide pass's solve
        # between two sides or more on each, which the drawing holds,
        # reported once from each via on each layer, y's left of a's and so
        # a's right of y's; the drawn m1 pads stand so, m1's space apart at
        # least. Stated back with the rest of the report, the cell is the
        # same, and no side is left open (`assert_stated_back`). Stated the
        # other way on m1, the statement holds whatever the solve would
        # choose: the drawn pads stand so, or, where they can't, the request
        # fails on a conflict that names it.
        given = _case("dummy_switches", "stepped", "sky130A")
        derived, _ = self.assert_stated_back(given)
        left, right = "t_y.y/sw.y.sd.4.via", "t_a.a/sw.a.sd.2.via"
        self.assertEqual(
            [s for s in derived.choices.sides if {s.via, s.other} == {left, right}],
            [
                SideTaken(right, "m1", left, "right of"),
                SideTaken(right, "via1", left, "right of"),
                SideTaken(left, "m1", right, "left of"),
                SideTaken(left, "via1", right, "left of"),
            ],
        )
        space = given.snapshot.tech.space("m1")

        def pads(lowering: DrawnGraph, via: str) -> list[Rect]:
            return [s.rect for o, s in lowering.shapes if o == via and s.layer == "m1"]

        def apart(lowering: DrawnGraph, a: str, b: str) -> bool:
            return all(
                r.x0 - pad.x1 >= space
                for pad in pads(lowering, a)
                for r in pads(lowering, b)
            )

        self.assertTrue(apart(derived, left, right))
        turned = side(left, right, "right of", layer="m1")
        again = dataclasses.replace(given, snapshot=given.snapshot.state(turned))
        try:
            moved = _lowered(again)
        except ConstraintError as error:
            self.assertIn(str(turned), str(error))
        else:
            self.assertTrue(apart(moved, right, left))

    def test_a_key_of_two_open_pairs_is_reported_once(self) -> None:
        # The widths' square on gf180mcuD: the m2 pads of the collector's
        # vias come near the landings' shapes, keys each of a choice of the
        # decide pass's solve among two sides or more: the report gives each
        # key once, with the side that all its pads stand on of all the
        # item's shapes, which the way back requires of a key; stated back,
        # the cell is the same (`assert_stated_back`).
        derived, _ = self.assert_stated_back(_case("widths", "square", "gf180mcuD"))
        keys = [(s.via, s.layer, s.other) for s in derived.choices.sides]
        self.assertEqual(len(keys), len(set(keys)))
        self.assertIn(("t_out.out/sw.out.sd.1.via", "m2", "vss_pin@taps"), keys)

    def test_a_one_cut_rooms_group_stated_back_is_split_and_its_cuts_accepted(
        self,
    ) -> None:
        # The landings' track on sky130A, its gaps pinned at 500 nm: the
        # upper row's three collecting vias, a group of the solve's, take one
        # cut each. Stated back, `single_cuts` at the three draws the same
        # shapes, but not the same report: each via is a choice of its own,
        # of the group that it forms without the statement (`free`), and its
        # connections by one cut are the block's, which the objective's level
        # leaves out, 3 to 0, as the cell's records and the sign-off's rating
        # of them change (lowering.md, "The lowering's choices and their
        # statements"). At the case's own gaps, 600 nm, the group takes two
        # cuts.
        derived, stated = self.assert_stated_back(
            _case("landings", "track", "sky130A", placing=_at(500, 500))
        )
        group = "t_upper.tail/upper.tail.sd.1.via"
        vias = tuple(f"t_upper.tail/upper.tail.sd.{i}.via" for i in range(1, 4))
        (one,) = (r for r in derived.choices.rooms if r.way == "one")
        self.assertEqual(
            (one.choice, tuple(v.via for v in one.vias), one.free),
            (group, vias, group),
        )
        split = [r for r in stated.choices.rooms if r.way == "one"]
        self.assertEqual(
            [(r.choice, r.free, r.mode) for r in split],
            [(via, group, "stated") for via in vias],
        )
        self.assertEqual(
            (
                derived.objective.connections_by_one_cut,
                stated.objective.connections_by_one_cut,
            ),
            (3, 0),
        )


class PathsTest(request_checks.ProgramChecks):
    def test_four_small_arrays_report_the_selection_that_parts_them(self) -> None:
        # The widths' square_small has two columns landing on two rails:
        # four 2 x 2 arrays, together the 16 cuts that via2's selector
        # counts. Each pair must part; each small array is tight on both cut
        # layers.
        decision, drawing = self.decided(_case("widths", "square_small", "gf180mcuD"))
        self.assertEqual(
            [f.clusters for f in decision.discovery.passes],
            [None, _selection(_SQUARE)],
        )
        self.assertEqual(drawing.discovery, decision.discovery)

    def test_a_stated_paired_array_order_survives_replay_once_and_keeps_its_gap(
        self,
    ) -> None:
        # Four 2 x 2 via2 blocks can make 16 cuts together. Their 260 nm
        # internal space is below 360, so a selected pair needs reach and
        # grid, 400 + 5 = 405 nm. The diagram's `left_of` of the pair's
        # columns stated in the layout instead, on the layers that the
        # completion separates, via2's cuts and the m2 and m3 pads: replay
        # needs only that one relation.
        given = _case("widths", "square_small", "gf180mcuD")
        pair = ("vss_pin@taps", "vss_col@taps")
        given = dataclasses.replace(
            given,
            graph=dataclasses.replace(
                given.graph,
                orders=tuple(
                    o for o in given.graph.orders if set(o.items) != set(pair)
                ),
            ),
            snapshot=dataclasses.replace(
                given.snapshot,
                stated=(
                    *(
                        s
                        for s in given.snapshot.stated
                        if not isinstance(s, Ordered)
                        or {s.first, s.second} != set(pair)
                    ),
                    order(pair[0], pair[1], "left of", layers=("via2", "m2", "m3")),
                ),
            ),
        )
        decision, drawing = self.decided(given)
        for orders in (decision.orders, drawing.orders):
            self.assertEqual(
                [(o.direction, o.items) for o in orders if set(o.items) == set(pair)],
                [("left_to_right", pair)],
                repr(orders),
            )
        by_owner = {
            owner: [
                shape.rect
                for name, shape in drawing.shapes
                if name == owner and shape.layer == "via2"
            ]
            for owner in pair
        }
        # Each selected small block keeps its 2 x 2 cuts; the left block's
        # rightmost edge at least 405 nm before the right block's left edge.
        self.assertEqual([len(by_owner[o]) for o in pair], [2 * 2, 2 * 2])
        self.assertGreaterEqual(
            min(r.x0 for r in by_owner[pair[1]]) - max(r.x1 for r in by_owner[pair[0]]),
            405,
        )


class RowsOfTest(request_checks.RowsOfChecks):
    """The lowering's rows (`lowered.rows_of`) on the cases' placements: the
    frames' top, the widths' square, the resistors' pair and the
    capacitors' over."""

    def natives(self) -> dict[str, NativeRows]:
        natives: dict[str, NativeRows] = {}
        for name, family, case in (
            ("top", "frames", "top gaps=auto"),
            ("square", "widths", "square"),
            ("resistors", "resistors", "pair"),
            ("capacitors", "capacitors", "over"),
        ):
            native = _case(family, case, "gf180mcuD").snapshot.native_rows
            assert native is not None
            natives[name] = native
        return natives


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(argv=[sys.argv[0], *rest])
