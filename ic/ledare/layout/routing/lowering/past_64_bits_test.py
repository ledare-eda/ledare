"""Tests the lowering's refusal of a value derived from its request that
passes a 64-bit type where that type takes it (decisions/authored_routing.md,
"The lowering's requests and its results ... are messages ..."): the
Constraints' differences, bounds and coefficients, each where the
Constraints hold it, before they hold or drop it; the rows of the solve,
where the lowering makes them; an access's bound, where its record holds
it; and the widths, lengths and rectangles that the rules' `_core` takes,
before it takes them, and a via's pads, whose area `_core.via` computes,
by a bound that covers it. Each on both sides of its boundary, and the cases
that a review found, where the Rust narrowed sooner than the Python: two
orders of fixed objects at either end of 64 bits, one held whatever the
coordinates, which the Python dropped, and one that can't hold, and a near
pair's side relaxed by a `big` past 64 bits, whose row the Python dropped
as the pair's other side holds; and frames side by side whose shapes the
rows' `facing` would compute past 64 bits, where its `_core` panicked: the
review's two requests, and each refusal before it on both sides of its
boundary."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from dataclasses import replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import graph_pb2, lowered
from ic.ledare.layout.routing.graph import Graph, NativeAccess, Pin, Segment, Via
from ic.ledare.layout.routing.lowering import (
    array_rule,
    assembly,
    graph_footprints,
    graph_rows,
    least_gaps,
    lowering_pb2,
    messages,
    placing,
    proofs,
    reading,
    realization,
    row_places,
    rows_messages,
    sides,
    via_rows,
)
from ic.ledare.layout.routing.lowering.constraints import Constraints, kept_row
from ic.ledare.layout.routing.lowering.graph_rows import OrderSpaces
from ic.ledare.layout.routing.lowering.metric import ConstraintError, Row
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint
from ic.ledare.layout.routing.lowering.results import Clusters, CutChoice
from ic.ledare.layout.routing.lowering.rows import Rows
from ic.ledare.layout.routing.lowering.sides import NearPair
from ic.ledare.layout.routing.lowering.spacings import Asked
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.rows import placed_pb2
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk

MOST = 2**63 - 1
LEAST = -(2**63)


def _tech(pdk: str = "sky130A") -> Tech:
    return Tech(Pdk(pdks.load(pdk).descriptor))


def _difference(reason: str, a: str, b: str, value: int, unit: str = "nm") -> str:
    return (
        f"{reason}: {b} - {a} >= {value} {unit}, past the 64 bits in which the "
        "solve holds a difference"
    )


def _coefficient(reason: str, name: str, value: int) -> str:
    return (
        f"{reason}: {name}'s coefficient {value}, past the 64 bits in which the "
        "solve holds a row"
    )


def _bound(reason: str, value: int) -> str:
    return (
        f"{reason}: a bound of {value} grid steps, past the 64 bits in which the "
        "solve holds a row"
    )


def _orders(first: str, second: str) -> lowering_pb2.LoweringRequest:
    """An exported native pin and two fixed, layerless objects at either end
    of 64 bits, `first` ordered left of `second`, on sky130A."""
    m = lowering_pb2.Request()
    m.placed.SetInParent()
    m.completion = lowering_pb2.Request.RULE
    m.rules.CopyFrom(pdks.load("sky130A").descriptor)
    m.circuit.name = m.circuit.module.name = "review"
    m.circuit.module.kind = circuit_pb2.Module.MANUFACTURABLE
    m.circuit.module.ports.add(name="a", direction=3)
    m.graph.nodes.add().pin.CopyFrom(
        graph_pb2.Pin(name="p", source="p", native_area=graph_pb2.Pin.OFF)
    )
    m.graph.exports.add(net="a", segment="p")
    pin = m.pins.add(name="p").shape
    pin.layer, pin.net = "m1", "a"
    pin.rect.x0, pin.rect.y0, pin.rect.x1, pin.rect.y1 = -100, -100, 100, 100
    for name, x0, x1 in (
        ("A", LEAST + 1000, LEAST + 2000),
        ("B", MOST - 1999, MOST - 999),
    ):
        o = m.objects.objects.add(name=name)
        o.rect.x0, o.rect.y0, o.rect.x1, o.rect.y1 = x0, 0, x1, 100
    m.graph.orders.add(
        direction=graph_pb2.SpatialOrder.LEFT_TO_RIGHT, items=[first, second]
    )
    return lowering_pb2.LoweringRequest(first=m)


class ReviewTest(unittest.TestCase):
    def test_an_order_held_whatever_the_coordinates_is_refused(self) -> None:
        # Its distance, 4005 nm past -2^64, the Python dropped, as both
        # objects are fixed, and the Rust narrowed: refused in both.
        result = lowered.result_of(_orders("A", "B"))
        self.assertEqual(result.failure.refused.kind, lowering_pb2.Refused.REQUEST)
        # A's right edge and the grid's space less B's left edge, rounded up
        # to the grid.
        distance = (LEAST + 2000) + 5 - (MOST - 1999)
        self.assertEqual(
            result.failure.refused.text,
            _difference(
                "orders[0]: A left of B", "$zero", "$zero", -(-distance // 5) * 5
            ),
        )

    def test_an_order_that_cant_hold_is_refused(self) -> None:
        result = lowered.result_of(_orders("B", "A"))
        self.assertEqual(result.failure.refused.kind, lowering_pb2.Refused.REQUEST)
        distance = (MOST - 999) + 5 - (LEAST + 1000)
        self.assertEqual(
            result.failure.refused.text,
            _difference(
                "orders[0]: B left of A", "$zero", "$zero", -(-distance // 5) * 5
            ),
        )

    def test_a_near_pairs_relaxation_past_64_bits_is_refused(self) -> None:
        # A choice of two options with no differences, and a pad near a
        # shape whose first side the differences leave open, its row
        # relaxed by `big`, and whose second side already holds, which drops
        # that row: refused where `big`'s grid steps pass 64 bits, as the
        # row holds them as a coefficient.
        choice = CutChoice(
            "v", (("v", frozenset(["via"])),), ((("via", "x"),), (("via", "y"),))
        )
        near = NearPair(
            "v",
            frozenset(["x"]),
            (("a", "b", 5, "first", ("v",)), ("$zero", "$zero", 0, "held", ("v",))),
            "near",
        )
        graph = Graph((Via("v", "m1", "m2"),), ())
        for big, refused in ((5 * 2**63, None), (5 * 2**63 + 1, -(2**63) - 1)):
            with self.subTest(big=big):
                rows = via_rows.OptionRows({"v": [[], []]})
                choose = lambda: via_rows.choose_cuts(  # noqa: E731
                    Constraints(5, {}), graph, [choice], rows, {}, [near], big
                )
                if refused is None:
                    self.assertEqual(len(choose().rows), 1)
                    continue
                with self.assertRaises(LayoutError) as caught:
                    choose()
                self.assertEqual(
                    str(caught.exception),
                    _coefficient("first", "$binary.side.0.0", refused),
                )


class ConstraintsTest(unittest.TestCase):
    def _refused(self, words: str, state) -> None:  # noqa: ANN001
        with self.assertRaises(LayoutError) as caught:
            state()
        self.assertEqual(str(caught.exception), words)

    def test_a_difference_is_held_in_64_bits_as_the_edge_keeps_it(self) -> None:
        c = Constraints(1)
        c.add("$zero", "a", MOST, "most")
        c.add("a", "b", LEAST, "least")
        self.assertEqual([e.distance for e in c.edges], [MOST, LEAST])
        self._refused(
            _difference("past", "$zero", "a", MOST + 1),
            lambda: c.add("$zero", "a", MOST + 1, "past"),
        )
        self._refused(
            _difference("under", "a", "b", LEAST - 1),
            lambda: c.add("a", "b", LEAST - 1, "under"),
        )
        # Rounded up to the grid first: 2^63 - 3 is on a grid of 5, 2^63 - 2
        # rounds past 64 bits.
        g = Constraints(5)
        g.add("$zero", "a", MOST - 2, "on the grid")
        self._refused(
            _difference("rounded", "$zero", "a", MOST + 3),
            lambda: g.add("$zero", "a", MOST - 1, "rounded"),
        )
        # A pinned variable's value counts, and a difference that holds
        # wherever the coordinates are is refused before it is dropped.
        p = Constraints(1, {"$row.r": 2**62})
        p.add("$row.r", "a", 2**62 - 1, "pinned")
        self._refused(
            _difference("pinned past", "$row.r", "a", MOST + 1),
            lambda: p.add("$row.r", "a", 2**62, "pinned past"),
        )
        p.add("$zero", "$zero", LEAST, "held")
        self._refused(
            _difference("held past", "$zero", "$zero", LEAST - 1),
            lambda: p.add("$zero", "$zero", LEAST - 1, "held past"),
        )
        self._refused(
            _difference("rows apart", "$row.r", "$row.s", 2**62 + 2**63),
            lambda: Constraints(1, {"$row.r": 2**62, "$row.s": -(2**63)}).equal(
                "$row.r", "$row.s", "rows apart"
            ),
        )

    def test_a_reflection_and_a_sum_hold_their_totals_in_64_bits(self) -> None:
        c = Constraints(1)
        c.reflected("a", "b", MOST, "most")
        self._refused(
            _bound("past", MOST + 1), lambda: c.reflected("a", "b", MOST + 1, "past")
        )
        # Refused before the grid is checked, as the row holds the total.
        self._refused(
            _bound("off the grid", MOST + 1),
            lambda: Constraints(5).reflected(
                "a", "b", 5 * (MOST + 1) + 1, "off the grid"
            ),
        )
        c.summed((("a", 1), ("b", -1)), LEAST, "least")
        self._refused(
            _bound("under", LEAST - 1),
            lambda: c.summed((("a", 1),), LEAST - 1, "under"),
        )
        c.summed((("a", 2**62), ("a", 2**62 - 1)), 0, "coefficients")
        self._refused(
            _coefficient("summed", "a", 2**63),
            lambda: c.summed((("a", 2**62), ("a", 2**62)), 0, "summed"),
        )
        p = Constraints(1, {"$row.r": 2**62})
        self._refused(
            _bound("pinned", LEAST - 1),
            lambda: p.summed((("$row.r", 2), ("a", 1)), -1, "pinned"),
        )

    def test_a_choice_holds_its_differences_and_its_relaxation_in_64_bits(self) -> None:
        c = Constraints(1)
        c.one_of(
            "most",
            [[("$zero", "x", MOST, "far", ())], [("x", "$zero", 0, "near", ())]],
            "most",
            big=2**63,
        )
        self._refused(
            _difference("too far", "$zero", "x", MOST + 1, "grid steps"),
            lambda: c.one_of(
                "past",
                [
                    [("$zero", "x", MOST + 1, "too far", ())],
                    [("x", "$zero", 0, "n", ())],
                ],
                "past",
                big=10,
            ),
        )
        # A difference that the pinned variables decide is refused before
        # it is dropped.
        self._refused(
            _difference("decided", "$row.r", "$zero", LEAST - 1, "grid steps"),
            lambda: Constraints(1, {"$row.r": -1}).one_of(
                "decided",
                [[("$row.r", "$zero", LEAST, "decided", ())], [("x", "y", 1, "n", ())]],
                "decided",
                big=10,
            ),
        )
        self._refused(
            _coefficient("far", "$choice.big.0", -(2**63) - 1),
            lambda: Constraints(1).one_of(
                "big",
                [[("$zero", "x", 1, "far", ())], [("x", "$zero", 0, "near", ())]],
                "big",
                big=2**63 + 1,
            ),
        )

    def test_a_cycle_through_the_least_difference_is_found(self) -> None:
        # Differences at either end of 64 bits, each held, in a positive
        # cycle a, b, c: found as the cycle, a's difference to b no equality
        # though b's back to a is 0 (the check's review found the Rust's
        # negation of -2^63 overflowing there).
        c = Constraints(1)
        c.add("a", "b", LEAST, "a to b")
        c.add("b", "c", MOST, "b to c")
        c.add("c", "a", MOST, "c to a")
        c.add("b", "a", 0, "b to a")
        with self.assertRaises(ConstraintError) as caught:
            c.check_differences()
        conflict = caught.exception.conflict
        assert conflict is not None
        self.assertEqual(
            [(r.terms, r.lower, r.upper, r.reason) for r in conflict.rows],
            [
                ((("a", 1), ("c", -1)), MOST, None, "c to a"),
                ((("b", 1), ("a", -1)), LEAST, None, "a to b"),
                ((("c", 1), ("b", -1)), MOST, None, "b to c"),
            ],
        )
        self.assertEqual(conflict.factors, (1, 1, 1))

    def test_a_row_holds_its_coefficients_and_bounds_in_64_bits(self) -> None:
        kept_row(Row((("a", LEAST), ("b", MOST)), LEAST, MOST, "most"))
        for row, words in (
            (
                Row((("a", MOST + 1),), 0, None, "coefficient"),
                _coefficient("coefficient", "a", MOST + 1),
            ),
            (
                Row((("a", 1), ("b", LEAST - 1)), 0, None, "second"),
                _coefficient("second", "b", LEAST - 1),
            ),
            (Row((("a", 1),), LEAST - 1, None, "lower"), _bound("lower", LEAST - 1)),
            (Row((("a", 1),), 0, MOST + 1, "upper"), _bound("upper", MOST + 1)),
        ):
            with self.subTest(reason=row.reason):
                self._refused(words, lambda: kept_row(row))
                self._refused(words, lambda: Constraints(1).transient([row], ()))


def _box(owner: str, net: str, low: int, high: int) -> Footprint:
    """A fixed square on m1 from ``low`` to ``high`` on both axes."""
    return Footprint(
        owner,
        "m1",
        net,
        Expr("$zero", low),
        Expr("$zero", low),
        Expr("$zero", high),
        Expr("$zero", high),
    )


class RulesTest(unittest.TestCase):
    """The rules' `_core` takes an int in 64 bits: each width, length and
    rectangle that the lowering gives it refused past them, before it does,
    and a via whose pads' area it would compute past them."""

    def test_an_orders_wide_metal(self) -> None:
        # A footprint whose narrower side, the width that the wide metal's
        # space reads, passes 64 bits by one, and one at them.
        tech = _tech()
        other = _box("o", "b", 0, 100)
        order = SpatialOrder("left_to_right", ("o", "w"))
        for low, refused in ((-1, True), (0, False)):
            wide = _box("w", "a", low, MOST)
            spaces = OrderSpaces(
                tech,
                {"w": [wide], "o": [other]},
                {},
                {},
                {},
                tech.grid,
                Asked(),
                Clusters(),
                {},
                {},
            )
            with self.subTest(low=low):
                if not refused:
                    found = graph_rows.order_differences(spaces, order, "order")
                    self.assertEqual(len(found), 1)
                    continue
                with self.assertRaises(LayoutError) as caught:
                    graph_rows.order_differences(spaces, order, "order")
                self.assertEqual(
                    str(caught.exception),
                    f"order: w's m1: {MOST + 1} nm wide, past the 64 bits in which the "
                    "rules take a width",
                )

    def test_an_accesss_lane_and_its_landings_pad(self) -> None:
        # The wide metal's space of native metal of another net in an
        # access's lane, and of its landing's own pad, each the widest that
        # 64 bits hold, which a proof of the landing clear of it reads.
        tech = _tech()
        window = Shape("m1", Rect(-1200, -800, -800, 1200), "x")
        graph = Graph(
            (Pin("pa", "pa"), Via("L", "m1", "m2")),
            (Segment("e", "m1", "pa", "L", "up"),),
            accesses=(NativeAccess("acc", "pa", "L", "up"),),
        )
        nodes = {n.name: n for n in graph.nodes}
        huge = Rect(LEAST, LEAST, MOST, MOST)
        small = Rect(-1150, 1600, -950, 1700)
        for pad, native, words in (
            (
                Rect(-100, -100, 100, 100),
                huge,
                f"acc: native m1 (q) {huge}: {2**64 - 1} nm wide",
            ),
            (huge, small, f"acc: its landing's m1 pad {huge}: {2**64 - 1} nm wide"),
        ):
            lanes = graph_rows.Lanes(
                tech,
                graph,
                nodes,
                {
                    "pa": [Shape("m1", Rect(-200, -70, 200, 70), "x")],
                    "L": [Shape("m1", pad, "x")],
                },
                {},
                [Shape("m1", Rect(-1300, -900, -700, 1300), "x")],
                {"pa": window},
                {"m1": [Shape("m1", native, "q")]},
                280,
                Asked(),
                {},
                {},
                {},
            )
            with self.subTest(pad=pad), self.assertRaises(LayoutError) as caught:
                graph_rows.access_bounds(lanes, Constraints(5))
            self.assertEqual(
                str(caught.exception),
                f"{words}, past the 64 bits in which the rules take a width",
            )

    def test_an_accesss_bounds_above_and_below(self) -> None:
        # Native metal of another net below the access's window and above
        # it, and a landing whose pad stands at the top of 64 bits, or at
        # their bottom: the landing's bound above the metal below, and below
        # the metal above, each past them by the pad's reach.
        tech = _tech()
        window = Shape("m1", Rect(-1200, -800, -800, 1200), "x")
        graph = Graph(
            (Pin("pa", "pa"), Via("L", "m1", "m2")),
            (Segment("e", "m1", "pa", "L", "up"),),
            accesses=(NativeAccess("acc", "pa", "L", "up"),),
        )
        nodes = {n.name: n for n in graph.nodes}
        for pad, native, side in (
            (
                Rect(-100, MOST - 10, 100, MOST),
                Rect(-1150, -2000, -950, -1500),
                "above",
            ),
            (
                Rect(-100, LEAST, 100, LEAST + 10),
                Rect(-1150, 1600, -950, 1700),
                "below",
            ),
        ):
            limit = (
                native.y1 + 280 - pad.y0
                if side == "above"
                else native.y0 - 280 - pad.y1
            )
            lanes = graph_rows.Lanes(
                tech,
                graph,
                nodes,
                {
                    "pa": [Shape("m1", Rect(-200, -70, 200, 70), "x")],
                    "L": [Shape("m1", pad, "x")],
                },
                {},
                [Shape("m1", Rect(-1300, -900, -700, 1300), "x")],
                {"pa": window},
                {"m1": [Shape("m1", native, "q")]},
                280,
                Asked(),
                {},
                {},
                {},
            )
            with self.subTest(side=side):
                with self.assertRaises(LayoutError) as caught:
                    graph_rows.access_bounds(lanes, Constraints(5))
                self.assertEqual(
                    str(caught.exception),
                    f"acc: a bound of {limit} nm {side} native m1 (q) {native}, past "
                    "the 64 bits in which its message holds it",
                )

    def test_an_accesss_bound(self) -> None:
        access = NativeAccess("acc", "p", "v", "up")
        obstacle = Shape("m1", Rect(0, 0, 10, 10), "n")
        self.assertEqual(graph_rows._limit(access, obstacle, "above", MOST), MOST)
        with self.assertRaises(LayoutError) as caught:
            graph_rows._limit(access, obstacle, "above", MOST + 1)
        self.assertEqual(
            str(caught.exception),
            f"acc: a bound of {MOST + 1} nm above native m1 (n) {obstacle.rect}, past "
            "the 64 bits in which its message holds it",
        )

    def test_a_vias_pads_for_their_area(self) -> None:
        # sky130A's via1, from m1 to m2: a cut whose pads' bound holds their
        # area in 64 bits, and one a nm larger; and with a region 2 um
        # square, a space at the bound and a nm past it, which a via of no
        # region doesn't read; and a matched device's figure
        # (`graph_footprints._pads_held`, which the rules' `_core.via`
        # panicked past).
        via = Via("v", "m1", "m2")

        def tech(**fields: int) -> Tech:
            descriptor = pdk_pb2.Pdk()
            descriptor.CopyFrom(pdks.load("sky130A").descriptor)
            (cut,) = (c for c in descriptor.layout.cuts if c.name == "via1")
            for name, value in fields.items():
                setattr(cut, name, value)
            return Tech(Pdk(descriptor))

        refused = (
            "v: its pads 3037000500 nm across, as far as its cuts' rules and "
            "regions reach, an area past the 64 bits in which the rules take one"
        )
        region = {"via1": Rect(-1000, -1000, 1000, 1000)}
        for name, given, regions, words in (
            ("size", {"size_nm": 3037000166}, {}, None),
            ("size", {"size_nm": 3037000167}, {}, refused),
            ("space", {"space_nm": 1518499008}, region, None),
            ("space", {"space_nm": 1518499009}, region, refused),
            ("space", {"space_nm": 1518499009}, {}, None),
        ):
            with self.subTest(name, given=given, regions=bool(regions)):
                try:
                    graph_footprints._pads_held(tech(**given), via, regions, None)
                    found = None
                except LayoutError as error:
                    found = str(error)
                self.assertEqual(found, words)
        # A matched device's figure by which a pad encloses the cut.
        for figure, words in ((1518500008, None), (1518500009, refused)):
            with self.subTest("around", figure=figure):
                try:
                    graph_footprints._pads_held(
                        tech(), via, {}, {"via1": {"m1": figure}}
                    )
                    found = None
                except LayoutError as error:
                    found = str(error)
                self.assertEqual(found, words)

    def test_a_runs_rectangles_for_its_area(self) -> None:
        # A run 10 nm wide, the first length that its area tries, and a pad
        # at its end whose edge that length takes past 64 bits by one, and
        # one to them.
        tech = _tech()
        run = Segment("s", "m1", "a", "b", "right", 10)
        alone = max(tech.grid, -(-tech.area("m1") // 10) - 10)
        tried = -(-alone // tech.grid) * tech.grid - tech.grid
        for edge, refused in ((MOST - tried + 1, True), (MOST - tried, False)):
            pad = Shape("m1", Rect(-5, -5, edge, 5), "a")
            with self.subTest(edge=edge):
                if not refused:
                    self.assertEqual(
                        graph_rows.least_length(tech, run, [], [pad], 10), tech.grid
                    )
                    continue
                with self.assertRaises(LayoutError) as caught:
                    graph_rows.least_length(tech, run, [], [pad], 10)
                self.assertEqual(
                    str(caught.exception),
                    f"run of s: its m1 {tried} nm long with its ends' pads, past the 64 "
                    "bits in which the rules take a rectangle",
                )

    def test_a_row_of_cuts_for_their_count(self) -> None:
        tech = _tech()
        via = Via("v", "m1", "m2")
        cut = tech.stack("m1", "m2")[0]
        inset = 2 * max(tech.enclosure(layer, cut.name).ends for layer in ("m1", "m2"))
        # At 64 bits less a micron the rules count the cuts; past them by one
        # the length is refused.
        for width, refused in ((MOST - 10**6 + inset, False), (MOST + inset + 1, True)):
            regions = {cut.name: Rect(0, -200, width, 200)}
            with self.subTest(width=width):
                if not refused:
                    via_rows.two_cuts(tech, via, regions, {cut.name: "x"}, None)
                    continue
                with self.assertRaises(LayoutError) as caught:
                    via_rows.two_cuts(tech, via, regions, {cut.name: "x"}, None)
                self.assertEqual(
                    str(caught.exception),
                    f"v: a row of {cut.name} {MOST + 1} nm long, past the 64 bits in "
                    "which the rules take a length",
                )


_WHY = "frames left and right: their shapes apart by the rules between them"


def _frames_rows() -> placed_pb2.Rows:
    """Two frames side by side, left and right, each of one row of its
    name, 100 nm square, and an m1 shape that the row owns, which the
    review's requests start from, aligned at their tops, their gap free."""
    rows = placed_pb2.Rows()
    for name, x in (("left", 0), ("right", 1000)):
        r = rows.rows.add(name=name, frame=name)
        _rect(r.envelope, x, 0, x + 100, 100)
        f = rows.frames.add(name=name, rows=[name], offset=x)
        _rect(f.envelope, x, 0, x + 100, 100)
        f.extent.CopyFrom(f.envelope)
        s = f.shapes.add(layer="m1", net=name)
        s.rect.CopyFrom(f.envelope)
        rows.owners.add(shape=len(rows.shapes), row=name)
        rows.shapes.add().CopyFrom(s)
    rows.frame_gaps.add(at_least=0)
    rows.align.side = placed_pb2.Align.TOP
    return rows


def _rect(target: cell_pb2.Rect, x0: int, y0: int, x1: int, y1: int) -> None:
    target.x0, target.y0, target.x1, target.y1 = x0, y0, x1, y1


def _frames_request(rows: placed_pb2.Rows) -> lowering_pb2.LoweringRequest:
    """A first request of ``rows`` alone, on sky130A."""
    m = lowering_pb2.Request()
    m.completion = lowering_pb2.Request.RULE
    m.rules.CopyFrom(pdks.load("sky130A").descriptor)
    m.circuit.name = m.circuit.module.name = "probe"
    m.graph.SetInParent()
    m.placed.native_rows.CopyFrom(rows)
    return lowering_pb2.LoweringRequest(first=m)


def _views(rows: placed_pb2.Rows) -> tuple[Rows, Rows]:
    """The left frame's and the right frame's rows and shapes, as
    `row_places._frames_apart` gives them to `facing`."""
    placed = rows_messages.rows_of_message(rows)
    left, right = (
        replace(
            placed,
            rows=tuple(r for r in placed.rows if r.frame == f.name),
            shapes=f.shapes,
        )
        for f in placed.frames
    )
    return left, right


class FramesTest(unittest.TestCase):
    """Frames side by side whose shapes the rows' `facing` would compute past
    64 bits (`row_places._readable`, `_within_reach`), refused before it
    takes them: the review's two requests, and each refusal on both sides of
    its boundary."""

    def test_the_reviews_requests_are_refused(self) -> None:
        across = _frames_rows()
        for s in (across.frames[0].shapes[0], across.shapes[0]):
            _rect(s.rect, MOST - 200, 0, MOST - 100, 100)
        edge = _frames_rows()
        r = edge.rows[1]
        r.offset = MOST - 1002
        _rect(r.envelope, 1000, MOST - 1002, 1100, MOST - 902)
        edge.frames[1].envelope.CopyFrom(r.envelope)
        edge.frames[1].extent.CopyFrom(r.envelope)
        del edge.owners[1:]
        e = edge.edges.add(shape=1)
        e.bottom.row = e.top.row = "right"
        e.bottom.above, e.top.above = 2000, 2100
        for rows, said in (
            (
                across,
                f"{_WHY}: {MOST + 40} nm across, as far as the rules between their "
                "shapes reach, past the 64 bits in which the rules take a distance",
            ),
            (
                edge,
                f"{_WHY}: frame right's shape 0, on m1, has an edge at "
                f"{MOST - 1002 + 2000} nm where the rows stand, past the 64 bits in "
                "which the rules take a coordinate",
            ),
        ):
            result = lowered.result_of(_frames_request(rows))
            self.assertEqual(result.failure.refused.kind, lowering_pb2.Refused.REQUEST)
            self.assertEqual(result.failure.refused.text, said)

    def _refusal(self, call: Callable[[], None]) -> str | None:
        try:
            call()
        except LayoutError as error:
            return str(error)
        return None

    def test_a_shape_that_its_row_owns_far_from_it(self) -> None:
        # The right row at LEAST + 101: its shape's top, 100, stands 2^63 - 1
        # above it; a nm lower and it passes.
        for offset, said in (
            (LEAST + 101, None),
            (
                LEAST + 100,
                f"{_WHY}: frame right's shape 0, on m1, has an edge {MOST + 1} nm "
                "above its row, past the 64 bits in which the rules take a coordinate",
            ),
        ):
            rows = _frames_rows()
            rows.rows[1].offset = offset
            _, right = _views(rows)
            with self.subTest(offset=offset):
                found = self._refusal(
                    lambda: row_places._readable(right, "right", _WHY)
                )
                self.assertEqual(found, said)

    def test_a_shapes_edge_where_its_row_stands(self) -> None:
        for above, said in (
            (999, None),
            (
                1001,
                f"{_WHY}: frame right's shape 0, on m1, has an edge at {MOST + 1} nm "
                "where the rows stand, past the 64 bits in which the rules take a "
                "coordinate",
            ),
        ):
            rows = _frames_rows()
            rows.rows[1].offset = MOST - 1000
            del rows.owners[1:]
            e = rows.edges.add(shape=1)
            e.bottom.row = e.top.row = "right"
            e.bottom.above, e.top.above = 900, above
            _, right = _views(rows)
            with self.subTest(above=above):
                found = self._refusal(
                    lambda: row_places._readable(right, "right", _WHY)
                )
                self.assertEqual(found, said)

    def test_the_envelope_of_a_row_that_keeps_a_clearance(self) -> None:
        for offset, said in (
            (LEAST + 101, None),
            (
                LEAST + 100,
                f"{_WHY}: frame right's row right's envelope has an edge {MOST + 1} nm "
                "above its offset, past the 64 bits in which the rules take a "
                "coordinate",
            ),
        ):
            rows = _frames_rows()
            rows.rows[1].offset = offset
            rows.rows[1].clearance = 100
            # Its shape of no row, its edges of no row, at 0 and 100.
            del rows.owners[1:]
            e = rows.edges.add(shape=1)
            e.top.above = 100
            _, right = _views(rows)
            with self.subTest(offset=offset):
                found = self._refusal(
                    lambda: row_places._readable(right, "right", _WHY)
                )
                self.assertEqual(found, said)

    def test_the_sums_across_from_the_frames_extremes(self) -> None:
        tech = _tech()

        def across(value: int) -> str:
            return (
                f"{_WHY}: {value} nm across, as far as the rules between their "
                "shapes reach, past the 64 bits in which the rules take a distance"
            )

        def left_at(rows: placed_pb2.Rows, x0: int, x1: int) -> None:
            for s in (rows.frames[0].shapes[0], rows.shapes[0]):
                s.rect.x0, s.rect.x1 = x0, x1

        def right_at(rows: placed_pb2.Rows, x0: int, x1: int) -> None:
            for s in (rows.frames[1].shapes[0], rows.shapes[1]):
                s.rect.x0, s.rect.x1 = x0, x1

        def narrowed(rows: placed_pb2.Rows) -> None:
            left_at(rows, LEAST, LEAST + 999)
            rows.rows[0].clearance = -1000

        # sky130A's m1 keeps 140 nm, at its narrow width: the widest that
        # `facing` adds here, each shape 100 nm wide or narrower than 3 um.
        cases: list[
            tuple[str, Callable[[placed_pb2.Rows], object], int, str | None]
        ] = [
            (
                "the earlier's right side",
                lambda m: left_at(m, MOST - 240, MOST - 140),
                0,
                None,
            ),
            (
                "the earlier's right side, a nm further",
                lambda m: left_at(m, MOST - 239, MOST - 139),
                0,
                across(MOST + 1),
            ),
            (
                "narrowed by a clearance below 0",
                narrowed,
                0,
                across(LEAST - 1),
            ),
            (
                "less the later's left side",
                lambda m: right_at(m, LEAST + 241, LEAST + 341),
                0,
                None,
            ),
            (
                "less the later's left side, a nm further",
                lambda m: right_at(m, LEAST + 240, LEAST + 340),
                0,
                across(MOST + 1),
            ),
            ("less nearer", lambda m: None, LEAST + 241, None),
            (
                "less nearer, a nm further",
                lambda m: None,
                LEAST + 240,
                across(MOST + 1),
            ),
        ]
        for name, edit, nearer, said in cases:
            rows = _frames_rows()
            edit(rows)
            left, right = _views(rows)
            with self.subTest(name):
                found = self._refusal(
                    lambda: row_places._within_reach(tech, left, right, nearer, _WHY)
                )
                self.assertEqual(found, said)


def _tall_request(height: int, transposed: bool) -> lowering_pb2.Request:
    """A review's request on sky130A: a wire up m1 from pin p to pin q,
    ``height`` nm either side of the origin, beside metal of its net drawn
    before the routing 100 nm to its right, joined to both pins, whose
    common extent with the wire passes 64 bits where ``height`` passes
    2^62; ``transposed``, a wire to the right and the metal above it."""
    m = lowering_pb2.Request()
    m.completion = lowering_pb2.Request.RULE
    m.rules.CopyFrom(pdks.load("sky130A").descriptor)
    m.circuit.name = m.circuit.module.name = "review"
    m.circuit.module.kind = circuit_pb2.Module.MANUFACTURABLE
    m.circuit.module.ports.add(name="x", direction=circuit_pb2.Port.INOUT)
    m.circuit.module.netlist.nets.append("x")

    def at(target: cell_pb2.Rect, x0: int, y0: int, x1: int, y1: int) -> None:
        if transposed:
            x0, y0, x1, y1 = y0, x0, y1, x1
        _rect(target, x0, y0, x1, y1)

    h = height
    for r in ((240, -h, 380, h), (0, -h, 380, -h + 140), (0, h - 140, 380, h)):
        s = m.placed.shapes.add(layer="m1", net="x")
        at(s.rect, *r)
    at(m.placed.extent, 0, -h, 380, h)
    for name, (y0, y1) in (("p", (-h, -h + 140)), ("q", (h - 140, h))):
        pin = m.pins.add(name=name)
        pin.shape.layer, pin.shape.net = "m1", "x"
        at(pin.shape.rect, 0, y0, 140, y1)
        m.graph.nodes.add().pin.CopyFrom(
            graph_pb2.Pin(name=name, source=name, native_area=graph_pb2.Pin.OFF)
        )
    m.graph.segments.add(
        name="wire",
        layer="m1",
        start="p",
        end="q",
        direction=graph_pb2.Segment.RIGHT if transposed else graph_pb2.Segment.UP,
    )
    m.objects.SetInParent()
    return m


class FillsAndProofTest(unittest.TestCase):
    """7b's refusals of the fills, the proof, what the single-cut pass moves
    with its rows and the room: a width past the 64 bits in which the rules
    take one at each `wide_space` of the fills' and the proof's, a net's
    metal past the 32 bits in which the decks take a coordinate or a
    distance, a shape moved with its row past 64 bits, a room's gap past
    them, and an access's window that its bar no longer covers where the
    single-cut pass moves the rows; each on both sides of its boundary. And
    a review's request, whose gap's extent passes 64 bits, which the proof
    takes as far as the decks' 32 bits."""

    def _refusal(self, call: Callable[[], object]) -> str | None:
        try:
            call()
        except LayoutError as error:
            return str(error)
        return None

    def test_a_width_for_the_wide_metal_space(self) -> None:
        tech = _tech()
        self.assertEqual(
            placing.wide_space(tech, "m1", MOST, "metal"),
            tech.wide_space("m1", MOST),
        )
        self.assertEqual(
            self._refusal(lambda: placing.wide_space(tech, "m1", MOST + 1, "metal")),
            f"metal: {MOST + 1} nm wide, past the 64 bits in which the rules take a width",
        )

    def test_the_fills_widths(self) -> None:
        # Two shapes of one net that the proof takes as one, the routed one
        # 2^63 nm high and as wide, or a nm less, beside a small one: the
        # fills' pairs take the first's width (`_facing_pairs`).
        tech = _tech()

        def box(owner: str, r: tuple[int, int, int, int]) -> Footprint:
            z = [Expr("$zero", v) for v in r]
            return Footprint(owner, "m2", "x", z[0], z[1], z[2], z[3], frozenset({"j"}))

        for size, said in ((MOST, None), (MOST + 1, MOST + 1)):
            big = box("big", (LEAST, LEAST, LEAST + size, LEAST + size))
            small = box("small", (LEAST + size + 100, 0, LEAST + size + 600, 500))
            with self.subTest(size=size):
                found = self._refusal(
                    lambda: realization._joined_gaps(
                        tech,
                        [big, small],
                        [],
                        [],
                        lambda a, b: True,
                        lambda f: f.shape({"$zero": 0}),
                    )
                )
                self.assertEqual(
                    found,
                    None
                    if said is None
                    else f"the fills of m2 (x): big's shape {big.shape({'$zero': 0}).rect}: "
                    f"{said} nm wide, past the 64 bits in which the rules take a width",
                )

    def test_a_native_ends_width(self) -> None:
        # The native metal that holds a run's pin 2^63 nm high and as wide,
        # or a nm less, its pad's fill a grid step under the space above it
        # (`_native_end`).
        tech = _tech()
        run = Segment("run", "m1", "p", "v", "up")
        for size, refused in ((MOST, False), (MOST + 1, True)):
            native = Rect(LEAST, LEAST, LEAST + size, LEAST + size)
            pad = Footprint(
                "v",
                "m1",
                "n",
                Expr("v.x", -130),
                Expr("v.y", -130),
                Expr("v.x", 130),
                Expr("v.y", 130),
                frozenset({"v"}),
            )
            points = {"v.x": native.x1 - 400, "v.y": native.y1 + 100 + 130}
            with self.subTest(size=size):
                found = self._refusal(
                    lambda: realization._native_end(
                        tech, run, native, pad, points, frozenset()
                    )
                )
                self.assertEqual(
                    found,
                    f"the fill of run's end: native m1 (n) {native}: {size} nm wide, past "
                    "the 64 bits in which the rules take a width"
                    if refused
                    else None,
                )

    def test_the_proofs_widths(self) -> None:
        # Two nets' shapes on m2, the first 2^63 nm high and as wide, or a
        # nm less (`_check_separation`); and of one conductor
        # (`_unfilled`).
        tech = _tech()

        def box(owner: str, net: str, r: tuple[int, int, int, int]) -> Footprint:
            z = [Expr("$zero", v) for v in r]
            return Footprint(owner, "m2", net, z[0], z[1], z[2], z[3], frozenset({"j"}))

        at = lambda f: f.shape({"$zero": 0})  # noqa: E731
        for size, refused in ((MOST, False), (MOST + 1, True)):
            big = box("big", "x", (LEAST, LEAST, LEAST + size, LEAST + size))
            near = (LEAST + size + 100, 0, LEAST + size + 600, 500)
            said = (
                f"the proof of big and small: big's m2 {at(big).rect}: {size} nm wide, "
                "past the 64 bits in which the rules take a width"
            )
            with self.subTest(size=size, by="separation"):
                found = self._refusal(
                    lambda: proofs._check_separation(
                        tech,
                        Constraints(tech.grid),
                        {"$zero": 0},
                        big,
                        box("small", "y", near),
                        shapes=at,
                    )
                )
                self.assertEqual(found, said if refused else None)
            with self.subTest(size=size, by="unfilled"):
                metal = proofs._Metal([big, box("small", "x", near)], (), at)
                found = self._refusal(
                    lambda: proofs._unfilled(
                        tech, big, box("small", "x", near), at, metal
                    )
                )
                self.assertEqual(found, said if refused else None)

    def test_a_room_gap(self) -> None:
        self.assertEqual(least_gaps._gap_held("upper to lower", MOST), MOST)
        self.assertEqual(least_gaps._gap_held("upper to lower", LEAST), LEAST)
        for value in (MOST + 1, LEAST - 1):
            with self.subTest(value=value):
                self.assertEqual(
                    self._refusal(
                        lambda: least_gaps._gap_held("upper to lower", value)
                    ),
                    f"the gap upper to lower: {value} nm, past the 64 bits in which "
                    "its message holds it",
                )

    def test_an_accesss_window_that_its_bar_no_longer_covers(self) -> None:
        # The bar that held the access's window, where the single-cut pass
        # moved the rows, no longer under it (`_native_joins`).
        tech = _tech()
        graph = Graph(
            (Pin("p", "p"), Via("land", "m1", "m2")),
            (),
            accesses=(NativeAccess("acc", "p", "land", "up"),),
        )
        pin = Shape("m1", Rect(-100, 0, 100, 400), "n")
        caps = {"land": [Shape("m1", Rect(-130, -130, 130, 130), "n")]}
        points = {"land.x": 0, "land.y": 1000}
        for bar, said in (
            (Rect(-1000, 0, 1000, 400), None),
            (
                Rect(-1000, 500, 1000, 900),
                "acc: native access window is not covered by existing same-net metal "
                "where the single-cut pass moves the rows",
            ),
        ):
            with self.subTest(bar=bar):
                found = self._refusal(
                    lambda: realization._native_joins(
                        tech,
                        graph,
                        {"p": "p", "land": "land"},
                        {"p": pin},
                        caps,
                        (Shape("m1", bar, "n"),),
                        [],
                        points,
                    )
                )
                self.assertEqual(found, said)

    def test_a_gap_whose_extent_passes_64_bits(self) -> None:
        # The review's: a wire and the metal of its net beside it 100 nm
        # away, along y and along x, their common extent 2^63 - 8 nm long,
        # within 64 bits, and 1000 nm longer, past them, which the proof
        # takes exactly (`_unfilled`) as far as the decks' 32 bits, which a
        # first request refuses and past which a request's room finds none.
        for height in ((2**62 // 5) * 5, (2**62 // 5) * 5 + 500):
            for transposed in (False, True):
                wire = (
                    Rect(-height, 0, height, 140)
                    if transposed
                    else Rect(0, -height, 140, height)
                )
                message = _tall_request(height, transposed)
                with self.subTest(height=height, transposed=transposed):
                    first = lowered.result_of(
                        lowering_pb2.LoweringRequest(first=message)
                    )
                    self.assertEqual(
                        first.failure.refused.kind, lowering_pb2.Refused.REQUEST
                    )
                    self.assertEqual(
                        first.failure.refused.text,
                        f"m1 (x): {wire}, with the rules' 140 nm around it, past the 32 "
                        "bits in which the decks take a coordinate",
                    )
                    room = lowered.result_of(
                        lowering_pb2.LoweringRequest(needed_room=message)
                    )
                    self.assertTrue(room.no_room)

    def test_the_corners_of_a_layout_past_32_bits(self) -> None:
        # sky130A's m1, 140 nm wide and apart, at each end of the 32 bits in
        # which the decks take a coordinate less its 140 nm, and a nm past
        # it, along x and along y (`_cornered`); and its least width at the
        # end of the 32 bits in which they take a distance, and past it.
        tech = _tech()
        top, bottom = 2**31 - 1, -(2**31)

        def box(r: tuple[int, int, int, int]) -> Footprint:
            z = [Expr("$zero", v) for v in r]
            return Footprint("a", "m1", "x", z[0], z[1], z[2], z[3], frozenset({"j"}))

        def refused(r: tuple[int, int, int, int], reach: int) -> str:
            return (
                f"m1 (x): {Rect(*r)}, with the rules' {reach} nm around it, past the 32 "
                "bits in which the decks take a coordinate"
            )

        at = lambda f: f.shape({"$zero": 0})  # noqa: E731
        for r, past in (
            ((top - 640, 0, top - 140, 500), False),
            ((top - 639, 0, top - 139, 500), True),
            ((bottom + 140, 0, bottom + 640, 500), False),
            ((bottom + 139, 0, bottom + 639, 500), True),
            ((0, top - 640, 500, top - 140), False),
            ((0, top - 639, 500, top - 139), True),
            ((0, bottom + 140, 500, bottom + 640), False),
            ((0, bottom + 139, 500, bottom + 639), True),
        ):
            with self.subTest(r=r):
                found = self._refusal(lambda: proofs._cornered(tech, [box(r)], [], at))
                self.assertEqual(found, refused(r, 140) if past else None)
        descriptor = pdks.load("sky130A").descriptor
        for width, said in (
            (2**32 - 1, refused((0, 0, 500, 500), 2**32 - 1)),
            (
                2**32,
                f"m1 (x): its least width, {2**32} nm, past the 32 bits in which the "
                "decks take a distance",
            ),
        ):
            edited = type(descriptor)()
            edited.CopyFrom(descriptor)
            for layer in edited.layout.layers:
                if layer.name == "m1":
                    layer.min_width_nm = width
            wide = Tech(Pdk(edited))
            with self.subTest(width=width):
                found = self._refusal(
                    lambda: proofs._cornered(wide, [box((0, 0, 500, 500))], [], at)
                )
                self.assertEqual(found, said)

    def test_a_shape_moved_with_its_row(self) -> None:
        # The frames' requests' later frame moved across by the single-cut
        # pass so far that its shape's right side stands at 2^63 - 1 nm, or
        # a nm further (`_moved_with_rows`).
        message = _frames_request(_frames_rows()).first
        # The rows' shapes drawn before the routing, as a layout's snapshot
        # gives them.
        message.placed.shapes.extend(message.placed.native_rows.shapes)
        request = messages.request_of_message(message)
        tech = Tech(Pdk(request.rules))
        read = reading.read(
            request, request.graph, request.pins, request.objects, tech=tech
        )
        held = reading.rows_held(request, read.graph, request.pins, read.objects, True)
        self.assertIn("$frame.right", held.free_rows)
        for by, refused in ((MOST - 1100, False), (MOST - 1099, True)):
            coordinates = {n: held.rows_at[n] for n in held.free_rows}
            coordinates["$frame.right"] += by
            with self.subTest(by=by):
                found = self._refusal(
                    lambda: assembly._moved_with_rows(read, held, coordinates, True)
                )
                self.assertEqual(
                    found,
                    f"m1 (right) {Rect(1000, 0, 1100, 100)}: moved with its row to "
                    f"{Rect(1000 + by, 0, 1100 + by, 100)}, past the 64 bits in which a "
                    "shape holds its rectangle"
                    if refused
                    else None,
                )


class DecideTest(unittest.TestCase):
    """7c's refusals: a shape's width that the pads' sides give the rules'
    wide metal past the 64 bits in which they take it (`sides._near_pair`),
    a decision's gap past the 64 bits in which its message holds it
    (`row_places.gaps_at`, `frame_gaps_at`), a selection's gap a grid step
    past the arrays' reach past them, where the discovery holds it
    (`array_rule.gaps_held`), and a pin moved again with its row past them
    (`row_places._moved`); each on both sides of its boundary."""

    def _refusal(self, call: Callable[[], object]) -> str | None:
        try:
            call()
        except LayoutError as error:
            return str(error)
        return None

    def test_a_shapes_width_beside_a_pads_sides(self) -> None:
        # A via's m1 pad, wider two cuts along x, beside another net's m1
        # 2^63 nm wide and high, or a nm less (`_near_pair`).
        tech = _tech()
        one = [Shape("m1", Rect(-100, -100, 100, 100), "n")]
        wide = [Shape("m1", Rect(-200, -100, 200, 100), "n")]
        ways = {"v": {None: one, "x": wide, "y": one}}
        pad = placing.at("v", "v", one[0], frozenset({"v"}))
        for size, refused in ((MOST, False), (MOST + 1, True)):
            z = [Expr("$zero", v) for v in (LEAST, LEAST, LEAST + size, LEAST + size)]
            q = Footprint("q", "m1", "o", z[0], z[1], z[2], z[3])
            with self.subTest(size=size):
                found = self._refusal(
                    lambda: sides.near_sides(
                        tech,
                        Constraints(tech.grid),
                        [pad, q],
                        [],
                        ways,
                        Asked(),
                        Clusters(),
                        lambda a, b, held: proofs.one_conductor(
                            a, b, continued={}, sources={}, held=held
                        ),
                        ({}, {}),
                    )
                )
                self.assertEqual(
                    found,
                    f"v's pads near q (m1, o): {size} nm wide, past the 64 bits in "
                    "which the rules take a width"
                    if refused
                    else None,
                )

    def test_a_decisions_gap(self) -> None:
        # Frames side by side, the right one moved by the solve so far that
        # the gap between them is 2^63 - 1 nm, or a nm more
        # (`frame_gaps_at`); and two rows in a stack alike (`gaps_at`).
        rows = _frames_rows()
        _rect(rows.frames[0].envelope, -(2**62), 0, -(2**62) + 100, 100)
        _rect(rows.frames[1].envelope, 2**62, 0, 2**62 + 100, 100)
        placed = rows_messages.rows_of_message(rows)
        right = placed.frames[1]
        for by, refused in ((99, False), (100, True)):
            gap = 2**63 - 100 + by
            with self.subTest(by=by, of="frames"):
                found = self._refusal(
                    lambda: row_places.frame_gaps_at(
                        placed, {"$frame.right": right.offset + by}
                    )
                )
                self.assertEqual(
                    found,
                    f"the gap frame left to frame right: {gap} nm, past the 64 bits "
                    "in which its message holds it"
                    if refused
                    else None,
                )
            with self.subTest(by=by, of="rows"):
                found = self._refusal(
                    lambda: row_places.gaps_at(
                        replace(
                            placed,
                            rows=(
                                replace(
                                    placed.rows[1],
                                    envelope=Rect(0, 2**62, 100, 2**62 + 100),
                                ),
                                replace(
                                    placed.rows[0],
                                    envelope=Rect(0, -(2**62), 100, -(2**62) + 100),
                                ),
                            ),
                        ),
                        ["$row.right", "$row.left"],
                        {"$row.right": 0, "$row.left": 0},
                        {"$row.right": by},
                    )
                )
                self.assertEqual(
                    found,
                    f"the gap right to left: {gap} nm, past the 64 bits in which its "
                    "message holds it"
                    if refused
                    else None,
                )

    def test_a_selections_gap(self) -> None:
        # A grid step past the reach at 2^63 - 1 nm, or a nm more
        # (`gaps_held`); array_rule_tests.rs's
        # `reach_plus_grid_is_checked_at_the_message_boundary_with_or_without_old_cuts`
        # holds the selection that the arrays' rule makes of such a reach.
        for past, refused in ((MOST, False), (MOST + 1, True)):
            with self.subTest(past=past):
                found = self._refusal(
                    lambda: array_rule.gaps_held(Clusters(gaps={"via1": (360, past)}))
                )
                self.assertEqual(
                    found,
                    f"the gap a grid step past the arrays' reach on via1: {past} nm, "
                    "past the 64 bits in which its message holds it"
                    if refused
                    else None,
                )

    def test_a_pin_moved_again_with_its_row(self) -> None:
        # The right frame placed again so far across that a pin on its row
        # ends at 2^63 - 1 nm, or a nm further (`_moved`).
        given = rows_messages.rows_of_message(_frames_rows())
        pins = {"p": Shape("m1", Rect(1000, 0, 1100, 100), "right")}
        for by, refused in ((MOST - 1100, False), (MOST - 1099, True)):
            again = _frames_rows()
            again.frames[1].offset += by
            moved = rows_messages.rows_of_message(again)
            with self.subTest(by=by):
                found = self._refusal(
                    lambda: row_places.moved_again(
                        given,
                        moved,
                        {"$frame.right": 1000 + by},
                        pins,
                        {},
                        "probe",
                    )
                )
                self.assertEqual(
                    found,
                    f"pin p: moved with its row to {Rect(1000 + by, 0, 1100 + by, 100)}, "
                    "past the 64 bits in which a shape holds its rectangle"
                    if refused
                    else None,
                )


if __name__ == "__main__":
    unittest.main()
