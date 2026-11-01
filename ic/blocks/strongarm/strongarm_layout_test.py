"""The StrongARM's layout's two pictures, tested together, as the four
tracks' picture, and so its tests, are the three levels' but for the
crossing: the layout draws the three levels (ROUTING), or the four tracks
(FOUR_TRACKS) where the parameters choose them (`output_crossing`). The
three levels' picture is kept formatted, draws a pin of each port, its
inputs' where the parameters state, and its rails to its left and right
edges, keeps its clock from its outputs, and can't keep its pair clear of
the clock. The four tracks' picture is kept formatted, draws what the three
levels' does but for the crossing, and is what the layout draws where the
parameters choose it.

The three levels are the block's layout, and the four tracks the variant
strongarm_four_tracks's, so each one's checks are its target's own: DRC,
LVS, the sign-off checks, the matching and parasitic-symmetry tests and its
golden (:strongarm_<pdk>_drc, :strongarm_four_tracks_<pdk>_drc, ...). The
tests of Ledare that use these pictures are in ic/framework_tests.
"""

import textwrap
import unittest
from collections.abc import Sequence

from ic.blocks.strongarm import strongarm_parameters
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_layout import (
    FOUR_TRACKS,
    ROUTING,
    SYMMETRY,
    TAIL,
    TECHNIQUES,
    draw_four_tracks,
    draw_strongarm,
    place_strongarm,
    routing,
    strongarm_layout,
)
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare import units
from ic.ledare.layout.layout import Layout, LayoutError, parameters_single_cuts
from ic.ledare.layout.routing.pictures import (
    PictureError,
    clear,
    expand,
    parse,
)
from ic.ledare.pdk import pdk as pdks
from tools.python import sharded_unittest


def params(name: str) -> StrongArmParameters:
    return strongarm_parameters.parameters(name)


class StrongArmLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (ROUTING, TAIL):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

    def test_draws_the_pins_where_stated_and_the_rails_to_the_edges(self) -> None:
        for pdk_name in strongarm_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                layout = Layout(strongarm(p, pdk), pdk)
                draw_strongarm(p, layout)
                cell = layout.finish()
                box = cell.bbox
                stated = {pin.port: units.length_nm(pin.at) for pin in p.pins}
                for port in ("inp", "inn"):
                    (pin,) = [q for q in cell.pins if q.net == port]
                    self.assertEqual(pin.rect.x0 + pin.rect.x1, 2 * stated[port])
                    self.assertEqual(pin.rect.y0, box.y0)
                # Each supply's pins are its rail's ends, at the left and
                # right edges.
                for net in ("vdd", "vss"):
                    left, right = sorted(
                        (q.rect for q in cell.pins if q.net == net),
                        key=lambda r: r.x0,
                    )
                    self.assertEqual((left.x0, right.x1), (box.x0, box.x1))
                    self.assertEqual((left.y0, left.y1), (right.y0, right.y1))
                self.assertEqual(layout.abutting, {"top", "bottom", "left", "right"})
                # Every port's pins; one a parent joins at an edge has one,
                # reaching it.
                self.assertEqual(
                    {q.net for q in cell.pins},
                    {"inp", "inn", "outp", "outn", "clk", "vdd", "vss"},
                )
                for net, edge in layout.schematic.edges.items():
                    (pin,) = [q for q in cell.pins if q.net == net]
                    reach = (
                        pin.rect.y1 == box.y1
                        if edge == "top"
                        else pin.rect.y0 == box.y0
                    )
                    self.assertTrue(reach, (net, edge))

    def test_keeps_the_clock_from_the_outputs(self) -> None:
        # In the finished cell, on each layer from m2 up where both are
        # drawn, m2 and m3, twice the layer's least spacing, as TECHNIQUES
        # states (README.md, "The clock kept from the outputs").
        for pdk_name in strongarm_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                layout = Layout(strongarm(p, pdk), pdk)
                draw_strongarm(p, layout)
                cell = layout.finish()
                tech = layout.tech
                for m in ("m2", "m3"):
                    gap = min(
                        max(
                            s.rect.x0 - f.rect.x1,
                            f.rect.x0 - s.rect.x1,
                            s.rect.y0 - f.rect.y1,
                            f.rect.y0 - s.rect.y1,
                        )
                        for f in cell.shapes
                        if f.layer == m and f.net == "clk"
                        for s in cell.shapes
                        if s.layer == m and s.net in ("outp", "outn")
                    )
                    self.assertGreaterEqual(gap, 2 * tech.space(m), m)

    def test_its_clock_over_the_pair_keeps_it_from_stating_it_clear(self) -> None:
        # The clock's columns C and D rise within the pair's brackets, so the
        # picture refuses clear("pair") on both PDKs, though on gf180mcuD
        # they stand between the pair's gates and the drawn cell meets "no
        # unrelated metal" (BUILD.bazel). What expand says is
        # ic/framework_tests's.
        for pdk_name in strongarm_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                native = place_strongarm(Layout(strongarm(params(pdk.name), pdk), pdk))
                with self.assertRaises(PictureError):
                    expand(
                        routing(),
                        native,
                        name="strongarm",
                        symmetry=[SYMMETRY],
                        techniques=[*TECHNIQUES, clear("pair")],
                    )


class FourTracksLayoutTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        # TAIL, drawn over it too, is StrongArmLayoutTest's.
        source = textwrap.dedent(FOUR_TRACKS).strip("\n") + "\n"
        self.assertEqual(parse(FOUR_TRACKS).formatted(), source)

    def test_it_draws_what_the_default_picture_does_but_the_crossing(self) -> None:
        # The two pictures name the same columns, and draw the same pins
        # and everything from the vdd rail down, the tail's column that an
        # overlay draws there included (TAIL, over both): they differ in the
        # lines between the outputs' arrows and the vdd rail, where the
        # outputs cross, on three levels or on four tracks.
        default = ROUTING.split("\n")
        four = FOUR_TRACKS.split("\n")

        def at(lines: Sequence[str], label: str) -> int:
            return next(i for i, line in enumerate(lines) if line.startswith(label))

        # The columns' names; the outputs' and the clock's arrows and ports,
        # whose line the default names top.
        self.assertEqual(four[1], default[1])
        self.assertEqual(four[2:4], [default[2].replace("top", "   ", 1), default[3]])
        # From the vdd rail down.
        self.assertEqual(four[at(four, "vdd") :], default[at(default, "vdd") :])
        # Twenty-two lines and the text's last line break.
        self.assertEqual(len(default) - at(default, "vdd"), 23)

    def test_the_layout_draws_it_where_the_parameters_choose_it(self) -> None:
        # The layout's generator draws the three levels at the parameter
        # files' crossing and the four tracks where `output_crossing`
        # chooses them, as the variant strongarm_four_tracks does, with the
        # nets that it states keep single cuts.
        pdk = pdks.load("sky130A")
        p = params("sky130A")
        self.assertEqual(p.output_crossing, StrongArmParameters.THREE_LEVELS)
        four = StrongArmParameters()
        four.CopyFrom(p)
        four.output_crossing = StrongArmParameters.FOUR_TRACKS
        for chosen, draw in ((p, draw_strongarm), (four, draw_four_tracks)):
            with self.subTest(crossing=chosen.output_crossing):
                layout = Layout(strongarm(chosen, pdk), pdk)
                layout.state(*parameters_single_cuts(chosen))
                draw(chosen, layout)
                self.assertEqual(
                    strongarm_layout.draw(chosen, pdk).cell.shapes,
                    layout.finish().shapes,
                )
        # An open enum reads an unknown number, which the layout refuses.
        setattr(four, "output_crossing", 7)
        with self.assertRaisesRegex(LayoutError, "output_crossing 7 is no crossing"):
            strongarm_layout.draw(four, pdk)


if __name__ == "__main__":
    sharded_unittest.main()
