"""Tests intervening_rows.py, the substrate tie between a large
fill-excluding marker and a channel near it, on shapes made up for it,
against gf180mcuD's figures: the package's reading of DCF.8b and DCF.11b
(drc/gf180mcuD/sections/dummy_rows.drc), its marker's size and the
fill's reach at their boundaries, a row with gaps of up to 3 um, a row
beside the marker or wholly past the channel's end, a tie in an n-well,
a resistor's own channel, and sky130A, which asks for no row; and
`Layout.finish`, which holds the rows to it, on rows of Ledare's own: an
NMOS input near a capacitor 85 um square, turned either way and mirrored,
refused without a tap row of vss between them and taken with one or
with a guard ring around it, whose top tap stands between them, and a
stated fill-excluded area of two capacitors, larger than 80 um both ways
where neither is, whose tie must stand outside it. Those rows are stick
diagrams of rows alone (testdata/intervening_*.stk), placed as the drawing
step places them (`case_drawing.rows`)."""

from __future__ import annotations

import random
import sys
import unittest
from typing import Any, cast

from ledare import units
from ledare.layout import intervening_rows
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.schematic import Block, Netlist, ground, inout

GF_PDK = pdk_lib.load("gf180mcuD")
GF = GF_PDK.descriptor.layout
SKY = pdk_lib.load("sky130A").descriptor.layout

UM = 1000
# The marker: NDMY 85 um square, its top edge at y = 85 um.
SIDE = 85 * UM


def _marker(width: int = SIDE, height: int = SIDE, layer: str = "ndmy") -> Shape:
    return Shape(layer, Rect(0, 0, width, height), "")


