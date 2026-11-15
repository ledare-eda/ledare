"""Tests the lowering's refusal of a via whose pads `primitives.via` would
draw empty, or whose cuts in a region it would count at a pitch of 0
(`graph_footprints._pads_drawable`), and of two cuts' region that
`via_rows.two_cuts` would draw empty, each on both sides of where the rules
would raise, on sky130A's via1 from m1 to m2 and via2 from m2 to m3; and the
rules' error that `primitives.via` gives before a later pad left empty."""

from __future__ import annotations

import unittest

from ic.ledare.layout.devices import primitives
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Via
from ic.ledare.layout.routing.lowering import graph_footprints, via_rows
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk


def _tech(
    cut: str = "via1", rule: tuple[str, int] | None = None, **fields: int
) -> Tech:
    """sky130A with ``cut``'s ``fields``, and its enclosure by ``rule``'s
    layer, on its sides and its ends, ``rule``'s value."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdks.load("sky130A").descriptor)
    (found,) = (c for c in descriptor.layout.cuts if c.name == cut)
    for name, value in fields.items():
        setattr(found, name, value)
    if rule is not None:
        layer, value = rule
        for r in descriptor.layout.rules:
            if r.layer == layer and r.other == cut:
                r.enclosure_nm = r.end_enclosure_nm = value
    return Tech(Pdk(descriptor))


def _refusal(
    tech: Tech, via: Via, regions: dict[str, Rect], around: dict | None
) -> str | None:
    try:
        graph_footprints._pads_drawable(tech, via, regions, around)
    except LayoutError as error:
        return str(error)
    return None


class PadsDrawableTest(unittest.TestCase):
    def test_a_cut_of_no_size(self) -> None:
        via = Via("v", "m1", "m2")
        self.assertEqual(
            _refusal(_tech(size_nm=0), via, {}, None),
            "v: its via1 cut 0 nm wide, which no square holds",
        )
        self.assertIsNone(_refusal(_tech(size_nm=5), via, {}, None))

    def test_a_pad_that_an_enclosure_empties(self) -> None:
        # via1 150 nm wide, enclosed by m1 by half of it below 0, and by
        # 5 nm less.
        via = Via("v", "m1", "m2")
        self.assertEqual(
            _refusal(_tech(rule=("m1", -75)), via, {}, None),
            "v: its m1 pad around its via1 cuts, enclosing them by -75 nm on their "
            "sides and -75 nm on their ends, empty",
        )
        self.assertIsNone(_refusal(_tech(rule=("m1", -70)), via, {}, None))

    def test_a_pad_that_a_matched_figure_empties(self) -> None:
        via = Via("v", "m1", "m2")
        self.assertEqual(
            _refusal(_tech(), via, {}, {"via1": {"m2": -75}}),
            "v: its m2 pad around its via1 cuts, enclosing them by -75 nm on every "
            "side, the PDK's figure for a matched device's cuts, empty",
        )
        self.assertIsNone(_refusal(_tech(), via, {}, {"via1": {"m2": -70}}))

    def test_a_region_that_the_inset_leaves_nothing_of(self) -> None:
        # via2's pads hold its cuts by m2's end enclosure, 85 nm: a region
        # 170 nm across leaves nothing, one 175 nm a 5 nm square.
        via = Via("v", "m2", "m3")
        for side, words in (
            (
                170,
                "v: its via2 cuts' region (-0.085, -0.085)-(0.085, 0.085) um, of which "
                "the inset by which their pads hold them, 85 nm, leaves nothing",
            ),
            (175, None),
        ):
            with self.subTest(side=side):
                region = {
                    "via2": Rect(
                        -(side // 2), -(side // 2), side - side // 2, side - side // 2
                    )
                }
                self.assertEqual(_refusal(_tech("via2"), via, region, None), words)

    def test_a_pitch_of_0_in_a_region(self) -> None:
        # via2 200 nm wide in a region that holds its cuts, 200 nm apart
        # below 0, a pitch of 0, and 195 nm; and the array's space.
        via = Via("v", "m2", "m3")
        region = {"via2": Rect(-1000, -1000, 1000, 1000)}
        self.assertEqual(
            _refusal(_tech("via2", space_nm=-200), via, region, None),
            "v: its via2 cuts 200 nm wide and -200 nm apart, at a pitch of 0, by "
            "which no count of them in its region divides",
        )
        self.assertIsNone(_refusal(_tech("via2", space_nm=-195), via, region, None))
        self.assertEqual(
            _refusal(
                _tech("via2", array_space_nm=-200, array_cuts=2), via, region, None
            ),
            "v: its via2 cuts 200 nm wide and -200 nm apart, at a pitch of 0, by "
            "which no count of them in its region divides",
        )
        self.assertIsNone(
            _refusal(
                _tech("via2", array_space_nm=-195, array_cuts=2), via, region, None
            )
        )


class ArrayPadsTest(unittest.TestCase):
    """An array of via2's cuts, 200 nm wide and apart, in a region that its
    pads' inset, m2's ends of 85 nm, leaves 1,000 by 200 nm: three columns
    in one row, 1,000 by 200 nm. The rules' ends are at least their sides."""

    def _refusal(self, layer: str, sides: int, ends: int, **fields: int) -> str | None:
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdks.load("sky130A").descriptor)
        for r in descriptor.layout.rules:
            if r.layer == layer and r.other == "via2":
                r.enclosure_nm, r.end_enclosure_nm = sides, ends
        (cut,) = (c for c in descriptor.layout.cuts if c.name == "via2")
        for name, value in fields.items():
            setattr(cut, name, value)
        region = {"via2": Rect(-585, -185, 585, 185)}
        return _refusal(Tech(Pdk(descriptor)), Via("v", "m2", "m3"), region, None)

    def test_its_sides_and_its_ends(self) -> None:
        # m2's pad, long along x: its sides 100 nm below 0 leave nothing of
        # the array's 200 nm across y, where its ends of 0 nm leave its
        # 1,000 along x.
        self.assertEqual(
            self._refusal("m2", -100, 0),
            "v: its m2 pad around its via2 cuts, enclosing them by -100 nm on "
            "their sides and 0 nm on their ends, empty",
        )

    def test_an_array_by_its_shorter_side(self) -> None:
        # m3's pad, long along y, its sides across x: an array of three or
        # more both ways at 100 nm apart, which one row is none, so the cuts
        # stay 200 nm apart, 1,000 nm along x, which sides of 450 nm below 0
        # leave 100 nm of, and of 500 nm nothing.
        array = {"array_space_nm": 100, "array_cuts": 3}
        self.assertIsNone(self._refusal("m3", -450, 0, **array))
        self.assertEqual(
            self._refusal("m3", -500, 0, **array),
            "v: its m3 pad around its via2 cuts, enclosing them by -500 nm on "
            "their sides and 0 nm on their ends, empty",
        )


