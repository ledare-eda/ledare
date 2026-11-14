"""What the expansion collects once, refuses, draws once or leaves
unordered, on the latch's rows (crossing_cases.py): a collector whose labels
name two rows, a landing with the rail drawn on both sides of it, two vias
that one column or one track joins, whose pads may overlap, as they do where
the latch's crossing columns land on their contacts, an overlay's column
on a collector's or an access's via, or passing over a via that it doesn't
join, and a via of one layer that a run of another passes beside, as a
column drawn a cell out of line passes its via."""

from __future__ import annotations

import re
import unittest
from collections import Counter
from collections.abc import Sequence
from dataclasses import replace
from unittest.mock import patch

from ic.ledare.layout import layout as layouts
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.layout import Layout, NativeRows, Routed, Snapshot
from ic.ledare.layout.routing import Lack, Unproven
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.lowered import DrawnGraph
from ic.ledare.layout.routing.lowering import graph_rows, open_orders
from ic.ledare.layout.routing.lowering.failures import Unseparated
from ic.ledare.layout.routing.lowering.metric import (
    Conflict,
    ConstraintError,
    Room,
    Row,
)
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import (
    Expansion,
    PictureError,
    draw,
    expand,
    overlay,
    parse,
)
from ic.ledare.layout.routing.pictures import expansion as expansions
from ic.ledare.layout.routing.pictures.crossing_cases import CASES
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Netlist, ground, inout, supply


def _rows() -> NativeRows:
    """The latch's rows: vdd's tap, pmos, nmos, vss's tap."""
    case = CASES["latch"]
    pdk = pdks.load("gf180mcuD")
    return case.place(Layout(case.block(pdk), pdk))


def _expanded(text: str) -> Expansion:
    return expand(parse(text), _rows(), name="test")


# q's contacts of both transistor rows on one run: the label above it names
# the PMOS row's, the one below the NMOS row's (shared_tracks_test.py draws
# such a track between rows that face it).
TWO_ROWS = """
vdd     [──────── vdd ────────]
pmos    [                     ]
          q.sd↓ ━━━━━━━━ q.sd↑
nmos    [                     ]
vss     [──────── vss ────────]
"""

# A column of vss rising from a landing in the middle of vss's rail.
MIDDLE = """
vdd     [────── vdd ───║────────]
pmos    [              ║        ]
nmos    [              ║        ]
vss     [────── vss ───•────────]
"""


# A column of vdd from the first line to the last, beyond the rows'
# brackets, landing on vdd's rail where it goes on beyond its bracket.
BESIDE = """
                           ║
vdd     [──────── vdd ───]─•
pmos    [                ] ║
nmos    [                ] ║
vss     [──────── vss ───] ║
"""

# A column of vdd from the first line to the last, landing on vdd's rail
# and crossing vss's within their brackets, beyond the narrower PMOS and
# NMOS rows'.
HELD = """
                          ║
vdd     [──────── vdd ────•──]
pmos    [               ] ║
nmos    [               ] ║
vss     [──────── vss ────║──]
                          ║
"""

# Two vdd tracks between two columns, which rise from landings on vdd's
# rail: each column joins its landing and its two tracks' vias.
TRACKS = """
          A          B
          •━━━━━━━━━━•
          ║          ║
          •━━━━━━━━━━•
          ║          ║
vdd     [─•── vdd ───•───]
pmos    [                ]
nmos    [                ]
vss     [──────── vss ───]
"""


# A column drawn a cell right of the via at a track's end: it passes the
# via without joining it, and lands on vdd's rail.
COLUMN_BESIDE = """
                    ║
          •━━━━━━━━•║
          ║         ║
vdd     [─•── vdd ──•─]
pmos    [             ]
nmos    [             ]
vss     [──────── vss ]
"""

# The via at a track's end with nothing beside it: its column left out.
ALONE = """
          •━━━━━━━━•
          ║
vdd     [─•── vdd ────]
pmos    [             ]
nmos    [             ]
vss     [──────── vss ]
"""

# An overlay's column from the top edge beside ALONE's via at its track's
# end, drawn below a line named top, to a landing on vdd's rail.
BESIDE_ALONE = """
top                 ↑
                    ║
                    ║
                    •
"""

# A track drawn a line below the via that it was to join in a column: it
# passes under the column.
TRACK_BELOW = """
                    ║
                    •
          •━━━━━━━━━║━━•
          ║         ║  ║
vdd     [─•── vdd ──•──•─]
pmos    [                ]
nmos    [                ]
vss     [──────── vss ───]
"""


class CollectorTest(unittest.TestCase):
    def test_a_run_between_two_rows_labels_collects_both(self) -> None:
        # One track takes both rows' contacts, rather than the first label's
        # row's alone, which finish then found open; here the two rows' q
        # contacts stand at one x, where the track would need one via for
        # both.
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 3, column 11: q.sd↓ and q.sd↑ collect pmos's q sd contact 1 "
                "of 1 and nmos's q sd contact 1 of 1, at x -0.80 and -0.80, whose "
                "windows overlap across x"
            ),
        ):
            _expanded(TWO_ROWS)
        # Each on its own run, they are two collectors.
        apart = TWO_ROWS.replace("━━━━━━━━ q.sd↑", "━━━•  •━ q.sd↑")
        names = [n.name for n in _expanded(apart).graph.nodes]
        for row in ("pmos", "nmos"):
            self.assertTrue(any(n.startswith(f"{row}.q.sd.collect") for n in names))