def _channel(x0: int, y0: int, width: int = 4 * UM, gate: int = 500) -> list[Shape]:
    """A transistor's diffusion, 1 um tall and `width` wide, from (x0, y0),
    under a gate `gate` wide across it at its middle."""
    middle = x0 + width // 2
    return [
        Shape("diff", Rect(x0, y0, x0 + width, y0 + UM), "d"),
        Shape(
            "poly",
            Rect(middle - gate // 2, y0 - 300, middle + gate // 2, y0 + UM + 300),
            "g",
        ),
    ]


def _tie(x0: int, y0: int, x1: int, y1: int, contacted: bool = True) -> list[Shape]:
    """A substrate tie on vss: p diffusion, its implant and a contact."""
    shapes = [
        Shape("tap", Rect(x0, y0, x1, y1), "vss"),
        Shape("pplus", Rect(x0 - 200, y0 - 200, x1 + 200, y1 + 200), ""),
    ]
    if contacted:
        shapes.append(
            Shape("contact", Rect(x0 + 100, y0 + 100, x0 + 320, y0 + 320), "vss")
        )
    return shapes


# The channel 5 um above the marker, its x within it; a tie 0.6 um tall
# 2 um above the marker, from end to end of the marker.
ABOVE = _channel(40 * UM, SIDE + 5 * UM)
TIE = _tie(0, SIDE + 2 * UM, SIDE, SIDE + 2600)


def _problems(*shapes: Shape, rules: pdk_pb2.LayoutRules = GF) -> list[str]:
    return intervening_rows.unprotected("cell", list(shapes), rules)


class UnprotectedTest(unittest.TestCase):
    def test_a_channel_without_a_row_is_named(self) -> None:
        (problem,) = _problems(_marker(), *ABOVE)
        self.assertIn("is 5 um from the ndmy at (0, 0)-(85, 85) um,", problem)
        self.assertIn("85 x 85 um", problem)
        self.assertIn(
            "(DCF.11b): state a tap of the substrate's net between them", problem
        )
        self.assertIn("keep the channel's diffusion 20 um from the marker", problem)

    def test_a_row_between_them_answers_it(self) -> None:
        self.assertEqual(_problems(_marker(), *ABOVE, *TIE), [])
        # Its net names the tap row to state where it is missing.
        (problem,) = _problems(_marker(), *ABOVE, *_tie(-30 * UM, 0, -29 * UM, UM))
        self.assertIn('state tap("vss") between them', problem)

    def test_res_mk_is_dcf_8b(self) -> None:
        (problem,) = _problems(_marker(layer="res_mk"), *ABOVE)
        self.assertIn("(DCF.8b)", problem)

    def test_the_markers_size_both_ways(self) -> None:
        self.assertEqual(_problems(_marker(height=80 * UM), *ABOVE), [])
        self.assertEqual(_problems(_marker(width=80 * UM), *ABOVE), [])
        self.assertEqual(len(_problems(_marker(80 * UM + 1, 80 * UM + 1), *ABOVE)), 1)

    def test_the_fills_reach(self) -> None:
        self.assertEqual(
            len(_problems(_marker(), *_channel(40 * UM, SIDE + 19_999))), 1
        )
        self.assertEqual(_problems(_marker(), *_channel(40 * UM, SIDE + 20 * UM)), [])

    def test_a_row_with_gaps_of_up_to_3_um(self) -> None:
        # A gate 8 um wide, from x = 41 to 49 um, and a row in two pieces,
        # split at x = 44 um.
        wide = _channel(40 * UM, SIDE + 5 * UM, width=10 * UM, gate=8 * UM)
        left = _tie(0, SIDE + 2 * UM, 44 * UM, SIDE + 2600)
        for gap, found in ((3 * UM, 0), (3 * UM + 1, 1)):
            with self.subTest(gap=gap):
                right = _tie(44 * UM + gap, SIDE + 2 * UM, SIDE, SIDE + 2600)
                self.assertEqual(len(_problems(_marker(), *wide, *left, *right)), found)

    def test_the_row_spans_the_channel_from_its_near_end(self) -> None:
        # A row that stops short of the channel's end, or starts past it,
        # crosses nothing.
        short = _tie(0, SIDE + 2 * UM, 42 * UM, SIDE + 2600)
        self.assertEqual(len(_problems(_marker(), *ABOVE, *short)), 1)
        late = _tie(41 * UM + 850, SIDE + 2 * UM, SIDE, SIDE + 2600)
        self.assertEqual(len(_problems(_marker(), *ABOVE, *late)), 1)

    def test_a_channel_beside_the_marker_needs_a_column(self) -> None:
        """Beside it, the corridor runs in x: a tie standing between them
        in x, along the channel's side in y, answers it; a row above the
        marker doesn't."""
        beside = _channel(SIDE + 6 * UM, 40 * UM)
        self.assertEqual(len(_problems(_marker(), *beside, *TIE)), 1)
        column = _tie(SIDE + 2 * UM, 30 * UM, SIDE + 2600, 50 * UM)
        self.assertEqual(_problems(_marker(), *beside, *column), [])

    def test_a_corridor_past_64_bits_names_its_edge(self) -> None:
        """A channel beside the marker, near its top, the marker's top the
        largest length that a Rect holds: the corridor between them, 3 um
        past the channel's top and so 1 um past the marker's, is refused
        with the edge that passes, as Rect refuses it."""
        top = 2**63 - 1
        lift = top - SIDE

        def lifted(shape: Shape) -> Shape:
            r = shape.rect
            return Shape(
                shape.layer, Rect(r.x0, r.y0 + lift, r.x1, r.y1 + lift), shape.net
            )

        beside = [lifted(s) for s in (_marker(), *_channel(SIDE + 6 * UM, 82 * UM))]
        with self.assertRaisesRegex(
            OverflowError,
            f"^{top + UM}: an edge past the 64 bits that a Rect holds$",
        ):
            _problems(*beside)

    def test_a_tie_in_an_n_well_or_without_a_contact_isnt_a_row(self) -> None:
        well = Shape("nwell", Rect(-UM, SIDE + UM, SIDE + UM, SIDE + 3600), "vdd")
        self.assertEqual(len(_problems(_marker(), *ABOVE, *TIE, well)), 1)
        bare = _tie(0, SIDE + 2 * UM, SIDE, SIDE + 2600, contacted=False)
        self.assertEqual(len(_problems(_marker(), *ABOVE, *bare)), 1)

    def test_a_resistors_own_channel_isnt_one(self) -> None:
        body = Shape(
            "resistor", Rect(39 * UM, SIDE + 4 * UM, 45 * UM, SIDE + 7 * UM), ""
        )
        self.assertEqual(_problems(_marker(), *ABOVE, body), [])

    def test_a_row_names_the_channel(self) -> None:
        (problem,) = intervening_rows.unprotected(
            "cell", [_marker(), *ABOVE], GF, lambda _: "pair"
        )
        self.assertIn("in row 'pair',", problem)

    def test_sky130A_asks_for_none(self) -> None:
        self.assertFalse(SKY.intervening_rows.markers)
        self.assertEqual(_problems(_marker(), *ABOVE, rules=SKY), [])


def _block(sides: tuple[tuple[float, float], ...] = ((85, 85),)) -> Block:
    """An NMOS MN of two fingers, 2 um wide, from out to vss, its gate g,
    and MIM capacitors CC1, ... of `sides`, in um, each from its own net to
    out."""
    core = GF_PDK.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MN",
        core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2),
        d="out",
        g="g",
        s="vss",
        b="vss",
    )
    nets = ["out", "g"]
    for k, (width, length) in enumerate(sides, start=1):
        cap = GF_PDK.capacitor_class("mim").capacitor(
            w=units.um(width), l=units.um(length)
        )
        netlist.add(f"CC{k}", cap, a=f"c{k}", b="out")
        nets.append(f"c{k}")
    return netlist.build("near", [*(inout(n) for n in nets), ground("vss")])


