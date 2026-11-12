"""The gaps that the lowering's cuts ask between their vias where the
PDK's decks would read them as an array under its space
(`array_rule._cluster_gaps`), on cuts of Ledare's own placed by hand: small
arrays that make one only together, arrays at the array's space that a
smaller gap joins, a thin cluster, a diagonal neighbour, cuts beyond the
decks' reach, a group too few to make one, and contacts; and the drawn
cuts' final check (`array_rule.check_clusters`), which refuses a cluster
that the arrays' rule didn't hold."""

from __future__ import annotations

import unittest

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.lowering.array_rule import _cluster_gaps, check_clusters
from ic.ledare.layout.routing.lowering.cluster_cases import CASES
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

GF = Tech(pdks.load("gf180mcuD"))
SKY = Tech(pdks.load("sky130A"))
# A grid step past gf180mcuD's vias' reach, 0.40 um, which parts two vias.
APART = 405


def _grid(
    owner: str, layer: str, x: int, y: int, columns: int, rows: int, space: int
) -> list[tuple[str, Shape]]:
    """`columns` x `rows` cuts of `layer`, `space` apart, from (x, y)."""
    size = GF.cut(layer).size_nm
    return [
        (owner, Shape(layer, Rect(x0, y0, x0 + size, y0 + size), "a"))
        for i in range(columns)
        for j in range(rows)
        for x0, y0 in ((x + i * (size + space), y + j * (size + space)),)
    ]


def _square(layer: str, gap: int) -> list[tuple[str, Shape]]:
    """Four vias of 2 x 2 cuts at the cuts' space, `gap` apart both ways."""
    size, space = GF.cut(layer).size_nm, GF.cut(layer).space_nm
    side = 2 * size + space
    at = ((0, 0), (side + gap, 0), (0, side + gap), (side + gap, side + gap))
    return [
        cut
        for k, (x, y) in enumerate(at)
        for cut in _grid(f"v{k}", layer, x, y, 2, 2, space)
    ]


def _pairs(gaps: dict[tuple[str, frozenset[str]], int]) -> dict[tuple[str, ...], int]:
    return {tuple(sorted(vias)): gap for (_, vias), gap in gaps.items()}


