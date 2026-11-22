"""Tests reading PDKs' layout rules, and checks the rules of every PDK
descriptor for what the layout code needs."""

from __future__ import annotations

import math
import typing
import unittest
from collections.abc import Callable

from google.protobuf import text_format

from drc.resources import configuration
from ledare.layout.tech import (
    NODE_LAYERS,
    RESISTANCES,
    Enclosure,
    Reversing,
    Tech,
    TechError,
)
from ledare.pdk import model_bins, model_bins_pb2, pdk_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.quantity.quantity import value_in
from ledare.signoff import catalogue

# Every PDK descriptor in ledare/pdk.
_PDKS = ("gf180mcuD", "sky130A")

# The layers that layouts use on every PDK (see `Layer` in pdk.proto).
_LAYERS = (
    "contact",
    "diff",
    "m1",
    "m2",
    "m3",
    "m4",
    "m5",
    "nplus",
    "nwell",
    "poly",
    "pplus",
    "tap",
    "via1",
    "via2",
    "via3",
    "via4",
)

# Rules that mos.py, rows/ and layout.py look up by name, besides the
# width and space of every conductor and the enclosure of every cut by the
# layers it joins, which are checked for all of them: implants and wells
# around transistors and taps, and the poly of gates.
_ENCLOSURES = (
    ("nplus", "diff"),
    ("nplus", "tap"),
    ("nwell", "diff"),
    ("nwell", "tap"),
    ("pplus", "diff"),
    ("pplus", "tap"),
)
_SPACES = (("nwell", "diff"), ("nwell", "tap"), ("poly", "diff"))
_EXTENSIONS = (("poly", "diff"),)

# A PDK with a few layers and rules, some of them missing, and some set to
# 0 (which isn't missing).
_TOY = """
name: "toy"
grid_nm: 5
layout {
  layers { name: "contact" gds { layer: 1 } }
  layers { name: "diff" gds { layer: 2 } min_width_nm: 100 min_space_nm: 120 }
  layers {
    name: "m1"
    gds { layer: 3 }
    pin { layer: 3 datatype: 1 }
    label { layer: 3 datatype: 2 }
    min_width_nm: 100
    min_space_nm: 100
    min_area_nm2: 20000
  }
  layers { name: "m2" gds { layer: 5 } min_width_nm: 150 }
  layers { name: "poly" gds { layer: 6 } min_width_nm: 50 min_space_nm: 70 }
  layers { name: "via1" gds { layer: 4 } }
  cuts {
    name: "contact"
    below: ["diff", "poly"]
    above: "m1"
    size_nm: 50
    space_nm: 50
  }
  cuts { name: "via1" below: "m1" above: "m2" size_nm: 60 space_nm: 70 }
  rules { layer: "m1" other: "via1" enclosure_nm: 0 }
  rules { layer: "m2" other: "via1" enclosure_nm: 10 end_enclosure_nm: 30 }
  rules { layer: "diff" other: "contact" enclosure_nm: 20 end_enclosure_nm: 5 }
  rules { layer: "poly" other: "diff" space_nm: 0 }
  metals: ["m1", "m2"]
}
signoff {
  tap_distance {
    source: "a test's"
    limits {
      rules { device_class: "core" steps { distance_nm: 30000 } }
      rules {
        device_class: "core"
        steps { distance_nm: 15000 }
        steps { well_space_nm: 1000 distance_nm: 20000 }
        well_space_within_nm: 30000
      }
      rules { device_class: "thick_oxide" }
    }
  }
  electromigration {
    source: "a test's"
    limits {
      columns {
        temperature { value: 100 unit: "degC" }
        limits {
          layer: "m1"
          unidirectional { value: 1 unit: "mA/um" }
          bidirectional { value: 1.5 unit: "mA/um" }
        }
        limits {
          layer: "contact"
          below: "poly"
          unidirectional { value: 0.1 unit: "mA" }
        }
        limits { layer: "contact" unidirectional { value: 0.2 unit: "mA" } }
        limits { layer: "contact" unidirectional { value: 0.3 unit: "mA" } }
      }
      columns {
        temperature { value: 50 unit: "degC" }
        limits {
          layer: "m1"
          unidirectional { value: 2 unit: "mA/um" }
          bidirectional { value: 3 unit: "mA/um" }
        }
      }
      unlimited: "m2"
      resistances {
        layer: "m1"
        typical { value: 0.1 unit: "ohm" }
        high { value: 0.2 unit: "ohm" }
        low { value: 0.05 unit: "ohm" }
      }
      resistances {
        layer: "contact"
        implant: "nplus"
        typical { value: 5 unit: "ohm" }
      }
      resistances {
        layer: "contact"
        below: "diff"
        implant: "nplus"
        typical { value: 6 unit: "ohm" }
      }
      resistances {
        layer: "contact"
        below: "poly"
        typical { value: 7 unit: "ohm" }
      }
    }
  }
}
"""


def _check_limit(
    test: unittest.TestCase, tech: Tech, layer: str, celsius: float, below: str = ""
) -> None:
    """A limit of a steady current, and of a reversing one's average and of
    the RMS current no lower, where the source gives those."""
    steady = tech.current_limit(layer, celsius, below)
    test.assertGreater(steady, 0)
    for figure in typing.get_args(Reversing):
        if tech.gives(layer, celsius, figure, below):
            test.assertLessEqual(
                steady, tech.reversing_limit(layer, celsius, figure, below)
            )


def _toy() -> Tech:
    return Tech(pdk_lib.Pdk(text_format.Parse(_TOY, pdk_pb2.Pdk())))