def _refusals(layout: Layout) -> list[str]:
    """The intervening rows' lines of what `finish` refuses in `layout`, as
    its rows stand unrouted, which it refuses for their opens too."""
    with unittest.TestCase().assertRaises(LayoutError) as refused:
        layout.finish()
    return [line for line in str(refused.exception).splitlines() if "(DCF.11b)" in line]


def _pairwise_groups(rects: list[Rect]) -> list[list[Rect]]:
    """The regions of `rects` by comparing every pair, as `_merged` did
    before its sweep."""
    parent = list(range(len(rects)))

    def find(i: int) -> int:
        while parent[i] != i:
            i = parent[i]
        return i

    for i, a in enumerate(rects):
        for j in range(i):
            if intervening_rows._joined(a, rects[j]):
                parent[find(i)] = find(j)
    groups: dict[int, list[Rect]] = {}
    for i, rect in enumerate(rects):
        groups.setdefault(find(i), []).append(rect)
    return list(groups.values())


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class RefusalTest(unittest.TestCase):
    """The check takes exactly the types that it states and refuses any
    other with a TypeError that names its type, never calling the value's
    `__repr__`: the cell's name a str, its shapes exactly a list or a
    tuple of `Shape`s, rectangles exactly `Rect`s, a boundary's edges
    exactly tuples of a str and three ints of 64 bits, and the place that
    `named` gives exactly a str; a marker's side of no word a KeyError, as
    the Python's lookup of the facing side raised."""

    def test_the_cell_and_its_shapes(self) -> None:
        bad: Any = Unprintable()
        shapes = [_marker(), *ABOVE]
        with self.assertRaisesRegex(TypeError, "cell must be a str, not Unprintable"):
            intervening_rows.unprotected(bad, shapes, GF)
        with self.assertRaisesRegex(
            TypeError, "shapes must be a list or a tuple of Shapes, not Unprintable"
        ):
            intervening_rows.unprotected("cell", bad, GF)
        with self.assertRaisesRegex(
            TypeError, "shapes must be a list or a tuple of Shapes, not generator"
        ):
            intervening_rows.unprotected("cell", cast(Any, (s for s in shapes)), GF)
        with self.assertRaisesRegex(
            TypeError, "shapes must be Shapes, not Unprintable"
        ):
            intervening_rows.unprotected("cell", [*shapes, bad], GF)

    def test_a_lone_surrogate_in_a_name(self) -> None:
        with self.assertRaises(UnicodeEncodeError):
            intervening_rows.unprotected("cell\udc80", [_marker(), *ABOVE], GF)

    def test_the_place_that_named_gives(self) -> None:
        shapes = [_marker(), *ABOVE]
        with self.assertRaisesRegex(
            TypeError,
            "a channel's place, as named names it, must be a str, not Unprintable",
        ):
            intervening_rows.unprotected(
                "cell",
                shapes,
                GF,
                lambda _: cast(Any, Unprintable()),
            )

        def failing(_: Rect) -> str:
            raise LookupError("no row")

        with self.assertRaisesRegex(LookupError, "no row"):
            intervening_rows.unprotected("cell", shapes, GF, failing)
        # Asked of a channel that a problem names, and of none else.
        asked: list[Rect] = []

        def counted(box: Rect) -> str:
            asked.append(box)
            return ""

        intervening_rows.unprotected("cell", [*shapes, *TIE], GF, counted)
        self.assertEqual(asked, [])
        intervening_rows.unprotected("cell", shapes, GF, counted)
        self.assertEqual(asked, [Rect(41750, 90000, 42250, 91000)])

    def test_rectangles(self) -> None:
        bad: Any = Unprintable()
        rect = Rect(0, 0, 10, 10)
        with self.assertRaisesRegex(TypeError, "b must be a Rect, not Unprintable"):
            intervening_rows._joined(rect, bad)
        for check in (intervening_rows._merged, intervening_rows.boundary):
            with self.subTest(check=check.__name__):
                with self.assertRaisesRegex(
                    TypeError, "rects must be a list or a tuple, not Unprintable"
                ):
                    check(bad)
                with self.assertRaisesRegex(
                    TypeError, "rects must be Rects, not Unprintable"
                ):
                    check([rect, bad])
        # The regions are the rectangles given, themselves.
        (group,) = intervening_rows._merged([rect])
        self.assertIs(group[0], rect)

    def test_edges(self) -> None:
        bad: Any = Unprintable()
        edges = intervening_rows.boundary([Rect(0, 0, 10, 10)])
        with self.assertRaisesRegex(
            TypeError, "marker must be a list or a tuple, not Unprintable"
        ):
            intervening_rows.separation(bad, edges)
        with self.assertRaisesRegex(
            TypeError, "active must be tuples of a str and three ints, not Unprintable"
        ):
            intervening_rows.separation(edges, [bad])
        with self.assertRaisesRegex(
            TypeError, "marker' sides must be a str, not Unprintable"
        ):
            intervening_rows.separation([(bad, 0, 0, 1)], edges)
        with self.assertRaisesRegex(
            TypeError, "marker' places must be an int, not Unprintable"
        ):
            intervening_rows.separation([("top", bad, 0, 1)], edges)
        with self.assertRaisesRegex(TypeError, "not one of 3 items"):
            intervening_rows.separation(cast(Any, [("top", 0, 0)]), edges)
        with self.assertRaisesRegex(
            OverflowError, "past the 64 bits of a length in nm"
        ):
            intervening_rows.separation([("top", 2**63, 0, 1)], edges)
        with self.assertRaises(KeyError) as raised:
            intervening_rows.separation([("top", 10, 0, 10), ("up", 0, 0, 1)], edges)
        self.assertEqual(raised.exception.args, ("up",))


