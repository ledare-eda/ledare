"""The StrongARM's picture is kept formatted, symmetric but for the outputs'
steps and trunks' vias in their crossing and the clock's via under the
tail's column, drawable, refuses the parameters' choices that it doesn't
draw, and keeps its routing through every edit that the edit tools
accept, on both PDKs, but for the edits that change what its symmetry
check finds, which it pins.

The picture is the block's default layout, so DRC, LVS and the
parasitic-symmetry check are the block's own (:strongarm_<pdk>_drc,
:strongarm_<pdk>_lvs and :strongarm_<pdk>_symmetry).
"""

import textwrap
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.strongarm import strongarm_picture
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.blocks.strongarm.strongarm_picture import (
    ROUTING,
    SYMMETRY,
    draw_strongarm_picture,
    place_strongarm,
    routing,
    undrawn,
)
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    expand,
    mirror_x,
    parse,
)
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
)
from ic.ledare.pdk import pdk as pdks


def params(name: str) -> StrongArmParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/strongarm/params/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), StrongArmParams)


def with_choice(p: StrongArmParams, field: str, value: str) -> StrongArmParams:
    """`p` with the enum `field` set to `value`, as a sweep's variant sets it."""
    changed = StrongArmParams()
    changed.CopyFrom(p)
    descriptor = changed.DESCRIPTOR
    assert descriptor is not None
    enum = descriptor.fields_by_name[field].enum_type
    assert enum is not None
    setattr(changed, field, enum.values_by_name[value].number)
    return changed


# How many edits the tools accept on the picture, and what they do, alike on
# both PDKs. The symmetry check finds otherwise after these:
# - a column inserted or deleted between two named columns on one side of
#   the axis (between G and N, P and H, H and D, D and J, or I and C): it
#   moves the named pairs outside it and not those inside, so their centres
#   disagree;
# - a column inserted between N and P, which every named pair straddles:
#   the axis moves half a column off T, and the elements on it (the tail's
#   column, the clock's vias and its arrow) lose their images;
# - a column inserted inside the outer columns, between the vdd rail and
#   the via at either end of it (11 or 132): the rail grows up to the via,
#   and the outer columns and the rail's landings lose their images;
# - every move and swap of columns that the tools accept, each of which
#   moves a column off its image, with its edge arrow: N or P a place to
#   either side, column 115 a place right (its image, 27, can't move: the
#   kept form puts vdd.sd in that column on line 12), two columns on one
#   side swapped, and I and J, the input gates' columns, swapped, which
#   trades their pairs.
# A rail cell beside N's or P's column across the vdd rail (46, 96) may be
# deleted, as one between two named columns on one side.
# A line inserted at 4 or 14 adds an order between two columns that then
# face each other, which the orders before imply only where a column stands
# at its ends.
# The kept form writes each label's arrow against its word, so the words'
# columns differ from the spaced form's; between N and P the tools refuse
# the column edits that would change which labels and elements overlap from
# one line to another, such as the latch's outp.g label over its outn
# drain's landing. The crossing on three levels changes no verdict of the
# two tracks' edits: its six new lines add four accepted edits, each
# keeping the routing. The line of the edge pins' arrows adds one, a line
# inserted below it, which keeps the routing too.
# Two swaps change the routing, as the picture says they would: 17>33 and
# 109>125 change what stands between the vdd row and the via at line 19 of
# the outer column (11, 131), which then faces the row, and the expansion
# orders it below the row on every layer. Before the swap, orders on some
# layers alone put it below the row, which keeps its pads on other layers
# unordered against the row: the lowering is told more after the swap.
EDITS = """
ROUTING
  ROUTING: 36 same, 48 symmetry
    moves and swaps: 24 symmetry, 2 changed
    symmetry: insert_columns 11 25-29 43-47 68-71 96-109 115-125 132, delete_columns 25 43 45 46 96 97 116, move_column 47>(46 49) 95>(94 97) 115>(117), swap_columns 17>125 27>29 29>33 29>35 33>35 50>51 50>54 50>58 51>54 54>58 84>88 84>92 88>91 88>92 91>92 107>109 107>113 109>113 113>115
    changed: swap_columns 17>33 109>125 (orders lost 0, gained 1)
    tolerated: insert_lines 4: wire.P.top-upper left of wire.B+1.above-below
    tolerated: insert_lines 14: wire.T.top-pmos+3 left of wire.P.pmos+1-drain
"""


class StrongArmPictureTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

    def test_only_the_crossing_and_the_clocks_via_are_asymmetric(self) -> None:
        # The outputs cross on three levels: each steps from the middle one,
        # outp up and outn down, and joins its trunk on its own, so the
        # steps' bends and the trunks' vias are reported. The tail's gate
        # is on the axis, under the tail's m3 column, so the clock's via is
        # drawn beside it.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(strongarm(params(pdk.name), pdk), pdk)
        expansion = expand(
            parse(ROUTING),
            place_strongarm(layout),
            name="strongarm",
            symmetry=[SYMMETRY],
        )
        self.assertEqual(
            expansion.asymmetric,
            (
                "bend.G+3.upper has no image",
                "via.P.upper has no image",
                "bend.G+3.mid is drawn unlike its image bend.P+3.mid",
                "via.N.lower has no image",
                "bend.P+3.lower has no image",
                "tail.clk.gate.access.via has no image",
            ),
        )

    def test_explain_gives_the_declaration_as_written(self) -> None:
        # The dotted nets are in the mapping, as no keyword can name them.
        pdk = pdks.load("gf180mcuD")
        native = place_strongarm(Layout(strongarm(params(pdk.name), pdk), pdk))
        expansion = expand(routing(), native, name="strongarm", symmetry=[SYMMETRY])
        self.assertIn(
            "\nSymmetry:\n"
            '  mirror_x 0, 24 pairs: mirror_x({"M1.d": "M10.d"}, inp="inn", '
            'outp="outn", A="B", I="J", C="D", G="H", N="P")\n',
            expansion.explain(),
        )

    def test_draws_on_both_pdks(self) -> None:
        # The orders draw() completes from the lowering's proof, by PDK: the
        # pair's internal-node collector below the clock's column C, the
        # input's gate below C's foot, the internal node's column's top
        # below vdd's landing on the rail's left end, and G's via on the
        # crossing's middle track left of outp's step, on both; on
        # gf180mcuD the latch's gate below the PMOS row's on the left; on
        # sky130A the latch's outn drain below its source; and outn's trunk's
        # foot below the latch's source, on both. Last, on both, C's foot
        # below outn's trunk's foot: two m2 to m3 vias that the expansion
        # orders on m2, where they face, whose m3 pads the proof needs apart
        # too. Each order is on the layer that the proof names (the input's
        # gate's, on via2 and the metals around it), so on sky130A the
        # latch's outn drain's order on m2 doesn't keep the trunk's foot clear
        # too. On gf180mcuD the clock's jog meets the collector's first via.
        jog = ("bottom_to_top", ("pair.M1.d.sd.collect.via0", "via.C.jog"))
        clock_jog = ("bottom_to_top", ("pair.M1.d.sd.collect.via1", "via.C.jog"))
        feet = ("bottom_to_top", ("via.C.jog", "via.N.drain"))
        clock_inputs = ("bottom_to_top", ("pair.inp.gate.access.via", "via.C.clock"))
        landing = ("bottom_to_top", ("via.A.pmos+1", "vdd.landing"))
        step = ("left_to_right", ("via.G.mid", "wire.G+3.upper-mid"))
        completed = {
            "gf180mcuD": [
                jog,
                (
                    "bottom_to_top",
                    ("latch.outp.gate.access.via", "pmos.outp.gate.access.via"),
                ),
                ("bottom_to_top", ("via.N.drain", "latch.M1.d.sd.access.via")),
                clock_inputs,
                landing,
                step,
                feet,
            ],
            "sky130A": [
                clock_jog,
                (
                    "bottom_to_top",
                    ("latch.outn.sd.access.via", "latch.M1.d.sd.access.via"),
                ),
                ("bottom_to_top", ("via.N.drain", "latch.M1.d.sd.access.via")),
                clock_inputs,
                landing,
                step,
                feet,
            ],
        }
        for pdk_name, orders in completed.items():
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(strongarm(params(pdk_name), pdk), pdk)
                drawn = draw_strongarm_picture(params(pdk_name), layout)
                self.assertEqual(
                    [(o.direction, o.items) for o in drawn.completed], orders
                )
                # On the layer of the proof's two shapes; a cut with the
                # metals around it.
                layers = {o.items: o.layers for o in drawn.completed}
                self.assertEqual(layers[clock_inputs[1]], ("via2", "m2", "m3"))
                self.assertEqual(layers[feet[1]], ("m3",))
                self.assertEqual(layers[step[1]], ("m2",))
                self.assertEqual(
                    {p.net for p in layout.cell.pins},
                    {"inp", "inn", "outp", "outn", "clk", "vdd", "vss"},
                )
                # A port a parent joins at an edge has one pin, reaching it.
                box = layout.cell.bbox
                for net, edge in layout.schematic.edges.items():
                    (pin,) = [p for p in layout.cell.pins if p.net == net]
                    reach = (
                        pin.rect.y1 == box.y1
                        if edge == "top"
                        else (pin.rect.y0 == box.y0)
                    )
                    self.assertTrue(reach, (net, edge))

    def test_about_names_a_dotted_net(self) -> None:
        pdk = pdks.load("gf180mcuD")
        native = place_strongarm(Layout(strongarm(params(pdk.name), pdk), pdk))
        stated = mirror_x(
            {"M1.d": "M10.d"},
            inp="inn",
            outp="outn",
            A="B",
            I="J",
            C="D",
            G="H",
            N="P",
            about=("pair.M1.d.sd", "pair.M10.d.sd"),
        )
        expansion = expand(parse(ROUTING), native, name="strongarm", symmetry=[stated])
        self.assertTrue(expansion.graph.correspondences)
        with self.assertRaisesRegex(PictureError, "renamed twice: inp"):
            mirror_x({"inp": "inn"}, inp="inn")

    def test_refuses_the_choices_that_it_does_not_draw(self) -> None:
        # The parameter files' own choices and unset ones are the picture's;
        # each other one is refused, by name, so that a sweep over it fails
        # rather than drawing the same picture for each variant.
        common = [
            ("input_pair", "CROSS_COUPLED_QUAD"),
            ("input_pair_columns", "CLEAR"),
            ("outputs_reach", "FULL"),
            ("outputs_reach", "BOTTOM"),
            ("inputs_reach", "FULL"),
            ("inputs_reach", "TOP"),
            ("outputs_pins", "BOTH"),
        ]
        other_crossing = {"gf180mcuD": "FOUR_TRACKS", "sky130A": "TWO_TRACKS"}
        for pdk_name, crossing in other_crossing.items():
            pdk = pdks.load(pdk_name)
            files = params(pdk_name)
            self.assertEqual(undrawn(files, pdk_name), [])
            self.assertEqual(undrawn(StrongArmParams(), pdk_name), [])
            for field, value in [*common, ("outputs_crossing", crossing)]:
                with self.subTest(pdk=pdk_name, field=field, value=value):
                    p = with_choice(files, field, value)
                    layout = Layout(strongarm(p, pdk), pdk)
                    with self.assertRaisesRegex(
                        LayoutError, f"doesn't draw {field}: {value}: .*--layout="
                    ):
                        draw_strongarm_picture(p, layout)

    def test_accepted_edits_keep_the_routing(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                self.edits_keep_the_routing(pdk_name)

    def edits_keep_the_routing(self, pdk_name: str) -> None:
        pdk = pdks.load(pdk_name)
        native = place_strongarm(Layout(strongarm(params(pdk.name), pdk), pdk))

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="strongarm", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            strongarm_picture,
            [(Composition(("ROUTING",)), routing())],
            expanded,
            symmetry=[SYMMETRY],
            expected=EDITS,
        )


if __name__ == "__main__":
    unittest.main()
