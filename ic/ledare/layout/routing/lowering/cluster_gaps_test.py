"""The gaps that the lowering's cuts ask between their vias where the
PDK's decks would read them as an array under its space
(`array_rule._cluster_gaps`), on cuts of Ledare's own placed by hand: small
arrays that make one only together, arrays at the array's space that a
smaller gap joins, a thin cluster, a diagonal neighbour, cuts beyond the
decks' reach, a group too few to make one, cuts drawn before the lowering,
by their groups (`array_rule._named_before`), and contacts; and the drawn
cuts' final check (`array_rule.check_clusters`), which refuses a cluster
that the arrays' rule didn't hold, of the lowering's vias or with cuts
drawn before it. And the raster on which the decks' closing is read,
refused past its squares before it is built (`array_rule._squares_held`):
at the limit and a square past it, and an array whose reach makes its
closing a little past it, in each reading; and a closing by half a reach
below 0, refused where NumPy raised, and a reach that cancels the cuts'
size, refused where the cells that find cuts within it divided by zero,
in each reading."""

from __future__ import annotations

import unittest

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.lowering.array_rule import (
    _array_rule,
    _closed,
    _closing,
    _cluster_gaps,
    _named_before,
    _squares_held,
    check_clusters,
    unspaced_arrays,
)
from ic.ledare.layout.routing.lowering.cluster_cases import CASES, MISSES
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import Fault
from ic.ledare.layout.routing.lowering.placing import fixed
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk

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

    def test_cuts_drawn_before_ask_as_a_via_does(self) -> None:
        # Two of the four vias drawn before the lowering, one group of them:
        # the cluster is still an array, and the group asks a gap of each
        # of the lowering's vias, as they do of each other. Two groups
        # drawn before ask nothing of each other, which the lowering places
        # neither of.
        drawn = {"v2": "before", "v3": "before"}
        cuts = [
            (drawn.get(owner, owner), shape) for owner, shape in _square("via1", 400)
        ]
        self.assertEqual(
            _pairs(_cluster_gaps(GF, cuts, {"before"})),
            {("v0", "v1"): APART, ("before", "v0"): APART, ("before", "v1"): APART},
        )
        cuts = [
            (owner if owner == "v0" else f"before {owner}", shape)
            for owner, shape in _square("via1", 400)
        ]
        groups = {f"before v{k}" for k in (1, 2, 3)}
        self.assertEqual(
            _pairs(_cluster_gaps(GF, cuts, groups)),
            {(group, "v0"): APART for group in groups},
        )

    def test_cuts_drawn_before_are_named_by_their_groups(self) -> None:
        # Two 4 x 4 arrays drawn before, 0.45 um apart, past the decks'
        # reach: two groups, each named for where its first cut stands; a
        # cut 0.40 um above the first, within the reach, of its group.
        top = 4 * 620 - 360
        shapes = [
            shape
            for _, shape in _grid("", "via2", 0, 0, 4, 4, 360)
            + _grid("", "via2", top + 450, 0, 4, 4, 360)
            + _grid("", "via2", 0, top + 400, 1, 1, 260)
        ]
        named = _named_before(GF, shapes)
        self.assertEqual(
            sorted({name for name, _ in named}),
            [
                "the cuts drawn before at (0, 0) um",
                "the cuts drawn before at (2.57, 0) um",
            ],
        )
        self.assertEqual(
            [name for name, shape in named if shape.rect.y0 == top + 400],
            ["the cuts drawn before at (0, 0) um"],
        )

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