class MergeTest(unittest.TestCase):
    def test_the_sweep_groups_as_every_pair_does(self) -> None:
        """On rectangles of a coarse grid, which touch at edges and corners
        and overlap often, the sweep in x makes the regions that comparing
        every pair makes, in the same order."""
        rng = random.Random(26)
        for _ in range(20):
            rects = []
            for _ in range(rng.randrange(1, 120)):
                x, y = rng.randrange(0, 40), rng.randrange(0, 40)
                w, h = rng.randrange(1, 6), rng.randrange(1, 6)
                rects.append(Rect(x * UM, y * UM, (x + w) * UM, (y + h) * UM))
            self.assertEqual(intervening_rows._merged(rects), _pairwise_groups(rects))

    def test_thousands_of_rectangles(self) -> None:
        """A grid of 4096 squares 1 um apart, each touching its diagonal
        neighbours at nothing, and every other row shifted to touch them at
        corners: 64 regions, the shifted rows joining their columns."""
        apart = [
            Rect(x * 2 * UM, y * 2 * UM, x * 2 * UM + UM, y * 2 * UM + UM)
            for x in range(64)
            for y in range(64)
        ]
        self.assertEqual(len(intervening_rows._merged(apart)), 4096)
        corners = [
            Rect(x * UM, y * UM, x * UM + UM, y * UM + UM)
            for x in range(64)
            for y in range(64)
            if (x + y) % 2 == 0
        ]
        self.assertEqual(len(intervening_rows._merged(corners)), 1)


