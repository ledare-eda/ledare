"""The lowering holds a MIM capacitor's bottom plate as its decks grow it,
whatever the net, and a cut on its plate cut's GDS layer its space from the
top plate (plate_reach_case.py; plate_reach_check_test runs the decks on
what these accept)."""

from __future__ import annotations

import math
import unittest

from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.routing.lowering import Unproven
from ledare.layout.routing.lowering.plate_reach_case import Case, build
from ledare.pdk import pdk as pdks

GF180 = pdks.load("gf180mcuD")
SKY130 = pdks.load("sky130A")


def _reach(case: Case) -> int:
    rules = case.tech.rules.capacitors
    return next(c.plate_reach_nm for c in rules if c.bottom == case.bottom)


def _routed(case: Case, layer: str) -> list[Shape]:
    """The shapes on `layer` that the routing drew, of the vias' and
    segments' owners."""
    return [
        s
        for s in case.layout.cell.shapes
        if s.layer == layer and not any(s.rect == p for p in case.plates)
    ]


def _gap(a: Rect, b: Rect) -> float:
    """The distance between two rectangles, 0 where they touch."""
    dx = max(b.x0 - a.x1, a.x0 - b.x1, 0)
    dy = max(b.y0 - a.y1, a.y0 - b.y1, 0)
    return math.hypot(dx, dy)


class PlateReachTest(unittest.TestCase):
    def test_a_via_on_a_gf180mcuD_plate_is_refused(self) -> None:
        """At origin/main the lowering drew it, its cut 0.33 um from the top
        plate and its pad past the plate's side: MIMTM.1, .2 and .5. The
        proof now lacks the stub's and the via's pad's space from the plate
        as the decks grow it (MIMTM.1) and the via's cut's from the top
        plate (MIMTM.5)."""
        with self.assertRaises(Unproven) as caught:
            build(GF180, leg=0)
        lacks = {
            (k.first, k.first_layer, k.second_layer) for k in caught.exception.lacks
        }
        self.assertLessEqual(
            {("stub0", "m4", "m4"), ("v0", "m4", "m4"), ("v0", "via4", "capm")},
            lacks,
        )

    def test_the_plates_lack_is_worded(self) -> None:
        """Where the plate is all that the proof lacks, at a leg's foot within
        1.2 um of it, the words say the plate's space and reach."""
        with self.assertRaises(Unproven) as caught:
            build(GF180, leg=1500)
        self.assertIn(
            "v0 (m4, bottom) and existing geometry (m4, bottom) lack a proven "
            "separation of 1.2 um from a MIM capacitor's bottom plate as the "
            "decks grow it 1.06 um from its top plate, whatever the net",
            str(caught.exception),
        )

    def test_a_leg_that_ends_within_the_reach_is_refused(self) -> None:
        """0.44 um: the stub runs on from within the decks' plate, which
        grows it, so that the pad 1.2 um past the foot is under 1.2 um from
        it (MIMTM.1 x4 on gf180mcuD): no order keeps it from the stub."""
        with self.assertRaises(Unproven) as caught:
            build(GF180, leg=440, held=True)
        self.assertIn("stub0 (m4, bottom) and unit0", str(caught.exception))

    def test_a_leg_to_the_reach_is_steered_clear(self) -> None:
        """0.46 um: the stub runs on from where the decks' plate ends, and
        the order completion keeps the vias' pads 1.2 um from it."""
        case = build(GF180, leg=460, held=True)
        reach = _reach(case)
        edge = min(t.y0 for t in case.tops) - reach
        cuts = _routed(case, case.cut)
        self.assertEqual(len(cuts), 4)
        pads = [
            s
            for s in _routed(case, case.bottom)
            if s.rect.width > case.wire and any(s.rect.overlaps(c.rect) for c in cuts)
        ]
        self.assertEqual(len(pads), 2)
        for pad in pads:
            self.assertGreaterEqual(edge - pad.rect.y1, 1200, pad)

    def test_the_end_pads_rooms_are_steered_clear_too(self) -> None:
        """0.46 um, held: the room that the lowering keeps for the end pad
        that G13 draws at each via's cut on the plate's layer stands the
        capacitor's space from the decks' plate too, whatever its net, so
        that G13 has room for the pad where the deck passes it. Here the
        unit's object holds each room off its box, as an order against an
        object does; where nothing holds a room, the proof refuses it and the
        completion offers the order (proofs_tests.rs, open_orders_tests.rs,
        `an_end_pads_room_...`, `completion_holds_an_end_pads_room_...`)."""
        case = build(GF180, leg=460, held=True)
        edge = min(t.y0 for t in case.tops) - _reach(case)
        rooms = [r for _, r in case.drawn.end_rooms if r.layer == case.bottom]
        self.assertEqual(len(rooms), 2, case.drawn.end_rooms)
        for room in rooms:
            self.assertGreaterEqual(edge - room.rect.y1, 1200, room)

    def test_a_long_leg_is_accepted(self) -> None:
        """A leg as the CDAC draws one, its via the plate's space and more
        below the plate: drawn where it lands."""
        case = build(GF180, leg=3000)
        self.assertEqual(len(_routed(case, case.cut)), 4)

    def test_a_via_on_a_sky130A_plate_keeps_the_top_plates_space(self) -> None:
        """sky130A states no reach: the via lands on the plate, as its decks
        allow, the order completion keeping its cuts 0.4 um from the top
        plate, the capacitor's contact space, as a seam holds them (at
        origin/main, 0.23 um). Where no object holds the plate, nothing can
        steer the via, which the proof then refuses."""
        case = build(SKY130, leg=0, held=True)
        cuts = _routed(case, case.cut)
        self.assertEqual(len(cuts), 4)
        for cut in cuts:
            for top in case.tops:
                self.assertGreaterEqual(_gap(cut.rect, top), 400, cut)
        with self.assertRaises(Unproven) as caught:
            build(SKY130, leg=0)
        self.assertIn(
            ("v0", "via3", "capm"),
            {(k.first, k.first_layer, k.second_layer) for k in caught.exception.lacks},
        )

    def test_routed_metal_stands_out_of_the_reach(self) -> None:
        """Every routed shape of a bottom plate's layer, but a stub that runs
        on from a leg's foot, stands the capacitor's space from the drawn
        plate, which encloses the top plate by the rules' enclosure, so
        outside the plate's reach (1.8 um from FuseTop on gf180mcuD, past
        1.06): no routed cut stands where MIMTM.2 asks 0.4 um of Metal4
        around it, which the proof therefore doesn't hold. A change to
        these figures that would bring routed metal within the reach fails
        here."""
        checked = 0
        for pdk in (GF180, SKY130):
            tech = build(pdk, leg=3000).tech
            for rules in tech.rules.capacitors:
                if not rules.plate_reach_nm:
                    continue
                enclosure = tech.enclosure(rules.bottom, rules.plate).sides
                beyond = rules.plate_reach_nm - enclosure
                with self.subTest(pdk=pdk.name):
                    self.assertGreater(rules.space_nm + enclosure, rules.plate_reach_nm)
                    # The reach's corner, nearest the plate's.
                    self.assertGreater(rules.space_nm, beyond * math.sqrt(2))
                checked += 1
        self.assertEqual(checked, 1)


if __name__ == "__main__":
    unittest.main()