class UnspacedArraysTest(unittest.TestCase):
    """The cuts that the decks would read in an array under its space, of
    a lowering's and with those drawn before it, which the soundness test
    reads as `finish` doesn't (`array_rule.unspaced_arrays`)."""

    def test_a_cut_beside_an_array_drawn_before(self) -> None:
        array = [shape for _, shape in _grid("", "via1", 0, 0, 4, 4, 360)]
        edge = 4 * 620 - 360
        near = [shape for _, shape in _grid("v", "via1", edge + 350, 0, 1, 1, 260)]
        (problem,) = unspaced_arrays(GF, near, array)
        self.assertIn("stand 0.35 um apart in an array that gf180mcuD's decks", problem)
        at = [shape for _, shape in _grid("v", "via1", edge + 360, 0, 1, 1, 260)]
        self.assertEqual(unspaced_arrays(GF, at, array), [])

    def test_it_reads_cuts_as_the_decks_do(self) -> None:
        # Each case of cluster_cases.py, its cuts the lowering's: the
        # reading finds a pair where either deck finds V2.2b, which the
        # DRC comparison checks (cluster_gaps_check_test), so neither THIN's
        # nor CORED's narrow parts, which the lowering parts all the same.
        for name, (cuts, array) in CASES.items():
            with self.subTest(case=name):
                found = unspaced_arrays(GF, [shape for _, shape in cuts], [])
                both = all(name in misses for misses in MISSES.values())
                self.assertEqual(bool(found), array and not both)
        thin = CASES["thin"][0]
        self.assertTrue(_cluster_gaps(GF, thin))
        self.assertEqual(unspaced_arrays(GF, [shape for _, shape in thin], []), [])

    def test_what_the_cuts_drawn_before_make_alone_isn_t_the_lowering_s(self) -> None:
        # An array drawn before at the cuts' space, under the array's: the
        # lowering's cut past its reach adds nothing. Fifteen cuts drawn
        # before, which make no array, and the lowering's sixteenth beside
        # them, which makes one: their pairs under the space are its.
        tight = [shape for _, shape in _grid("", "via1", 0, 0, 4, 4, 260)]
        edge = 4 * 520 - 260
        far = [shape for _, shape in _grid("v", "via1", edge + 405, 0, 1, 1, 260)]
        self.assertEqual(unspaced_arrays(GF, far, tight), [])
        last = tight[-1]
        self.assertEqual(len(unspaced_arrays(GF, [last], tight[:-1])), 24)


class CheckClustersTest(unittest.TestCase):
    """The drawn cuts' final check, which reads every cut as the decks do:
    it refuses, as the lowering's fault (`Fault`) and naming the vias, a
    cluster that the decks would read as an array under its space in which
    two vias' cuts stand nearer than the arrays' rule asks, which the
    rule's selection didn't hold; it raises, and nothing solves again."""

    def test_a_stagger_of_single_cuts_is_refused(self) -> None:
        # Single-cut vias, each its own, which the rule's selection leaves
        # out: an array that only they make together.
        with self.assertRaisesRegex(
            Fault,
            r"gf180mcuD's decks would read the lowering's cuts as an array "
            r"under its space, .*\('via2', \['v0', 'v1'\], 360\)",
        ):
            check_clusters(GF, CASES["stagger"][0], [])

    def test_cuts_drawn_before_complete_the_cluster(self) -> None:
        # Two of four small vias drawn before the lowering, which make an
        # array with the lowering's two, 0.40 um apart where the rule asks a
        # grid step past the reach: refused, naming the lowering's two and
        # the group of those drawn before. Alone they make none, and pass.
        cuts = _square("via1", 400)
        before = [shape for owner, shape in cuts if owner in ("v2", "v3")]
        mine = [(owner, shape) for owner, shape in cuts if owner not in ("v2", "v3")]
        group = r"'the cuts drawn before at \(0, 1\.18\) um'"
        with self.assertRaisesRegex(
            Fault,
            rf"\[\('via1', \[{group}, 'v0'\], 405\), "
            rf"\('via1', \[{group}, 'v1'\], 405\), "
            r"\('via1', \['v0', 'v1'\], 405\)\]",
        ):
            check_clusters(GF, mine, before)
        check_clusters(GF, mine, [])

    def test_a_cut_beside_an_array_drawn_before_is_refused(self) -> None:
        # A 4 x 4 array of via1 drawn before the lowering at the array's
        # space, and the lowering's one cut 0.35 um right of it, within the
        # decks' reach: refused, as the array's space is asked of both. At
        # the array's space, it passes.
        array = [shape for _, shape in _grid("", "via1", 0, 0, 4, 4, 360)]
        edge = 4 * 620 - 360
        for apart, refused in ((350, True), (360, False)):
            with self.subTest(apart=apart):
                mine = _grid("v", "via1", edge + apart, 0, 1, 1, 260)
                if refused:
                    with self.assertRaisesRegex(
                        Fault,
                        r"\[\('via1', \['the cuts drawn before at \(0, 0\) um', "
                        r"'v'\], 360\)\]",
                    ):
                        check_clusters(GF, mine, array)
                else:
                    check_clusters(GF, mine, array)

    def test_vias_past_the_reach_pass(self) -> None:
        check_clusters(GF, _square("via1", APART), [])