class DeckReadingTest(unittest.TestCase):
    """Where the deck's reading and a naive one differ: regions merged as
    KLayout merges them, a corridor's sorted corners, and the deck's
    separation, which a diffusion inside the marker has none of."""

    def test_markers_that_touch_at_a_corner_are_one(self) -> None:
        """NDMY (0, 0)-(50, 50) and (50, 50)-(100, 100) um, one region of
        100 x 100 um as KLayout merges them, though neither is larger than
        80 um alone: a channel above the second needs a row."""
        low = Shape("ndmy", Rect(0, 0, 50 * UM, 50 * UM), "")
        high = Shape("ndmy", Rect(50 * UM, 50 * UM, 100 * UM, 100 * UM), "")
        channel = _channel(70 * UM, 105 * UM)
        (problem,) = _problems(low, high, *channel)
        self.assertIn("100 x 100 um", problem)
        self.assertEqual(_problems(low, *channel), [])

    def test_a_channel_inside_a_concave_markers_box(self) -> None:
        """An L of NDMY, (0, 0)-(85, 10) and (0, 0)-(10, 85) um, and a
        channel at (15, 40)-(15.5, 42), outside it but inside its box, 5 um
        from its upright: the corridor between them, its corners sorted as
        the deck's are, holds a tie at (11, 39)-(12, 43)."""
        foot = Shape("ndmy", Rect(0, 0, 85 * UM, 10 * UM), "")
        upright = Shape("ndmy", Rect(0, 0, 10 * UM, 85 * UM), "")
        channel = [
            Shape("diff", Rect(15 * UM, 40 * UM, 15500, 42 * UM), "d"),
            Shape("poly", Rect(14 * UM, 40 * UM, 16500, 42 * UM), "g"),
        ]
        (problem,) = _problems(foot, upright, *channel)
        self.assertIn("is 5 um from the ndmy", problem)
        tie = _tie(11 * UM, 39 * UM, 12 * UM, 43 * UM)
        self.assertEqual(_problems(foot, upright, *channel, *tie), [])

    def test_a_channel_wholly_inside_the_marker_needs_none(self) -> None:
        """NDMY (0, 0)-(100, 100) um over a transistor's diffusion at
        (45, 45)-(49, 46): no edge of the diffusion faces one of the
        marker's, as the deck's separation finds them, so no row."""
        marker = Shape("ndmy", Rect(0, 0, 100 * UM, 100 * UM), "")
        self.assertEqual(_problems(marker, *_channel(45 * UM, 45 * UM)), [])

    def test_a_diffusion_that_abuts_the_marker_is_0_um_from_it(self) -> None:
        """A transistor's diffusion whose left edge stands on the marker's
        right edge, as a frame beside a capacitor's may: the deck's
        separation finds the edges at 0 um, so it needs a row, which none
        stands between them to give."""
        (problem,) = _problems(_marker(), *_channel(SIDE, 40 * UM))
        self.assertIn("is 0 um from the ndmy at (0, 0)-(85, 85) um,", problem)

    def test_collinear_edges_apart_along_are_no_separation(self) -> None:
        """NDMY (0, 0)-(85, 85) and (85, 0)-(100, 30) um, merged, and a
        transistor's diffusion at (80, 30)-(81, 31), wholly inside it: the
        marker's top edge from (85, 30) to (100, 30) lies on the line of
        the diffusion's bottom edge, 4 um from it along, which the deck's
        separation doesn't pair, so no row."""
        foot = Shape("ndmy", Rect(0, 0, SIDE, SIDE), "")
        step = Shape("ndmy", Rect(SIDE, 0, 100 * UM, 30 * UM), "")
        diffusion = Rect(80 * UM, 30 * UM, 81 * UM, 31 * UM)
        marker = intervening_rows.boundary([foot.rect, step.rect])
        active = intervening_rows.boundary([diffusion])
        self.assertIsNone(intervening_rows.separation(marker, active))
        channel = [
            Shape("diff", diffusion, "d"),
            Shape("poly", Rect(80_400, 29_700, 80_600, 31_300), "g"),
        ]
        self.assertEqual(_problems(foot, step, *channel), [])

    def test_beside_a_marker_a_guard_rings_column_is_named(self) -> None:
        (beside,) = _problems(_marker(), *_channel(SIDE + 6 * UM, 40 * UM))
        self.assertIn("or a guard ring around the channel's rows, `ring(...)`", beside)
        (above,) = _problems(_marker(), *ABOVE)
        self.assertNotIn("guard ring", above)


