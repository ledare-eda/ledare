# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests arrays of cuts, the metal around them, and via stacks."""

from __future__ import annotations

import unittest

from google.protobuf import text_format

from ledare.layout.cell import Shape
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech, TechError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2

# Round numbers: cuts 60 nm with 70 nm between them (a pitch of 130),
# enclosed by "m1" by 10 on the sides and 30 at the ends.
_TOY = """
name: "toy"
grid_nm: 5
layout {
  layers { name: "m1" gds { layer: 1 } min_width_nm: 50 min_area_nm2: 20000 }
  layers { name: "m2" gds { layer: 3 } min_width_nm: 150 }
  layers { name: "via1" gds { layer: 2 } }
  cuts { name: "via1" below: "m1" above: "m2" size_nm: 60 space_nm: 70 }
  rules { layer: "m1" other: "via1" enclosure_nm: 10 end_enclosure_nm: 30 }
  rules { layer: "m2" other: "via1" enclosure_nm: 20 }
  metals: ["m1", "m2"]
}
"""


def _toy() -> Tech:
    return Tech(pdk_lib.Pdk(text_format.Parse(_TOY, pdk_pb2.Pdk())))


def _cut(x0: int, y0: int) -> Shape:
    return Shape("via1", Rect(x0, y0, x0 + 60, y0 + 60), "n")


class CutsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tech = _toy()

    def test_count(self) -> None:
        for length, count in (
            (0, 1),
            (59, 1),
            (60, 1),
            (189, 1),
            (190, 2),
            (319, 2),
            (320, 3),
        ):
            with self.subTest(length=length):
                self.assertEqual(primitives.cut_count(self.tech, "via1", length), count)

    def test_array_that_fills_its_region(self) -> None:
        cuts = primitives.cuts(self.tech, "via1", Rect(0, 0, 320, 190), "n")
        self.assertCountEqual(
            cuts, [_cut(x, y) for x in (0, 130, 260) for y in (0, 130)]
        )

    def test_array_is_centred(self) -> None:
        cuts = primitives.cuts(self.tech, "via1", Rect(0, 0, 400, 100), "n")
        self.assertCountEqual(cuts, [_cut(40, 20), _cut(170, 20), _cut(300, 20)])

    def test_array_is_on_the_grid(self) -> None:
        region = Rect(3, 7, 404, 108)
        cuts = primitives.cuts(self.tech, "via1", region, "n")
        self.assertEqual(len(cuts), 3)
        for cut in cuts:
            r = cut.rect
            self.assertEqual([v % 5 for v in (r.x0, r.y0, r.x1, r.y1)], [0, 0, 0, 0], r)
            self.assertTrue(region.contains(r), r)
        box = Rect.bounding(cut.rect for cut in cuts)
        self.assertLessEqual(abs(box.cx - region.cx), 5)
        self.assertLessEqual(abs(box.cy - region.cy), 5)

    def test_a_region_smaller_than_a_cut_gets_one_centred(self) -> None:
        cuts = primitives.cuts(self.tech, "via1", Rect(0, 0, 20, 20), "n")
        self.assertEqual(cuts, [_cut(-20, -20)])

    def test_a_row_of_cuts_and_a_pad_past_64_bits_are_refused(self) -> None:
        """A row of cuts' regions whose length passes 64 bits, and a pad
        grown past them, are refused as the rules refuse a length past
        them, where the crate panicked (!1461's review)."""
        with self.assertRaises(OverflowError):
            primitives.row_regions(self.tech, "m1", "m2", 2**62, "x")
        with self.assertRaises(OverflowError):
            primitives.at_least(self.tech, "m1", Rect(2**63 - 11, 0, 2**63 - 1, 10))

    def test_arrays_past_64_bits_are_refused(self) -> None:
        """A region whose width, or a cut's place in it, passes 64 bits is
        refused as the rules refuse a length past them, where the crate
        panicked."""
        for region in (
            Rect(-(2**63), 0, 2**63 - 1, 100),
            Rect(2**63 - 21, 0, 2**63 - 1, 20),
        ):
            with self.subTest(region=region):
                with self.assertRaises(OverflowError) as raised:
                    primitives.cuts(self.tech, "via1", region, "n")
                self.assertEqual(str(raised.exception), "a length past 64 bits")
        with self.assertRaises(OverflowError):
            primitives.cut_count(self.tech, "via1", 2**63 - 1)


class EncloseTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tech = _toy()
        self.row = [_cut(0, 0), _cut(130, 0), _cut(260, 0)]

    def test_ends_along_the_longer_side(self) -> None:
        self.assertEqual(
            primitives.enclose(self.tech, "m1", self.row), Rect(-30, -10, 350, 70)
        )
        column = [_cut(0, 0), _cut(0, 130)]
        self.assertEqual(
            primitives.enclose(self.tech, "m1", column), Rect(-10, -30, 70, 220)
        )

    def test_ends_where_asked(self) -> None:
        self.assertEqual(
            primitives.enclose(self.tech, "m1", self.row, horizontal=False),
            Rect(-10, -30, 330, 90),
        )

    def test_grows_to_the_minimum_width(self) -> None:
        # 20 around a 60 nm cut is 100; "m2" is at least 150 wide.
        self.assertEqual(
            primitives.enclose(self.tech, "m2", [_cut(0, 0)]), Rect(-45, -45, 105, 105)
        )

    def test_grows_to_the_minimum_area_along_its_length(self) -> None:
        # 120 x 80 is 9600 nm^2, and "m1" needs 20000: 250 x 80.
        pad = primitives.enclose(self.tech, "m1", [_cut(0, 0)], horizontal=True)
        self.assertEqual(pad, Rect(-95, -10, 155, 70))
        pad = primitives.enclose(self.tech, "m1", [_cut(0, 0)], horizontal=False)
        self.assertEqual(pad, Rect(-10, -95, 70, 155))
        self.assertGreaterEqual(pad.area, self.tech.area("m1"))

    def test_without_area(self) -> None:
        pad = primitives.enclose(
            self.tech, "m1", [_cut(0, 0)], horizontal=True, area=False
        )
        self.assertEqual(pad, Rect(-30, -10, 90, 70))

    def test_growth_is_symmetric_and_on_the_grid(self) -> None:
        # 20000 / 80 = 250 is 130 more than 120: 65 on each side.
        for rect in (Rect(0, 0, 3, 3), Rect(0, 0, 120, 80), Rect(5, 5, 26, 71)):
            with self.subTest(rect=rect):
                grown = primitives.at_least(self.tech, "m1", rect)
                self.assertEqual(rect.x0 - grown.x0, grown.x1 - rect.x1)
                self.assertEqual(rect.y0 - grown.y0, grown.y1 - rect.y1)
                self.assertEqual((rect.x0 - grown.x0) % 5, 0)
                self.assertEqual((rect.y0 - grown.y0) % 5, 0)
                self.assertGreaterEqual(min(grown.width, grown.height), 50)
                self.assertGreaterEqual(grown.area, 20000)