class PdkTest(unittest.TestCase):
    """Tech on the real PDKs."""

    def setUp(self) -> None:
        self.gf180 = Tech(pdk_lib.load("gf180mcuD"))
        self.sky130 = Tech(pdk_lib.load("sky130A"))

    def test_conductors_bottom_up(self) -> None:
        metals = ("m1", "m2", "m3", "m4", "m5")
        self.assertEqual(self.gf180.conductors, metals)
        self.assertEqual(self.sky130.conductors, ("li", *metals))
        for tech in (self.gf180, self.sky130):
            self.assertEqual(tech.metals, metals)

    def test_stack_of_cuts(self) -> None:
        def names(tech: Tech, bottom: str, top: str) -> list[str]:
            return [cut.name for cut in tech.stack(bottom, top)]

        self.assertEqual(names(self.gf180, "diff", "m2"), ["contact", "via1"])
        self.assertEqual(names(self.sky130, "diff", "m2"), ["contact", "mcon", "via1"])
        self.assertEqual(names(self.sky130, "poly", "li"), ["contact"])
        self.assertEqual(names(self.sky130, "li", "m1"), ["mcon"])
        self.assertEqual(names(self.gf180, "m2", "m5"), ["via2", "via3", "via4"])
        self.assertEqual(names(self.gf180, "m3", "m3"), [])
        with self.assertRaisesRegex(TechError, "gf180mcuD has no way from m3 up to m1"):
            self.gf180.stack("m3", "m1")

    def test_cut_between(self) -> None:
        self.assertEqual(self.sky130.cut_between("li", "m1").name, "mcon")
        self.assertEqual(self.sky130.cut_between("tap", "li").name, "contact")
        self.assertEqual(self.gf180.cut_between("poly", "m1").name, "contact")
        self.assertEqual(self.gf180.cut_between("m3", "m4").name, "via3")
        with self.assertRaisesRegex(TechError, "gf180mcuD has no cut from li to m1"):
            self.gf180.cut_between("li", "m1")
        with self.assertRaisesRegex(TechError, "sky130A has no cut from diff to m1"):
            self.sky130.cut_between("diff", "m1")

    def test_connects(self) -> None:
        self.assertEqual(self.sky130.connects("contact"), ("diff", "tap", "poly", "li"))
        self.assertEqual(self.sky130.connects("mcon"), ("li", "m1"))
        self.assertEqual(self.gf180.connects("contact"), ("diff", "tap", "poly", "m1"))
        self.assertEqual(self.gf180.connects("via4"), ("m4", "m5"))
        with self.assertRaisesRegex(TechError, "gf180mcuD has no cut layer 'mcon'"):
            self.gf180.connects("mcon")

    def test_relaxed_widths(self) -> None:
        """G13's width: gf180mcuD's 10 % of a metal's least width, the
        increase rounded up to the 5 nm grid: 23 nm to 25 on m1, 28 to
        30 on m3, 44 to 45 on m5; none off the metals, nor on sky130A,
        whose descriptor gives no figure."""
        for layer, least, increase in (
            ("m1", 230, 25),
            ("m3", 280, 30),
            ("m5", 440, 45),
        ):
            with self.subTest(layer=layer):
                self.assertEqual(self.gf180.width(layer), least)
                self.assertEqual(self.gf180.relaxed_width(layer), least + increase)
        self.assertIsNone(self.gf180.relaxed_width("poly"))
        self.assertIsNone(self.sky130.relaxed_width("m3"))

    def test_relaxed_and_drawn_spaces(self) -> None:
        """Ledare's drawn space beyond the PDK's least, which stays the
        PDK's: gf180mcuD's 10 % between two nets' metal, rounded up to the
        grid, 230 to 255 nm on m1 and 280 to 310 on m3, and between poly
        and diffusion or a tap, 100 to 110 (DFM.7, DFM.8), at the least
        where a block keeps the rows' figures; none elsewhere, nor on
        sky130A. A step's wider gate region, which only the rows' drawing
        reads, is tech_tests.rs's."""
        for layer, other, least, drawn in (
            ("m1", None, 230, 255),
            ("m3", None, 280, 310),
            ("poly", "diff", 100, 110),
            ("poly", "tap", 100, 110),
        ):
            with self.subTest(layer=layer, other=other):
                self.assertEqual(self.gf180.space(layer, other), least)
                self.assertEqual(self.gf180.relaxed_space(layer, other), drawn)
                self.assertEqual(self.gf180.drawn_space(layer, other), drawn)
        self.assertIsNone(self.gf180.relaxed_space("poly"))
        self.assertEqual(self.gf180.drawn_space("poly"), self.gf180.space("poly"))
        self.assertIsNone(self.sky130.relaxed_space("m3"))
        self.assertEqual(self.sky130.drawn_space("m3"), self.sky130.space("m3"))
        kept = Tech(self.gf180.pdk)
        kept.least_rows |= {"poly", "diff"}
        self.assertEqual(kept.drawn_space("poly", "diff"), 100)
        self.assertEqual(kept.drawn_space("m3"), 310)

    def test_a_relaxed_width_names_its_source(self) -> None:
        """A descriptor that gives G13's figure says what it reads, which
        the sign-off names."""
        for tech in (self.gf180, self.sky130):
            rules = tech.rules
            self.assertEqual(
                rules.HasField("relaxed_line_width_percent"),
                bool(rules.relaxed_line_width_source),
                tech.name,
            )

    def test_end_pad_layers(self) -> None:
        """gf180mcuD's DMF.5 pads poly at a contact, not m1 or diffusion,
        and both metals at a via; sky130A asks for none."""
        self.assertEqual(self.gf180.end_pad_layers("contact"), ("poly",))
        self.assertEqual(self.gf180.end_pad_layers("via1"), ("m1", "m2"))
        self.assertEqual(self.gf180.end_pad_layers("via4"), ("m4", "m5"))
        for cut in self.sky130.rules.cuts:
            self.assertEqual(self.sky130.end_pad_layers(cut.name), (), cut.name)

    def test_end_pad_reach(self) -> None:
        """A pad reaches the cut's end enclosure past a narrow line's sides
        and past the cut, on the conductors that the guideline names; none
        elsewhere, nor on sky130A."""
        for layer in ("m1", "m2"):
            self.assertEqual(
                self.gf180.end_pad_reach(layer, "via1"),
                self.gf180.enclosure(layer, "via1").ends,
            )
        self.assertIsNone(self.gf180.end_pad_reach("m1", "contact"))
        self.assertIsNone(self.gf180.end_pad_reach("m3", "via1"))
        for cut in self.sky130.rules.cuts:
            for layer in self.sky130.connects(cut.name):
                self.assertIsNone(self.sky130.end_pad_reach(layer, cut.name))

    def test_end_room_growth(self) -> None:
        """A room reaches past its pad by half the relaxed width's increase,
        rounded up to the grid: 15 nm on gf180mcuD's m2 to m4, whose 0.28 um
        lines G13 widens by 30 nm, and 25 nm on its m5, by 45 nm; none on
        sky130A, which gives no relaxed width."""
        for layer, increase, growth in (
            ("m2", 30, 15),
            ("m3", 30, 15),
            ("m4", 30, 15),
            ("m5", 45, 25),
        ):
            relaxed = self.gf180.relaxed_width(layer)
            assert relaxed is not None
            self.assertEqual(relaxed - self.gf180.width(layer), increase, layer)
            self.assertEqual(self.gf180.end_room_growth(layer), growth, layer)
        self.assertEqual(self.sky130.end_room_growth("m2"), 0)

    def test_kinds_of_layers(self) -> None:
        for tech in (self.gf180, self.sky130):
            with self.subTest(tech.name):
                for layer in ("diff", "tap", "poly", "m1", "m5"):
                    self.assertTrue(tech.is_conductor(layer), layer)
                    self.assertFalse(tech.is_cut(layer), layer)
                for layer in ("contact", "via1", "via4"):
                    self.assertTrue(tech.is_cut(layer), layer)
                    self.assertFalse(tech.is_conductor(layer), layer)
                for layer in ("nwell", "nplus", "pplus", "npc"):
                    self.assertFalse(tech.is_conductor(layer), layer)
                    self.assertFalse(tech.is_cut(layer), layer)
        self.assertTrue(self.sky130.is_conductor("li"))
        self.assertTrue(self.sky130.is_cut("mcon"))
        self.assertTrue(self.sky130.has("npc"))
        self.assertFalse(self.gf180.is_conductor("li"))
        self.assertFalse(self.gf180.is_cut("mcon"))
        self.assertFalse(self.gf180.has("li"))
        self.assertFalse(self.gf180.has("npc"))

    def test_rules(self) -> None:
        """A few rules from the PDKs' manuals, as the descriptors give them."""
        sky130, gf180 = self.sky130, self.gf180
        self.assertEqual(sky130.grid, 5)
        self.assertEqual(gf180.grid, 5)
        # met1.1, met1.2, met1.6; M1.1, M1.2a, M1.3.
        self.assertEqual(
            (sky130.width("m1"), sky130.space("m1"), sky130.area("m1")),
            (140, 140, 83000),
        )
        self.assertEqual(
            (gf180.width("m1"), gf180.space("m1"), gf180.area("m1")),
            (230, 230, 144400),
        )
        # via.4a and via.5a: more at the ends.
        self.assertEqual(sky130.enclosure("m1", "via1"), Enclosure(55, 85))
        # met3.4: the same all round.
        self.assertEqual(sky130.enclosure("m3", "via2"), Enclosure(65, 65))
        # V1.3a: none needed on the sides.
        self.assertEqual(gf180.enclosure("m1", "via1"), Enclosure(0, 60))
        # poly.8, PL.4: the end cap of gates.
        self.assertEqual(sky130.extension("poly", "diff"), 130)
        self.assertEqual(gf180.extension("poly", "diff"), 220)
        self.assertEqual(sky130.space("poly", "diff"), 75)
        self.assertEqual(sky130.space("poly", "poly"), sky130.space("poly"))
        self.assertEqual(gf180.cut("contact").size_nm, 220)
        self.assertEqual(sky130.area("nwell"), 0)

    def test_tap_distances(self) -> None:
        """gf180mcuD's 3.3 V devices: LU.3 and LU.4's 15 um where an n-well
        is less than 1 um from n-diffusion, else DF.13 and DF.14's 20 um,
        which hold before LU's 30 and 50 um; its 5/6 V devices 15 um at
        any space; on sky130A SkyWater's 6 um, outside areaid.ld. LU's
        space is asked within 50 um; a flat rule asks none."""
        asked: list[int] = []

        def at(space: float) -> Callable[[int], float]:
            def well_space(within: int) -> float:
                asked.append(within)
                return space

            return well_space

        for space, core in ((0, 15_000), (999, 15_000), (1000, 20_000)):
            with self.subTest(space=space):
                self.assertEqual(self.gf180.tap_distance("core", at(space)), core)
        self.assertEqual(self.gf180.tap_distance("core", at(math.inf)), 20_000)
        self.assertEqual(set(asked), {50_000})
        asked.clear()
        for space in (0, 2000, math.inf):
            with self.subTest(space=space):
                self.assertEqual(
                    self.gf180.tap_distance("thick_oxide", at(space)), 15_000
                )
                self.assertEqual(self.sky130.tap_distance("core", at(space)), 6_000)
                self.assertEqual(
                    self.sky130.tap_distance("thick_oxide", at(space)), 6_000
                )
        self.assertEqual(asked, [])

    def test_current_limits(self) -> None:
        """The design manual's tables 14.3 and 14.4 at 125 and 110 C: thin
        metal and MetalTop 11 kA (gf180mcuD's m5), per um of drawn width;
        the COMP and POLY2 contacts and a via, per cut. A temperature takes
        the coolest column at or above it."""
        gf180 = self.gf180

        def limit(layer: str, celsius: float, below: str = "") -> float:
            return gf180.current_limit(layer, celsius, below)

        self.assertEqual(limit("m1", 125), 0.67)
        self.assertEqual(limit("m4", 125), 0.67)
        self.assertEqual(limit("m5", 125), 1.5)
        self.assertEqual(limit("contact", 125, "diff"), 0.18)
        self.assertEqual(limit("contact", 125, "tap"), 0.18)
        self.assertEqual(limit("contact", 125, "poly"), 0.14)
        self.assertEqual(limit("via2", 125), 0.18)
        self.assertEqual(limit("capm_via", 125), 0.18)
        self.assertEqual(limit("m3", 110), 1.0)
        self.assertEqual(limit("via1", 110), 0.28)
        self.assertEqual(gf180.reversing_limit("m2", 125, "bidirectional"), 1.0)
        self.assertEqual(gf180.reversing_limit("via1", 110, "bidirectional"), 0.42)
        self.assertEqual(
            gf180.reversing_limit("contact", 125, "bidirectional", "poly"), 0.21
        )
        self.assertTrue(gf180.gives("m5", 125, "bidirectional"))
        self.assertFalse(gf180.gives("m1", 125, "rms"))
        with self.assertRaisesRegex(
            TechError,
            "gf180mcuD's electromigration limits at 125 °C give no rms figure of m1",
        ):
            gf180.reversing_limit("m1", 125, "rms")
        self.assertEqual(limit("m1", 111), 0.67)
        self.assertEqual(limit("m1", 100), 1.0)
        self.assertEqual(limit("m1", 27), 2.09)
        self.assertEqual(value_in(gf180.limit_column(-40).temperature, "degC"), 85)
        with self.assertRaisesRegex(
            TechError,
            "no source covers gf180mcuD at 130 °C: its electromigration limits "
            "are tabulated at 85, 110, 125 °C",
        ):
            gf180.current_limit("m1", 130)
        self.assertEqual(gf180.unlimited, {"capm"})
        with self.assertRaisesRegex(TechError, "limits no current of capm"):
            gf180.current_limit("capm", 125)
        self.assertTrue(gf180.current_limits)

    def test_sky130_current_limits(self) -> None:
        """The standard cells' tech LEF at 90 C, its only column: met1 to
        met5 per um of drawn width, with their RMS figures; mcon and the
        vias per cut, as its comments read them, the top plate's vias via3's;
        no bidirectional figure, which the LEF doesn't give; li, its
        contacts and the MIM top plate unlimited. A use hotter than 90 C has
        no limits."""
        sky130 = self.sky130

        def limit(layer: str, celsius: float = 90) -> float:
            return sky130.current_limit(layer, celsius)

        self.assertTrue(sky130.current_limits)
        self.assertEqual(limit("m1"), 2.8)
        self.assertEqual(limit("m2"), 2.8)
        self.assertEqual(limit("m3"), 6.8)
        self.assertEqual(limit("m4"), 6.8)
        self.assertEqual(limit("m5"), 10.17)
        self.assertEqual(limit("mcon"), 0.36)
        self.assertEqual(limit("via1"), 0.29)
        self.assertEqual(limit("via2"), 0.48)
        self.assertEqual(limit("via3"), 0.48)
        self.assertEqual(limit("via4"), 2.49)
        self.assertEqual(limit("capm_via"), 0.48)
        self.assertEqual(limit("m1", 27), 2.8)
        self.assertEqual(sky130.reversing_limit("m1", 90, "rms"), 6.1)
        self.assertEqual(sky130.reversing_limit("m5", 90, "rms"), 22.34)
        self.assertFalse(sky130.gives("via1", 90, "rms"))
        self.assertFalse(sky130.gives("m3", 90, "bidirectional"))
        # A figure that the descriptor doesn't give, 0, is no limit.
        with self.assertRaisesRegex(
            TechError,
            "sky130A's electromigration limits at 90 °C give no bidirectional "
            "figure of m3",
        ):
            sky130.reversing_limit("m3", 90, "bidirectional")
        with self.assertRaisesRegex(TechError, "give no rms figure of via1"):
            sky130.reversing_limit("via1", 90, "rms")
        self.assertEqual(sky130.unlimited, {"li", "contact", "capm"})
        with self.assertRaisesRegex(TechError, "limits no current of li"):
            sky130.current_limit("li", 90)
        with self.assertRaisesRegex(
            TechError,
            "no source covers sky130A at 125 °C: its electromigration limits "
            "are tabulated at 90 °C",
        ):
            sky130.current_limit("m1", 125)

    def test_a_descriptor_without_limits(self) -> None:
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(self.sky130.pdk.descriptor)
        bare.signoff.electromigration.unchecked.reason = "a test's"
        tech = Tech(pdk_lib.Pdk(bare))
        self.assertFalse(tech.current_limits)
        with self.assertRaisesRegex(
            TechError, "sky130A's descriptor gives no electromigration limits"
        ):
            tech.current_limit("m1", 90)

    def test_resistances(self) -> None:
        """The Magic tech files' resistances, per square and per cut: typical,
        high and low; GF180MCU's cuts at their typical value at the low
        corner, where the tech file gives 0 ohms; and the contacts on poly
        and SKY130's on diffusion at the figures that the parasitic
        extraction's copies of the tech files have, GF's and the models'."""
        gf180, sky130 = self.gf180, self.sky130
        self.assertEqual(
            [gf180.resistance("m1", corner) for corner in RESISTANCES],
            [0.090, 0.104, 0.076],
        )
        self.assertEqual(
            [gf180.resistance("m5", corner) for corner in RESISTANCES],
            [0.040, 0.049, 0.031],
        )
        self.assertEqual(
            [gf180.resistance("via3", corner) for corner in RESISTANCES],
            [4.5, 15, 4.5],
        )
        self.assertEqual(gf180.resistance("contact", "typical", "diff", "nplus"), 6.3)
        self.assertEqual(gf180.resistance("contact", "typical", "tap", "pplus"), 5.2)
        self.assertEqual(gf180.resistance("contact", "typical", "poly"), 5.9)
        self.assertEqual(gf180.resistance("contact", "low", "poly"), 5.9)
        self.assertEqual(
            [sky130.resistance("via1", corner) for corner in RESISTANCES],
            [4.5, 15, 2.0],
        )
        self.assertEqual(sky130.resistance("li", "typical"), 12.8)
        self.assertEqual(sky130.resistance("contact", "typical", "diff", "pplus"), 600)
        self.assertEqual(sky130.resistance("contact", "high", "poly"), 213.88)
        self.assertEqual(sky130.resistance("capm", "typical"), 5.8)
        self.assertEqual(gf180.wires, ("m1", "m2", "m3", "m4", "m5", "capm"))
        self.assertEqual(sky130.wires, ("li", "m1", "m2", "m3", "m4", "m5", "capm"))

    def test_wide_metal(self) -> None:
        """met4.5b: more space next to met4 at least 3 um wide, HugeM, from
        3.000 um inclusive as the sign-off deck holds it; M4.2b and MT.2b
        next to metal wider than 10 um. None for layers without a rule."""
        self.assertEqual(self.sky130.wide_space("m4", 2995), 0)
        self.assertEqual(self.sky130.wide_space("m4", 3000), 400)
        self.assertEqual(self.sky130.wide_space("m5", 100_000), 0)
        self.assertEqual(self.gf180.wide_space("m4", 10_000), 0)
        self.assertEqual(self.gf180.wide_space("m4", 10_005), 300)
        self.assertEqual(self.gf180.wide_space("m5", 10_005), 600)
        self.assertEqual(self.gf180.wide_space("poly", 100_000), 0)