class FinishTest(unittest.TestCase):
    def test_turned_and_mirrored_rows_need_a_tie_and_take_one(self) -> None:
        """Each way that the input's row is turned, and mirrored, its
        channels within 20 um of the capacitor are refused, naming the tap
        row to state; that row, stated between them, answers it, and the
        rows draw what they drew."""
        for declared in (
            CaseParameters(pattern="MN"),
            CaseParameters(pattern="MN", down=True),
            CaseParameters(pattern="MN | MN"),
        ):
            with self.subTest(row=declared.pattern, down=declared.down):
                bare = Layout(_block(), GF_PDK)
                case_drawing.rows(bare, "intervening_bare.stk", declared)
                refused = _refusals(bare)
                self.assertTrue(refused)
                for line in refused:
                    self.assertIn("in row 'input',", line)
                    self.assertIn('state tap("vss") between them', line)
                tied = Layout(_block(), GF_PDK)
                case_drawing.rows(tied, "intervening_tied.stk", declared)
                self.assertEqual(_refusals(tied), [])

    def test_a_guard_ring_is_a_tie(self) -> None:
        """A ring of vss around the input (G6's `ring`), its top tap between
        the input and the capacitor, is the row that the rule asks for."""
        layout = Layout(_block(), GF_PDK)
        case_drawing.rows(layout, "intervening_ringed.stk")
        self.assertEqual(_refusals(layout), [])

    def test_a_fill_exclusion_within_80_um_one_way_needs_none(self) -> None:
        # The fill exclusion over a capacitor 77 um wide, its bottom plate's,
        # is 78.66 um wide.
        layout = Layout(_block(((77, 85),)), GF_PDK)
        case_drawing.rows(layout, "intervening_bare.stk", CaseParameters(pattern="MN"))
        self.assertEqual(_refusals(layout), [])

    def test_a_stated_fill_excluded_area(self) -> None:
        """Two capacitors 82 by 41 um, each's own fill exclusion within
        80 um one way, in one stated area larger than 80 um both ways: the
        input below needs a tie between it and the area, which one between
        the capacitors, inside the area, isn't."""
        sides = ((82, 41), (82, 41))
        why = "a test of a stated area's tie"
        for between, refused in (("inside", True), ("outside", False), ("two", True)):
            with self.subTest(tie=between):
                layout = Layout(_block(sides), GF_PDK)
                case_drawing.rows(layout, f"intervening_{between}.stk")
                layout.exclude_fill("CC1", "CC2", why=why)
                self.assertEqual(bool(_refusals(layout)), refused)
        # Without the statement, neither capacitor's own needs one.
        layout = Layout(_block(sides), GF_PDK)
        case_drawing.rows(layout, "intervening_two.stk")
        self.assertEqual(_refusals(layout), [])


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
