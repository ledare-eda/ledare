"""The Miller OTA's pictures, its layout (miller_ota_layout.py), are kept
formatted, its pins reach the edges that they are drawn to, the frames
stand as far apart as the parameters state, the bottom rails stand level,
the layout refuses what a PDK's picture isn't drawn for, and draws other
sizes; and on sky130A the rows draw it with every diffusion within 6 um of
its taps. The tests of Ledare that use these pictures are in
ic/framework_tests (miller_ota_picture_test.py)."""

from __future__ import annotations

import textwrap
import unittest

from google.protobuf import text_format

from ic.blocks.miller_ota import miller_ota_parameters
from ic.blocks.miller_ota.miller_ota import miller_ota
from ic.blocks.miller_ota.miller_ota_layout import (
    ROUTING_GF180MCUD,
    ROUTING_SKY130A,
    draw_miller_ota,
    miller_ota_layout,
)
from ic.blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.layout.signoff import tap_distance
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2
from ic.ledare.units import length_nm

PDKS = miller_ota_parameters.PROCESSES


def params(pdk: str, extra: str = "") -> MillerOtaParameters:
    p = miller_ota_parameters.parameters(pdk)
    # Over the file's, as a sweep's variant is.
    text_format.Merge(extra, p)
    return p


class MillerOtaLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (ROUTING_GF180MCUD, ROUTING_SKY130A):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

    def test_pins_reach_their_edges(self) -> None:
        # The inputs and ibias from the rows to the top edge, where the
        # schematic joins them, inn's left of the core's axis and inp's its
        # mirror image, ibias's on the axis (and on gf180mcuD the second
        # stage's too); out, vdd and vss straps over the cell's height,
        # vdd's and vss's a pair each side of the core's axis (and on
        # gf180mcuD one each beside the second stage), out's the second
        # stage's on gf180mcuD and a pair either side of the axis on
        # sky130A, where the second stage is the core's rows. All m3.
        for pdk, straps in (
            ("gf180mcuD", {"out": 1, "vdd": 3, "vss": 3}),
            ("sky130A", {"out": 2, "vdd": 2, "vss": 2}),
        ):
            with self.subTest(pdk=pdk):
                cell = miller_ota_layout.draw(params(pdk), pdks.load(pdk)).cell
                box = cell.bbox
                self.assertEqual({pin.layer for pin in cell.pins}, {"m3"})
                for pin in cell.pins:
                    reaches = (pin.rect.y0 == box.y0, pin.rect.y1 == box.y1)
                    if pin.net in straps:
                        self.assertEqual(reaches, (True, True), pin)
                    else:
                        self.assertEqual(reaches, (False, True), pin)
                counted = {
                    net: sum(pin.net == net for pin in cell.pins) for net in straps
                }
                self.assertEqual(counted, straps)
                x = {pin.net: pin.rect.cx for pin in cell.pins if pin.net[:2] == "in"}
                self.assertLess(x["inn"], 0)
                self.assertEqual(x["inp"], -x["inn"])
                ibias = sorted(p.rect.cx for p in cell.pins if p.net == "ibias")
                self.assertEqual(ibias[0], 0)
                self.assertEqual(len(ibias), 2 if pdk == "gf180mcuD" else 1)

    def test_the_frames_stand_as_far_apart_as_stated(self) -> None:
        # On gf180mcuD the second stage at least stage_gap from the core,
        # between their rows' envelopes, and its well 5 um from the core's;
        # stated wider, further apart. compensation_gap sets the least
        # between the compensation and the rows beside it on either PDK.
        pdk = pdks.load("gf180mcuD")
        for extra, least in (
            ("", 5860),
            ("stage_gap { um: 7 }", 7000),
        ):
            with self.subTest(extra=extra):
                p = params("gf180mcuD", extra)
                layout = Layout(miller_ota(p, pdk), pdk)
                native = draw_miller_ota(p, layout).native
                core, second, compensation = native.frames
                self.assertEqual(second.envelope.x0 - core.envelope.x1, least)
                wells = sorted(
                    (s.rect for s in native.shapes if s.layer == "nwell"),
                    key=lambda r: r.x0,
                )
                self.assertEqual(wells[1].x0 - wells[0].x1, least - 860)
        for pdk_name, before in (("gf180mcuD", "second"), ("sky130A", "core")):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name, "compensation_gap { um: 9 }")
                layout = Layout(miller_ota(p, pdk), pdk)
                native = draw_miller_ota(p, layout).native
                frames = {f.name: f for f in native.frames}
                self.assertEqual(
                    frames["compensation"].envelope.x0 - frames[before].envelope.x1,
                    9000,
                )

    def test_the_second_stages_current_runs_on_wires_as_wide_as_stated(
        self,
    ) -> None:
        # On gf180mcuD the supplies' and out's straps as wide as wire_width
        # states, and every tap row's rail as tall as rail_width states;
        # out's run onto CC's bottom plate at m5's least, which the plate's
        # window holds, as the width leaves m5 out. sky130A states neither.
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                wide = length_nm(p.wire_width) if p.HasField("wire_width") else None
                tall = length_nm(p.rail_width) if p.HasField("rail_width") else None
                self.assertEqual(
                    (wide is not None, tall is not None),
                    (pdk_name == "gf180mcuD",) * 2,
                )
                layout = Layout(miller_ota(p, pdk), pdk)
                native = draw_miller_ota(p, layout).native
                cell = layout.finish()
                tech = layout.tech
                straps = {
                    pin.rect.width
                    for pin in cell.pins
                    if pin.net in ("out", "vdd", "vss")
                }
                self.assertEqual(straps, {wide or tech.width("m3")})
                rails = {
                    r.declaration.name: r.rail.shape.rect.height
                    for r in native.rows
                    if r.rail is not None and r.declaration.name != "rz"
                }
                if tall is None:
                    self.assertEqual(dict(native.rail_widths), {})
                else:
                    self.assertEqual(set(rails.values()), {tall})
                    self.assertEqual(dict(native.rail_widths), rails)
                    m5 = [
                        s.rect
                        for s in cell.shapes
                        if s.layer == "m5" and s.net == "out"
                    ]
                    self.assertTrue(m5)
                    self.assertEqual(
                        min(min(r.width, r.height) for r in m5), tech.width("m5")
                    )

    def test_the_bottom_rails_stand_level(self) -> None:
        # vss runs along one line from the core's ground rail to the
        # resistor's tap's, on gf180mcuD by the second stage's: the frames
        # align at the rails' middles, drawn as placed, the lowering having
        # widened the rows. On gf180mcuD the second stage's top rail stands
        # above the core's, as the picture draws vdd's step (G) up from the
        # one to the other.
        for pdk_name, level in (
            ("gf180mcuD", ("ground", "ground2", "rz")),
            ("sky130A", ("ground", "rz")),
        ):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                layout = Layout(miller_ota(p, pdk), pdk)
                native = draw_miller_ota(p, layout).native
                rails = {
                    r.declaration.name: native.pins[r.rail.name].rect
                    for r in native.rows
                    if r.rail is not None
                }
                self.assertEqual(
                    {rails[name].cy for name in level}, {rails["ground"].cy}
                )
                if pdk_name == "gf180mcuD":
                    self.assertGreater(rails["well2"].cy, rails["top"].cy)

    def test_refuses_what_the_picture_isnt_drawn_for(self) -> None:
        # sky130A's picture draws the second stage in the core's rows, so a
        # gap between a core and a second stage is refused by name before
        # anything is placed.
        pdk = pdks.load("sky130A")
        p = params("sky130A", "stage_gap { um: 5 }")
        layout = Layout(miller_ota(p, pdk), pdk)
        with self.assertRaisesRegex(LayoutError, "stage_gap is the gap between"):
            draw_miller_ota(p, layout)
        self.assertFalse(layout.cell.shapes)

    def test_draws_other_sizes(self) -> None:
        # The input pair's fingers doubled, or the pair twice as long, which
        # widen its row and the core, and on gf180mcuD the driver's fingers
        # doubled, move contacts, rows and frames, which the lowering places
        # the routing on; draw() finishes the cell, checking opens, shorts
        # and every device's terminals.
        for pdk_name, extra in (
            ("gf180mcuD", "input { fingers: 16 }"),
            ("gf180mcuD", "input { l { um: 1 } }"),
            ("gf180mcuD", "driver { fingers: 24 }"),
            ("sky130A", "input { fingers: 16 }"),
            ("sky130A", "input { l { um: 1 } }"),
        ):
            with self.subTest(pdk=pdk_name, extra=extra):
                cell = miller_ota_layout.draw(
                    params(pdk_name, extra), pdks.load(pdk_name)
                ).cell
                self.assertGreater(cell.bbox.width, 0)

    def test_sky130A_draws_every_diffusion_within_6_um_of_its_taps(self) -> None:
        # sky130A holds its blocks to 6 um, SkyWater's tap distance where the
        # chip doesn't mark them low tap density (proposals/signoff.md,
        # decision 4), which its descriptor gives from step 5c of that
        # proposal, and the sign-off test then holds the cell to; until
        # then it gives Magic's 15 um. So this draws the layout with a copy
        # of the descriptor at 6 um, as the rows and the lowering will hold
        # it then, and measures the cell as the sign-off check will: the
        # same cell as at 15 um, so that 5c moves nothing, and every
        # diffusion within 6 um, the tail's by the well tap below it.
        pdk = pdks.load("sky130A")
        six = pdk_pb2.Pdk()
        six.CopyFrom(pdk.descriptor)
        for rule in six.signoff.tap_distance.limits.rules:
            for step in rule.steps:
                step.distance_nm = 6000
        at_six = pdks.Pdk(six)
        drawn = miller_ota_layout.draw(params("sky130A"), at_six)
        self.assertEqual(
            drawn.cell.fingerprint(),
            miller_ota_layout.draw(params("sky130A"), pdk).cell.fingerprint(),
        )
        found = tap_distance.findings(drawn.cell, drawn.schematic.package, Tech(at_six))
        self.assertTrue(found)
        for finding in found:
            with self.subTest(item=finding.item):
                self.assertEqual(finding.limit, 6)
                self.assertLessEqual(
                    finding.value,
                    6,
                    f"{finding.item}'s diffusion is {finding.value:.3f} um from "
                    f"its taps at ({finding.x_um:g}, {finding.y_um:g}) um",
                )


if __name__ == "__main__":
    unittest.main()
