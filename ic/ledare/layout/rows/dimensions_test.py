"""Tests the routing's dimensions from the PDKs' rules (`dimensions`)."""

from __future__ import annotations

import dataclasses
import unittest

from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import testing
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.tech import Tech

# Rules that the dimensions must round, unlike the PDKs': odd numbers of
# grid steps, which widths and pitches round to even ones, and of nm, whose
# halves round up on a 1 nm grid; and a least area of "m2" that no whole
# number of grid steps of track has exactly. With more space between "m2"
# tracks than between the pads of vias on "m1", and wider "m3" than the
# vias' pads on it, other rules than the PDKs' set the pitch and the
# columns.
_ODD = {
    ("m1", "min_space_nm"): 145,
    ("m2", "min_width_nm"): 285,
    ("m2", "min_space_nm"): 205,
    ("m2", "min_area_nm2"): 69700,
    ("m3", "min_width_nm"): 345,
    ("m3", "min_space_nm"): 305,
}


def _techs() -> dict[str, Tech]:
    """The PDKs, and sky130A with odd rules, on its grid and on 1 nm."""
    techs = {name: testing.tech(name) for name in testing.PDKS}
    techs["sky130A, odd"] = testing.varied("sky130A", _ODD)
    techs["sky130A, odd, 1 nm grid"] = testing.varied("sky130A", _ODD, grid=1)
    return techs


def _pad_half(routing: Dimensions) -> int:
    """How far a track reaches past the strap or column at its end: half
    the widest via pad on "m2"."""
    return max(routing.via1_m2.width, routing.via2_m2.width) // 2