class LandingTest(unittest.TestCase):
    def test_a_landing_in_the_middle_of_a_rail_lands_once(self) -> None:
        expansion = _expanded(MIDDLE)
        landings = [
            n
            for n in expansion.graph.nodes
            if isinstance(n, core.Via) and n.name.startswith("vss.landing")
        ]
        self.assertEqual([n.name for n in landings], ["vss.landing"])
        self.assertIn(
            ((3, 23), "• landing on vss's rail (vss), m1 to m3"), expansion.notes
        )

    def test_beside_straps_it_stands_where_the_rail_is_drawn(self) -> None:
        # In the middle of the rail, it isn't ordered against the straps,
        # which the picture doesn't place: the rail holds its pad (see
        # landings_test.py).
        strapped = MIDDLE.replace(
            "nmos    [              ║", "nmos    [ vss.sd↓      ║"
        )
        orders = [o.name for o in _expanded(strapped).graph.orders]
        self.assertNotIn("vss.landing_beside_straps", orders)
        # The rail on one side, it stands beyond the straps on that side.
        right = strapped.replace("───•────────]", "───•        ]")
        orders = [o.name for o in _expanded(right).graph.orders]
        self.assertIn("vss.landing_beside_straps", orders)


class FacingTest(unittest.TestCase):
    def test_a_row_faces_every_item_on_the_nearest_line_above_it(self) -> None:
        # Each of the latch's rows has, on the nearest line above it that
        # faces it, two vias that are each other's mirror images under the
        # latch's mirror_x, Q's and P's or C's and D's: the expansion orders
        # the row below both, as it orders an item below every item that
        # faces it there, whichever of the two it made first. A rule that
        # ordered the row below one of them alone, the first that its scan
        # found or the first that it doesn't join, would leave the row's
        # orders unlike their images.
        _, _, expanded = _latch()
        orders = {(o.direction, o.items) for o in expanded.graph.orders}
        for row, pair in (
            ("row.pmos", ("via.Q.vdd+3", "via.P.vdd+3")),
            ("row.nmos", ("via.C.pmos+3", "via.D.pmos+3")),
            ("row.vdd", ("via.Q.low", "via.P.low")),
            ("row.vss", ("via.Q.nmos+2", "via.P.nmos+2")),
        ):
            for via in pair:
                with self.subTest(row=row, via=via):
                    self.assertIn(("bottom_to_top", (row, via)), orders)

    def test_explain_notes_a_column_beside_narrower_rows_within_wider_ones(
        self,
    ) -> None:
        # HELD's column, m3, lands on vdd's rail and crosses vss's within
        # their brackets, and stands right of the narrower PMOS and NMOS
        # rows, which have no m3: ordered beyond their ends at every size,
        # and held within the wider rows' by what it lands on there.
        heading = "Beside rows that have none of their layers"

        def listed(text: str, native: NativeRows) -> list[str]:
            explained = expand(parse(text), native, name="test").explain()
            return explained.split(heading)[1].split("\nSymmetry")[0].split("\n")

        rows = _rows()
        self.assertEqual(
            listed(HELD, rows)[1:],
            [
                "  L3C27  m3, right of rows pmos, nmos, within the brackets of "
                "rows vdd, vss"
            ],
        )
        # BESIDE's column, beside every row it passes, is moved out with them;
        # MIDDLE's stands within the rows' brackets, ordered against none; and
        # rows that have m3 are none that HELD's has none of the layers of.
        m3 = replace(
            rows,
            object_layers={
                name: (*layers, "m3") if name in ("row.pmos", "row.nmos") else layers
                for name, layers in rows.object_layers.items()
            },
        )
        for text, native in ((BESIDE, rows), (MIDDLE, rows), (HELD, m3)):
            with self.subTest(text=text):
                self.assertEqual(listed(text, native), [": none"])


def _joined(expanded: Expansion) -> dict[frozenset[str], frozenset[str]]:
    """The vias that the expansion's graph's segments join, as the lowering
    reads them (`graph_rows.joined`)."""
    return graph_rows.joined_of(expanded.graph)