class ErrorTest(unittest.TestCase):
    """Missing rules are errors that name them, on a small PDK."""

    def setUp(self) -> None:
        self.tech = _toy()

    def test_missing_layers(self) -> None:
        with self.assertRaisesRegex(TechError, "toy has no layer 'm9'"):
            self.tech.layer("m9")
        with self.assertRaisesRegex(TechError, "toy has no layer 'm9'"):
            self.tech.width("m9")
        with self.assertRaisesRegex(TechError, "toy has no cut layer 'via2'"):
            self.tech.cut("via2")
        with self.assertRaisesRegex(TechError, "toy has no cut from m2 to m3"):
            self.tech.cut_between("m2", "m3")
        with self.assertRaisesRegex(TechError, "toy has no way from diff up to m3"):
            self.tech.stack("diff", "m3")

    def test_missing_layer_rules(self) -> None:
        with self.assertRaisesRegex(
            TechError, "toy's layout rules don't give the via1 width"
        ):
            self.tech.width("via1")
        with self.assertRaisesRegex(TechError, "don't give the m2 space"):
            self.tech.space("m2")
        with self.assertRaisesRegex(TechError, "don't give the m2 space"):
            self.tech.space("m2", "m2")
        self.assertEqual(self.tech.area("m2"), 0)

    def test_missing_rules_between_layers(self) -> None:
        with self.assertRaisesRegex(TechError, "don't give the space from m1 to m2"):
            self.tech.space("m1", "m2")
        # The rule exists, without a space.
        with self.assertRaisesRegex(TechError, "don't give the space from m1 to via1"):
            self.tech.space("m1", "via1")
        with self.assertRaisesRegex(
            TechError, "don't give the enclosure of contact by m1"
        ):
            self.tech.enclosure("m1", "contact")
        with self.assertRaisesRegex(
            TechError, "don't give the extension of poly past diff"
        ):
            self.tech.extension("poly", "diff")

    def test_rules_set_to_zero_are_not_missing(self) -> None:
        self.assertEqual(self.tech.enclosure("m1", "via1"), Enclosure(0, 0))
        self.assertEqual(self.tech.space("poly", "diff"), 0)

    def test_enclosure_at_the_ends_is_at_least_the_sides(self) -> None:
        self.assertEqual(self.tech.enclosure("m2", "via1"), Enclosure(10, 30))
        self.assertEqual(self.tech.enclosure("diff", "contact"), Enclosure(20, 20))

    def test_a_pdk_without_layout_rules(self) -> None:
        with self.assertRaisesRegex(TechError, "bare's descriptor has no layout rules"):
            Tech(pdk_lib.Pdk(pdk_pb2.Pdk(name="bare", grid_nm=5)))

    def test_conductors(self) -> None:
        tech = self.tech
        self.assertEqual(tech.conductors, ("m1", "m2"))
        self.assertEqual(tech.connects("contact"), ("diff", "poly", "m1"))
        self.assertTrue(tech.is_conductor("poly"))
        self.assertFalse(tech.is_conductor("via1"))

    def test_tap_distances_by_device_class(self) -> None:
        """The least distance that the class's rules allow at the well
        space, each rule its last step at or below it; an error for a class
        that no rule with steps names."""
        for space, distance in ((0, 15_000), (999, 15_000), (1000, 20_000)):
            with self.subTest(space=space):
                self.assertEqual(
                    self.tech.tap_distance("core", lambda _, s=space: s), distance
                )
        self.assertEqual(self.tech.tap_distance("core", lambda _: math.inf), 20_000)
        for device_class in ("thick_oxide", "native"):
            with (
                self.subTest(device_class),
                self.assertRaisesRegex(
                    TechError,
                    f"toy's descriptor gives no tap distance of {device_class}",
                ),
            ):
                self.tech.tap_distance(device_class, lambda _: 0)

    def test_tap_limits_by_the_steps_that_a_wider_space_reaches(self) -> None:
        """What the class's rules allow at the space, and at each wider space
        at which a rule's step allows more, with the space that it needs by
        the rule's reach, none where the space has reached the last step;
        of two rules of several steps, their steps' combinations, but those
        whose spaces cover another's that allows as much."""
        for space, limits in (
            (0, [(15_000, ()), (20_000, ((30_000, 1000),))]),
            (999, [(15_000, ()), (20_000, ((30_000, 1000),))]),
            (1000, [(20_000, ())]),
            (math.inf, [(20_000, ())]),
        ):
            with self.subTest(space=space):
                self.assertEqual(
                    self.tech.tap_limits("core", lambda _, s=space: s), limits
                )
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.tech.pdk.descriptor)
        rules = descriptor.signoff.tap_distance.limits.rules
        del rules[:]
        for within, (low, high, space) in (
            (5000, (10_000, 20_000, 1000)),
            (9000, (15_000, 30_000, 2000)),
        ):
            rule = rules.add(device_class="core", well_space_within_nm=within)
            rule.steps.add(distance_nm=low)
            rule.steps.add(well_space_nm=space, distance_nm=high)
        # The second rule's step alone allows no more than the first rule's
        # 10 um: it is left out.
        self.assertEqual(
            Tech(pdk_lib.Pdk(descriptor)).tap_limits("core", lambda _: 0),
            [
                (10_000, ()),
                (15_000, ((5000, 1000),)),
                (20_000, ((5000, 1000), (9000, 2000))),
            ],
        )

    def test_a_tap_distance_whose_steps_dont_start_at_0_is_refused(self) -> None:
        """A rule must say what it allows at every well space."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.tech.pdk.descriptor)
        for rule in descriptor.signoff.tap_distance.limits.rules:
            for step in rule.steps:
                step.well_space_nm += 500
        tech = Tech(pdk_lib.Pdk(descriptor))
        with self.assertRaisesRegex(
            TechError, "steps don't start at a well space of 0"
        ):
            tech.tap_distance("core", lambda _: 0)

    def test_a_tap_distance_of_steps_without_their_reach_is_refused(self) -> None:
        """A rule of several steps says how far from the diffusion its
        space to an n-well is looked for."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.tech.pdk.descriptor)
        for rule in descriptor.signoff.tap_distance.limits.rules:
            rule.ClearField("well_space_within_nm")
        tech = Tech(pdk_lib.Pdk(descriptor))
        with self.assertRaisesRegex(
            TechError, "without the reach .*well_space_within_nm"
        ):
            tech.tap_distance("core", lambda _: 0)

    def test_a_tap_distance_without_figures_is_refused(self) -> None:
        """A descriptor that leaves the hazard unanswered, or answers it by
        a deck or as unchecked, gives the rows no figure to draw their taps
        by, which is an error that names the hazard, not no limit."""
        for answer, error in (
            ("", "tap distance .* is unanswered"),
            ("deck", "tap distance .* is answered by a deck"),
            ("unchecked", "tap distance .* is answered as unchecked"),
        ):
            descriptor = pdk_pb2.Pdk()
            descriptor.CopyFrom(self.tech.pdk.descriptor)
            descriptor.signoff.ClearField("tap_distance")
            if answer == "deck":
                descriptor.signoff.tap_distance.deck.deck = pdk_pb2.DeckRules.MAGIC_DRC
            elif answer == "unchecked":
                descriptor.signoff.tap_distance.unchecked.reason = "a test's"
            tech = Tech(pdk_lib.Pdk(descriptor))
            with self.subTest(answer), self.assertRaisesRegex(TechError, error):
                tech.tap_distance("core", lambda _: 0)

    def test_current_limits_by_temperature_and_conductor(self) -> None:
        tech = self.tech
        self.assertEqual(tech.current_limit("m1", 50), 2)
        self.assertEqual(tech.current_limit("m1", 60), 1)
        self.assertEqual(tech.reversing_limit("m1", 60, "bidirectional"), 1.5)
        self.assertFalse(tech.gives("m1", 60, "rms"))
        # The entry for a contact's conductor, else the one for any.
        self.assertEqual(tech.current_limit("contact", 60, "poly"), 0.1)
        with self.assertRaisesRegex(TechError, "toy limits no current of m2"):
            tech.gives("m2", 60, "rms")
        with self.assertRaisesRegex(
            TechError, "limits at 100 °C give no one limit of contact on diff"
        ):
            tech.current_limit("contact", 60, "diff")
        with self.assertRaisesRegex(
            TechError, "limits at 50 °C give no one limit of contact on poly"
        ):
            tech.current_limit("contact", 40, "poly")
        with self.assertRaisesRegex(TechError, "toy limits no current of m2"):
            tech.current_limit("m2", 60)
        with self.assertRaisesRegex(TechError, "no source covers toy at 101 °C"):
            tech.current_limit("m1", 101)

    def test_resistances_by_conductor_and_implant(self) -> None:
        tech = self.tech
        self.assertEqual(tech.resistance("m1", "high"), 0.2)
        self.assertEqual(tech.resistance("contact", "typical", "diff", "nplus"), 6)
        self.assertEqual(tech.resistance("contact", "typical", "tap", "nplus"), 5)
        self.assertEqual(tech.resistance("contact", "typical", "poly"), 7)
        with self.assertRaisesRegex(
            TechError, "gives no one resistance of contact on tap through pplus"
        ):
            tech.resistance("contact", "typical", "tap", "pplus")
        with self.assertRaisesRegex(TechError, "gives no one resistance of m2"):
            tech.resistance("m2", "typical")

    def test_snapping_to_the_grid(self) -> None:
        tech = self.tech
        self.assertEqual(tech.grid, 5)
        for value, down, up in (
            (10, 10, 10),
            (11, 10, 15),
            (14, 10, 15),
            (-11, -15, -10),
        ):
            with self.subTest(value=value):
                self.assertEqual(tech.snap_down(value), down)
                self.assertEqual(tech.snap_up(value), up)


