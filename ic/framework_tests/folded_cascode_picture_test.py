"""Ledare's pictures, routing and lowering on the folded cascode's picture,
its layout (ic/blocks/folded_cascode/folded_cascode_layout.py): its
symmetry check's report, the gaps that the lowering derives and the orders
that draw() completes, that names move nothing, and that it keeps its
routing through every edit that the edit tools accept.

Its five classes are dealt to the test's five shards whole, so that the
edits of lines and columns, the moves and swaps of columns, and each set of
draws of the picture, which take minutes, run in a shard of their own.

The block's own layout tests are in
ic/blocks/folded_cascode/folded_cascode_layout_test.py.
"""

import unittest
from collections.abc import Mapping, Sequence
from typing import ClassVar
from unittest import mock

from ic.blocks.folded_cascode import folded_cascode_layout, folded_cascode_parameters
from ic.blocks.folded_cascode.folded_cascode import folded_cascode
from ic.blocks.folded_cascode.folded_cascode_layout import (
    ROUTING,
    SYMMETRY,
    draw_folded_cascode,
    place_folded_cascode,
    routing,
    techniques,
)
from ic.blocks.folded_cascode.folded_cascode_pb2 import FoldedCascodeParameters
from ic.ledare.layout.layout import Gap, Layout, NativeRows, parameters_single_cuts
from ic.ledare.layout.routing import lowering
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Expansion,
    Picture,
    Symmetry,
    draw,
    expand,
    parse,
)
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    Kind,
    assert_edits_keep_routing,
    completed_digest,
)
from ic.ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelled_statements,
    relabelling,
)
from ic.ledare.pdk import pdk as pdks
from tools.python import sharded_unittest

PDK = "gf180mcuD"

# The gaps that the block's, auto, come to, top to bottom, the first and
# the last what the rules ask: with its vias two cuts each but those that
# its parameters name, and the nets nb and vss, the second cuts' pads
# stand the second, fifth, ninth and tenth gaps 780 to 3980 nm further
# apart than while f1, f2, p1, p2, pb and tail were stated whole (6965,
# 3700, 6620 and 1845 nm), and the sixth and the last 200 and 260 nm
# nearer (390 and 1425 nm; !332). Before !327, with x's and out's vias
# one cut, as HiGHS 1.8 called their solves infeasible, the first five
# were 460, 6445, 165, 480 and 2860 nm, the ninth 6220 nm and the last
# 1685 nm. At G13's relaxed spaces, from the gaps above at the PDK's
# least (610, 8265, 450, 480, 5520, 190, 1325, 420, 10600, 2625, 2985,
# 540, 460 and 1165 nm), the rules' gaps are 5 to 40 nm wider, the fifth
# and the ninth 1475 and 2810 nm nearer, and the seventh, tenth, eleventh
# and last 500 to 1625 nm further apart. The fifth is 225 nm nearer than
# 4045 nm since a via whose second cut fails at the least space along its
# axis is drawn there turned before it keeps one cut
# (lowering._lower_doubled).
BLOCK_GAPS: tuple[Gap, ...] = (
    645,
    8505,
    485,
    510,
    3820,
    230,
    1905,
    425,
    7790,
    3125,
    4610,
    570,
    495,
    1745,
)


def params() -> FoldedCascodeParameters:
    return folded_cascode_parameters.parameters(PDK)


def placed(
    gaps: Sequence[Gap] = (), names: Mapping[str, str] | None = None
) -> tuple[Layout, NativeRows]:
    """The block's rows, at ``gaps`` if given, else at the block's own,
    with the nets and the vias that its parameters state keep single cuts,
    as the block's layout draws them, the vias named as the picture
    relabelled by ``names`` names them (`relabelled_statements`)."""
    pdk = pdks.load(PDK)
    layout = Layout(folded_cascode(params(), pdk), pdk)
    layout.state(*relabelled_statements(parameters_single_cuts(params()), names or {}))
    if not gaps:
        return layout, place_folded_cascode(layout)
    with mock.patch.object(folded_cascode_layout, "_GAPS", tuple(gaps)):
        return layout, place_folded_cascode(layout)