class ColumnTest(unittest.TestCase):
    def test_two_vias_that_one_column_joins_have_no_order(self) -> None:
        # The column's wire puts one below the other, and joins their m3
        # pads, so the tracks are as close as their m2 lets them be: the
        # vias' m2 pads a spacing apart, not their wider m3 pads.
        pdk = pdks.load("gf180mcuD")
        case = CASES["latch"]
        layout = Layout(case.block(pdk), pdk)
        native = case.place(layout)
        expanded = expand(parse(TRACKS), native, name="test")
        joined = {
            frozenset(pair)
            for pair in (
                ("vdd.landing", "via.A.L3"),
                ("via.A.L3", "via.A.L1"),
                ("vdd.landing.2", "via.B.L3"),
                ("via.B.L3", "via.B.L1"),
            )
        }
        # The tracks join their two vias too, on m2.
        tracks = {
            frozenset(("via.A.L1", "via.B.L1")),
            frozenset(("via.A.L3", "via.B.L3")),
        }
        self.assertEqual(
            dict(expanded.joined),
            dict.fromkeys(joined, frozenset({"m3"}))
            | dict.fromkeys(tracks, frozenset({"m2"})),
        )
        # The lowering reads the same of the graph's segments, which the
        # order completion reads (`graph_rows.joined`).
        self.assertEqual(_joined(expanded), dict(expanded.joined))
        ordered = {frozenset(o.items) for o in expanded.graph.orders}
        self.assertFalse(ordered & joined)
        # The proof still covers every pair of shapes. Against the vdd tap
        # row, on its own layers, the lower track keeps only a grid; each
        # landing on the row's rail faces the track's via, which its column
        # joins it to, and the track's wire beside it on that line: the
        # expansion orders the landing below the wire, on m2, which keeps
        # the via's cut and pad clear of the landing's too, but not on m3,
        # which the column joins. draw() completes none. When the expansion
        # ordered the landing only against the first item that it found on
        # that line, the via, which it orders against nothing, draw added
        # the landing's orders below the wire, on m2, and the via, on via2
        # and m2; no picture here leaves such a pair to draw now, so the
        # test below gives draw the proof's lack.
        for landing in ("vdd.landing", "vdd.landing.2"):
            self.assertIn(
                ("bottom_to_top", (landing, "wire.L3.A-B"), ("m2",)),
                [(o.direction, o.items, o.layers) for o in expanded.graph.orders],
            )
        drawn = draw(layout, expanded, native)
        self.assertEqual(drawn.completed, ())
        at = {n: y for n, _, y in drawn.lowered.points}
        pads = {
            s.layer: s.rect.height
            for owner, s in drawn.lowered.shapes
            if owner == "via.A.L1"
        }
        pitch = pads["m2"] + layout.tech.space("m2")
        self.assertEqual(at["via.A.L1"] - at["via.A.L3"], pitch)
        self.assertLess(pitch, pads["m3"] + layout.tech.space("m3"))

    def test_draw_completes_an_order_between_them_off_the_columns_layer(
        self,
    ) -> None:
        # Where the proof lacks two such vias' cuts apart, the order that
        # draw() adds keeps apart their cuts and their pads around them, but
        # for those on the column's layer, which it joins.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(CASES["latch"].block(pdk), pdk)
        self.assertEqual(
            open_orders._completing(layout.tech, "via2"), ("via2", "m2", "m3")
        )
        self.assertEqual(
            open_orders._completing(layout.tech, "via2", {"m3"}), ("via2", "m2")
        )
        self.assertEqual(open_orders._completing(layout.tech, "m2", {"m3"}), ("m2",))
        # Runs on both of a cut's metals, were two to join the same vias.
        self.assertEqual(
            open_orders._completing(layout.tech, "via2", {"m2", "m3"}), ("via2",)
        )

    def test_draw_offers_their_order_where_the_proof_lacks_them(self) -> None:
        # Where the proof lacks a landing's cut and that of the via that its
        # column joins it to apart, the lowering's solve takes their order,
        # any relation that keeps them apart, by line first, on the cut and
        # the metal that the column doesn't join.
        pdk = pdks.load("gf180mcuD")
        case = CASES["latch"]
        layout = Layout(case.block(pdk), pdk)
        native = case.place(layout)
        expanded = expand(parse(TRACKS), native, name="test")
        landing, via = "vdd.landing", "via.A.L3"
        lack = Lack(landing, "via2", via, "via2")
        self.assertEqual(
            [
                (o.direction, o.items, o.layers)
                for o in open_orders.order_options(layout.tech, _joined(expanded), lack)
            ],
            [
                ("bottom_to_top", (via, landing), ("via2", "m2")),
                ("bottom_to_top", (landing, via), ("via2", "m2")),
                ("left_to_right", (landing, via), ("via2", "m2")),
                ("left_to_right", (via, landing), ("via2", "m2")),
            ],
        )

    def test_draw_lowers_once_and_reports_the_orders_that_it_took(self) -> None:
        pdk = pdks.load("gf180mcuD")
        case = CASES["latch"]
        layout = Layout(case.block(pdk), pdk)
        native = case.place(layout)
        expanded = expand(parse(TRACKS), native, name="test")
        taken = SpatialOrder(
            "bottom_to_top", ("vdd.landing", "via.A.L3"), layers=("via2", "m2")
        )
        calls: list[dict[str, object]] = []

        def lower(snapshot: Snapshot, *_: object, **given: object) -> DrawnGraph:
            calls.append(given)
            # A lowering that draws nothing, which draw applies.
            routed = Routed(snapshot, ())
            return DrawnGraph(
                (), (), 0, native=snapshot.native_rows, orders=(taken,), routed=routed
            )

        with patch.object(expansions, "lower", lower):
            drawn = draw(layout, expanded, native)
        # Once, with no rule of its own, the lowering completing the orders
        # that the picture leaves open by the IR's, and no gaps of its own,
        # those held equal stated of the layout (`Alike`).
        self.assertEqual(len(calls), 1)
        self.assertEqual(calls[0], {})
        self.assertEqual(drawn.completed, (taken,))

    def test_draw_offers_an_order_between_two_that_a_track_joins_off_its_layer(
        self,
    ) -> None:
        # A track joins its two vias' pads on m2, which may overlap where the
        # vias stand close, so an order that the proof's lack of their cuts
        # apart brings keeps apart their cuts and their m3 pads, not m2's.
        pdk = pdks.load("gf180mcuD")
        case = CASES["latch"]
        layout = Layout(case.block(pdk), pdk)
        expanded = expand(parse(TRACKS), case.place(layout), name="test")
        lack = Lack("via.A.L1", "via2", "via.B.L1", "via2")
        orders = open_orders.order_options(layout.tech, _joined(expanded), lack)
        self.assertEqual(len(orders), 4)
        self.assertEqual({o.layers for o in orders}, {("via2", "m3")})

    def test_a_via_of_one_layer_names_a_run_that_passes_beside_it(self) -> None:
        # As a column or a track drawn a cell out of line does, where the
        # via is refused rather than the misalignment.
        refused = {
            COLUMN_BESIDE: "line 2, column 20: a via joins two layers; this one "
            "has one, m2, and an m3 run passes beside it without joining it, at "
            "line 2, column 21: draw that run in the via's column, if they are "
            "to join",
            TRACK_BELOW: "line 2, column 21: a via joins two layers; this one "
            "has one, m3, and an m2 run passes beside it without joining it, at "
            "line 3, column 21: draw that run on the via's line, if they are to "
            "join",
            # Nothing passes beside it.
            ALONE: "line 1, column 20: a via joins two layers; this one has one",
        }
        for text, message in refused.items():
            with (
                self.subTest(message=message),
                self.assertRaisesRegex(PictureError, "^" + re.escape(message) + "$"),
            ):
                _expanded(text)
        # An overlay's run beside it would join it with a via of its own: it
        # isn't one that the via left.
        with self.assertRaisesRegex(
            PictureError,
            "^line 2, column 20: a via joins two layers; this one has one$",
        ):
            _expanded_over(ALONE.replace("\n", "\ntop\n", 1), BESIDE_ALONE)


