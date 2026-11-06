"""Tests a guard ring's declaration (`declarations.ring`) and what the
rows' checks refuse of it (`checking._rings`): its rows from its top tap
to its bottom tap, on one net, the rows between them the ring's net's, in
no other ring, or one ring of the other region's taps alone, which it
surrounds (`Taps.around`); and where it places its columns
(`rings.Columns`), beside the rows that it surrounds, or beside that
ring's, its tap rows spanning to their outer edges."""

from __future__ import annotations

import unittest

from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.rows import testing
from ic.ledare.layout.rows.declarations import (
    CellRow,
    DeclarationError,
    RowsError,
    Taps,
    ring,
    row,
    tap,
)
from ic.ledare.layout.rows.native import NativeRows, place
from ic.ledare.schematic.schematic import Netlist


class DeclarationTest(unittest.TestCase):
    def test_a_ring_states_its_two_taps(self) -> None:
        rows = ring(
            tap("vss", name="top", contact_rows=2),
            row("MN", name="n", sd="up"),
            tap("vss", name="bottom"),
            name="guard",
        )
        self.assertEqual(len(rows), 3)
        top, middle, bottom = rows
        assert isinstance(top, Taps) and isinstance(bottom, Taps)
        self.assertEqual((top.ring, bottom.ring), ("guard", "guard"))
        self.assertEqual(top.contact_rows, 2)
        self.assertEqual(
            repr(top), 'tap("vss", name="top", contact_rows=2, ring="guard")'
        )
        self.assertNotIsInstance(middle, Taps)

    def test_a_ring_that_isnt_one_is_refused(self) -> None:
        top, bottom = tap("vss", name="top"), tap("vss", name="bottom")
        n = row("MN", name="n", sd="up")
        for rows, wrong in (
            ((top, bottom), "a ring is its top tap"),
            ((n, top, bottom), "first and last rows are its taps"),
            ((top, n, tap("vdd", name="b")), "its top tap is on vss"),
            ((top, top, bottom), "one row of transistors or more"),
            (
                (*ring(top, n, bottom, name="inner"), n, bottom),
                "another ring's already",
            ),
        ):
            with self.subTest(wrong), self.assertRaises(DeclarationError) as raised:
                ring(*rows, name="guard")
            self.assertIn(wrong, str(raised.exception))
            self.assertIn("rings_test.py:", str(raised.exception))
        with self.assertRaises(DeclarationError) as raised:
            ring(top, n, bottom, name="a ring")
        self.assertIn("a ring's name is letters", str(raised.exception))

    def test_a_ring_around_a_ring_states_what_it_surrounds(self) -> None:
        inner = ring(
            tap("vss", name="top"),
            row("MN", name="n", sd="up"),
            tap("vss", name="bottom"),
            name="guard",
        )
        rows = ring(
            tap("vdd", name="otop"), *inner, tap("vdd", name="obot"), name="outer"
        )
        self.assertEqual(len(rows), 5)
        first, last = rows[0], rows[-1]
        assert isinstance(first, Taps) and isinstance(last, Taps)
        self.assertEqual((first.ring, first.around), ("outer", "guard"))
        self.assertEqual((last.ring, last.around), ("outer", "guard"))
        self.assertEqual(rows[1:4], inner)
        self.assertEqual(
            repr(first), 'tap("vdd", name="otop", ring="outer", around="guard")'
        )
        other = tap("vdd", name="other")
        for given, wrong in (
            ((*inner, row("MN", name="m", sd="up")), "one ring and nothing else"),
            ((tap("vss", name="a"), *inner), "one ring and nothing else"),
            (rows, "surrounds a ring already"),
        ):
            with self.subTest(wrong), self.assertRaises(DeclarationError) as raised:
                ring(other, *given, tap("vdd", name="b"), name="third")
            self.assertIn(wrong, str(raised.exception))
        with self.assertRaises(DeclarationError) as raised:
            ring(tap("vss", name="a"), *inner, tap("vss", name="b"), name="same")
        self.assertIn("its own net", str(raised.exception))