# How many edits the tools accept on the picture, and what they do: EDITS
# for the edits of lines and columns, MOVES for the moves and swaps of
# columns, each tried in a shard of its own (AExpansionTest, AMovesTest).
# Most that the symmetry check pins move a column or a line off its image
# under mirror_x, or between a crossing's tracks, off its image under its
# half turn. A column inserted at 301 to 306, right of the tap rows' brackets,
# leaves the tail row's right bnc via (drainb, F+25) facing ibias's landing
# on the diode's track (O), which the expansion then orders against it.
# Swapping columns 193 and 216, right of the axis, keeps vss's landing on
# sink2s (L) ordered below the folding node's via at Z above it, which it
# faces with every item on that line whatever the swap moves between: when
# the expansion ordered an item only below the first item that it found on
# the nearest line above it, the swap lost that order.
EDITS = """
ROUTING (lines and columns only)
  ROUTING: 85 same, 203 symmetry, 6 changed
    symmetry: insert_columns 23-39 43-50 58-69 72-76 89-101 114-129 133-137 150-152 167-180 186-193 199-216 222-226 234 251 261-266 279-300, delete_columns 24 32 33 35 36 42 43 114 115 122 123 125 126 133-136 150 151 171 172 186 187 199 200 207 208 262 279 280 286 287 289-291 297 298, insert_lines 11 12 15 16 48 49 52 53 68 69 72 73
    changed: insert_columns 301-306 (orders lost 0, gained 1)
    tolerated: insert_lines 4: wire.M.top-gate left of wire.N.vdd_top-sources
    tolerated: insert_lines 56: wire.Z.fc0-tail1+3 left of wire.Z+15.tail1+1-tail2+2
    tolerated: insert_lines 60: wire.H.tail1-tail2 left of wire.K.quad1+1-quad2+1, wire.W.tail1-tail2 left of wire.Y.quad1+1-quad2+2
    tolerated: insert_lines 74: wire.H.tail2-tail_tap left of wire.K.ic0-bottom
"""
MOVES = """
ROUTING (moves and swaps only)
  ROUTING: 75 symmetry
    symmetry: move_column 34>(32 33 36 37) 96>(94 95 98) 101>(103 104) 116>(114 115 118 119) 124>(123 126) 137>(133-136 139 140) 152>(150 151) 170>(172 173) 185>(183 184 187 188) 198>(197 200) 206>(205 208 209) 221>(219 220) 226>(225 228 229) 261>(263) 263>(262) 288>(286 287 290-292) 294>(291-293 296-298), swap_columns 48>50 48>62 48>63 56>57 61>62 61>63 62>63 99>101 106>129 116>124 129>142 156>161 180>193 193>216 198>206 221>223 259>260 259>261 259>274 260>261 260>274 265>266 272>274
"""


def edits_keep_routing(test: unittest.TestCase, only: Kind, expected: str) -> None:
    """The edits of the kind ``only`` that the tools accept keep the
    routing, but for those that ``expected`` pins."""
    _, native = placed()

    def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
        return expand(picture, native, name="folded_cascode", symmetry=symmetry)

    assert_edits_keep_routing(
        test,
        folded_cascode_layout,
        [(Composition(("ROUTING",)), routing())],
        expanded,
        symmetry=SYMMETRY,
        expected=expected,
        only=only,
    )


class AExpansionTest(unittest.TestCase):
    maxDiff = None

    def expanded(self) -> Expansion:
        _, native = placed()
        return expand(
            routing(),
            native,
            name="folded_cascode",
            symmetry=SYMMETRY,
            techniques=techniques(params()),
        )

    def test_only_x_and_out_are_asymmetric(self) -> None:
        # The mirror's gates are x, on the axis in the channel above the
        # mirror, where x's access and the run from it to x's column (M)
        # have no image, out having no terminal there; and out's pin has
        # no image, x being no port. The three crossings are their own
        # images turned half a turn, which the half turns pair, and
        # everything else mirrors.
        self.assertEqual(
            self.expanded().asymmetric,
            (
                "via.M.gate has no image (mirror_x 0)",
                "mirror.x.gate.access.via (x) is its own image, but x pairs "
                "with out (mirror_x 0)",
                "port @out on wire.R.top-casx (out) has no image (mirror_x 0)",
            ),
        )

    def test_accepted_edits_of_lines_and_columns_keep_the_routing(self) -> None:
        edits_keep_routing(self, "lines and columns", EDITS)


class AMovesTest(unittest.TestCase):
    """The moves and swaps of columns, in a shard of their own."""

    maxDiff = None

    def test_accepted_moves_and_swaps_keep_the_routing(self) -> None:
        edits_keep_routing(self, "moves and swaps", MOVES)