def _latch() -> tuple[Layout, NativeRows, Expansion]:
    """The latch case's layout, rows and expanded picture on gf180mcuD."""
    pdk = pdks.load("gf180mcuD")
    case = CASES["latch"]
    layout = Layout(case.block(pdk), pdk)
    native = case.place(layout)
    picture = parse(case.picture(pdk.name))
    return layout, native, expand(picture, native, name="latch", symmetry=case.symmetry)


def _conflict(*orders: SpatialOrder, stopped: str = "") -> ConstraintError:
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
    conflict = Conflict(rows, 5, None, len(rows), stopped)
    return ConstraintError.of(conflict)


class OrderOptionsTest(unittest.TestCase):
    """The relations that the IR's rule offers between two objects that the
    proof lacks apart, every one that keeps them apart, by line first, of
    which the lowering's solve takes one; and draw, which lowers once."""

    # Two vias drawn on different lines and in different columns, C's below
    # and left of Q's, which the expansion doesn't order.
    LOW, HIGH = "via.C.high+4", "via.Q.high"

    def setUp(self) -> None:
        self.layout, self.native, self.expanded = _latch()

    def options(self, a: str, b: str) -> list[tuple[str, tuple[str, ...]]]:
        return [
            (o.direction, o.items)
            for o in open_orders.order_options(
                self.layout.tech, _joined(self.expanded), Lack(a, "m2", b, "m2")
            )
        ]

    def test_every_pair_offers_every_relation_by_line_first(self) -> None:
        # Wherever the picture draws the two: diagonally apart, or in one
        # column, by line the earlier in the graph's order above first, left
        # to right the earlier left first.
        for low, high in ((self.LOW, self.HIGH), ("via.Q.low", "via.Q.high")):
            with self.subTest(pair=(low, high)):
                self.assertEqual(
                    self.options(low, high),
                    [
                        ("bottom_to_top", (high, low)),
                        ("bottom_to_top", (low, high)),
                        ("left_to_right", (low, high)),
                        ("left_to_right", (high, low)),
                    ],
                )

    def test_a_stated_order_takes_the_place_of_the_solves(self) -> None:
        # Of two objects that the proof lacks apart, the solve takes one
        # relation. Stated, the same draws the same, the solve holding it
        # at its side among the open orders, which are found without it
        # (`_held_open`), so that it takes the order that it took open; the
        # reverse, which the contacts rule out here, is stated after them,
        # so that the conflict names it.
        drawn = draw(self.layout, self.expanded, self.native)
        taken = next(o for o in drawn.completed if o.layers)
        other = replace(taken, items=taken.items[::-1])
        pair = set(taken.items)
        for order, holds in ((taken, True), (other, False)):
            relation = {"left_to_right": "left of", "bottom_to_top": "below"}[
                order.direction
            ]
            first, second = order.items
            stated = layouts.order(first, second, relation, layers=order.layers)
            layout, native, expanded = _latch()
            layout.state(stated)
            with self.subTest(relation=relation):
                if not holds:
                    with self.assertRaisesRegex(
                        ConstraintError, f"{re.escape(first)} .* {relation}"
                    ):
                        draw(layout, expanded, native)
                    continue
                again = draw(layout, expanded, native)
                self.assertEqual(
                    [o for o in again.completed if set(o.items) == pair],
                    [o for o in drawn.completed if set(o.items) == pair],
                )
                self.assertEqual(
                    Counter(again.lowered.shapes), Counter(drawn.lowered.shapes)
                )

    def test_a_stated_order_of_another_scope_stands_on_its_own(self) -> None:
        # An order that the solve took on several layers, stated on fewer,
        # on more or on every layer: the solve takes the pair's order as
        # open, its own relation on its own layers, and the statement holds
        # beside it on the statement's, never forcing the pair's choice on
        # layers that it doesn't name, nor kept apart on fewer than it names.
        drawn = draw(self.layout, self.expanded, self.native)
        taken = next(o for o in drawn.completed if len(o.layers) > 1)
        relation = {"left_to_right": "left of", "bottom_to_top": "below"}[
            taken.direction
        ]
        first, second = taken.items

        def scoped(orders: Sequence[SpatialOrder]) -> set[tuple[object, ...]]:
            return {
                (o.direction, o.items, frozenset(o.layers))
                for o in orders
                if set(o.items) == {first, second}
            }

        for layers in (taken.layers[:1], (*taken.layers, "m3"), ()):
            stated = layouts.order(first, second, relation, layers=layers)
            layout, native, expanded = _latch()
            layout.state(stated)
            with self.subTest(layers=layers):
                again = draw(layout, expanded, native)
                self.assertEqual(
                    scoped(again.completed),
                    scoped(drawn.completed)
                    | {(taken.direction, taken.items, frozenset(layers))},
                )

    def test_a_stated_order_that_no_lowering_held_is_refused_at_finish(
        self,
    ) -> None:
        # An order that the lowering held finishes; one that names an
        # object that no lowering's graph held, as a misspelled name, or
        # that the layout states after the lowering that held its objects,
        # is refused at finish, as the statements of cuts' names are.
        held = layouts.order(self.LOW, self.HIGH, "below")
        layout, native, expanded = _latch()
        layout.state(held)
        draw(layout, expanded, native)
        layout.finish()
        cases = {
            "misspelled": (layouts.order(self.LOW, "via.Q.hihg", "below"), False),
            "after its lowering": (held, True),
        }
        for case, (stated, after) in cases.items():
            with self.subTest(case=case):
                layout, native, expanded = _latch()
                if not after:
                    layout.state(stated)
                draw(layout, expanded, native)
                if after:
                    layout.state(stated)
                with self.assertRaisesRegex(
                    layouts.LayoutError,
                    re.escape(str(stated)) + ": no routing lowering of the layout "
                    "held both objects that it names",
                ):
                    layout.finish()

    def test_an_order_that_means_nothing_is_refused(self) -> None:
        for args, message in (
            ((self.LOW, self.HIGH, "beside"), "relate the two by"),
            ((self.LOW, self.LOW, "below"), re.escape(f"names {self.LOW} twice")),
            (("", self.HIGH, "below"), "name two objects"),
        ):
            with self.subTest(args=args):
                with self.assertRaisesRegex(layouts.LayoutError, message):
                    layouts.order(*args)

    def lowerings(self, error: Exception) -> list[int]:
        """Patch draw's lowering to raise ``error``; returns the count of
        lowerings, in a list."""
        calls = [0]

        def lower(*_: object, **__: object) -> None:
            calls[0] += 1
            raise error

        patcher = patch.object(expansions, "lower", lower)
        patcher.start()
        self.addCleanup(patcher.stop)
        return calls

    def test_a_lack_left_over_is_an_error_never_a_loop(self) -> None:
        lack = Unproven(
            Unseparated(self.LOW, "m2", "", self.HIGH, "m2", ""),
            [Lack(self.LOW, "m2", self.HIGH, "m2")],
        )
        calls = self.lowerings(lack)
        with self.assertRaises(Unproven):
            draw(self.layout, self.expanded, self.native)
        self.assertEqual(calls, [1])

    def test_a_conflict_is_reported_located_without_lowering_again(self) -> None:
        order = SpatialOrder(
            "bottom_to_top",
            (self.LOW, self.HIGH),
            f"completed: {self.LOW} below {self.HIGH}",
            layers=("m2",),
        )
        calls = self.lowerings(_conflict(order))
        with self.assertRaises(ConstraintError) as raised:
            draw(self.layout, self.expanded, self.native)
        self.assertEqual(calls, [1])
        self.assertIn(f"below {self.HIGH} (L", str(raised.exception))

    def test_a_conflict_whatever_the_gaps_keeps_its_lead_located(self) -> None:
        # A lowering that fails whatever the gaps between the rows, as `lower`
        # reports it where the rows' gaps may widen and its room says that no
        # gaps would do (`ConstraintError.whatever_the_gaps`): draw names its
        # objects where the picture draws them, and keeps its lead.
        order = SpatialOrder(
            "bottom_to_top",
            (self.LOW, self.HIGH),
            f"completed: {self.LOW} below {self.HIGH}",
            layers=("m2",),
        )
        failed = _conflict(order)
        assert failed.conflict is not None
        room = Room(None, conflict=failed.conflict)
        self.lowerings(ConstraintError.of(failed.conflict, room).whatever_the_gaps())
        with self.assertRaises(ConstraintError) as raised:
            draw(self.layout, self.expanded, self.native)
        message = str(raised.exception)
        self.assertTrue(
            message.startswith(
                "contradictory geometry constraints, whatever the gaps between the "
                "rows, every row's order and x kept: "
            ),
            message,
        )
        self.assertIn(f"below {self.HIGH} (L", message)