class RasterTest(unittest.TestCase):
    """The closing's raster, refused past its squares before it is built,
    in each reading."""

    def _words(self, cuts: int, half: int, step: int, width: int, height: int) -> str:
        return (
            f"via2: {cuts} cuts closed by half the arrays' reach, {half} nm, on a "
            f"grid of {step} nm: {width} by {height} squares, past the 1000000000 "
            "that the arrays' rule's raster takes"
        )

    def test_a_raster_at_its_squares_and_one_past_them(self) -> None:
        # 31,250 by 32,000 squares, the limit, held; 19,019 by 52,579, a
        # square past it, refused.
        _squares_held("via2", 16, 7451, 1, 31250, 32000)
        with self.assertRaises(LayoutError) as raised:
            _squares_held("via2", 16, 7451, 1, 19019, 52579)
        self.assertEqual(str(raised.exception), self._words(16, 7451, 1, 19019, 52579))

    def test_a_closing_past_the_rasters_squares_is_refused(self) -> None:
        # A 4 x 4 array 520 nm apart with the arrays' reach at 14,902 nm,
        # whose closing by half of it is 31,624 squares of 1 nm both ways:
        # refused in the gaps that the lowering reads, its check, the decks'
        # reading and the rule's selection of a group drawn before.
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdks.load("gf180mcuD").descriptor)
        (cut,) = (c for c in descriptor.layout.cuts if c.name == "via2")
        cut.array_reach_nm = 14902
        tech = Tech(Pdk(descriptor))
        cuts = _grid("v", "via2", 0, 0, 4, 4, 260)
        shapes = [s for _, s in cuts]
        routed = [fixed("w", Shape("via2", Rect(10000, 0, 10260, 260), "a"))]
        before = [(fixed("existing geometry", s), s) for s in shapes]
        for name, call in (
            ("gaps", lambda: _cluster_gaps(tech, cuts)),
            ("check", lambda: check_clusters(tech, cuts, [])),
            ("decks", lambda: unspaced_arrays(tech, shapes, [])),
            (
                "selection",
                lambda: _array_rule(tech, Constraints(tech.grid), routed, before),
            ),
        ):
            with self.subTest(name):
                with self.assertRaises(LayoutError) as raised:
                    call()
                self.assertEqual(
                    str(raised.exception), self._words(16, 7451, 1, 31624, 31624)
                )

    def test_a_closing_by_a_half_below_0_is_refused(self) -> None:
        # Two cuts of via2 1,000 nm apart, closed by 1 nm below 0, where
        # NumPy's filter of no size raised RuntimeError, and by 3,000 nm
        # below 0, a raster of fewer than no squares, where its zeros raised
        # ValueError: refused; closed by 0, apart.
        rects = [Rect(0, 0, 200, 200), Rect(1200, 0, 1400, 200)]
        for half in (-1, -3000):
            with self.subTest(half=half):
                with self.assertRaises(LayoutError) as raised:
                    _closing("via2", rects, half)
                self.assertEqual(str(raised.exception), _below_0(2, half))
        self.assertEqual(_closed("via2", rects, 0), [0, 1])

    def test_a_reach_below_0_is_refused_where_the_closing_grows_by_it(self) -> None:
        # sky130A's via2, which has no array of its own, with the arrays'
        # reach 1 nm below 0, which halves to 1 nm below 0, as Python's
        # floor division does: two cuts 1,000 nm apart, each a cluster of
        # its own, refused in the gaps that the lowering reads, its check,
        # the decks' reading and the rule's selection of a group drawn
        # before; and of 1 nm, which halves to 0, read.
        for reach, refused in ((-1, _below_0(1, -1)), (1, None)):
            descriptor = pdk_pb2.Pdk()
            descriptor.CopyFrom(pdks.load("sky130A").descriptor)
            (cut,) = (c for c in descriptor.layout.cuts if c.name == "via2")
            cut.array_reach_nm = reach
            tech = Tech(Pdk(descriptor))
            shapes = [Shape("via2", Rect(x, 0, x + 200, 200), "a") for x in (0, 1200)]
            cuts = [("v", s) for s in shapes]
            routed = [fixed("w", Shape("via2", Rect(10000, 0, 10200, 200), "a"))]
            before = [(fixed("existing geometry", s), s) for s in shapes]
            for name, call in (
                ("gaps", lambda: _cluster_gaps(tech, cuts)),
                ("check", lambda: check_clusters(tech, cuts, [])),
                ("decks", lambda: unspaced_arrays(tech, shapes, [])),
                (
                    "selection",
                    lambda: _array_rule(tech, Constraints(tech.grid), routed, before),
                ),
            ):
                with self.subTest(reach=reach, call=name):
                    try:
                        call()
                        found = None
                    except LayoutError as error:
                        found = str(error)
                    self.assertEqual(found, refused)

    def test_a_reach_that_cancels_the_cuts_size_is_refused(self) -> None:
        # gf180mcuD's via2, 260 nm wide, a 4 x 4 array 360 nm apart, with
        # the arrays' reach 260 nm below 0, which leaves the cells in which
        # the rule finds cuts within the reach 0 nm across, where the Python
        # divided by zero: refused in the gaps that the lowering reads, its
        # check, the decks' reading and the rule's selection of a group drawn
        # before; and a nm either side of it, read.
        for reach, refused in (
            (
                -260,
                "via2: cuts 260 nm wide with the arrays' reach -260 nm, which leave "
                "the cells in which the arrays' rule finds cuts within the reach 0 "
                "nm across",
            ),
            (-259, None),
            (-261, None),
        ):
            descriptor = pdk_pb2.Pdk()
            descriptor.CopyFrom(pdks.load("gf180mcuD").descriptor)
            (cut,) = (c for c in descriptor.layout.cuts if c.name == "via2")
            cut.array_reach_nm = reach
            tech = Tech(Pdk(descriptor))
            cuts = _grid("v", "via2", 0, 0, 4, 4, 360)
            shapes = [s for _, s in cuts]
            routed = [fixed("w", Shape("via2", Rect(10000, 0, 10260, 260), "a"))]
            before = [(fixed("existing geometry", s), s) for s in shapes]
            for name, call in (
                ("gaps", lambda: _cluster_gaps(tech, cuts)),
                ("check", lambda: check_clusters(tech, cuts, [])),
                ("decks", lambda: unspaced_arrays(tech, shapes, [])),
                (
                    "selection",
                    lambda: _array_rule(tech, Constraints(tech.grid), routed, before),
                ),
            ):
                with self.subTest(reach=reach, call=name):
                    try:
                        call()
                        found = None
                    except LayoutError as error:
                        found = str(error)
                    self.assertEqual(found, refused)


def _below_0(cuts: int, half: int) -> str:
    """The words of a closing of ``cuts`` cuts of via2 by ``half``, below
    0, refused (`_closing`)."""
    return (
        f"via2: {cuts} cuts closed by half the arrays' reach, {half} nm, below 0, "
        "by which the arrays' rule's raster can't grow them"
    )


if __name__ == "__main__":
    unittest.main()