class BDrawTest(unittest.TestCase):
    """The block's picture drawn at its own gaps, auto."""

    maxDiff = None
    result: ClassVar[Drawn]
    lowerings: ClassVar[int]

    @classmethod
    def setUpClass(cls) -> None:
        pdk = pdks.load(PDK)
        layout = Layout(folded_cascode(params(), pdk), pdk)
        # As the block's layout draws it, with the nets that keep single
        # cuts stated.
        layout.state(*parameters_single_cuts(params()))
        counted = mock.patch(
            "ic.ledare.layout.routing.pictures.expansion.lower",
            wraps=lowering.lower,
        )
        with counted as lower:
            cls.result = draw_folded_cascode(params(), layout)
        cls.lowerings = lower.call_count

    def test_derives_its_gaps(self) -> None:
        rows = self.result.native.rows
        gaps = tuple(
            upper.envelope.y0 - lower.envelope.y1
            for upper, lower in zip(rows, rows[1:], strict=False)
        )
        # Sixty lowerings at G13's relaxed spaces. Sixty-six before them, ten
        # more than while f1, f2, p1, p2, pb and tail were stated whole (!332),
        # and 22 more than while every via was one cut, whose second cuts' pads
        # need the rows further apart: on the rows as near as the rules let
        # them, which the routing doesn't fit, and on the rows placed again,
        # further apart each time, a lowering where the proof wants orders,
        # which draw adds, and those that contradict the rows' gaps, which it
        # turns, until the room that they need places the rows again; the last
        # of them, where it draws.
        # Forty-four while every via was one cut; nineteen, the rows placed
        # again twice, before the first via1s on the matched devices'
        # metal, and on the rails that the routing joins to them, enclosed
        # their cuts by 0.12 um (!317), whose pads need more orders and more
        # room.
        # Forty, the rows placed again five times, when the expansion
        # ordered an item only below the first item that it found on the
        # nearest line above it, as the rows' first room counted the orders
        # for the others only once draw had added them.
        self.assertEqual(gaps, BLOCK_GAPS)
        self.assertEqual(self.lowerings, 60)

    def test_completes_the_orders_that_the_proof_needs(self) -> None:
        # The orders that draw() completes from the lowering's proof on the
        # rows where it draws, 75 of them (other orders at G13's relaxed spaces
        # than at the PDK's least, and than while f1, f2, p1, p2, pb and tail
        # were stated whole, !332; 69 with x's and out's vias one cut, before
        # !327; 40 before !317), by a digest of the sorted list, which the
        # failure lists to re-pin: most keep a track's vias, on m2, from a
        # diagonal neighbour's run, which the picture draws on another line and
        # in another column. It completed 106 when the expansion ordered an
        # item only below the first item that it found on the nearest line
        # above it.
        digest, listed = completed_digest(self.result.completed)
        self.assertEqual(len(self.result.completed), 75)
        self.assertEqual(digest, "79de8083a11b49a4", listed)


class CRelabelTest(unittest.TestCase):
    def test_relabelled_columns_and_lines_draw_the_same(self) -> None:
        # The picture's columns and lines relabelled so that their names
        # sort the other way round, the declarations' with them, draw the
        # same layout (ic/ledare/layout/routing/renaming.py), on the rows at
        # the block's gaps, stated; and the lowering finds every via that
        # the parameters name, relabelled, which a via that can't take a
        # second cut would draw the same without.
        def draws(
            texts: Sequence[str],
            symmetry: Sequence[Symmetry],
            names: Mapping[str, str],
        ) -> str:
            layout, native = placed(BLOCK_GAPS, names)
            (text,) = texts
            expansion = expand(
                parse(text),
                native,
                name="folded_cascode",
                symmetry=symmetry,
                techniques=techniques(params()),
            )
            draw(layout, expansion, native)
            self.assertEqual(
                sorted(set(layout._single_vias()) - layout._vias_found), []
            )
            return layout.cell.fingerprint()

        texts = [ROUTING]
        first, relabelled = relabelled_fingerprints(
            draws, texts, SYMMETRY, relabelling(*texts)
        )
        self.assertEqual(relabelled, first)


class DRenamedTest(unittest.TestCase):
    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the picture's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py), on the
        # rows where the block's gaps put them, stated.
        layout, native = placed(BLOCK_GAPS)
        expansion = expand(
            routing(),
            native,
            name="folded_cascode",
            symmetry=SYMMETRY,
            techniques=techniques(params()),
        )
        first, renamed = fingerprints(
            lambda: placed(BLOCK_GAPS), drawn(layout, expansion, native)
        )
        self.assertEqual(renamed, first)


if __name__ == "__main__":
    sharded_unittest.main()