class PadsTest(unittest.TestCase):
    def test_the_latchs_columns_stand_as_near_their_contacts_as_the_rules_let(
        self,
    ) -> None:
        # Q's column lands on its rows' q contacts through an m2 run from its
        # via to each contact's access (•━• q.sd↑), whose pads overlap. A
        # wire of m2's minimum area alone held it 0.24 um (gf180mcuD) and
        # 0.345 um (sky130A) off its contacts; the rows engine stood its
        # crossing columns 0.09 and 0.19 um off theirs, one m2 pad over both
        # vias. Its vias' two cuts stand side by side along x, and their
        # pads, the wider for it, meet m2's minimum area alone; the column
        # stands between C's column and what stands right of it: on
        # gf180mcuD, q's own m2 jog at the low line, which the picture
        # orders right of Q's via there, at m2's spacing from its pad, and
        # which faces its image across the axis, qb's wire at that line, at
        # the space that the layout draws two nets' m2 apart (0.31 um,
        # `Tech.drawn_space`), half of it either side, which holds the
        # column 0.365 um off its contacts; on sky130A, vdd's landing on
        # the axis, its two cuts side by side along x, as the solve chooses
        # them on the rows' pinned gaps, at m3's spacing, 0.545 um off.
        for pdk_name, off in (("gf180mcuD", 365), ("sky130A", 545)):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                case = CASES["latch"]
                layout = Layout(case.block(pdk), pdk)
                native = case.place(layout)
                expanded = expand(
                    parse(case.picture(pdk_name)),
                    native,
                    name="latch",
                    symmetry=case.symmetry,
                )
                drawn = draw(layout, expanded, native).lowered
                tech = layout.tech
                at = {n: (x, y) for n, x, y in drawn.points}
                for row, column, image in (
                    ("pmos", "via.Q.vdd+3", "via.P.vdd+3"),
                    ("nmos", "via.Q.nmos+2", "via.P.nmos+2"),
                ):
                    access = f"{row}.q.sd.access.via"
                    (x, y), (end, _) = at[column], at[access]
                    self.assertEqual(end - x, off)
                    self.assertEqual(at[image][0], -x)
                    pads = {
                        o: s.rect
                        for o, s in drawn.shapes
                        if o in (column, access) and s.layer == "m2"
                    }
                    # On sky130A the rows' pinned gaps leave the accesses'
                    # vias one cut, their pads short of the column's.
                    if pdk_name == "gf180mcuD":
                        self.assertTrue(pads[column].overlaps(pads[access]))
                    # The run's metal: the two pads and the wire between them.
                    (wire,) = [
                        s.rect
                        for o, s in drawn.shapes
                        if s.layer == "m2"
                        and o not in pads
                        and s.rect.contains(Rect(x, y, end, y + 1))
                    ]
                    metal = [*pads.values(), wire]
                    self.assertGreaterEqual(union_area(metal), tech.area("m2"))
                    self.assertGreaterEqual(pads[column].area, tech.area("m2"))
                if pdk_name == "gf180mcuD":
                    (pad,) = [
                        s.rect
                        for o, s in drawn.shapes
                        if o == "via.Q.low" and s.layer == "m2"
                    ]
                    (jog,) = [
                        s.rect
                        for o, s in drawn.shapes
                        if o == "wire.Q+9.high+4-low" and s.layer == "m2"
                    ]
                    self.assertEqual(jog.x0 - pad.x1, tech.space("m2"))
                if pdk_name == "sky130A":
                    (landing,) = [
                        s.rect
                        for o, s in drawn.shapes
                        if o == "vdd.landing" and s.layer == "m3"
                    ]
                    space = tech.space("m3")
                    facing = [
                        s.rect.x1
                        for _, s in drawn.shapes
                        if s.layer == "m3"
                        and s.net == "q"
                        and s.rect.x1 <= landing.x0
                        and s.rect.y0 < landing.y1 + space
                        and landing.y0 - space < s.rect.y1
                    ]
                    self.assertEqual(landing.x0 - max(facing), space)


