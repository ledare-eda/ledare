"""Symmetry declarations on a picture of frames side by side, each within
one frame, which `frame=` names (pictures.md, "Symmetry"): refused without
it, naming no frame, or on a picture of one frame; each holds its frame's
columns, from the span of the frame before it to the next one's, and takes
its centre from its frame's rows; the lowering holds each frame's points
mirrored about that frame's own axis; and a declaration within a frame
pairs the gaps between that frame's rows, which a matched group across
them needs. On frame_cases.py's PAIRS, two differential pairs side by
side."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence
from dataclasses import replace

from ic.ledare import units
from ic.ledare.layout.layout import Layout, NativeRows, frame, row, tap
from ic.ledare.layout.routing.graph import Pin
from ic.ledare.layout.routing.pictures import (
    Expansion,
    PictureError,
    Symmetry,
    draw,
    expand,
    mirror_x,
    mirror_y,
    parse,
)
from ic.ledare.layout.routing.pictures.expansion import _check_mirrored_rows
from ic.ledare.layout.routing.pictures.frame_cases import (
    MIRRORED,
    PAIRS,
    PAIRS_SYMMETRY,
)
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import CommonCentroid
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

_PDKS = ("gf180mcuD", "sky130A")


def _placed(pdk: str = "gf180mcuD") -> tuple[Layout, NativeRows]:
    loaded = pdks.load(pdk)
    layout = Layout(MIRRORED.block(loaded), loaded)
    return layout, MIRRORED.place(layout)


def _expanded(
    symmetry: Sequence[Symmetry] = PAIRS_SYMMETRY,
    native: NativeRows | None = None,
    text: str = PAIRS,
) -> Expansion:
    if native is None:
        _, native = _placed()
    return expand(parse(text), native, name="pairs", symmetry=symmetry)


class DeclarationTest(unittest.TestCase):
    def test_a_declaration_on_frames_names_its_frame(self) -> None:
        # Without frame=, it would hold both frames, symmetry across frames
        # (proposals/done/composition.md, decision 6).
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                'mirror_x(inp="inn", A="B"): a picture of frames side by side '
                "takes a declaration within one frame, which frame= names (pair1, "
                "pair2)"
            ),
        ):
            _expanded([mirror_x(inp="inn", A="B")])
        with self.assertRaisesRegex(
            PictureError, "no frame pair3; the frames are pair1, pair2"
        ):
            _expanded([mirror_x(inp="inn", A="B", frame="pair3")])

    def test_a_declaration_on_one_frame_names_none(self) -> None:
        loaded = pdks.load("gf180mcuD")
        layout = Layout(MIRRORED.block(loaded), loaded)
        native = layout.place_rows(
            row("MN1 | MN2", name="pair1", sd="down"),
            row("MN3 | MN4", name="pair2", sd="down"),
            tap("vss", name="ground"),
        )
        picture = parse(
            "pair1   [          ]\npair2   [          ]\nground  [── vss ───]\n"
        )
        with self.assertRaisesRegex(
            PictureError, "but the rows are placed as one .*: leave it out"
        ):
            expand(
                picture,
                native,
                name="pairs",
                symmetry=[mirror_x(inp="inn", frame="pair1")],
            )

    def test_its_center_stands_in_its_frames_columns(self) -> None:
        with self.assertRaisesRegex(
            PictureError, "its center, column C, stands outside frame pair1's columns"
        ):
            _expanded(
                [mirror_x(inp="inn", center="C", frame="pair1"), PAIRS_SYMMETRY[1]]
            )

    def test_its_pairs_and_within_name_its_frames_columns_and_rows(self) -> None:
        # Another frame's would have no image in the frame that it holds.
        for declaration, message in (
            (
                mirror_x(inp="inn", A="B", C="D", frame="pair1"),
                "column C stands outside frame pair1's columns",
            ),
            (
                mirror_x(inp="inn", A="B", pair1="pair2", frame="pair1"),
                "row pair2 is no row of frame pair1",
            ),
            (
                replace(PAIRS_SYMMETRY[0], within=("pair1", "ground2")),
                "within's ground2 is no row of frame pair1; name its own rows or "
                "the lines'",
            ),
        ):
            with (
                self.subTest(declaration=str(declaration)),
                self.assertRaisesRegex(PictureError, re.escape(message)),
            ):
                _expanded([declaration, PAIRS_SYMMETRY[1]])

    def test_its_about_names_its_frames_rows(self) -> None:
        with self.assertRaisesRegex(
            PictureError, "about's pair2.inp.g is no bundle of frame pair1's rows"
        ):
            _expanded(
                [
                    replace(PAIRS_SYMMETRY[0], about=("pair2.inp.g", "pair2.inn.g")),
                    PAIRS_SYMMETRY[1],
                ]
            )


class HoldsItsFrameTest(unittest.TestCase):
    def test_each_declaration_holds_its_frames_columns(self) -> None:
        # Each pairs its frame's gates' and drains' accesses and its columns'
        # arrows, the first's at both edges and the second's at the bottom;
        # the tracks that join the inputs across both frames, whose vias at
        # A and B on ti and tn have no image in the first frame and those at
        # C and D none in the second, and the rails' landings in the gap,
        # both frames' columns, have none. The other frame's elements
        # aren't reported.
        expansion = _expanded()
        self.assertEqual(
            [(str(s), pairs) for s, pairs, _ in expansion.symmetry],
            [(str(s), n) for s, n in zip(PAIRS_SYMMETRY, (4, 3), strict=True)],
        )
        self.assertEqual(
            sorted(expansion.asymmetric),
            sorted(
                [
                    "via.A.ti has no image (mirror_x 0)",
                    "via.B.tn has no image (mirror_x 0)",
                    "ground.landing has no image (mirror_x 0); "
                    "ground.landing has no image (mirror_x 1)",
                    "ground2.landing has no image (mirror_x 0); "
                    "ground2.landing has no image (mirror_x 1)",
                    "via.C.ti has no image (mirror_x 1)",
                    "via.D.tn has no image (mirror_x 1)",
                ]
            ),
        )

    def test_each_takes_its_centre_from_its_frames_rows(self) -> None:
        # Both frames' rows have inp's and inn's gates, which each
        # declaration renames: the second's centre is its own frame's
        # gates', not the first's, which sort first.
        _, native = _placed()
        expansion = _expanded(native=native)
        rows = {r.declaration.name: {c.name for c in r.contacts} for r in native.rows}
        sources = {
            n.name: n.source for n in expansion.graph.nodes if isinstance(n, Pin)
        }
        abouts = [c.about for c in expansion.graph.correspondences]
        self.assertEqual(len(abouts), 2)
        for about, name in zip(abouts, ("pair1", "pair2"), strict=True):
            with self.subTest(frame=name):
                self.assertTrue(
                    all(sources.get(p, p) in rows[name] for p in about), about
                )

    def test_each_frame_is_drawn_mirrored_about_its_own_axis(self) -> None:
        # The second frame's axis stands right of the first's: each
        # declaration's pairs stand mirrored about their frame's, where the
        # frames are placed (`NativeFrame.offset`), not about x = 0.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native = _placed(pdk)
                expansion = _expanded(native=native)
                drawn = draw(layout, expansion, native)
                layout.finish()
                axes = {f.name: f.offset for f in drawn.native.frames}
                self.assertGreater(axes["pair2"], axes["pair1"])
                points = {n: (x, y) for n, x, y in drawn.lowered.points}
                for correspondence, name in zip(
                    expansion.graph.correspondences, ("pair1", "pair2"), strict=True
                ):
                    # Its accesses' vias and its arrows' boundaries.
                    for a, b in correspondence.pairs:
                        (xa, ya), (xb, yb) = points[a], points[b]
                        self.assertEqual((xa + xb, ya), (2 * axes[name], yb), (a, b))


def _grouped(pdk: pdks.Pdk) -> Block:
    """M1 and M2 a common-centroid pair, and M3 in no group."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    for name, d in (("M1", "o1"), ("M2", "o2"), ("M3", "o3")):
        netlist.add(name, device, d=d, g="i", s="vss", b="vss")
    netlist.add_intents(CommonCentroid(members=("M1", "M2")))
    nets = ("o1", "o2", "o3", "i")
    return netlist.build("grouped", [*(inout(net) for net in nets), ground("vss")])