class ViaTest(unittest.TestCase):
    """Via stacks on the real PDKs."""

    def setUp(self) -> None:
        self.techs = [Tech(pdk_lib.load(name)) for name in ("gf180mcuD", "sky130A")]

    def _check_stack(self, tech: Tech, shapes: list[Shape], x: int, y: int) -> None:
        """Every cut is centred on (x, y), and every pad encloses the cuts
        it joins as the rules say."""
        by_layer: dict[str, list[Rect]] = {}
        for shape in shapes:
            self.assertEqual(shape.net, "n")
            by_layer.setdefault(shape.layer, []).append(shape.rect)
        for layer, rects in by_layer.items():
            self.assertEqual(len(rects), 1, f"{layer}: {rects}")
        for layer, (rect,) in by_layer.items():
            if tech.is_cut(layer):
                size = tech.cut(layer).size_nm
                self.assertEqual(rect, Rect.centered(x, y, size, size), layer)
                for other in tech.connects(layer):
                    if other not in by_layer:
                        continue
                    (pad,) = by_layer[other]
                    enclosure = tech.enclosure(other, layer)
                    left, right = rect.x0 - pad.x0, pad.x1 - rect.x1
                    bottom, top = rect.y0 - pad.y0, pad.y1 - rect.y1
                    message = f"{other} {pad} around {layer} {rect}"
                    self.assertGreaterEqual(
                        min(left, right, bottom, top), enclosure.sides, message
                    )
                    self.assertGreaterEqual(
                        max(min(left, right), min(bottom, top)), enclosure.ends, message
                    )
            else:
                self.assertGreaterEqual(min(rect.width, rect.height), tech.width(layer))

    def test_from_diffusion_up(self) -> None:
        expected = {
            "gf180mcuD": ["contact", "m1", "m2", "via1"],
            "sky130A": ["contact", "li", "m1", "m2", "mcon", "via1"],
        }
        for tech in self.techs:
            with self.subTest(tech.name):
                shapes = primitives.via(tech, "diff", "m2", 1005, -2010, "n")
                # No pad on diffusion: the caller draws it.
                self.assertEqual(sorted(s.layer for s in shapes), expected[tech.name])
                self._check_stack(tech, shapes, 1005, -2010)
                for shape in shapes:
                    if tech.is_conductor(shape.layer):
                        self.assertGreaterEqual(shape.rect.area, tech.area(shape.layer))

    def test_metal_stacks(self) -> None:
        for tech in self.techs:
            for bottom, top in (("m1", "m2"), ("m1", "m3"), ("m2", "m5")):
                with self.subTest(tech.name, bottom=bottom, top=top):
                    shapes = primitives.via(tech, bottom, top, 0, 0, "n")
                    conductors = tech.conductors
                    span = conductors[
                        conductors.index(bottom) : conductors.index(top) + 1
                    ]
                    self.assertEqual(
                        sorted(s.layer for s in shapes if not tech.is_cut(s.layer)),
                        sorted(span),
                    )
                    self._check_stack(tech, shapes, 0, 0)

    def test_pads_run_as_wires_do(self) -> None:
        """Pads are long along y on odd metals and along x on even ones,
        unless asked otherwise."""
        for tech in self.techs:
            with self.subTest(tech.name):
                pads = {
                    s.layer: s.rect
                    for s in primitives.via(tech, "m1", "m2", 0, 0, "n")
                    if not tech.is_cut(s.layer)
                }
                self.assertGreater(pads["m1"].height, pads["m1"].width)
                self.assertGreater(pads["m2"].width, pads["m2"].height)
                turned = {
                    s.layer: s.rect
                    for s in primitives.via(
                        tech, "m1", "m2", 0, 0, "n", horizontal={"m1": True}
                    )
                    if not tech.is_cut(s.layer)
                }
                self.assertEqual(turned["m1"].width, pads["m1"].height)
                self.assertEqual(turned["m2"], pads["m2"])

    def test_landed_pads_skip_the_minimum_area(self) -> None:
        tech = Tech(pdk_lib.load("gf180mcuD"))
        landed = primitives.via(tech, "m1", "m2", 0, 0, "n", landed=("m1",))
        pads = {s.layer: s.rect for s in landed if not tech.is_cut(s.layer)}
        # GF180MCU's "m1" around a via is 260 x 380 nm, under M1.3's area.
        self.assertEqual(pads["m1"], Rect.centered(0, 0, 260, 380))
        self.assertLess(pads["m1"].area, tech.area("m1"))
        self.assertGreaterEqual(pads["m2"].area, tech.area("m2"))
        self._check_stack(tech, landed, 0, 0)

    def test_nothing_between_a_conductor_and_itself(self) -> None:
        for tech in self.techs:
            self.assertEqual(primitives.via(tech, "m2", "m2", 0, 0, "n"), [])

    def test_only_up(self) -> None:
        tech = self.techs[0]
        with self.assertRaisesRegex(TechError, "no way from m3 up to m1"):
            primitives.via(tech, "m3", "m1", 0, 0, "n")

    def test_pad_of_a_cut_in_a_wire(self) -> None:
        for tech in self.techs:
            with self.subTest(tech.name):
                pad = primitives.via_pad(tech, "m2", "via1", horizontal=True)
                enclosure = tech.enclosure("m2", "via1")
                size = tech.cut("via1").size_nm
                self.assertEqual(
                    pad,
                    Rect.centered(
                        0, 0, size + 2 * enclosure.ends, size + 2 * enclosure.sides
                    ),
                )