# The PMOS row's q contact, collected above the row from both sides, or
# accessed above it; and its vdd contact's access beside q's.
COLLECTED = """
top
vdd     [──────── vdd ─────────]
          q.sd↑ ━━━━•━━━━ q.sd↑
pmos    [                      ]
nmos    [                      ]
vss     [──────── vss ─────────]
"""

ACCESSED = """
top
vdd     [──────── vdd ─────────]
          • q.sd↑   • vdd.sd↑
pmos    [                      ]
nmos    [                      ]
vss     [──────── vss ─────────]
"""

# A column from the top edge to COLLECTED's middle via, and one to
# ACCESSED's q via.
RISING = """
top                 ↑
                    ║
                    •
"""

RISING_AT_Q = """
top       ↑
          ║
          •
"""

# A run from ACCESSED's q via to the right edge, over vdd's via (on m1,
# first over q's label).
OVER = """
top

          •━━━━━━━━━━━━━━━━━━━━━━━━→
"""

# An m1 column from the top edge to ACCESSED's q via, across vdd's rail; and
# one to its vdd via, across the rail's name.
ACROSS_THE_RAIL = """
top       ↑
          │
          •
"""

ACROSS_ITS_NAME = """
top                 ↑
                    │
                    •
"""

# A run from COLLECTED's middle via to the right edge, along its track.
ALONG = """
top

                    •━━━━━━━━━━━━━━━→
"""

