"""The StrongARM's two layouts, the default (strongarm_layout.py) and the
alternative (strongarm_four_tracks_layout.py), tested together, as the
alternative's picture, and so its tests, are the default's but for the
crossing. The default's picture is kept formatted, draws a pin of each port,
its inputs' where the parameters state, and its rails to its left and right
edges, keeps its clock from its outputs, and can't keep its pair clear of the
clock. The four tracks' picture, the alternative, is kept formatted and draws
what the default's does but for the crossing. On sky130A the rows draw each
with every diffusion within 6 um of its taps.

The default is the block's layout, so DRC, LVS and the parasitic-symmetry
check are the block's own (:strongarm_<pdk>_drc, :strongarm_<pdk>_lvs and
:strongarm_<pdk>_symmetry), and :strongarm_layout_golden pins what it
draws. The alternative's DRC, LVS and parasitic-symmetry check are
:strongarm_four_tracks_check_test_<pdk>, the matched groups' geometry
:strongarm_four_tracks_matching_test_<pdk>, and what it draws
:strongarm_four_tracks_layout_golden. The tests of Ledare that use these
pictures are in ic/framework_tests.
"""

import textwrap
import unittest
from collections.abc import Sequence

from ic.blocks.strongarm import strongarm_parameters
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_four_tracks_layout import (
    FOUR_TRACKS,
    strongarm_four_tracks_layout,
)
from ic.blocks.strongarm.strongarm_layout import (
    ROUTING,
    SYMMETRY,
    TAIL,
    TECHNIQUES,
    draw_strongarm,
    place_strongarm,
    routing,
    strongarm_layout,
)
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare import units
from ic.ledare.layout.layout import Layout, LayoutGenerator
from ic.ledare.layout.routing.pictures import (
    PictureError,
    clear,
    expand,
    parse,
)
from ic.ledare.layout.signoff import tap_distance
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2
from tools.python import sharded_unittest


def params(name: str) -> StrongArmParameters:
    return strongarm_parameters.parameters(name)


def assert_within_6_um(
    case: unittest.TestCase, generator: LayoutGenerator[StrongArmParameters]
) -> None:
    """`generator`'s sky130A layout, drawn with a copy of the descriptor at
    6 um, is the cell drawn at the descriptor's figure, with every diffusion
    within 6 um of its taps, as the sign-off check measures it.

    sky130A holds its blocks to 6 um, SkyWater's tap distance where the chip
    doesn't mark them low tap density (proposals/signoff.md, decision 4),
    which its descriptor gives from step 5c of that proposal, and the
    sign-off test then holds the cell to; until then it gives Magic's
    15 um. So this draws the layout as the rows and the lowering will hold
    it then, and measures the cell as the sign-off check will: the same cell
    as at 15 um, so that 5c moves nothing, and every diffusion within 6 um."""
    pdk = pdks.load("sky130A")
    six = pdk_pb2.Pdk()
    six.CopyFrom(pdk.descriptor)
    for rule in six.signoff.tap_distance.limits.rules:
        for step in rule.steps:
            step.distance_nm = 6000
    at_six = pdks.Pdk(six)
    drawn = generator.draw(params("sky130A"), at_six)
    case.assertEqual(
        drawn.cell.fingerprint(),
        generator.draw(params("sky130A"), pdk).cell.fingerprint(),
    )
    found = tap_distance.findings(drawn.cell, drawn.schematic.package, Tech(at_six))
    case.assertTrue(found)
    for finding in found:
        with case.subTest(item=finding.item):
            case.assertEqual(finding.limit, 6)
            case.assertLessEqual(
                finding.value,
                6,
                f"{finding.item}'s diffusion is {finding.value:.3f} um from "
                f"its taps at ({finding.x_um:g}, {finding.y_um:g}) um",
            )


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

    def test_sky130A_draws_every_diffusion_within_6_um_of_its_taps(self) -> None:
        # The tap row between the latch and the pair, vss2, holds both
        # (place_strongarm).
        assert_within_6_um(self, strongarm_layout)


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

    def test_sky130A_draws_every_diffusion_within_6_um_of_its_taps(self) -> None:
        # On the default's rows, with its tap rows.
        assert_within_6_um(self, strongarm_four_tracks_layout)


if __name__ == "__main__":
    sharded_unittest.main()