class DescriptorTest(unittest.TestCase):
    """Every PDK descriptor's layout rules and its answers to what sign-off
    checks are complete and consistent."""

    def test_layers_are_sorted_and_known(self) -> None:
        for name in _PDKS:
            rules = pdk_lib.load(name).descriptor.layout
            layers = [layer.name for layer in rules.layers]
            with self.subTest(pdk=name):
                self.assertEqual(layers, sorted(layers))
                self.assertEqual(len(layers), len(set(layers)))
                self.assertLessEqual(set(_LAYERS), set(layers))
                named = set(rules.metals)
                for cut in rules.cuts:
                    named.update((cut.name, cut.above, *cut.below))
                for rule in rules.rules:
                    named.update((rule.layer, rule.other))
                for exclusion in (
                    rules.fill_exclusion,
                    *rules.stated_fill_exclusions,
                ):
                    if exclusion:
                        named.add(exclusion)
                for capacitor in rules.capacitors:
                    named.update(marker.layer for marker in capacitor.markers)
                    if capacitor.HasField("length_marker"):
                        named.add(capacitor.length_marker.layer)
                self.assertLessEqual(named, set(layers))

    def test_every_layer_that_is_drawn_has_a_gds_layer(self) -> None:
        for name in _PDKS:
            tech = Tech(pdk_lib.load(name))
            for layer in tech.rules.layers:
                with self.subTest(pdk=name, layer=layer.name):
                    self.assertTrue(layer.HasField("gds"))

    def test_metals_have_pin_and_label_layers(self) -> None:
        for name in _PDKS:
            tech = Tech(pdk_lib.load(name))
            self.assertEqual(tech.metals[0], "m1", name)
            for metal in tech.metals:
                with self.subTest(pdk=name, metal=metal):
                    self.assertIn(metal, tech.conductors)
                    layer = tech.layer(metal)
                    self.assertTrue(layer.HasField("pin"))
                    self.assertTrue(layer.HasField("label"))

    def test_cuts(self) -> None:
        """Cuts have sizes, start at diffusion and poly, and join each
        conductor to the next."""
        for name in _PDKS:
            tech = Tech(pdk_lib.load(name))
            with self.subTest(pdk=name):
                self.assertEqual(
                    sorted(tech.connects("contact")[:-1]), ["diff", "poly", "tap"]
                )
                for cut in tech.rules.cuts:
                    self.assertGreater(cut.size_nm, 0, cut.name)
                    self.assertGreater(cut.space_nm, 0, cut.name)
                conductors = tech.conductors
                for below, above in zip(conductors, conductors[1:]):
                    tech.cut_between(below, above)
                for cut in tech.rules.cuts:
                    self.assertLessEqual(
                        set(cut.end_pad_layers), set(tech.connects(cut.name)), cut.name
                    )

    def test_rules_the_layout_code_looks_up(self) -> None:
        for name in _PDKS:
            tech = Tech(pdk_lib.load(name))
            for layer in ("diff", "tap", "poly", *tech.conductors):
                with self.subTest(pdk=name, layer=layer):
                    tech.width(layer)
                    tech.space(layer)
            for cut in tech.rules.cuts:
                for layer in tech.connects(cut.name):
                    with self.subTest(pdk=name, cut=cut.name, layer=layer):
                        tech.enclosure(layer, cut.name)
            for layer, other in _ENCLOSURES:
                with self.subTest(pdk=name, enclosure=(layer, other)):
                    tech.enclosure(layer, other)
            for layer, other in _SPACES:
                with self.subTest(pdk=name, space=(layer, other)):
                    tech.space(layer, other)
            for layer, other in _EXTENSIONS:
                with self.subTest(pdk=name, extension=(layer, other)):
                    tech.extension(layer, other)
            if tech.has("npc"):
                tech.enclosure("npc", "contact")
            mos = tech.rules.mos
            self.assertGreater(mos.contact_to_gate_nm, 0, name)
            self.assertGreater(mos.poly_contact_to_diff_nm, 0, name)

    def test_every_hazard_is_answered(self) -> None:
        """Every hazard of `Signoff`, found by reflection, in the descriptor
        or in the PDK's sign-off file (`signoff.load`): by a deck that the
        package runs and its rules, by figures with their source, or as
        unchecked with a reason (`catalogue.unanswered`)."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                answers = signoff_lib.load(pdk)
                self.assertEqual(catalogue.unanswered(configuration(name), answers), [])

    def test_the_answers_are_split_by_their_readers(self) -> None:
        """The descriptor answers the hazards that programs which draw or
        simulate read (`pdk.IN_DESCRIPTOR`), and the sign-off file every
        other, which only checks and tests read, so that no such program
        loads them (`signoff.whole`)."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                signoff = pdk_lib.load(name).descriptor.signoff
                self.assertEqual(
                    sorted(field.name for field, _ in signoff.ListFields()),
                    sorted(pdk_lib.IN_DESCRIPTOR),
                )
                answers = signoff_lib.load(pdk_lib.load(name))
                self.assertEqual(
                    sorted(field.name for field, _ in answers.ListFields()),
                    sorted(
                        [hazard for hazard, _ in catalogue.hazards(answers)]
                        + [
                            "left_out",
                            "matching",
                            "package_guidelines",
                            "poly_resistance",
                        ]
                        # Where the PDK's sources give a guideline that
                        # only a spec's limit holds.
                        + (
                            ["spec_held_guidelines"]
                            if answers.spec_held_guidelines
                            else []
                        )
                    ),
                )

    def test_what_is_unanswered_is_named(self) -> None:
        """A hazard left out, an empty answer, and each answer without what
        it needs, a deck of the hazard alone with rules, Magic's DRC, whose
        rules have no names, or a rule that another answer claims, on a copy
        of gf180mcuD's descriptor, whose decks are KLayout's."""
        loaded = pdk_lib.load("gf180mcuD")
        whole = signoff_lib.load(loaded)

        def broken(change: Callable[[signoff_pb2.Signoff], object]) -> list[str]:
            answers = signoff_pb2.Signoff()
            answers.CopyFrom(whole)
            change(answers)
            return catalogue.unanswered(configuration(loaded.name), answers)

        def magic(signoff: signoff_pb2.Signoff) -> None:
            signoff.antenna.deck.deck = pdk_pb2.DeckRules.MAGIC_DRC

        def magic_antenna(signoff: signoff_pb2.Signoff) -> None:
            signoff.antenna.deck.deck = pdk_pb2.DeckRules.MAGIC_ANTENNA

        def empty(signoff: signoff_pb2.Signoff) -> None:
            signoff.tap_distance.ClearField("limits")
            signoff.tap_distance.limits.SetInParent()

        def shared(signoff: signoff_pb2.Signoff) -> None:
            """A rule that two answers claim, which the DRC test couldn't
            list under one hazard's key."""
            signoff.well_bias.deck.CopyFrom(signoff.antenna.deck)
            del signoff.well_bias.deck.rules[1:]

        for change, problems in (
            (lambda s: s.ClearField("aging"), ["aging: unanswered"]),
            (
                lambda s: s.stress_migration.ClearField("unchecked"),
                ["stress_migration: an empty answer"],
            ),
            (
                lambda s: s.stress_migration.unchecked.ClearField("reason"),
                ["stress_migration: unchecked without a reason"],
            ),
            (
                lambda s: s.resistor_currents.ClearField("source"),
                ["resistor_currents: figures without their source"],
            ),
            (
                lambda s: s.tap_distance.ClearField("source"),
                ["tap_distance: figures without their source"],
            ),
            (
                lambda s: s.antenna.deck.ClearField("rules"),
                ["antenna: a deck without the rules that report it"],
            ),
            (
                magic,
                [
                    "antenna: a deck that the package doesn't run",
                    "antenna: a deck whose rules have no names to answer by",
                ],
            ),
            (
                magic_antenna,
                [
                    "antenna: a deck that the package doesn't run",
                    "antenna: rules of a deck that checks it alone",
                ],
            ),
            (empty, ["tap_distance: empty figures"]),
            (shared, ["well_bias: claims ANT.1 of its deck, as antenna does"]),
        ):
            with self.subTest(problems[0]):
                self.assertEqual(broken(change), problems)

    def test_every_hazard_is_answered_alike(self) -> None:
        """Each field of `Signoff` but `left_out`, what the checks leave out,
        `matching`, the matching test's figures, `package_guidelines`, the
        package's guideline IDs that Ledare's checks judge,
        `poly_resistance`, the poly checks' resistance, and
        `spec_held_guidelines`, the guidelines that only a spec's limit
        holds, is a hazard's message, so that a new hazard is answered as
        the others are, by the same field numbers: a oneof `answer` of the
        hazard's figures, if any, as `limits` (1), a deck's rules (2) and
        unchecked (3); and `guideline` (4) and `source` (5). Contact
        coverage also carries the two ledger purpose attributions (6),
        which the table reads."""
        signoff = signoff_pb2.Signoff.DESCRIPTOR
        assert signoff is not None
        hazards = {name for name, _ in catalogue.hazards(signoff_pb2.Signoff())}
        self.assertEqual(
            {field.name for field in signoff.fields} - hazards,
            {
                "left_out",
                "matching",
                "package_guidelines",
                "poly_resistance",
                "spec_held_guidelines",
            },
        )
        for field in signoff.fields:
            if field.name not in hazards:
                continue
            with self.subTest(hazard=field.name):
                message = field.message_type
                assert message is not None
                members: dict[str, str] = {}
                for member in message.oneofs_by_name["answer"].fields:
                    kind = member.message_type
                    assert kind is not None, member.name
                    members[member.name] = kind.full_name
                self.assertEqual(
                    {k: v for k, v in members.items() if k != "limits"},
                    {"deck": "ledare.DeckRules", "unchecked": "ledare.Unchecked"},
                )
                numbers = {"limits": 1, "deck": 2, "unchecked": 3}
                self.assertEqual(
                    {name: f.number for name, f in message.fields_by_name.items()},
                    {
                        **{name: numbers[name] for name in members},
                        "guideline": 4,
                        "source": 5,
                        **({"purposes": 6} if field.name == "contact_coverage" else {}),
                    },
                )

    def test_tap_distances(self) -> None:
        """A rule for every device class, and only for those; each a table
        of steps from a well space of 0 up, each a distance, none less than
        the one before: a wider space never allows less, so that rows that
        move apart stay within what they were placed within (rows/taps.rs's
        `holds`); and a rule of several steps, how far from the diffusion
        its space is looked for."""
        for name in _PDKS:
            descriptor = pdk_lib.load(name).descriptor
            classes = {c.name for c in descriptor.device_classes}
            rules = descriptor.signoff.tap_distance.limits.rules
            self.assertEqual({rule.device_class for rule in rules}, classes, name)
            for rule in rules:
                with self.subTest(pdk=name, device_class=rule.device_class):
                    spaces = [step.well_space_nm for step in rule.steps]
                    self.assertEqual(spaces[:1], [0])
                    self.assertEqual(spaces, sorted(set(spaces)))
                    for step in rule.steps:
                        self.assertGreater(step.distance_nm, 0)
                    distances = [step.distance_nm for step in rule.steps]
                    self.assertEqual(distances, sorted(distances))
                    if len(rule.steps) > 1:
                        self.assertGreater(rule.well_space_within_nm, 0)

    def test_well_bias_rules(self) -> None:
        """A descriptor that answers the well bias by its rules names the
        source's rule for each body, which a finding cites: the n-well's and
        the substrate's."""
        for name in _PDKS:
            answer = signoff_lib.load(pdk_lib.load(name)).well_bias
            if answer.WhichOneof("answer") == "limits":
                with self.subTest(pdk=name):
                    self.assertTrue(answer.limits.n_well)
                    self.assertTrue(answer.limits.substrate)

    def test_tap_contact_area(self) -> None:
        """A PDK that answers the tap contacts by its figure gives a least
        fraction of the channels' area, above 0 and below 1."""
        for name in _PDKS:
            answer = signoff_lib.load(pdk_lib.load(name)).tap_contacts
            if answer.WhichOneof("answer") == "limits":
                with self.subTest(pdk=name):
                    self.assertGreater(answer.limits.at_least_fraction, 0)
                    self.assertLess(answer.limits.at_least_fraction, 1)

    def test_contact_coverage_rules(self) -> None:
        """A PDK that answers the contact coverage by its figures gives the
        widest stretch of a source or drain without a contact and, for each
        conductor that it bounds, one of its layout's conductors, once, the
        most squares of it without a cut."""
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            answer = signoff_lib.load(pdk).contact_coverage
            if answer.WhichOneof("answer") != "limits":
                continue
            with self.subTest(pdk=name):
                rules = answer.limits
                self.assertGreater(rules.diffusion_without_contact_nm, 0)
                self.assertTrue(rules.conductors)
                layers = [c.layer for c in rules.conductors]
                self.assertEqual(len(layers), len(set(layers)))
                conductors = Tech(pdk).conductors
                for conductor in rules.conductors:
                    self.assertIn(conductor.layer, conductors)
                    self.assertGreater(conductor.at_most_squares, 0)

    def test_redundant_cut_rules(self) -> None:
        """A PDK that answers the redundant cuts by the cuts that it holds
        names cuts of its layout, each once, whose conductors below and
        above the layout encloses them by, so that the check can say where
        two fit."""
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            answer = signoff_lib.load(pdk).redundant_cuts
            if answer.WhichOneof("answer") != "limits":
                continue
            with self.subTest(pdk=name):
                cuts = list(answer.limits.cuts)
                self.assertTrue(cuts)
                self.assertEqual(len(cuts), len(set(cuts)))
                tech = Tech(pdk)
                for cut in cuts:
                    for layer in (*tech.cut(cut).below, tech.cut(cut).above):
                        tech.enclosure(layer, cut)

    def test_matched_sizes(self) -> None:
        """Every PDK answers the matching test's non-minimum size: by a
        multiple of at least 1 of its classes' least, with its source, or
        unchecked, with why."""
        for name in _PDKS:
            sizes = signoff_lib.load(pdk_lib.load(name)).matching.sizes
            with self.subTest(pdk=name):
                kind = sizes.WhichOneof("answer")
                self.assertIn(kind, ("least_multiple", "unchecked"))
                if kind == "least_multiple":
                    self.assertGreaterEqual(sizes.least_multiple, 1)
                    self.assertTrue(sizes.source)
                else:
                    self.assertTrue(sizes.unchecked.reason)

    def test_matched_cut_rules(self) -> None:
        """A PDK that answers the matched cuts by its figures gives each cut
        of its layout and each conductor that the cut joins once, at least
        the descriptor's own enclosure of the cut by it, on its sides and its
        ends, so that the rows can draw it; one that answers it unchecked
        has the rows draw a matched transistor's cuts as any other's."""
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            answer = signoff_lib.load(pdk).matched_cuts
            tech = Tech(pdk)
            with self.subTest(pdk=name):
                self.assertEqual(
                    tech.holds_matched_cuts(), answer.WhichOneof("answer") == "limits"
                )
                if answer.WhichOneof("answer") != "limits":
                    self.assertEqual(tech.matched_enclosure("m1", "contact"), 0)
                    continue
                pairs = [(e.cut, e.layer) for e in answer.limits.enclosures]
                self.assertTrue(pairs)
                self.assertEqual(len(pairs), len(set(pairs)))
                for e in answer.limits.enclosures:
                    self.assertIn(e.layer, tech.connects(e.cut))
                    enclosure = tech.enclosure(e.layer, e.cut)
                    self.assertGreaterEqual(e.enclosure_nm, enclosure.sides)
                    self.assertGreaterEqual(e.enclosure_nm, enclosure.ends)
                    self.assertEqual(
                        tech.matched_enclosure(e.layer, e.cut), e.enclosure_nm
                    )

    def test_what_the_checks_leave_out_says_why(self) -> None:
        """Each omission that a PDK's answers name, of DRC's decks or of the
        matching test's rules, says what and why."""
        for name in _PDKS:
            left_out = signoff_lib.load(pdk_lib.load(name)).left_out
            for omission in (*left_out.drc, *left_out.matching):
                with self.subTest(pdk=name, what=omission.what):
                    self.assertTrue(omission.what)
                    self.assertTrue(omission.reason)

    def test_resistor_current_figures(self) -> None:
        """Every PDK gives the resistor current check a figure or a reason
        for each resistor class, once, and for no other, and their kind; or
        answers the hazard unchecked. So too the current that it prefers,
        the guideline beside it, of the same message, marked a guideline
        where it gives figures, each below the class's figure that the
        check holds."""
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            answers = signoff_lib.load(pdk)
            for hazard in ("resistor_currents", "preferred_resistor_currents"):
                with self.subTest(pdk=name, hazard=hazard):
                    self._resistor_current_figures(pdk, getattr(answers, hazard))
            preferred = answers.preferred_resistor_currents
            if preferred.WhichOneof("answer") != "limits":
                continue
            with self.subTest(pdk=name, hazard="preferred_resistor_currents"):
                self.assertTrue(preferred.guideline)
                most = {
                    figure.device_class: value_in(figure.at_most, "mA/um")
                    for figure in answers.resistor_currents.limits.resistors
                    if figure.WhichOneof("figure") == "at_most"
                }
                for figure in preferred.limits.resistors:
                    if figure.device_class in most:
                        self.assertLess(
                            value_in(figure.at_most, "mA/um"),
                            most[figure.device_class],
                        )

    def test_poly_figures(self) -> None:
        """Every PDK gives each poly check its own figure, `poly_currents`'
        most current per um and `narrow_poly`'s least width as a multiple of
        poly's least and its drop figure, or a reason; or answers the
        hazard unchecked. `narrow_poly`'s figures are a guideline's. Every
        PDK gives poly's resistance per square, each corner's above 0 and
        the typical between the others."""
        own = {
            "poly_currents": ("at_most",),
            "narrow_poly": ("least_width_multiple", "drop"),
        }
        units = {"at_most": "mA/um", "drop": "mV"}
        for name in _PDKS:
            answers = signoff_lib.load(pdk_lib.load(name))
            with self.subTest(pdk=name, figure="poly_resistance"):
                resistance = answers.poly_resistance
                self.assertEqual(resistance.layer, "poly")
                low, typical, high = (
                    value_in(getattr(resistance, corner), "ohm")
                    for corner in ("low", "typical", "high")
                )
                self.assertGreater(low, 0)
                self.assertLessEqual(low, typical)
                self.assertLessEqual(typical, high)
            for hazard, fields in own.items():
                answer = getattr(answers, hazard)
                with self.subTest(pdk=name, hazard=hazard):
                    self.assertIn(answer.WhichOneof("answer"), ("limits", "unchecked"))
                    if answer.WhichOneof("answer") != "limits":
                        continue
                    held = [answer.limits.figure, answer.limits.drop][: len(fields)]
                    for figure, field in zip(held, fields):
                        self.assertIn(figure.WhichOneof("figure"), (field, "unchecked"))
                        if figure.WhichOneof("figure") == "unchecked":
                            self.assertTrue(figure.unchecked.reason)
                        elif field in units:
                            given = value_in(getattr(figure, field), units[field])
                            self.assertGreater(given, 0)
                        else:
                            self.assertGreater(getattr(figure, field), 0)
                    if len(fields) == 1:
                        self.assertFalse(answer.limits.HasField("drop"))
                    self.assertEqual(answer.guideline, hazard == "narrow_poly")

    def _resistor_current_figures(
        self, pdk: pdk_lib.Pdk, answer: signoff_pb2.ResistorCurrents
    ) -> None:
        self.assertIn(answer.WhichOneof("answer"), ("limits", "unchecked"))
        if answer.WhichOneof("answer") != "limits":
            return
        limits = answer.limits
        self.assertNotEqual(limits.kind, pdk_pb2.VoltageFigures.KIND_UNSPECIFIED)
        self.assertEqual(
            sorted(r.device_class for r in limits.resistors),
            sorted(c.name for c in pdk.descriptor.resistor_classes),
        )
        for figure in limits.resistors:
            which = figure.WhichOneof("figure")
            if which == "unchecked":
                self.assertTrue(figure.unchecked.reason)
            else:
                self.assertEqual(which, "at_most")
                self.assertGreater(value_in(figure.at_most, "mA/um"), 0)

    def test_device_sizes(self) -> None:
        """Every PDK answers each of its device classes' sizes once, and no
        other class, with its source: a MOSFET class by its cells' models'
        bins, which their build step found binned, a class by the sizes
        that its source states, of which a least, a width's, a length's or
        an area's, is at most the most and each width that it lists between
        them, and which allow a passive at its class's least in the
        descriptor, or unchecked with why; or answers the hazard
        unchecked."""
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            answer = signoff_lib.load(pdk).device_sizes
            with self.subTest(pdk=name):
                self.assertIn(answer.WhichOneof("answer"), ("limits", "unchecked"))
                if answer.WhichOneof("answer") != "limits":
                    continue
                descriptor = pdk.descriptor
                bins = {c.cell: c for c in model_bins.load(name).cells}
                for kind, classes in (
                    ("mosfets", descriptor.device_classes),
                    ("resistors", descriptor.resistor_classes),
                    ("capacitors", descriptor.capacitor_classes),
                ):
                    answered = getattr(answer.limits, kind)
                    self.assertEqual(
                        sorted(c.device_class for c in answered),
                        sorted(c.name for c in classes),
                        kind,
                    )
                    for sizes in answered:
                        with self.subTest(kind=kind, device_class=sizes.device_class):
                            self._class_sizes(sizes, kind, descriptor, bins)

    def _class_sizes(
        self,
        sizes: signoff_pb2.ClassSizes,
        kind: str,
        descriptor: pdk_pb2.Pdk,
        bins: dict[str, model_bins_pb2.CellBins],
    ) -> None:
        allowed = sizes.WhichOneof("allowed")
        if allowed == "unchecked":
            self.assertTrue(sizes.unchecked.reason)
            return
        self.assertTrue(sizes.source)
        if allowed == "model_bins":
            self.assertEqual(kind, "mosfets")
            (mosfets,) = [
                c for c in descriptor.device_classes if c.name == sizes.device_class
            ]
            for cell in (mosfets.nmos.cell, mosfets.pmos.cell):
                self.assertTrue(bins[cell].bins, cell)
            return
        self.assertEqual(allowed, "sizes")
        s = sizes.sizes
        self.assertTrue(s.ListFields())
        for least, most in (
            (s.min_width_nm, s.max_width_nm),
            (s.min_length_nm, s.max_length_nm),
            (s.min_area_nm2, s.max_area_nm2),
        ):
            if least and most:
                self.assertLessEqual(least, most)
        for width in s.widths_nm:
            self.assertGreaterEqual(width, s.min_width_nm)
            if s.max_width_nm:
                self.assertLessEqual(width, s.max_width_nm)
        if kind == "mosfets":
            return
        # The descriptor's constructors build no passive below its class's
        # least, which the check must allow.
        classes = (
            descriptor.resistor_classes
            if kind == "resistors"
            else descriptor.capacitor_classes
        )
        (least,) = [c for c in classes if c.name == sizes.device_class]
        self.assertGreaterEqual(least.min_width_nm, s.min_width_nm)
        self.assertGreaterEqual(least.min_length_nm, s.min_length_nm)
        self.assertGreaterEqual(
            least.min_width_nm * least.min_length_nm, s.min_area_nm2
        )

    def test_high_voltage_wells_rule(self) -> None:
        """A PDK that states the rule names a well layer that its layout
        draws, a voltage, a marker and the supply at which the check reads
        a well's net; else it answers unchecked."""
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            answer = signoff_lib.load(pdk).high_voltage_wells
            with self.subTest(pdk=name):
                self.assertIn(answer.WhichOneof("answer"), ("limits", "unchecked"))
                if answer.WhichOneof("answer") != "limits":
                    continue
                rule = answer.limits
                layers = {layer.name for layer in pdk.descriptor.layout.layers}
                self.assertIn(rule.well, layers)
                self.assertGreater(value_in(rule.above, "V"), 0)
                self.assertTrue(rule.marker)
                self.assertGreater(rule.supply_scale, 0)

    def test_voltage_figures(self) -> None:
        """Every descriptor gives the voltage check its figures and their
        kind: for each device class, each polarity, and each resistor and
        capacitor class, once, and for no other; each figure a voltage, 0 or
        more, or unchecked with a reason, none left empty, which the check
        would fail on. No deck checks the voltages, so none answers them."""
        for name in _PDKS:
            descriptor = pdk_lib.load(name).descriptor
            answer = descriptor.signoff.voltages
            with self.subTest(pdk=name):
                self.assertIn(answer.WhichOneof("answer"), ("limits", "unchecked"))
            if answer.WhichOneof("answer") != "limits":
                continue
            limits = answer.limits
            with self.subTest(pdk=name):
                self.assertNotEqual(
                    limits.kind, pdk_pb2.VoltageFigures.KIND_UNSPECIFIED
                )
            for figures, classes in (
                (limits.mosfets, descriptor.device_classes),
                (limits.resistors, descriptor.resistor_classes),
                (limits.capacitors, descriptor.capacitor_classes),
                (limits.diodes, descriptor.diode_classes),
            ):
                named = [entry.device_class for entry in figures]
                self.assertEqual(sorted(named), sorted(c.name for c in classes), name)
            given: list[tuple[str, pdk_pb2.VoltageFigure]] = []
            terminal_fields = pdk_pb2.TerminalVoltages.DESCRIPTOR
            assert terminal_fields is not None
            for mosfets in limits.mosfets:
                for polarity in ("nmos", "pmos"):
                    with self.subTest(pdk=name, cls=mosfets.device_class, of=polarity):
                        self.assertTrue(mosfets.HasField(polarity))
                    terminals = getattr(mosfets, polarity)
                    given += [
                        (
                            f"{mosfets.device_class} {polarity} {field.name}",
                            getattr(terminals, field.name),
                        )
                        for field in terminal_fields.fields
                    ]
            for passive in [*limits.resistors, *limits.capacitors, *limits.diodes]:
                given.append((f"{passive.device_class} across", passive.across))
            for what, figure in given:
                with self.subTest(pdk=name, figure=what):
                    answer = figure.WhichOneof("figure")
                    self.assertIn(answer, ("at_most", "unchecked"))
                    if answer == "at_most":
                        self.assertGreaterEqual(value_in(figure.at_most, "V"), 0)
                    else:
                        self.assertTrue(figure.unchecked.reason)

    def test_electromigration_limits(self) -> None:
        """Every descriptor gives limits, which the electromigration check
        fails without, and in every column one for every wire and cut of the
        check's network that isn't unlimited, for a contact on each
        conductor below it, a steady current's no more than a reversing
        one's or the RMS current's, where the source gives those
        (`_check_limit`); and every unlimited layer is one of those."""
        for name in _PDKS:
            tech = Tech(pdk_lib.load(name))
            rules = tech.pdk.descriptor.signoff.electromigration.limits
            self.assertTrue(tech.current_limits, f"{name} gives no limits")
            cuts = [cut.name for cut in tech.rules.cuts]
            self.assertLessEqual(tech.unlimited, {*tech.wires, *cuts}, name)
            for column in rules.columns:
                celsius = value_in(column.temperature, "degC")
                for layer in tech.wires:
                    if layer in tech.unlimited:
                        continue
                    with self.subTest(pdk=name, celsius=celsius, layer=layer):
                        _check_limit(self, tech, layer, celsius)
                for cut in tech.rules.cuts:
                    if cut.name in tech.unlimited:
                        continue
                    for below in cut.below:
                        with self.subTest(
                            pdk=name, celsius=celsius, cut=cut.name, below=below
                        ):
                            _check_limit(self, tech, cut.name, celsius, below)
            temperatures = [
                value_in(column.temperature, "degC") for column in rules.columns
            ]
            self.assertEqual(len(temperatures), len(set(temperatures)), name)

    def test_figures_given_alike(self) -> None:
        """Within a column, every metal's limit gives a reversing current's
        figure or none does, and so does every cut's, and the RMS figure
        likewise, as a source tabulates them by kind of layer: so that one
        left out reads as a mistake, not as none given."""
        for name in _PDKS:
            tech = Tech(pdk_lib.load(name))
            cuts = {cut.name for cut in tech.rules.cuts}
            rules = tech.pdk.descriptor.signoff.electromigration.limits
            for column in rules.columns:
                for kind, limits in (
                    ("metals", [x for x in column.limits if x.layer not in cuts]),
                    ("cuts", [x for x in column.limits if x.layer in cuts]),
                ):
                    for figure in ("bidirectional", "rms"):
                        given = {
                            f"{x.layer}{'/' + x.below if x.below else ''}": x.HasField(
                                figure
                            )
                            for x in limits
                        }
                        with self.subTest(
                            pdk=name,
                            celsius=value_in(column.temperature, "degC"),
                            kind=kind,
                            figure=figure,
                        ):
                            self.assertLessEqual(len(set(given.values())), 1, given)

    def test_resistances(self) -> None:
        """Every descriptor gives a resistance of every wire and cut of the
        check's network, for a contact on diffusion and taps through either
        implant and on poly, low, typical and high in order."""
        for name in _PDKS:
            tech = Tech(pdk_lib.load(name))
            looked_up: list[tuple[str, str, str]] = [
                (layer, "", "") for layer in tech.wires
            ]
            for cut in tech.rules.cuts:
                for below in cut.below:
                    implants = ("nplus", "pplus") if below in ("diff", "tap") else ("",)
                    looked_up += [(cut.name, below, implant) for implant in implants]
            for layer, below, implant in looked_up:
                with self.subTest(pdk=name, layer=layer, below=below, implant=implant):
                    low, typical, high = (
                        tech.resistance(layer, corner, below, implant)
                        for corner in ("low", "typical", "high")
                    )
                    self.assertGreater(low, 0)
                    self.assertLessEqual(low, typical)
                    self.assertLessEqual(typical, high)
            self.assertTrue(set(NODE_LAYERS) <= set(tech.connects("contact")), name)


if __name__ == "__main__":
    unittest.main()