# The PMOS row's q contact joined to the NMOS row's on m2, round two bends;
# and a run from the left edge to the upper via, over the upper bend.
BENT = """
top
vdd     [──────── vdd ─────────]
            ┏━━━━━━━• q.sd↑
pmos    [   ┃                  ]
nmos    [   ┃                  ]
            ┗━━━━━━━• q.sd↓
vss     [──────── vss ─────────]
"""

OVER_THE_BEND = """
top

        ←━━━━━━━━━━━•
"""

# A column from the top edge to no metal below, between ACCESSED's labels.
TO_NOTHING = """
top               ↑
                  ║
                  •
"""


def _mixed_rows(*, narrow_fingers: int = 1, same_drain: bool = False) -> NativeRows:
    """A PMOS row and an NMOS row, each of a device 2 µm wide, whose drain
    is q, and one 1 µm wide, whose drain is qb: the PMOS row's contacts
    escape up, the NMOS row's down."""
    pdk = pdks.load("gf180mcuD")
    devices = pdk.device_class("core")
    netlist = Netlist()
    for name, make, w, d, rail in (
        ("M3", devices.pmos, 2000, "q", "vdd"),
        ("M4", devices.pmos, 1000, "qb", "vdd"),
        ("M1", devices.nmos, 2000, "q", "vss"),
        ("M2", devices.nmos, 1000, "qb", "vss"),
    ):
        fingers = narrow_fingers if w == 1000 else 1
        netlist.add(
            name,
            make(w=w * fingers, l=devices.min_length_nm, fingers=fingers),
            d="q" if same_drain else d,
            g="g",
            s=rail,
            b=rail,
        )
    block = netlist.build(
        "mixed",
        [supply("vdd"), ground("vss"), inout("q"), inout("g")]
        + ([] if same_drain else [inout("qb")]),
    )
    return Layout(block, pdk).place_rows(
        layouts.tap("vdd", name="vdd"),
        layouts.row("M3 M4", name="pmos", sd="up"),
        layouts.row("M1 M2", name="nmos", sd="down"),
        layouts.tap("vss", name="vss"),
    )


# An access to each drain of _mixed_rows, above the PMOS row and below the
# NMOS row, on the nearest lines; and with qb's a line further out than
# q's, which stand in other columns.
NEAREST = """
top
vdd     [──────── vdd ─────────]
          • q.sd↑   • qb.sd↑
pmos    [                      ]
nmos    [                      ]
          • q.sd↓   • qb.sd↓
vss     [──────── vss ─────────]
"""
FARTHER = """
top
vdd     [──────── vdd ─────────]
                    • qb.sd↑
          • q.sd↑
pmos    [                      ]
nmos    [                      ]
          • q.sd↓
                    • qb.sd↓
vss     [──────── vss ─────────]
"""

# Collect several contacts of the narrow device onto a track. As for the
# accesses above, the PMOS row's scan stops at q's nearer line in FARTHER;
# a q track extended under qb's, instead, keeps qb above it and the row.
COLLECTORS_NEAREST = """
top
vdd     [──────── vdd ──────────────────────]
          q.sd↑ ━━•          qb.sd↑ ━━•
pmos    [                                   ]
nmos    [                                   ]
          q.sd↓ ━━•          qb.sd↓ ━━•
vss     [──────── vss ──────────────────────]
"""
COLLECTORS_FARTHER = """
top
vdd     [──────── vdd ──────────────────────]
                             qb.sd↑ ━━•
          q.sd↑ ━━•
pmos    [                                   ]
nmos    [                                   ]
          q.sd↓ ━━•
                             qb.sd↓ ━━•
vss     [──────── vss ──────────────────────]
"""


def _collector_marks(text: str, rows: NativeRows) -> set[str]:
    """The labels whose collector notes say their tracks may stand over a row."""
    expansion = expand(parse(text), rows, name="test")
    notes = [note for _, note in expansion.notes if ": collector " in note]
    return {
        note.split(":")[0]
        for note in notes
        if "nothing orders its track beyond the row" in note
    }