# Two frames, the second's rows a, b and c, which hold M1 and M2's places
# in unequal shares, mirror images top to bottom, above its tap; the
# first's, M3 above its tap; the third line, where the first frame has no
# row, named l2.
_GROUPED = """
o, a      [          ]   [          ]
vss1, b   [── vss ───]   [          ]
l2, c                    [          ]
, vss2                   [── vss ───]
"""


class GapsTest(unittest.TestCase):
    def _checked(self, symmetry: Sequence[Symmetry]) -> None:
        """Check the second frame's group against the gaps that the
        lowering derives, under ``symmetry``, as if the picture drew points
        that each declaration pairs."""
        loaded = pdks.load("gf180mcuD")
        layout = Layout(_grouped(loaded), loaded)
        native = layout.place_frames(
            frame("other", row("M3", name="o", sd="down"), tap("vss", name="vss1")),
            frame(
                "group",
                row("M1", name="a", sd="down"),
                row("M2 M2", name="b", sd="up"),
                row("M1", name="c", sd="down"),
                tap("vss", name="vss2"),
            ),
            align="top",
        )
        expansion = expand(parse(_GROUPED), native, name="grouped", symmetry=symmetry)
        expansion = replace(
            expansion, symmetry=tuple((d, 1, own) for d, _, own in expansion.symmetry)
        )
        _check_mirrored_rows(layout, expansion, native)

    def test_a_declaration_within_a_frame_pairs_its_rows_gaps(self) -> None:
        # The gap a to b moves M1's centroid against M2's by half its
        # change, and its image, b to c, as much back.
        self._checked([mirror_y(a="c", frame="group")])

    def test_another_frames_declaration_pairs_none_of_them(self) -> None:
        # The first frame's declaration over the first three lines turns
        # them about the second, where the group's rows a and c are each
        # other's images, but holds its own frame's rows only.
        with self.assertRaisesRegex(
            PictureError, re.escape("derives the gaps a to b, b to c, which")
        ):
            self._checked([mirror_y(within=("o", "l2"), frame="other")])


if __name__ == "__main__":
    unittest.main()