class CheckingTest(unittest.TestCase):
    def _refused(self, *rows: CellRow) -> str:
        tech = testing.tech("gf180mcuD")
        with self.assertRaises(RowsError) as raised:
            place(tech, rows, testing.inverter(tech.pdk))
        return str(raised.exception)

    def test_rows_of_another_net_in_a_ring_are_refused(self) -> None:
        """A well's tap and a PMOS row in a ring of the substrate's taps."""
        message = self._refused(
            *ring(
                tap("vss", name="top"),
                row("MN", name="n", sd="up"),
                tap("vdd", name="well"),
                row("MP", name="p", sd="down"),
                tap("vss", name="bottom"),
                name="guard",
            )
        )
        self.assertIn("in ring 'guard' on vss, but its taps are vdd", message)
        self.assertIn("in ring 'guard' on vss, but its bulk is vdd", message)

    def test_a_ring_of_one_tap_and_rings_in_rings_are_refused(self) -> None:
        tech = testing.tech("gf180mcuD")
        lone = (
            Taps("vss", name="top", ring="guard"),
            row("MN", name="n", sd="up"),
            tap("vss", name="bottom"),
            tap("vdd", name="well"),
            row("MP", name="p", sd="up"),
        )
        with self.assertRaises(RowsError) as raised:
            place(tech, lone, testing.inverter(tech.pdk))
        self.assertIn("ring 'guard' has 1 tap row", str(raised.exception))
        # Rings that overlap, stated by hand, as `ring` states none so.
        crossed = (
            Taps("vss", name="top", ring="outer"),
            Taps("vss", name="a", ring="inner"),
            row("MN", name="n", sd="up"),
            Taps("vss", name="bottom", ring="outer"),
            Taps("vss", name="b", ring="inner"),
            tap("vdd", name="well"),
            row("MP", name="p", sd="up"),
        )
        with self.assertRaises(RowsError) as raised:
            place(tech, crossed, testing.inverter(tech.pdk))
        self.assertIn("rings stand apart", str(raised.exception))

    def test_a_second_ring_is_the_other_region_s(self) -> None:
        """A ring on vdd, the PMOS's bulk, around the substrate's ring on
        vss: its taps the n-well's, its columns beyond the first ring's."""
        tech = testing.tech("gf180mcuD")
        inner = ring(
            tap("vss", name="a"),
            row("MN", name="n", sd="up"),
            tap("vss", name="b"),
            name="guard",
        )
        placed = place(
            tech,
            (
                *ring(
                    tap("vdd", name="otop"),
                    *inner,
                    tap("vdd", name="obot"),
                    name="second",
                ),
                tap("vdd", name="well"),
                row("MP", name="p", sd="up"),
            ),
            testing.inverter(tech.pdk),
        )
        self.assertEqual(
            [(r.name, r.kind, r.around) for r in placed.rings],
            [("guard", "ptap", ""), ("second", "ntap", "guard")],
        )
        # The second ring's columns beyond the first's taps by the n-well's
        # enclosure of its taps and its space from the first's.
        guard, second = placed.rings
        rows = {r.declaration.name: r for r in placed.rows}
        inner_edge = min(guard.columns[0].x0, *(rows[n].active.x0 for n in guard.taps))
        need = tech.enclosure("nwell", "tap").sides + tech.space("nwell", "tap")
        self.assertGreaterEqual(inner_edge - second.columns[0].x1, need)