class FingersTest(unittest.TestCase):
    def test_a_collector_of_narrower_contacts_is_marked_only_if_unheld(self) -> None:
        rows = _mixed_rows(narrow_fingers=4)
        for text, marked in (
            (COLLECTORS_NEAREST, set()),
            (COLLECTORS_FARTHER, {"qb.sd↑"}),
            # This nearer track reaches under qb's track, so their order
            # keeps qb's outside the row transitively.
            (
                COLLECTORS_FARTHER.replace("q.sd↑ ━━•", "q.sd↑ ━━━━━━━━━━━━━━━━━━━━━•"),
                set(),
            ),
        ):
            with self.subTest(picture=text):
                self.assertEqual(_collector_marks(text, rows), marked)

    def test_a_collector_that_also_takes_a_widest_contact_is_not_marked(self) -> None:
        rows = _mixed_rows(narrow_fingers=4, same_drain=True)
        # The farther track now collects q from wide and narrow devices
        # together. A collector of their gates stops the row's upward
        # scan in the other columns.
        text = (
            COLLECTORS_FARTHER.replace("qb.sd", "q.sd")
            .replace("          q.sd↑ ━━•", "          g.g↑ ━━•")
            .replace("          q.sd↓ ━━•", "          g.g↓ ━━•")
        )
        notes = expand(parse(text), rows, name="test").notes
        self.assertEqual(sum(": collector " in note for _, note in notes), 4)
        self.assertEqual(_collector_marks(text, rows), set())

    def test_an_access_on_a_narrower_finger_that_nothing_keeps_out_is_marked(
        self,
    ) -> None:
        # qb's contacts, on the 1 µm fingers, stop short of q's, on the
        # 2 µm ones, on the side they leave. On the nearest line beside its
        # row, qb's landing is ordered beyond the row. A line further out,
        # above the PMOS row, past q's in other columns, nothing orders it
        # above the row, whose scan up stops at q's line: it, and a track
        # there, may stand inside the row's outline. Below the NMOS row, its
        # own scan up meets the row past q's, which orders it below. q's
        # contacts reach the row's widest.
        mark = (
            ", on a finger narrower than the row's widest, and nothing orders "
            "its landing beyond the row: it, and a track there, may stand "
            "inside the row's outline, over the narrower fingers"
        )
        rows = _mixed_rows()
        for text, marked in ((NEAREST, set()), (FARTHER, {"qb.sd↑"})):
            expanded = expand(parse(text), rows, name="test")
            notes = [t for _, t in expanded.notes if ": access " in t]
            with self.subTest(marked=marked):
                self.assertEqual(len(notes), 4, notes)
                self.assertEqual(
                    {t.split(":")[0] for t in notes if t.endswith(mark)}, marked
                )


class OverlayTest(unittest.TestCase):
    """An overlay's via on a via below adds its layers there: the via that
    an overlay's column rises from rises to the column's layer."""

    def via(self, expansion: Expansion, name: str) -> core.Via:
        (via,) = [
            n
            for n in expansion.graph.nodes
            if isinstance(n, core.Via) and n.name == name
        ]
        return via

    def test_an_overlays_column_is_a_collectors_spine(self) -> None:
        expansion = _expanded_over(COLLECTED, RISING)
        via = self.via(expansion, "pmos.q.sd.collect.via0")
        self.assertEqual((via.bottom, via.top), ("m1", "m3"))
        self.assertIn(
            (
                (2, 20),
                "• spine of pmos.q.sd.collect, rising on m3 at contact 1 of 1 "
                "(x -0.80)",
            ),
            expansion.notes,
        )

    def test_an_access_rises_to_an_overlays_column(self) -> None:
        expansion = _expanded_over(ACCESSED, RISING_AT_Q)
        via = self.via(expansion, "pmos.q.sd.access.via")
        self.assertEqual((via.bottom, via.top), ("m1", "m3"))

    def test_an_overlays_run_passes_over_metal_of_other_layers_only(self) -> None:
        # On m4 the run passes over vdd's via, an m1 to m2 via; on m2 it
        # would short them. The cells are those of the picture below.
        expansion = _expanded_over(ACCESSED, OVER.replace("━", "┅"))
        self.assertEqual(self.via(expansion, "pmos.q.sd.access.via").top, "m4")
        refused = {
            "over a via's pad": (
                ACCESSED,
                OVER,
                "line 3, column 21 of the picture below: the overlay's m2 run "
                "passes over pmos.vdd.sd.access.via, a via from m1 to m2, "
                "without joining it, which would short them on m2",
            ),
            "over a label, whose contacts' straps are m1": (
                ACCESSED,
                OVER.replace("━", "─"),
                "line 3, column 13 of the picture below: the overlay's m1 run "
                "passes over q.sd↑, whose contacts and their straps are m1, "
                "without joining it",
            ),
            "over a rail": (
                ACCESSED,
                ACROSS_THE_RAIL,
                "line 2, column 11 of the picture below: the overlay's m1 run "
                "passes over vdd's rail without joining it",
            ),
            "over a rail's name": (
                ACCESSED,
                ACROSS_ITS_NAME,
                "line 2, column 21 of the picture below: the overlay's m1 run "
                "passes over vdd's rail without joining it",
            ),
            "over a run": (
                COLLECTED,
                ALONG,
                "line 3, column 22 of the picture below: the overlay's m2 run "
                "passes over an m2 run without joining it",
            ),
            "over a bend": (
                BENT,
                OVER_THE_BEND,
                "line 3, column 13 of the picture below: the overlay's m2 run "
                "passes over an m2 bend without joining it",
            ),
        }
        _expanded(BENT)
        for what, (text, top, message) in refused.items():
            with (
                self.subTest(what),
                self.assertRaisesRegex(PictureError, "^" + re.escape(message)),
            ):
                _expanded_over(text, top)

    def test_an_overlays_via_on_no_metal_with_one_layer_is_refused(self) -> None:
        # It joins nothing, as where the picture below is edited without the
        # overlay; said before the collector or access it was drawn for
        # would find no layer to rise to.
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 3, column 19 of the picture below: the overlay's via has "
                "one layer, m3, and stands on no metal below, so it joins nothing"
            ),
        ):
            _expanded_over(ACCESSED, TO_NOTHING)


def _expanded_over(text: str, top: str) -> Expansion:
    return expand(overlay(parse(text), parse(top)), _rows(), name="test")


if __name__ == "__main__":
    unittest.main()