class DimensionsTest(unittest.TestCase):
    def test_widths_and_pitches_are_even_numbers_of_grid_steps(self) -> None:
        """So that half of one is on the grid too: a track centred on the
        grid has its edges on it."""
        for name, tech in _techs().items():
            routing = dimensions(tech)
            lengths = {
                "track": routing.track,
                "pitch": routing.pitch,
                "column": routing.column,
                "column_pitch": routing.column_pitch,
                "min_track": routing.min_track,
            }
            for length, value in lengths.items():
                with self.subTest(name, length=length):
                    self.assertEqual(value % (2 * tech.grid), 0)

    def test_lengths_are_on_the_grid(self) -> None:
        """Every length, and every coordinate of the via pads."""
        for name, tech in _techs().items():
            routing = dimensions(tech)
            for field in dataclasses.fields(routing):
                value = getattr(routing, field.name)
                with self.subTest(name, length=field.name):
                    if isinstance(value, Rect):
                        coordinates = [value.x0, value.y0, value.x1, value.y1]
                    else:
                        coordinates = [value]
                    for coordinate in coordinates:
                        self.assertEqual(coordinate % tech.grid, 0)

    def test_via_pads_enclose_their_cuts_as_the_rules_require(self) -> None:
        """Centred on the origin, with the enclosure of the cut's ends
        along the strap (y) or the track (x), and of its sides across."""
        for name, tech in _techs().items():
            routing = dimensions(tech)
            pads = (
                ("via1_m1", routing.via1_m1, "m1", "via1", False),
                ("via1_m2", routing.via1_m2, "m2", "via1", True),
                ("via2_m2", routing.via2_m2, "m2", "via2", True),
            )
            for pad_name, pad, layer, cut, horizontal in pads:
                with self.subTest(name, pad=pad_name):
                    self.assertEqual((pad.x0, pad.y0), (-pad.x1, -pad.y1))
                    size = tech.cut(cut).size_nm
                    enclosure = tech.enclosure(layer, cut)
                    along, across = (
                        (pad.width, pad.height)
                        if horizontal
                        else (pad.height, pad.width)
                    )
                    self.assertGreaterEqual(along, size + 2 * enclosure.ends)
                    self.assertGreaterEqual(across, size + 2 * enclosure.sides)
                    self.assertGreaterEqual(across, tech.width(layer))

    def test_straps_hold_a_via_along_them(self) -> None:
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                via1 = tech.cut("via1").size_nm
                sides = tech.enclosure("m1", "via1").sides
                self.assertGreaterEqual(routing.strap, via1 + 2 * sides)
                self.assertGreaterEqual(routing.strap, tech.width("m1"))

    def test_tracks_are_the_least_that_hold_their_vias(self) -> None:
        """At least the width of "m2" and as tall as the via pads on it:
        the least even number of grid steps that is."""
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                least = max(
                    tech.width("m2"), routing.via1_m2.height, routing.via2_m2.height
                )
                self.assertGreaterEqual(routing.track, least)
                self.assertLess(routing.track - 2 * tech.grid, least)

    def test_pitch_keeps_tracks_and_via_pads_apart(self) -> None:
        """Neighbouring tracks keep the space of "m2", and the via pads on
        them the space of their layer, even where a strap from below ends
        on one at the x where a strap from above ends on the other. One
        even number of grid steps less, something would be too close."""
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)

                def apart(pitch: int) -> bool:
                    return (
                        pitch - routing.track >= tech.space("m2")
                        and pitch - routing.via1_m1.height >= tech.space("m1")
                        and pitch - routing.via1_m2.height >= tech.space("m2")
                        and pitch - routing.via2_m2.height >= tech.space("m2")
                    )

                self.assertTrue(apart(routing.pitch))
                self.assertFalse(apart(routing.pitch - 2 * tech.grid))
                self.assertEqual(routing.track_space, tech.space("m2"))

    def test_margin_keeps_the_nearest_tracks_pads_clear_of_the_row(self) -> None:
        """A via's pad on the track nearest a row, a margin from its edge,
        keeps the space of "m1" from the row's straps; a grid step nearer,
        it wouldn't."""
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                pad = routing.via1_m1
                self.assertGreaterEqual(routing.margin + pad.y0, tech.space("m1"))
                self.assertLess(routing.margin - tech.grid + pad.y0, tech.space("m1"))

    def test_columns_hold_their_vias_and_keep_the_space_of_m3(self) -> None:
        """A column is the least even number of grid steps wide that is at
        least the width of "m3" and holds the vias from "m2" and to "m4"
        with their enclosure on the sides; columns a pitch apart keep the
        space of "m3", and one even number of grid steps closer, don't."""
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                least = max(
                    [tech.width("m3")]
                    + [
                        tech.cut(cut).size_nm + 2 * tech.enclosure("m3", cut).sides
                        for cut in ("via2", "via3")
                    ]
                )
                self.assertGreaterEqual(routing.column, least)
                self.assertLess(routing.column - 2 * tech.grid, least)
                space = routing.column_pitch - routing.column
                self.assertGreaterEqual(space, tech.space("m3"))
                self.assertLess(space - 2 * tech.grid, tech.space("m3"))

    def test_min_track_is_the_least_length_for_the_area_of_m2(self) -> None:
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                area = tech.area("m2")
                self.assertGreaterEqual(routing.min_track * routing.track, area)
                shorter = routing.min_track - 2 * tech.grid
                self.assertLess(shorter * routing.track, area)

    def test_min_track_is_0_without_a_least_area(self) -> None:
        tech = testing.varied("sky130A", {("m2", "min_area_nm2"): 0})
        self.assertEqual(dimensions(tech).min_track, 0)

    def test_straps_a_clearance_apart_keep_the_space_of_m1(self) -> None:
        """Centre to centre: straps or via pads on "m1" a clearance apart
        keep its space, and a grid step closer, the widest don't."""
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                widest = max(routing.strap, routing.via1_m1.width)
                self.assertGreaterEqual(routing.clearance - widest, tech.space("m1"))
                self.assertLess(
                    routing.clearance - tech.grid - widest, tech.space("m1")
                )

    def test_straps_a_landing_apart_have_vias_of_their_own(self) -> None:
        """Straps of a net a landing apart, centre to centre, keep their
        vias the space of "via1" apart, and their pads clear of each
        other's; a grid step closer, one or the other wouldn't."""
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                via1 = tech.cut("via1")

                def own(distance: int) -> bool:
                    widest = max(routing.strap, routing.via1_m1.width)
                    return (
                        distance - via1.size_nm >= via1.space_nm
                        and distance - widest >= tech.space("m1")
                    )

                self.assertTrue(own(routing.landing))
                self.assertFalse(own(routing.landing - tech.grid))

    def test_mirror_images_tracks_on_one_index_keep_apart_at_the_axis(
        self,
    ) -> None:
        """Mirror images' straps or columns `axis` from the axis, x and -x:
        their tracks, which reach half a via pad past them towards it, keep
        the space of "m2" across it; a grid step nearer, they wouldn't."""
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                end = routing.axis - _pad_half(routing)
                self.assertGreaterEqual(2 * end, tech.space("m2"))
                self.assertLess(2 * (end - tech.grid), tech.space("m2"))

    def test_crossing_nets_change_tracks_clear_of_each_other(self) -> None:
        """One net steps from a track to the next on "m2" a track wide,
        centred `jog` from the axis; the other's track there ends as far
        the other side of the axis, and keeps the space of "m2" from the
        step; a grid step nearer the axis, it wouldn't."""
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                half = routing.track // 2

                def gap(jog: int) -> int:
                    # From the step's edge nearer the axis to the end of the
                    # other net's track.
                    return (jog - half) - (-jog + half)

                self.assertGreaterEqual(gap(routing.jog), tech.space("m2"))
                self.assertLess(gap(routing.jog - tech.grid), tech.space("m2"))

    def test_crossing_nets_columns_meet_tracks_that_end_short_of_the_step(
        self,
    ) -> None:
        """A track that ends the space of "m2" short of the other net's
        step still holds the via pad of a column `twist` from the axis,
        which a grid step nearer it wouldn't; and the columns keep as far
        from the axis as other mirror images' do."""
        for name, tech in _techs().items():
            with self.subTest(name):
                routing = dimensions(tech)
                end = routing.jog + routing.track // 2 + tech.space("m2")
                pad = _pad_half(routing)
                self.assertGreaterEqual(routing.twist - pad, end)
                self.assertLess(routing.twist - tech.grid - pad, end)
                self.assertGreaterEqual(routing.twist, routing.axis)


if __name__ == "__main__":
    unittest.main()