class RulesFirstTest(unittest.TestCase):
    """sky130A's via from m1 to m3, m3's enclosure of via2 100 nm below 0,
    which empties its pad: refused there; but with m2's least width of 0,
    which `primitives.via` reads at m2's pad of via1, before, the rules'
    error there, as `primitives.via` gives it."""

    def _tech(self, no_width: bool) -> Tech:
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdks.load("sky130A").descriptor)
        for r in descriptor.layout.rules:
            if r.layer == "m3" and r.other == "via2":
                r.enclosure_nm = r.end_enclosure_nm = -100
        if no_width:
            (m2,) = (layer for layer in descriptor.layout.layers if layer.name == "m2")
            m2.min_width_nm = 0
        return Tech(Pdk(descriptor))

    def test_a_later_pad_left_empty(self) -> None:
        self.assertEqual(
            _refusal(self._tech(False), Via("v", "m1", "m3"), {}, None),
            "v: its m3 pad around its via2 cuts, enclosing them by -100 nm on "
            "their sides and -100 nm on their ends, empty",
        )

    def test_a_rule_read_before_it(self) -> None:
        via = Via("v", "m1", "m3")
        message = "sky130A's layout rules don't give the m2 width"
        with self.assertRaisesRegex(TechError, f"^{message}$"):
            _refusal(self._tech(True), via, {}, None)
        with self.assertRaisesRegex(TechError, f"^{message}$"):
            primitives.via(self._tech(True), "m1", "m3", 0, 0, "x")


class TwoCutsTest(unittest.TestCase):
    def test_two_cuts_region_left_empty(self) -> None:
        # via1 150 nm wide, its pads' inset 85 nm: two cuts side by side 470
        # nm apart below 0 leave a region 0 nm long, 465 nm 5 nm.
        via = Via("v", "m1", "m2")
        for space, words in (
            (
                -470,
                "v: two via1 cuts side by side, 150 nm wide and -470 nm apart, and "
                "their pads' inset, 85 nm, leave their region 0 by 320 nm, empty",
            ),
            (-465, None),
        ):
            with self.subTest(space=space):
                try:
                    via_rows.two_cuts(
                        _tech(space_nm=space), via, {}, {"via1": "x"}, None
                    )
                    found = None
                except LayoutError as error:
                    found = str(error)
                self.assertEqual(found, words)


if __name__ == "__main__":
    unittest.main()