class MatchedViaTest(unittest.TestCase):
    """A first via above a matched device's metal, whose pads enclose its
    cuts by gf180mcuD's figure, 0.12 um by m1 and by m2 (`around`)."""

    tech = Tech(pdk_lib.load("gf180mcuD"))
    around = {"via1": {"m1": 120, "m2": 120}}

    def test_each_pad_encloses_the_cut_by_the_figure(self) -> None:
        shapes = primitives.via(self.tech, "m1", "m2", 0, 0, "n", around=self.around)
        pads = {s.layer: s.rect for s in shapes if s.layer in ("m1", "m2")}
        square = Rect(-250, -250, 250, 250)
        for layer, pad in pads.items():
            with self.subTest(layer):
                self.assertTrue(pad.contains(square), pad)

    def test_an_array_stands_within_its_region_by_the_figure(self) -> None:
        """At the layers' own enclosure an array stands 60 nm within its
        region, at the figure 120 nm: a 1.02 um region holds two by two
        cuts at the figure, a 0.9 um one a single cut."""
        self.assertEqual(primitives.array_inset(self.tech, "via1", ["m1", "m2"]), 60)
        self.assertEqual(
            primitives.array_inset(
                self.tech, "via1", ["m1", "m2"], self.around["via1"]
            ),
            120,
        )
        for side, count in ((1020, 4), (900, 1)):
            with self.subTest(side=side):
                shapes = primitives.via(
                    self.tech,
                    "m1",
                    "m2",
                    0,
                    0,
                    "n",
                    regions={"via1": Rect.centered(0, 0, side, side)},
                    around=self.around,
                )
                self.assertEqual(sum(s.layer == "via1" for s in shapes), count)


class PdkArraysTest(unittest.TestCase):
    """Arrays of cuts on the PDKs' own rules, where wide wires meet: a
    via's region filled, at the array's pitch where it is large enough
    to keep the larger space of a large array (gf180mcuD's V*.2b), and a
    small array at the cuts' least space."""

    def test_a_via_fills_a_region_with_cuts(self) -> None:
        for pdk, count, pitch in (("gf180mcuD", 16, 620), ("sky130A", 36, 400)):
            with self.subTest(pdk=pdk):
                tech = Tech(pdk_lib.load(pdk))
                region = Rect(-1200, -1200, 1200, 1200)
                shapes = primitives.via(
                    tech, "m2", "m3", 0, 0, "n", regions={"via2": region}
                )
                cuts = [s.rect for s in shapes if s.layer == "via2"]
                self.assertEqual(len(cuts), count)
                xs = sorted({r.x0 for r in cuts})
                self.assertEqual({b - a for a, b in zip(xs, xs[1:])}, {pitch})
                for pad in (s.rect for s in shapes if s.layer in ("m2", "m3")):
                    self.assertTrue(region.contains(pad))
                single = primitives.via(tech, "m2", "m3", 0, 0, "n")
                self.assertEqual(len([s for s in single if s.layer == "via2"]), 1)

    def test_a_small_array_keeps_the_least_space(self) -> None:
        tech = Tech(pdk_lib.load("gf180mcuD"))
        cuts = primitives.cuts(tech, "via2", Rect(0, 0, 1300, 1300), "n")
        # 3 x 3 at V2.2a's 0.26 um: no array of 4 x 4 or more.
        self.assertEqual(len(cuts), 9)
        xs = sorted({c.rect.x0 for c in cuts})
        self.assertEqual({b - a for a, b in zip(xs, xs[1:])}, {520})


if __name__ == "__main__":
    unittest.main()
