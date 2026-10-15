"""Tests reading PDKs' layout rules, and checks the rules of every PDK
descriptor for what the layout code needs."""

from __future__ import annotations

import unittest

from google.protobuf import text_format

from ic.ledare.layout.tech import Enclosure, Tech, TechError
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2

# Every PDK descriptor in ic/ledare/pdk.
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

# Rules that mos.py, rows.py and layout.py look up by name, besides the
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
"""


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

    def test_wide_metal(self) -> None:
        """met4.5b: more space next to met4 wider than 3 um; M4.2b and MT.2b
        next to metal wider than 10 um. None for layers without a rule."""
        self.assertEqual(self.sky130.wide_space("m4", 3000), 0)
        self.assertEqual(self.sky130.wide_space("m4", 3005), 400)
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
    """Every PDK descriptor's layout rules are complete and consistent."""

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
                if rules.fill_exclusion:
                    named.add(rules.fill_exclusion)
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
            self.assertGreater(tech.rules.max_tap_distance_nm, 0, name)


if __name__ == "__main__":
    unittest.main()
