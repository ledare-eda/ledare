"""A point that is its own image under a symmetry declaration, on its axis
or at a half turn's centre, is held there, at the gaps that the rows take
or that a layout states; an end at nothing there isn't, as only another
image holds an end (pictures.md, "Symmetry")."""

from __future__ import annotations

import unittest
from collections.abc import Sequence

from ledare import units
from ledare.layout.layout import Gap, Layout, NativeRows, auto, no_end_pads, row, tap
from ledare.layout.routing.pictures import (
    PictureError,
    Symmetry,
    draw,
    expand,
    half_turn,
    mirror_x,
    parse,
)
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import Block, Netlist, ground, inout

_PDKS = ("gf180mcuD", "sky130A")

# A mirrored row, M3 M1 | M2 M4, below a tap row, whose outer
# transistors' gates are one net, c, its own image: their contacts, either
# side of the axis, join on a track in the channel between the rows, from
# which c's column on the axis, T, rises over the tap's rail to the top
# edge. The inner pair's gates, i1 and i2, each other's images, give the
# declaration its centre. Nothing but the declaration puts T on the axis:
# the track's wire is as long wherever T's via stands on it, and so is the
# column; without it, the solve's tie-break put T 5 nm right of the left
# gate's via, 2.395 um left of the axis on gf180mcuD and 1.285 um on
# sky130A, whatever the gap between the rows (the StrongARM's clock column,
# whose place the gaps moved, is a block's: framework_tests).
PICTURE = """
                         T
top                      ↑
                         ║@c
vss     [────────────────║─── vss ────────]
        c.g↑ •━━━━━━━━━━━•━━━━━━━━━━━• c.g↑
             i1.g↑ •           • i2.g↑
pair    [                                 ]  # M3 M1 | M2 M4
"""

MIRROR = mirror_x(i1="i2", center="T")

# The track's line named, for a half turn of it alone about T's via, whose
# centre across the columns the inner gates give.
TURNED = PICTURE.replace("        c.g↑ •", "mid     c.g↑ •")
TURN = half_turn(center="T", within=("mid", "mid"), about=("pair.i1.g", "pair.i2.g"))


def _block(pdk: pdks.Pdk) -> Block:
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="o1", g="i1", s="t", b="vss")
    netlist.add("M2", device, d="o2", g="i2", s="t", b="vss")
    netlist.add("M3", device, d="o1", g="c", s="t", b="vss")
    netlist.add("M4", device, d="o2", g="c", s="t", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")), Symmetric(("M3", "M4")))
    nets = ("o1", "o2", "i1", "i2", "c", "t")
    return netlist.build("axis", [*(inout(net) for net in nets), ground("vss")])


def _placed(pdk_name: str, gap: Gap = auto) -> tuple[Layout, NativeRows]:
    pdk = pdks.load(pdk_name)
    layout = Layout(_block(pdk), pdk)
    # The rooms of the end pads move what the test measures, which
    # is not their subject (decisions/authored_routing.md, "The
    # lowering keeps the room of the end pad ...").
    layout.state(no_end_pads(why="the test's subject isn't the rooms"))
    native = layout.place_rows(
        tap("vss", name="vss"), row("M3 M1 | M2 M4", name="pair", sd="down"), gaps=[gap]
    )
    return layout, native


def _drawn(
    pdk_name: str, gap: Gap, text: str = PICTURE, symmetry: Symmetry = MIRROR
) -> tuple[dict[str, int], int]:
    """Each point's x, as the picture draws it on rows ``gap`` apart, and
    the gap between the rows as drawn."""
    layout, native = _placed(pdk_name, gap)
    expansion = expand(parse(text), native, name="axis", symmetry=[symmetry])
    drawn = draw(layout, expansion, native)
    placed = layout.native_rows
    assert placed is not None
    upper, lower = placed.rows
    return (
        {n: x for n, x, _ in drawn.lowered.points},
        upper.envelope.y0 - lower.envelope.y1,
    )


class AxisTest(unittest.TestCase):
    def test_a_column_on_the_axis_stands_on_it(self) -> None:
        # T's via on the track and its arrow at the top edge, at the rows'
        # least gap (auto) and three wider ones, pinned: T stands on the
        # axis at each, where the gates' vias are each other's images. The
        # narrowest pinned gap holds c's track above the inner gates' vias
        # at the space that the layout draws two nets' m2 apart
        # (`Tech.drawn_space`): on gf180mcuD, 1 um left it 0.04 um short.
        gaps: Sequence[Gap] = (auto, 1100, 1500, 2000)
        for pdk_name in _PDKS:
            drawn_gaps: list[int] = []
            for gap in gaps:
                x, between = _drawn(pdk_name, gap)
                drawn_gaps.append(between)
                with self.subTest(pdk=pdk_name, gap=gap):
                    self.assertEqual(x["via.T.vss+1"], 0)
                    self.assertEqual(x["edge.T.top"], 0)
                    self.assertEqual(
                        x["pair.c.gate.access.via"], -x["pair.c.gate.access.2.via"]
                    )
            with self.subTest(pdk=pdk_name):
                self.assertEqual(len(set(drawn_gaps)), len(gaps), drawn_gaps)

    def test_explain_counts_the_points_on_the_axis(self) -> None:
        # The gates' vias, a pair each, and T's via and arrow, each its own
        # image, which the declaration holds on its axis.
        _, native = _placed("gf180mcuD")
        expansion = expand(parse(PICTURE), native, name="axis", symmetry=[MIRROR])
        self.assertEqual([n[1:] for n in expansion.symmetry], [(2, 2)])
        self.assertIn(
            '\n  mirror_x 0, 2 pairs and 2 points on its axis: mirror_x(i1="i2", '
            'center="T")\n',
            expansion.explain("gf180mcuD"),
        )

    def test_a_point_at_a_half_turns_centre_stands_there(self) -> None:
        # The track's line turned half a turn about T's via: the outer
        # gates' vias are each other's images, and T's via its own, which
        # the half turn holds at its centre, across the columns between the
        # inner gates.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                _, native = _placed(pdk_name)
                expansion = expand(parse(TURNED), native, name="axis", symmetry=[TURN])
                (turn,) = expansion.graph.correspondences
                self.assertIn(("via.T.mid", "via.T.mid"), turn.pairs)
                self.assertEqual([n[1:] for n in expansion.symmetry], [(1, 1)])
                self.assertIn(
                    "half_turn 0, 1 pair and 1 point at its centre: ",
                    expansion.explain(pdk_name),
                )
                x, _ = _drawn(pdk_name, auto, TURNED, TURN)
                self.assertEqual(x["via.T.mid"], 0)

    def test_an_end_at_nothing_on_the_axis_is_held_by_nothing(self) -> None:
        # T's column ending at nothing at its top rather than at the edge:
        # it is its own image, which holds no end, as the lowering draws an
        # end towards another image; so the picture is refused, as before
        # points on the axis were held, rather than its end held there.
        ending = PICTURE.replace(
            "top                      ↑", "top                      ◦"
        )
        ending = ending.replace("║@c", "║")
        _, native = _placed("gf180mcuD")
        with self.assertRaisesRegex(
            PictureError,
            r"line 1, column 26: ◦: a run ending at nothing needs a mirror image "
            r".*\(mirror_x 0: on the axis, its own image, which holds nothing\)$",
        ):
            expand(parse(ending), native, name="axis", symmetry=[MIRROR])


if __name__ == "__main__":
    unittest.main()