class ClusterGapsTest(unittest.TestCase):
    def test_four_small_vias_that_make_an_array_together(self) -> None:
        # 16 cuts 1.96 um across, which gf180mcuD's decks join where they
        # face each other within 0.40 um, of spaces under 0.36 um: each two
        # vias at most 0.40 um apart, the diagonal two too, which the DRC
        # package's deck holds with the cluster, stand a grid step further.
        for layer in ("via1", "via3"):
            with self.subTest(layer=layer):
                gaps = _cluster_gaps(GF, _square(layer, 400))
                self.assertEqual({layer for layer, _ in gaps}, {layer})
                self.assertEqual(
                    _pairs(gaps),
                    {
                        (f"v{a}", f"v{b}"): APART
                        for a in range(4)
                        for b in range(a + 1, 4)
                    },
                )
                self.assertEqual(_cluster_gaps(GF, _square(layer, APART)), {})

    def test_a_stagger_is_an_array(self) -> None:
        # Rows of single cuts, each next row's in the gaps of the row
        # before, 0.04 um from each neighbour along x and 0.30 um above it:
        # no two across rows face each other, but the decks' shrinking
        # keeps them one cluster, through the band that each row's grown
        # squares make. Every two at most 0.40 um apart, along a row and
        # across rows, keep the array's space, as each is one cut.
        gaps = _pairs(_cluster_gaps(GF, CASES["stagger"][0]))
        self.assertEqual(set(gaps.values()), {360})
        self.assertIn(("v0", "v1"), gaps)  # across rows, 0.04 x 0.30 um
        self.assertIn(("v0", "v4"), gaps)  # along a row, 0.34 um

    def test_a_checkerboard_is_none(self) -> None:
        # Cuts 0.25 um apart both ways, diagonally, no two facing: their
        # grown squares meet only at corners, which the shrinking parts.
        self.assertEqual(_cluster_gaps(GF, CASES["checker"][0]), {})

    def test_cuts_beyond_the_reach_keep_the_cuts_space(self) -> None:
        # 0.45 and 0.60 um apart, past the decks' 0.40 um, though under a
        # cut and the array's space: no cluster, nothing asked.
        for gap in (450, 600):
            with self.subTest(gap=gap):
                self.assertEqual(_cluster_gaps(GF, _square("via2", gap)), {})

    def test_two_arrays_at_their_space_keep_it_between_them(self) -> None:
        # Two 4 x 4 arrays at 0.36 um, 0.30 um apart: one array at the
        # array's space once 0.36 um apart.
        top = 4 * 620 - 360
        cuts = _grid("a", "via2", 0, 0, 4, 4, 360) + _grid(
            "b", "via2", 0, top + 300, 4, 4, 360
        )
        self.assertEqual(_pairs(_cluster_gaps(GF, cuts)), {("a", "b"): 360})
        far = _grid("a", "via2", 0, 0, 4, 4, 360) + _grid(
            "b", "via2", 0, top + 360, 4, 4, 360
        )
        self.assertEqual(_cluster_gaps(GF, far), {})

    def test_a_thin_cluster_is_an_array(self) -> None:
        # 2 x 8 cuts and 6 x 2 beside their foot, 0.30 um apart, at the
        # cuts' space: an L 3.94 x 3.90 um whose arms are 0.78 um wide. The
        # PDK's deck drops it for its narrow parts, and the DRC package's
        # deck holds only such a cluster's 4 x 4 cores, of which it has
        # none (sections/cuts.drc:12-36, cluster_cases.MISSES): the
        # lowering, stricter than both, holds it.
        arm = 2 * 520 - 260
        cuts = _grid("a", "via2", 0, 0, 2, 8, 260) + _grid(
            "b", "via2", arm + 300, 0, 6, 2, 260
        )
        self.assertEqual(_pairs(_cluster_gaps(GF, cuts)), {("a", "b"): APART})

    def test_a_diagonal_neighbour_of_an_array(self) -> None:
        # The DRC package's own fixture (gf180mcuD's own_test, via2b): a cut
        # 0.25 x 0.255 um off a 4 x 4 array's corner, 0.357 um from it
        # corner to corner, which the PDK's projection misses: both keep
        # the array's space among their own cuts, so they keep it apart.
        corner = 4 * 620 - 360
        cuts = _grid("a", "via1", 0, 0, 4, 4, 360) + _grid(
            "b", "via1", corner + 250, corner + 255, 1, 1, 260
        )
        self.assertEqual(_pairs(_cluster_gaps(GF, cuts)), {("a", "b"): 360})

    def test_an_array_at_the_least_extent(self) -> None:
        # 4 x 4 cuts at the cuts' space span 1.82 um, which the DRC
        # package's deck reads as an array (the PDK's from 1.86 um): two
        # vias of 4 x 2 cuts, at the cuts' space apart, make one.
        cuts = _grid("a", "via2", 0, 0, 4, 2, 260) + _grid(
            "b", "via2", 0, 2 * 520, 4, 2, 260
        )
        self.assertEqual(_pairs(_cluster_gaps(GF, cuts)), {("a", "b"): APART})

    def test_too_few_cuts_for_an_array_keep_the_cuts_space(self) -> None:
        # 4 x 3 cuts at the cuts' space and one cut 0.30 um beside them,
        # 13 cuts: no array, as the decks count 16 at least.
        cuts = _grid("a", "via2", 0, 0, 4, 3, 260) + _grid(
            "b", "via2", 4 * 520 - 260 + 300, 0, 1, 1, 260
        )
        self.assertEqual(_cluster_gaps(GF, cuts), {})

    def test_cuts_that_stand_apart_both_ways_dont_join(self) -> None:
        # Two 2 x 4 groups, 0.30 um apart both ways: the decks' shrinking
        # parts their grown corners, so no cluster of 16 forms.
        side = 2 * 520 - 260
        tall = 4 * 520 - 260
        cuts = _grid("a", "via2", 0, 0, 2, 4, 260) + _grid(
            "b", "via2", side + 300, tall + 300, 2, 4, 260
        )
        self.assertEqual(_cluster_gaps(GF, cuts), {})

    def test_cuts_drawn_before_count_and_ask_nothing(self) -> None:
        # Two of the four vias drawn before the lowering: the cluster is
        # still an array, and asks for gaps of its own vias alone.
        cuts = [
            ("" if owner in ("v2", "v3") else owner, shape)
            for owner, shape in _square("via1", 400)
        ]
        self.assertEqual(_pairs(_cluster_gaps(GF, cuts)), {("v0", "v1"): APART})

    def test_contacts_ask_nothing(self) -> None:
        # gf180mcuD's contacts have an array rule (CO.2b) but no reach in
        # the descriptor: the lowering draws none, and the rows hold their
        # own to it.
        size = GF.cut("contact").size_nm
        cuts = [
            (owner, Shape("contact", Rect(x, y, x + size, y + size), "a"))
            for owner, x0 in (("a", 0), ("b", 2 * (size + 250) + 50))
            for i in range(2)
            for j in range(4)
            for x, y in ((x0 + i * (size + 250), j * (size + 250)),)
        ]
        self.assertEqual(_cluster_gaps(GF, cuts), {})

    def test_no_array_rule_no_gaps(self) -> None:
        cuts = [
            (owner, Shape("via1", Rect(r.x0, r.y0, r.x0 + 150, r.y0 + 150), "a"))
            for owner, s in _square("via1", 100)
            for r in (s.rect,)
        ]
        self.assertEqual(_cluster_gaps(SKY, cuts), {})


class CheckClustersTest(unittest.TestCase):
    """The drawn cuts' final check, which reads every cut as the decks do:
    it refuses, as the lowering's fault and naming the vias, a cluster that
    the decks would read as an array under its space in which two vias'
    cuts stand nearer than the arrays' rule asks, which the rule's
    selection didn't hold; it raises, and nothing solves again."""

    def test_a_stagger_of_single_cuts_is_refused(self) -> None:
        # Single-cut vias, each its own, which the rule's selection leaves
        # out: an array that only they make together.
        with self.assertRaisesRegex(
            LayoutError,
            r"gf180mcuD's decks would read the lowering's cuts as an array "
            r"under its space, .*\('via2', \['v0', 'v1'\], 360\)",
        ):
            check_clusters(GF, CASES["stagger"][0], [])

    def test_cuts_drawn_before_complete_the_cluster(self) -> None:
        # Two of four small vias drawn before the lowering, which make an
        # array with the lowering's two, 0.40 um apart where the rule asks a
        # grid step past the reach: refused, naming the lowering's two. Alone
        # they make none, and pass.
        cuts = _square("via1", 400)
        before = [shape for owner, shape in cuts if owner in ("v2", "v3")]
        mine = [(owner, shape) for owner, shape in cuts if owner not in ("v2", "v3")]
        with self.assertRaisesRegex(
            LayoutError, r"\[\('via1', \['v0', 'v1'\], 405\)\]"
        ):
            check_clusters(GF, mine, before)
        check_clusters(GF, mine, [])

    def test_vias_past_the_reach_pass(self) -> None:
        check_clusters(GF, _square("via1", APART), [])


if __name__ == "__main__":
    unittest.main()