class ColumnsTest(unittest.TestCase):
    def test_the_columns_stand_beside_the_rows_and_the_taps_span_them(
        self,
    ) -> None:
        """A ring around MN, its columns beyond MN's diffusion by at least
        diffusion's space to a tap, the ring's taps from the left column's
        outer edge to the right one's; MP's row, outside it, as before."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.inverter(tech.pdk)
                rows = (
                    tap("vdd", name="well"),
                    row("MP", name="p", sd="up"),
                    tap("vdd", name="middle"),
                    *ring(
                        tap("vss", name="top"),
                        row("MN", name="n", sd="down"),
                        tap("vss", name="bottom"),
                        name="guard",
                    ),
                )
                placed = place(tech, rows, devices)
                by_name = {r.declaration.name: r for r in placed.rows}
                (guard,) = placed.rings
                left, right = guard.columns
                active = by_name["n"].active
                space = tech.space("diff", "tap")
                self.assertGreaterEqual(active.x0 - left.x1, space)
                self.assertGreaterEqual(right.x0 - active.x1, space)
                for tap_name in ("top", "bottom"):
                    span = by_name[tap_name].active
                    self.assertLessEqual(span.x0, left.x0)
                    self.assertGreaterEqual(span.x1, right.x1)
                unringed = place(
                    tech,
                    (
                        rows[0],
                        rows[1],
                        rows[2],
                        tap("vss", name="top"),
                        row("MN", name="n", sd="down"),
                        tap("vss", name="bottom"),
                    ),
                    devices,
                )
                before = {r.declaration.name: r for r in unringed.rows}
                self.assertEqual(by_name["p"].active, before["p"].active)
                self.assertEqual(placed.rings[0].rows, ("n",))


def _covered(target: Rect, rects: list[Rect]) -> bool:
    """Whether the union of `rects` covers `target`."""
    clipped = [
        Rect(
            max(r.x0, target.x0),
            max(r.y0, target.y0),
            min(r.x1, target.x1),
            min(r.y1, target.y1),
        )
        for r in rects
        if r.overlaps(target)
    ]
    return union_area(clipped) == target.width * target.height


def _arrays(name: str) -> NativeRows:
    """A ring of taps of four rows of contacts around a short row, MS, of
    two fingers 0.5 um wide, and a long one, ML, of two 4 um wide, a tap row
    of its net between them: on gf180mcuD, whose contacts keep CO.2b's
    larger space in an array of 4 x 4 or more, the column's span beside MS
    holds too few contacts along it for an array, and the span beside ML
    enough."""
    tech = testing.tech(name)
    core = tech.pdk.device_class("core")
    netlist = Netlist()
    for device, width in (("MS", 1000), ("ML", 8000)):
        netlist.add(
            device,
            core.nmos(w=width, l=core.min_length_nm, fingers=2),
            d=device.lower(),
            g="g",
            s="vss",
            b="vss",
        )
    rows = ring(
        tap("vss", name="top", contact_rows=4),
        row("MS", name="short", sd="up"),
        tap("vss", name="middle", contact_rows=4),
        row("ML", name="long", sd="down"),
        tap("vss", name="bottom", contact_rows=4),
        name="guard",
    )
    return place(tech, rows, testing.devices(netlist))


class ArraysTest(unittest.TestCase):
    def test_a_column_keeps_one_geometry_across_its_spans(self) -> None:
        """Each column, as wide in both spans, its contacts within its tap
        and its metal, and its implant enclosing its tap as placement
        placed it; on gf180mcuD, its contacts at CO.2b's space both ways in
        both spans and from the tap rows' contacts, the long span an array
        of its own and the short one too few along for one."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                placed = _arrays(name)
                (guard,) = placed.rings
                strap = tech.cut("contact").above
                metal = [s.rect for s in guard.shapes if s.layer == strap]
                cuts = [s.rect for s in guard.shapes if s.layer == "contact"]
                reach = tech.enclosure("pplus", "tap").sides
                implant = [s.rect for s in placed.shapes if s.layer == "pplus"]
                middle = next(
                    r.active for r in placed.rows if r.declaration.name == "middle"
                )
                cut = tech.cut("contact")
                for column in guard.columns:
                    taps = [
                        s.rect
                        for s in guard.shapes
                        if s.layer == "tap" and s.rect.x0 == column.x0
                    ]
                    self.assertEqual(taps, [column])
                    own = [c for c in cuts if column.x0 <= c.x0 and c.x1 <= column.x1]
                    self.assertEqual(
                        len(own), len([c for c in cuts if column.overlaps(c)])
                    )
                    for c in own:
                        self.assertTrue(_covered(c, metal), c)
                    self.assertTrue(
                        _covered(
                            Rect(
                                column.x0 - reach,
                                column.y0,
                                column.x1 + reach,
                                column.y1,
                            ),
                            implant,
                        )
                    )
                    # The short span above the middle tap, the long one
                    # below it: each four contacts across, at the array's
                    # space both ways where the PDK has one, the short
                    # span's too, as its contacts may join the tap rows' in
                    # one array, which the deck reads by their distance.
                    space = cut.array_space_nm or cut.space_nm
                    for span, long in (
                        ([c for c in own if c.y0 > middle.y1], False),
                        ([c for c in own if c.y1 < middle.y0], True),
                    ):
                        xs = sorted({c.x0 for c in span})
                        ys = sorted({c.y0 for c in span})
                        self.assertEqual(len(xs), 4, (long, xs))
                        self.assertEqual(xs[1] - xs[0] - cut.size_nm, space)
                        if len(ys) > 1:
                            self.assertEqual(ys[1] - ys[0] - cut.size_nm, space)
                        if long:
                            self.assertGreaterEqual(len(ys), 4)
                    # The column's contacts at least the array's space from
                    # the tap rows' within its width.
                    theirs = [
                        s.rect
                        for s in placed.shapes
                        if s.layer == "contact"
                        and column.x0 <= s.rect.x0
                        and s.rect.x1 <= column.x1
                        and s.rect not in own
                    ]
                    self.assertTrue(theirs)
                    self.assertGreaterEqual(
                        min(a.distance(b) for a in own for b in theirs), space
                    )


if __name__ == "__main__":
    unittest.main()
