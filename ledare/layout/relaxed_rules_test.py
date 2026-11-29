# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests G13's finishing of a cell's metal (relaxed_rules.py) on
gf180mcuD's rules, whose m3 is 280 nm wide and apart, 310 nm wide and
apart where G13 relaxes it: lines widened where room allows, mirrored and
matched lines alike or not at all, whatever order they were drawn in;
why the pass leaves each line; its check of the finished cell; and its
end pads at cuts, with the same-net fill of the notches that they would
leave."""

from __future__ import annotations

import itertools
import unittest
from collections.abc import Callable, Collection, Iterator, Sequence
from typing import Any, cast

from ledare.layout import _core, connectivity, relaxed_rules, spacing
from ledare.layout.cell import Cell, G13Line, Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.relaxed_rules import (
    EndPad,
    KeepOff,
    Room,
    Widening,
    WidthOutcome,
)
from ledare.layout.tech import Tech
from ledare.layout.techniques import (
    LeastEnclosures,
    LeastEndCaps,
    LeastSpaces,
    LeastWidths,
    NoEndPads,
    NoNotchFill,
)
from ledare.pdk import pdk as pdk_lib

GF = Tech(pdk_lib.load("gf180mcuD"))
BOX = Rect(-3000, -3000, 3000, 3000)


def _cell(
    lines: Sequence[tuple[str, Rect]], box: Rect = BOX, layer: str = "m3"
) -> Cell:
    cell = Cell("g13")
    cell.add("ndmy", box)
    for net, rect in lines:
        cell.add(layer, rect, net)
    return cell


def _widen(
    lines: Sequence[tuple[str, Rect]],
    box: Rect = BOX,
    **options: Any,
) -> tuple[Cell, list[Widening], list[WidthOutcome]]:
    """The cell of `lines` within `box`, what G13 adds to it, and why it
    leaves the lines it doesn't widen by the whole figure."""
    cell = _cell(lines, box)
    outcomes: list[WidthOutcome] = []
    added = relaxed_rules.widen_lines(
        cell, GF, list(cell.shapes), outcomes=outcomes, **options
    )
    return cell, added, outcomes


def _strips(added: Sequence[Widening]) -> tuple[tuple[str, Rect], ...]:
    return tuple(sorted((w.line.net, r) for w in added for r in w.added))


def _reflected(rect: Rect) -> Rect:
    return Rect(-rect.x1, rect.y0, -rect.x0, rect.y1)


def _reasons(outcomes: Sequence[WidthOutcome]) -> dict[str, str]:
    return {o.line.net: o.reason for o in outcomes}


def _line(net: str, x0: int, layer: str = "m3", width: int = 280) -> Shape:
    return Shape(layer, Rect(x0, -2000, x0 + width, 2000), net)


class WideningTest(unittest.TestCase):
    def test_mirrored_lines_split_the_free_width(self) -> None:
        _, added, _ = _widen(
            [
                ("a", Rect(-1000, -2000, -720, 2000)),
                ("b", Rect(720, -2000, 1000, 2000)),
            ],
            net_images={"a": "b", "b": "a"},
        )
        self.assertEqual(len(added), 2)
        self.assertEqual({w.nm for w in added}, {30})
        self.assertEqual({s.width for w in added for s in w.added}, {15})
        by_net = {w.line.net: w for w in added}
        self.assertEqual(
            {_reflected(r) for r in by_net["a"].added}, set(by_net["b"].added)
        )

    def test_a_line_on_the_mirror_axis_takes_its_one_free_side(self) -> None:
        for reflected, expected in (
            (False, Rect(140, -2000, 170, 2000)),
            (True, Rect(-170, -2000, -140, 2000)),
        ):
            near = Rect(-900, -2000, -430, 2000)
            _, added, _ = _widen(
                [
                    ("a", Rect(-140, -2000, 140, 2000)),
                    ("a", _reflected(near) if reflected else near),
                ]
            )
            self.assertEqual([w.added for w in added], [(expected,)])

    def test_a_mirror_pair_widens_alike_or_not_at_all(self) -> None:
        """b is crowded, a free: neither widens; a, which had room, for
        want of its image's, b by what stops it, whichever is drawn on
        which side."""
        lines = [
            ("a", Rect(-1000, -2000, -720, 2000)),
            ("b", Rect(720, -2000, 1000, 2000)),
            ("c", Rect(300, -2000, 710, 2000)),
            ("d", Rect(1010, -2000, 1400, 2000)),
        ]
        for reflected in (False, True):
            _, added, outcomes = _widen(
                [(n, _reflected(r) if reflected else r) for n, r in lines],
                net_images={"a": "b", "b": "a"},
            )
            self.assertEqual(added, [])
            self.assertEqual(
                _reasons(outcomes),
                {"a": relaxed_rules.IMAGE_BLOCKED, "b": "no room: c's m3"},
            )

    def test_a_matched_group_of_three_widens_alike_in_every_order(self) -> None:
        """Three matched lines equally spaced are one group, which splits
        each line alike, whichever order they were drawn in: drawn in order
        abc, the pass had widened a and b, in order cba, c and b, and in
        order bac, none."""
        routes = {
            "a": Rect(-800, -2000, -520, 2000),
            "b": Rect(0, -2000, 280, 2000),
            "c": Rect(800, -2000, 1080, 2000),
        }
        expected = tuple(
            sorted(
                (net, strip)
                for net, rect in routes.items()
                for strip in (
                    Rect(rect.x0 - 15, rect.y0, rect.x0, rect.y1),
                    Rect(rect.x1, rect.y0, rect.x1 + 15, rect.y1),
                )
            )
        )
        for order in itertools.permutations("abc"):
            with self.subTest(order="".join(order)):
                _, added, outcomes = _widen(
                    [(net, routes[net]) for net in order], matched_nets=set(order)
                )
                self.assertEqual(_strips(added), expected)
                self.assertEqual(outcomes, [])

    def test_a_matched_group_widens_none_where_one_member_has_no_room(self) -> None:
        _, added, outcomes = _widen(
            [
                ("a", Rect(-800, -2000, -520, 2000)),
                ("b", Rect(0, -2000, 280, 2000)),
                ("c", Rect(800, -2000, 1080, 2000)),
                ("d", Rect(1370, -2000, 2000, 2000)),
            ],
            matched_nets={"a", "b", "c"},
        )
        self.assertEqual(added, [])
        self.assertEqual(
            _reasons(outcomes),
            {
                "a": relaxed_rules.GROUP_BLOCKED,
                "b": relaxed_rules.GROUP_BLOCKED,
                "c": f"{relaxed_rules.GROUP_SPLIT}: d's m3",
            },
        )

    def test_a_mirror_pair_and_a_matched_line_beside_it_add_each_strip_once(
        self,
    ) -> None:
        """a and c are mirror images, and b, on the axis, is matched with
        them: one group, each line split once, not a twice, once with c
        and once with b."""
        for order in itertools.permutations("abc"):
            routes = {
                "a": Rect(-1080, -2000, -800, 2000),
                "b": Rect(-140, -2000, 140, 2000),
                "c": Rect(800, -2000, 1080, 2000),
            }
            with self.subTest(order="".join(order)):
                cell, added, _ = _widen(
                    [(net, routes[net]) for net in order],
                    net_images={"a": "c", "c": "a"},
                    matched_nets={"a", "b", "c"},
                )
                self.assertEqual(sorted(w.line.net for w in added), ["a", "b", "c"])
                strips = [(s.layer, s.rect) for s in cell.shapes if s.relaxed_strip]
                self.assertEqual(len(strips), len(set(strips)))
                self.assertEqual(len(strips), 6)

    def test_competing_lines_take_mirror_images_in_either_order(self) -> None:
        """Two lines 330 nm apart can't both split, which brings them 300
        nm apart, under the relaxed 310: neither takes the split, and each
        then takes its outer side, mirror images, in either order. Drawn in
        order ab, the pass had split a and widened b outward alone."""
        routes = {
            "a": Rect(-445, -2000, -165, 2000),
            "b": Rect(165, -2000, 445, 2000),
        }
        found = []
        for order in ("ab", "ba"):
            _, added, _ = _widen([(net, routes[net]) for net in order])
            found.append(_strips(added))
        self.assertEqual(found[0], found[1])
        self.assertEqual(
            found[0],
            (
                ("a", Rect(-475, -2000, -445, 2000)),
                ("b", Rect(445, -2000, 475, 2000)),
            ),
        )

    def test_permuting_or_mirroring_the_lines_changes_nothing_but_mirrors(
        self,
    ) -> None:
        lines = [
            ("p", Rect(-1500, -2000, -1220, 2000)),
            ("q", Rect(1220, -2000, 1500, 2000)),
            ("a", Rect(-445, -2000, -165, 2000)),
            ("b", Rect(165, -2000, 445, 2000)),
            ("s", Rect(2000, -1000, 2280, 1500)),
        ]
        images = {"p": "q", "q": "p"}
        first = None
        for order in itertools.permutations(lines):
            _, added, outcomes = _widen(order, net_images=images)
            found = (
                _strips(added),
                sorted((o.line.net, o.line.rect, o.reason) for o in outcomes),
            )
            if first is None:
                first = found
            self.assertEqual(found, first)
        assert first is not None
        _, added, _ = _widen(
            [(net, _reflected(rect)) for net, rect in lines], net_images=images
        )
        self.assertEqual(
            sorted((net, _reflected(r)) for net, r in _strips(added)),
            sorted(first[0]),
        )

    def test_a_wide_neighbour_keeps_its_own_space(self) -> None:
        """A 10.1 x 12 um plate is wide metal, which GF180MCU keeps 300 nm
        from other metal: a's step of 20 nm toward it, which the plate's
        280 nm least space had let it take, is too near."""
        _, added, _ = _widen(
            [
                ("b", Rect(-560, 0, -280, 3000)),
                ("a", Rect(0, 0, 280, 3000)),
                ("plate", Rect(580, -6000, 10680, 6000)),
            ],
            Rect(-3000, -7000, 13000, 7000),
        )
        self.assertNotIn("a", [w.line.net for w in added])

    def test_keeps_the_box_and_the_abutment_margin(self) -> None:
        """a stands the abutment margin from the abutting right edge, 155
        nm, half m3's drawn space (`Tech.drawn_space`), so it widens left
        alone; b, crowded at the drawn space 310 nm from it, leaves it
        nothing."""
        for crowded in (False, True):
            lines = [("a", Rect(565, -1500, 845, 1500))]
            if crowded:
                lines.append(("b", Rect(-100, -1500, 255, 1500)))
            cell, added, _ = _widen(
                lines, Rect(-2000, -2000, 1000, 2000), abutting={"right"}
            )
            self.assertEqual(cell.bbox, Rect(-2000, -2000, 1000, 2000))
            self.assertEqual(
                [w.added for w in added],
                [] if crowded else [(Rect(535, -1500, 565, 1500),)],
            )

    def test_a_dfm2_pair_takes_the_largest_step_that_fits(self) -> None:
        """a and b at m3's least space, 280 nm, which a block's
        `least_spaces` lets them stand at where the layout draws two nets
        at the relaxed 310, take the largest grid step that keeps it; at
        310 they take the whole figure."""
        stated = LeastSpaces(("a",), ("m3",), "a pitch-matched bus")
        for gap, expected in ((280, 25), (310, 30)):
            _, added, outcomes = _widen(
                [
                    ("a", Rect(0, 0, 280, 3000)),
                    ("b", Rect(280 + gap, 0, 560 + gap, 3000)),
                ],
                Rect(-2000, -2000, 3000, 5000),
                least_spaces=[stated],
            )
            self.assertEqual({w.nm for w in added}, {expected})
            self.assertEqual({w.line.net for w in added}, {"a", "b"})
            self.assertEqual(
                _reasons(outcomes),
                dict.fromkeys("ab", relaxed_rules.STEP) if expected < 30 else {},
            )

    def test_a_line_without_room_widens_a_supported_stretch(self) -> None:
        for half_gap, expected in ((600, True), (450, False)):
            cell = _cell([])
            line = cell.add("m3", Rect(-140, -2000, 140, 2000), "a")
            cell.add("m3", Rect(140, -2000, 170, -half_gap), "a")
            cell.add("m3", Rect(140, half_gap, 170, 2000), "a")
            cell.add("m3", Rect(450, -2000, 700, -1000), "b")
            cell.add("m3", Rect(-700, -half_gap, -450, half_gap), "c")
            outcomes: list[WidthOutcome] = []
            added = relaxed_rules.widen_lines(
                cell, GF, list(cell.shapes), outcomes=outcomes
            )
            partial = [w for w in added if w.line == line]
            self.assertEqual(bool(partial), expected)
            if expected:
                self.assertTrue(partial[0].partial)
                self.assertEqual(partial[0].added, (Rect(140, -600, 170, 600),))
                self.assertIn(WidthOutcome(line, relaxed_rules.PARTIAL), outcomes)

    def test_sky130a_has_no_width_figure(self) -> None:
        sky = Tech(pdk_lib.load("sky130A"))
        cell = _cell([("a", Rect(-150, -2000, 150, 2000))])
        before = tuple(cell.shapes)
        self.assertEqual(relaxed_rules.widen_lines(cell, sky, list(before)), [])
        self.assertEqual(tuple(cell.shapes), before)


class RoomTest(unittest.TestCase):
    """What keeps G13's whole figure from a line: a's m3, 0 to 280 nm, has
    room unless the shapes beside it, on both sides, stop each way to
    widen it."""

    def setUp(self) -> None:
        self.line = Shape("m3", Rect(0, 0, 280, 3000), "a")

    def _room(self, shapes: Sequence[Shape], **options: Any) -> bool:
        return relaxed_rules.full_width_room(
            GF, self.line, [self.line, *shapes], Room(GF, BOX, **options)
        )

    def test_a_line_alone_has_room(self) -> None:
        self.assertTrue(self._room([]))

    def test_another_nets_cuts_under_the_strips(self) -> None:
        cuts = [Rect(-270, 1000, -10, 1260), Rect(290, 1000, 550, 1260)]
        self.assertTrue(self._room([Shape("via2", r, "a") for r in cuts]))
        self.assertFalse(self._room([Shape("via2", r, "b") for r in cuts]))

    def test_another_nets_pins(self) -> None:
        pins = [Rect(-20, 0, -5, 100), Rect(285, 0, 300, 100)]
        self.assertTrue(self._room([], pins=[Pin("a", "m3", r) for r in pins]))
        self.assertFalse(self._room([], pins=[Pin("b", "m3", r) for r in pins]))

    def test_a_gate_kept_off_but_by_its_own_nets(self) -> None:
        gate = Rect(-100, 1000, 400, 1500)
        self.assertFalse(self._room([], keep_off=[KeepOff(gate)]))
        self.assertFalse(self._room([], keep_off=[KeepOff(gate, frozenset({"b"}))]))
        self.assertTrue(self._room([], keep_off=[KeepOff(gate, frozenset({"a"}))]))

    def test_a_spacing_statement_measured_as_its_check_measures(self) -> None:
        """b stands 565 nm from a along x and 300 nm beyond its end, on
        both sides: twice m3's space, 560, as the statement's check
        measures it along x or along y, which each way to widen breaks,
        though the corners stand further apart (Euclidean) than that."""
        b = [
            Shape("m3", Rect(-565 - 280, 3300, -565, 3600), "b"),
            Shape("m3", Rect(280 + 565, 3300, 280 + 565 + 280, 3600), "b"),
        ]
        self.assertTrue(self._room(b))
        self.assertFalse(self._room(b, separations={("a", "b", "m3"): 560}))
        self.assertTrue(self._room(b, separations={("a", "b", "m2"): 560}))

    def test_a_capacitor_bottom_plate_keeps_its_space(self) -> None:
        line = Shape("m4", Rect(0, 0, 280, 3000), "a")
        plates = [
            Shape("m4", Rect(-1210 - 600, -500, -1210, 3500), "bot"),
            Shape("m4", Rect(280 + 1210, -500, 280 + 1210 + 600, 3500), "bot"),
        ]
        tops = [Shape("capm", p.rect.grown(-100), "top") for p in plates]
        for with_tops, expected in ((False, True), (True, False)):
            shapes = [line, *plates, *(tops if with_tops else [])]
            room = Room(
                GF, BOX, capacitor_bases=relaxed_rules.capacitor_spacing(GF, shapes)
            )
            self.assertEqual(
                relaxed_rules.full_width_room(GF, line, shapes, room), expected
            )

    def test_the_decks_grown_plate_keeps_its_space_from_its_own_net(self) -> None:
        """A 5 um unit, its bottom plate enclosing its top plate by 0.6 um
        and a leg 0.46 um long below it, whose foot stands where the decks'
        plate ends, 1.06 um past the top plate (MIMTM.1's virtual plate).
        A line of the plate's own net 1.21 um below the foot, which another
        net's metal below keeps from widening down, has no room to widen up
        within the capacitor's 1.2 um of the plate so grown, though it
        stands past it; the leg, which the plate's metal grows, has room.
        Without the grown plates, the line has room."""
        top = Shape("capm", Rect(0, 0, 5000, 5000), "top")
        plate = Shape("m4", Rect(-600, -600, 5600, 5600), "bot")
        leg = Shape("m4", Rect(2360, -1060, 2640, -600), "bot")
        line = Shape("m4", Rect(0, -1060 - 1210 - 280, 4000, -1060 - 1210), "bot")
        # At the drawn space between two nets, which widening down breaks.
        gap = GF.relaxed_space("m4") or GF.space("m4")
        below = Shape(
            "m4", Rect(0, line.rect.y0 - gap - 300, 4000, line.rect.y0 - gap), "c"
        )
        shapes = [top, plate, leg, line, below]
        grown = spacing.deck_plates(GF, shapes)
        self.assertEqual(len(grown), 1)
        box = Rect(-5000, -5000, 10000, 10000)
        for deck_plates, expected in (((), True), (grown, False)):
            room = Room(
                GF,
                box,
                capacitor_bases=relaxed_rules.capacitor_spacing(GF, shapes),
                deck_plates=deck_plates,
            )
            self.assertEqual(
                relaxed_rules.full_width_room(GF, line, shapes, room), expected
            )
        room = Room(GF, box, deck_plates=grown)
        self.assertTrue(relaxed_rules.full_width_room(GF, leg, shapes, room))

    def test_a_same_net_notch_under_the_layers_space(self) -> None:
        """Pieces of a's own net beside it keep m3's least space, 280, not
        G13's 310: 300 nm away, a still splits; 290 nm away, it leaves a
        notch however it widens. Another net 300 nm away blocks it."""

        def both(net: str, gap: int) -> list[Shape]:
            return [
                Shape("m3", Rect(-gap - 300, 0, -gap, 3000), net),
                Shape("m3", Rect(280 + gap, 0, 580 + gap, 3000), net),
            ]

        self.assertTrue(self._room(both("a", 300)))
        self.assertFalse(self._room(both("a", 290)))
        self.assertFalse(self._room(both("b", 300)))

    def test_corners_are_measured_from_corner_to_corner(self) -> None:
        """A shape beyond a's end, diagonally, is as far as DRC measures,
        corner to corner: 215 nm along x and 200 along y from a's split
        is 294 nm, beyond m3's 280 for a's own net; 220 by 220 is 311,
        beyond G13's 310 for another's."""
        same = [
            Shape("m3", Rect(-520, 3200, -230, 3500), "a"),
            Shape("m3", Rect(510, 3200, 800, 3500), "a"),
        ]
        self.assertTrue(self._room(same))
        other = [
            Shape("m3", Rect(-520, 3220, -235, 3500), "b"),
            Shape("m3", Rect(515, 3220, 800, 3500), "b"),
        ]
        self.assertTrue(self._room(other))


def _apart_um(a: Rect, b: Rect) -> float:
    """How far apart two rectangles stand, corner to corner, as DRC
    measures a space; 0 where they touch."""
    dx = max(0, b.x0 - a.x1, a.x0 - b.x1)
    dy = max(0, b.y0 - a.y1, a.y0 - b.y1)
    return (dx * dx + dy * dy) ** 0.5


class GrownPlateTest(unittest.TestCase):
    """G13 widens lines beside a gf180mcuD MIM unit, 5 um square, its
    bottom plate of net bot enclosing its top plate by 0.6 um: what it
    adds keeps MIMTM.1's 1.2 um between the plate as the decks grow it,
    1.06 um past the top plate within the metal that touches it, and every
    other Metal4, whatever its net, the plate's growth against what is
    drawn and what one round adds (review round 1 of !1133). At 4e2e37ed9
    G13 added each strip below, and DRC found MIMTM.1."""

    REACH = 1060

    def _widened(self, extra: Sequence[tuple[Rect, str]]) -> list[Shape]:
        cell = Cell("grown_plate")
        # A box with room around the shapes, as `_cell` draws one.
        cell.add("ndmy", Rect(-5000, -5000, 12000, 10000))
        cell.add("capm", Rect(0, 0, 5000, 5000), "top")
        cell.add("m4", Rect(-600, -600, 5600, 5600), "bot")
        for rect, net in extra:
            cell.add("m4", rect, net)
        relaxed_rules.widen_lines(cell, GF, list(cell.shapes))
        return [s for s in cell.shapes if s.layer == "m4"]

    def test_a_legs_growth_keeps_its_space_from_other_metal(self) -> None:
        """A leg of the plate's metal, right of it and within the reach,
        and another net's metal up and right of it, 1201 nm apart corner
        to corner: the leg widened 15 nm up stood 1199.6 nm from it (the
        reviewer's diagonal case)."""
        other = Rect(7255, 2800, 7655, 4800)
        shapes = self._widened([(Rect(5600, 2400, 6060, 2680), "bot"), (other, "o")])
        leg = [s.rect for s in shapes if s.net == "bot" and s.rect.x0 >= 5600]
        self.assertTrue(leg)
        for rect in leg:
            self.assertGreaterEqual(_apart_um(rect, other), 1200, rect)

    def test_a_strip_beside_one_leg_keeps_its_space_from_another(self) -> None:
        """Two long legs of the plate's metal below it, 1.21 um apart, each
        running on past the reach: a strip that widens one toward the other
        stood 1.195 um from the other's metal within the reach."""
        shapes = self._widened(
            [
                (Rect(1000, -3000, 1280, -600), "bot"),
                (Rect(2490, -3000, 2770, -600), "bot"),
            ]
        )
        first = [s.rect for s in shapes if s.rect.x1 <= 1300 and s.rect.y1 <= -600]
        second = [s.rect for s in shapes if 2470 <= s.rect.x0 and s.rect.y1 <= -600]
        self.assertTrue(first and second)
        gap = min(b.x0 for b in second) - max(a.x1 for a in first)
        self.assertGreaterEqual(gap, 1200)

    def test_one_rounds_strips_keep_the_space_of_the_plate_they_grow(self) -> None:
        """A long leg of the plate's metal below it, 140 nm in from its
        side, and a wire of the plate's net right of it, past the plate's
        side and 100 nm below the reach, 1.229 um from the leg within it: a
        strip beside either alone keeps 1.2 um, but the two that one round
        proposed stood 1.199 um apart."""
        wire = Rect(6685, -3000, 6965, -self.REACH - 100)
        shapes = self._widened([(Rect(5180, -3000, 5460, -600), "bot"), (wire, "bot")])
        within = Rect(-self.REACH, -self.REACH, 5000 + self.REACH, 5000 + self.REACH)
        leg = [
            s.rect
            for s in shapes
            if 5100 <= s.rect.x0
            and s.rect.x1 <= 5500
            and s.rect.y1 <= -600
            and s.rect.overlaps(within)
        ]
        wires = [s.rect for s in shapes if s.rect.x0 >= 6600]
        self.assertTrue(leg and wires)
        for a in leg:
            clipped = Rect(a.x0, max(a.y0, within.y0), a.x1, a.y1)
            for b in wires:
                self.assertGreaterEqual(_apart_um(clipped, b), 1200, (a, b))

    def test_two_end_pads_keep_the_plates_space_together(self) -> None:
        """A leg of the plate's metal right of it, within the reach, and a
        line of the plate's net up and right of it, each with a via4 whose
        pad G13 reads: the leg's spans it, 60 nm above and below, touching
        the plate, so that it grows the plate within the reach; the line's
        reaches 15 nm left of it. Each pad alone keeps 1.2 um, the line's
        1.2005 um from the leg's corner, the leg's 1.214 um from the line;
        the two together stood 1.199 um apart, and one reading drew both
        (review round 2 of !1133). Both go without, as two pads that want
        the same room do."""
        top = Shape("capm", Rect(0, 0, 5000, 5000), "top")
        plate = Shape("m4", Rect(-600, -600, 5600, 5600), "bot")
        leg = Shape("m4", Rect(5600, 2400, 6060, 2680), "bot")
        wire = Shape("m4", Rect(7274, 2740, 7554, 4000), "bot")
        on_leg = Shape("via4", Rect(5700, 2410, 5960, 2670), "bot")
        on_wire = Shape("via4", Rect(7284, 2750, 7544, 3010), "bot")
        pads = {
            on_leg.rect: (leg, Shape("m4", Rect(5600, 2340, 6060, 2740), "bot")),
            on_wire.rect: (wire, Shape("m4", Rect(7259, 2740, 7554, 3020), "bot")),
        }
        shapes = [top, plate, leg, wire, on_leg, on_wire]
        plates, metal = relaxed_rules.grown_plates(GF, shapes)
        room = Room(
            GF,
            Rect(-5000, -5000, 12000, 10000),
            capacitor_bases=relaxed_rules.capacitor_spacing(GF, shapes),
            deck_plates=plates,
            plate_metal=metal,
        )

        def read(
            tech: Tech, cut: Shape, near: Sequence[Shape]
        ) -> list[tuple[Shape, Shape]]:
            return [pads[cut.rect]] if cut.layer == "via4" else []

        for cuts, drawn in (
            ([on_leg], [True]),
            ([on_wire], [True]),
            ([on_leg, on_wire], [False, False]),
        ):
            found = relaxed_rules.end_pads(GF, cuts, shapes, room, candidates=read)
            self.assertEqual([o.pad is not None for o in found], drawn, found)
            if len(cuts) == 2:
                self.assertEqual(
                    {o.why for o in found}, {relaxed_rules.CONTESTED_PAD}, found
                )

    def test_a_mirrored_pair_of_pads_keeps_the_plates_space(self) -> None:
        """A cell mirrored about y = 6.53 um, its net bot its own image: a
        leg of the plate's metal up from a unit's plate to a via4 at its
        end, whose pad, touching the plate, runs 50 nm past the leg's end,
        so that it grows the plate within the reach; and the leg's image, a
        line of bot that no plate holds, with its via's pad, the pad's
        image. Each pad alone keeps 1.2 um, 1.21 um; the two, one mirrored
        group that one reading judges together, stood 1.16 um apart, and
        G13 drew both with no reason (review round 3 of !1133). On the
        finished geometry both go without, saying the plate's space."""
        top = Shape("capm", Rect(0, 0, 5000, 5000), "top")
        plate = Shape("m4", Rect(-600, -600, 5600, 5600), "bot")
        leg = Shape("m4", Rect(2360, 5600, 2640, 5900), "bot")
        image = Shape("m4", Rect(2360, 7160, 2640, 7460), "bot")
        cut = Shape("via4", Rect(2370, 5630, 2630, 5890), "bot")
        cut_image = Shape("via4", Rect(2370, 7170, 2630, 7430), "bot")
        pads = {
            cut.rect: (leg, Shape("m4", Rect(2300, 5570, 2700, 5950), "bot")),
            cut_image.rect: (image, Shape("m4", Rect(2300, 7110, 2700, 7490), "bot")),
        }
        shapes = [top, plate, leg, image, cut, cut_image]
        plates, metal = relaxed_rules.grown_plates(GF, shapes)
        room = Room(
            GF,
            Rect(-8000, -2000, 13000, 15060),
            capacitor_bases=relaxed_rules.capacitor_spacing(GF, shapes),
            deck_plates=plates,
            plate_metal=metal,
        )

        def read(
            tech: Tech, at: Shape, near: Sequence[Shape]
        ) -> list[tuple[Shape, Shape]]:
            return [pads[at.rect]] if at.layer == "via4" else []

        found = relaxed_rules.end_pads(
            GF,
            [cut, cut_image],
            shapes,
            room,
            net_images={"bot": "bot"},
            candidates=read,
        )
        self.assertEqual(
            [(o.pad, o.why) for o in found],
            [(None, relaxed_rules.PLATE_SPACE)] * 2,
            found,
        )

    def test_the_plate_grows_through_one_addition_into_another(self) -> None:
        """Three additions beside a unit's plate, within the reach: x
        touches the plate, y touches x alone, and z, of another net, stands
        1.18 um from y and 1.38 um from x. x and y keep the space together,
        y growing the plate through x, and so do x and z; y without x is
        metal 0.2 um from the plate that nothing joins to it. The three
        together break it, z within the space of the plate as y grows it
        through x: the violation owes itself to all three, which are
        withheld."""
        top = Shape("capm", Rect(0, 0, 5000, 5000), "top")
        plate = Shape("m4", Rect(-600, -600, 5600, 5600), "bot")
        x = Shape("m4", Rect(5600, 2400, 5800, 2680), "bot")
        y = Shape("m4", Rect(5800, 2400, 6000, 2680), "bot")
        z = Shape("m4", Rect(7180, 2400, 7460, 2680), "z")
        plates, metal = relaxed_rules.grown_plates(GF, [top, plate])
        room = Room(GF, BOX, deck_plates=plates, plate_metal=metal)
        breaks = relaxed_rules._plate_breaks
        self.assertEqual(breaks(room, (x, y)), set())
        self.assertEqual(breaks(room, (x, z)), set())
        self.assertEqual(breaks(room, (y,)), {0})
        self.assertEqual(breaks(room, (x, y, z)), {0, 1, 2})

    def test_a_region_owes_the_fewest_additions_on_any_path(self) -> None:
        """r, within the reach, reaches the plate through a and then b, or
        through c alone, and another net's metal drawn before, z, stands
        1.18 um from it: r owes c and itself, the fewest, which go
        without, whatever the order of the additions (review round 5 of
        !1133: at bf83d0481 the order a, b, r, c withheld a, b and r, and
        a, b, c, r withheld c and r)."""
        top = Shape("capm", Rect(0, 0, 5000, 5000), "top")
        plate = Shape("m4", Rect(-600, -600, 5600, 5600), "bot")
        a = Shape("m4", Rect(5600, 2000, 5800, 2280), "bot")
        b = Shape("m4", Rect(5800, 2000, 6000, 2280), "bot")
        c = Shape("m4", Rect(5600, 2280, 5800, 2560), "bot")
        r = Shape("m4", Rect(5800, 2280, 6040, 2560), "bot")
        z = Shape("m4", Rect(7220, 2280, 7500, 2560), "z")
        plates, metal = relaxed_rules.grown_plates(GF, [top, plate, z])
        room = Room(GF, BOX, deck_plates=plates, plate_metal=metal)
        for order in itertools.permutations((a, b, c, r)):
            withheld = {order[i] for i in relaxed_rules._plate_breaks(room, order)}
            self.assertEqual(withheld, {c, r}, order)

    def test_coincident_additions_go_without_together(self) -> None:
        """Two additions of one rectangle, x and its twin, each a bridge
        from the plate to y, drawn before, which z, drawn before too,
        stands 1.18 um from, and another addition w on the plate's other
        side: both bridges go without, and w keeps its room, whatever the
        order (at 2f04850b9 the order named which bridge, one alone)."""
        top = Shape("capm", Rect(0, 0, 5000, 5000), "top")
        plate = Shape("m4", Rect(-600, -600, 5600, 5600), "bot")
        y = Shape("m4", Rect(5800, 2400, 6000, 2680), "bot")
        z = Shape("m4", Rect(7180, 2400, 7460, 2680), "z")
        bridge = Rect(5600, 2400, 5800, 2680)
        added = {
            "x": Shape("m4", bridge, "bot"),
            "twin": Shape("m4", bridge, "bot"),
            "w": Shape("m4", Rect(-800, 2400, -600, 2680), "bot"),
        }
        plates, metal = relaxed_rules.grown_plates(GF, [top, plate, y, z])
        room = Room(GF, BOX, deck_plates=plates, plate_metal=metal)
        for order in itertools.permutations(added):
            shapes = [added[name] for name in order]
            withheld = {order[i] for i in relaxed_rules._plate_breaks(room, shapes)}
            self.assertEqual(withheld, {"x", "twin"}, order)

    def test_what_is_withheld_owes_nothing_to_the_additions_order(self) -> None:
        """The three additions of `test_the_plate_grows_through_one_...`,
        in every order: all three are withheld each time."""
        top = Shape("capm", Rect(0, 0, 5000, 5000), "top")
        plate = Shape("m4", Rect(-600, -600, 5600, 5600), "bot")
        x = Shape("m4", Rect(5600, 2400, 5800, 2680), "bot")
        y = Shape("m4", Rect(5800, 2400, 6000, 2680), "bot")
        z = Shape("m4", Rect(7180, 2400, 7460, 2680), "z")
        plates, metal = relaxed_rules.grown_plates(GF, [top, plate])
        room = Room(GF, BOX, deck_plates=plates, plate_metal=metal)
        for order in itertools.permutations((x, y, z)):
            withheld = {order[i] for i in relaxed_rules._plate_breaks(room, order)}
            self.assertEqual(withheld, {x, y, z}, order)

    def test_an_addition_grows_the_plate_through_metal_drawn_before(self) -> None:
        """y, drawn before, touches x alone, and z, drawn before too, as an
        earlier pass's strip would be, stands 1.18 um from y: adding x,
        which touches the plate, grows the plate through y, and z then
        stands within its space. The pair owes itself to x, which is
        withheld, though both its shapes were drawn before (review round 4
        of !1133: at 3cd6b2f8c nothing was, as the pair's two shapes
        predated the pass). Where y touches the plate itself, the same z
        stood within its space before G13, which is the deck's to find:
        an addition elsewhere is withheld for none of it."""
        top = Shape("capm", Rect(0, 0, 5000, 5000), "top")
        plate = Shape("m4", Rect(-600, -600, 5600, 5600), "bot")
        x = Shape("m4", Rect(5600, 2400, 5800, 2680), "bot")
        y = Shape("m4", Rect(5800, 2400, 6000, 2680), "bot")
        z = Shape("m4", Rect(7180, 2400, 7460, 2680), "z", relaxed_strip=True)
        plates, metal = relaxed_rules.grown_plates(GF, [top, plate, y, z])
        room = Room(GF, BOX, deck_plates=plates, plate_metal=metal)
        breaks = relaxed_rules._plate_breaks
        self.assertEqual(breaks(room, (x,)), {0})
        # The control: y touches the plate before G13, and an addition on
        # the plate's other side.
        touching = Shape("m4", Rect(5600, 2400, 6000, 2680), "bot")
        elsewhere = Shape("m4", Rect(-800, 2400, -600, 2680), "bot")
        plates, metal = relaxed_rules.grown_plates(GF, [top, plate, touching, z])
        room = Room(GF, BOX, deck_plates=plates, plate_metal=metal)
        self.assertEqual(breaks(room, (elsewhere,)), set())

    def test_a_fills_plate_reason_comes_after_its_gate(self) -> None:
        """A notch fill of the plate's net between a pad and more of its
        net below the plate, within the space of the plate as its decks
        grow it, and over a transistor's gate: it goes without for the
        gate, which the G13 decision orders before the plate's space; with
        no gate there, for the plate (at 4e2e37ed9, for the plate either
        way)."""
        top = Shape("capm", Rect(0, -1000, 5000, 4000), "top")
        plate = Shape("m4", Rect(-600, -1600, 5600, 4600), "a")
        line = Shape("m4", Rect(-140, -3300, 140, -2110), "a")
        beside = Shape("m4", Rect(380, -3300, 660, -2110), "a")
        bar = Shape("m4", Rect(-140, -3300, 660, -3000), "a")
        pad = Shape("m4", Rect(-200, -2490, 200, -2110), "a")
        poly = Shape("poly", Rect(260, -2450, 320, -2150), "g")
        diff = Shape("diff", Rect(220, -2360, 360, -2240), "")
        for gate, why in (
            ((poly, diff), relaxed_rules.FILL_GATE),
            ((), relaxed_rules.FILL_PLATE_SPACE),
        ):
            shapes = [top, plate, line, beside, bar, *gate]
            room = Room(
                GF,
                Rect(-5000, -5000, 12000, 10000),
                deck_plates=spacing.deck_plates(GF, shapes),
            )
            near = relaxed_rules._Near(shapes)
            joined = relaxed_rules._Joined(GF, shapes)
            self.assertEqual(
                relaxed_rules._notch_fill(room, [pad], near, joined), ((), why)
            )


class OutcomeTest(unittest.TestCase):
    """Why the pass leaves each line below the whole figure, and G13's
    check of the finished cell, apart from the pass's pairing."""

    def test_every_line_left_below_has_its_reason(self) -> None:
        stated = LeastWidths(("s",), ("m3",), "measured load")
        cell, added, outcomes = _widen(
            [
                ("p", Rect(-1500, -2000, -1220, 2000)),
                ("s", Rect(1800, -2000, 2080, 2000)),
                ("m", Rect(-2500, -2000, -2220, 2000)),
                ("w", Rect(2500, -2000, 2780, 2000)),
            ],
            net_images={"p": "q", "q": "p", "w": "v", "v": "w"},
            matched_nets={"m"},
            least_widths=[stated],
        )
        self.assertEqual(added, [])
        self.assertEqual(
            _reasons(outcomes),
            {
                "p": relaxed_rules.NO_IMAGE,
                "s": relaxed_rules.STATED,
                "m": relaxed_rules.NO_PARTNER,
                "w": relaxed_rules.NO_IMAGE,
            },
        )

    def test_a_statement_on_one_of_a_pair_keeps_both(self) -> None:
        _, added, outcomes = _widen(
            [
                ("a", Rect(-1000, -2000, -720, 2000)),
                ("b", Rect(720, -2000, 1000, 2000)),
            ],
            net_images={"a": "b", "b": "a"},
            least_widths=[LeastWidths(("a",), (), "measured load")],
        )
        self.assertEqual(added, [])
        self.assertEqual(
            _reasons(outcomes),
            {"a": relaxed_rules.STATED, "b": relaxed_rules.UNIT_STATED},
        )

    def test_a_statement_of_the_cells_leaves_another_drawings_line(
        self,
    ) -> None:
        """A line of another drawing's, a `pass_through`'s copy of a
        placed cell's pin (`Shape.scope`), isn't the cell's to explain: the
        cell's statement of its net leaves it to the pass, which widens it
        where it has room, and the check doesn't take the statement for
        it, while the cell's own line of the net stays stated."""
        stated = LeastWidths(("a",), ("m3",), "measured load")
        cell = _cell(
            [("a", Rect(-1500, -2000, -1220, 2000)), ("a", Rect(0, -2000, 280, 2000))]
        )
        copy = cell.shapes[-1].replace(scope="X1")
        cell.shapes[-1] = copy
        outcomes: list[WidthOutcome] = []
        added = relaxed_rules.widen_lines(
            cell, GF, list(cell.shapes), outcomes=outcomes, least_widths=[stated]
        )
        self.assertEqual([w.line for w in added], [copy])
        self.assertEqual(
            [(o.line.scope, o.reason) for o in outcomes],
            [("", relaxed_rules.STATED)],
        )
        lines = relaxed_rules.least_width_lines(GF, cell.shapes)
        findings = relaxed_rules.room_findings(
            GF, lines, [], [], list(cell.shapes), Room(GF, BOX), [stated]
        )
        self.assertEqual(
            [(f.line.scope, f.statement, f.why) for f in findings],
            [("", relaxed_rules.STATED, "measured load"), ("X1", "", "")],
        )

    def test_coincident_lines_keep_their_own_drawings(self) -> None:
        """A line of the cell's own and another drawing's on it, the same
        metal of one net (a `pass_through`'s copy of a placed cell's pin on
        the cell's own line), whichever the cell drew first: the cell's
        statement of the net covers its own line alone, so it leaves the
        metal to the pass, which widens it; and the check takes the outcome
        of neither line for the other's, as a shape's equality leaves its
        drawing out."""
        stated = LeastWidths(("a",), ("m3",), "measured load")
        own = Shape("m3", Rect(0, -2000, 280, 2000), "a")
        copy = own.replace(scope="X1")
        for lines in ([own, copy], [copy, own]):
            with self.subTest(first=lines[0].scope):
                cell = _cell([])
                cell.shapes.extend(lines)
                outcomes: list[WidthOutcome] = []
                added = relaxed_rules.widen_lines(
                    cell,
                    GF,
                    list(cell.shapes),
                    outcomes=outcomes,
                    least_widths=[stated],
                )
                self.assertEqual([(w.line, w.partial) for w in added], [(own, False)])
                self.assertEqual(outcomes, [])
                findings = relaxed_rules.room_findings(
                    GF,
                    lines,
                    [],
                    [WidthOutcome(own, relaxed_rules.STATED)],
                    lines,
                    Room(GF, BOX),
                    [stated],
                )
                self.assertEqual(
                    sorted((f.line.scope, f.statement, f.why) for f in findings),
                    [("", relaxed_rules.STATED, "measured load"), ("X1", "", "")],
                )

    def test_lines_that_want_the_same_room_and_no_other(self) -> None:
        """a and b, 330 nm apart, have room to split alone but not both,
        and, with wide metal beside them, no other way: neither widens,
        and the check finds each, with that reason."""
        lines = [
            ("c", Rect(-1300, -2000, -775, 2000)),
            ("a", Rect(-445, -2000, -165, 2000)),
            ("b", Rect(165, -2000, 445, 2000)),
            ("d", Rect(775, -2000, 1300, 2000)),
        ]
        cell, added, outcomes = _widen(lines)
        self.assertEqual(added, [])
        self.assertEqual(
            _reasons(outcomes), dict.fromkeys("ab", relaxed_rules.CONTESTED)
        )
        findings = relaxed_rules.room_findings(
            GF,
            relaxed_rules.least_width_lines(GF, cell.shapes),
            added,
            outcomes,
            list(cell.shapes),
            Room(GF, BOX),
        )
        self.assertEqual(
            [(f.line.net, f.statement, f.why) for f in findings],
            [
                ("a", relaxed_rules.OUTCOME, relaxed_rules.CONTESTED),
                ("b", relaxed_rules.OUTCOME, relaxed_rules.CONTESTED),
            ],
        )

    def test_the_check_finds_a_line_that_the_pass_skips_by_its_pairing(
        self,
    ) -> None:
        """A paired net's line with no mirror image has room, which the
        check finds, apart from the pass: the pass's reason explains it,
        and without one, nothing does, which the sign-off fails."""
        cell, added, outcomes = _widen(
            [("a", Rect(-140, -2000, 140, 2000))], net_images={"a": "b"}
        )
        self.assertEqual(added, [])
        lines = relaxed_rules.least_width_lines(GF, cell.shapes)
        room = Room(GF, BOX)
        findings = relaxed_rules.room_findings(
            GF, lines, added, outcomes, list(cell.shapes), room
        )
        self.assertEqual(
            [
                (f.statement, f.why, f.target_width_nm, f.drawn_width_nm)
                for f in findings
            ],
            [(relaxed_rules.OUTCOME, relaxed_rules.NO_IMAGE, 310, 280)],
        )
        unexplained = relaxed_rules.room_findings(
            GF, lines, added, [], list(cell.shapes), room
        )
        self.assertEqual([(f.statement, f.why) for f in unexplained], [("", "")])
        stated = relaxed_rules.room_findings(
            GF,
            lines,
            added,
            outcomes,
            list(cell.shapes),
            room,
            [LeastWidths(("a",), (), "measured load")],
        )
        self.assertEqual(
            [(f.statement, f.why) for f in stated],
            [(relaxed_rules.STATED, "measured load")],
        )

    def test_the_check_skips_widened_lines_and_lines_without_room(self) -> None:
        cell, added, outcomes = _widen(
            [
                ("a", Rect(-1500, -2000, -1220, 2000)),
                ("b", Rect(0, -2000, 280, 2000)),
                ("c", Rect(-300, -2000, -10, 2000)),
                ("c", Rect(290, -2000, 600, 2000)),
            ]
        )
        self.assertEqual([w.line.net for w in added], ["a"])
        self.assertEqual(
            relaxed_rules.room_findings(
                GF,
                relaxed_rules.least_width_lines(GF, cell.shapes),
                added,
                outcomes,
                list(cell.shapes),
                Room(GF, BOX),
            ),
            [],
        )


def _via1(net: str, x: int) -> tuple[Shape, Shape]:
    """A via1 at (x, 0) on the end of a narrow m1 line from below."""
    return (
        Shape("via1", Rect(x - 130, -130, x + 130, 130), net),
        Shape("m1", Rect(x - 140, -1000, x + 140, 190), net),
    )


def _theirs(pair: tuple[Shape, Shape]) -> tuple[Shape, Shape]:
    """`pair`, a cut and its line, the cut a subcell `first`'s that the
    cell places, by the scope that it carries (`Shape.scope`)."""
    cut, line = pair
    return cut.replace(scope="first"), line


def _theirs_lines(
    read: Callable[[Tech, Shape, list[Shape]], list[tuple[Shape, Shape]]],
    nets: Collection[str] = (),
) -> Callable[[Tech, Shape, list[Shape]], list[tuple[Shape, Shape]]]:
    """`read`, a reading of the landings at a cut, each line of a cut of
    `nets`, every cut's where none, a placed block X1's, which the cell
    doesn't draw, by the scope that the line carries (`Layout._relax`)."""

    def landings(
        tech: Tech, cut: Shape, shapes: list[Shape]
    ) -> list[tuple[Shape, Shape]]:
        return [
            (
                line.replace(scope="X1") if not nets or cut.net in nets else line,
                pad,
            )
            for line, pad in read(tech, cut, shapes)
        ]

    return landings


def _judged(
    cut: Shape, line: Shape, pad: Shape, obstacles: list[Shape], room: Room
) -> EndPad:
    """The outcome of `cut`'s end pad `pad`, at the end of `line`, among
    `obstacles`, as `end_pads` judges a pad that its candidates give and no
    mirror image joins."""
    (outcome,) = relaxed_rules.end_pads(
        GF,
        [cut],
        obstacles,
        room,
        candidates=lambda tech, c, shapes: [(line, pad)],
    )
    return outcome


class EndPadTest(unittest.TestCase):
    def test_a_pad_only_at_a_line_at_most_twice_the_cuts_width(self) -> None:
        cut = Shape("via1", Rect(-130, -130, 130, 130), "a")
        narrow = Shape("m1", Rect(-140, -1000, 140, 190), "a")
        wide = Shape("m1", Rect(-300, -1000, 300, 190), "a")
        self.assertEqual(
            len(relaxed_rules.end_pad_candidates_at_cut(GF, cut, [narrow])), 1
        )
        self.assertEqual(relaxed_rules.end_pad_candidates_at_cut(GF, cut, [wide]), [])

    def test_a_contact_pads_poly_but_not_m1(self) -> None:
        """DMF.5's deck reads a contact on poly, not the m1 above it, as an
        S/D strap's contacts have."""
        cut = Shape("contact", Rect(-110, -110, 110, 110), "a")
        metal = Shape("m1", Rect(-115, -1000, 115, 170), "a")
        poly = Shape("poly", Rect(-140, -1000, 140, 180), "a")
        self.assertEqual(relaxed_rules.end_pad_candidates_at_cut(GF, cut, [metal]), [])
        self.assertEqual(
            [
                p.layer
                for _, p in relaxed_rules.end_pad_candidates_at_cut(GF, cut, [poly])
            ],
            ["poly"],
        )

    def test_a_gate_whose_edge_is_under_its_heads_contact_is_its_line(
        self,
    ) -> None:
        """A gate head's first contact whose centre is over its gate's edge,
        as a row of 0.35 um gates on gf180mcuD draws it at the left end and
        its mirror image at the right, is the end of the gate's line on both
        sides, as the deck reads it (DMF.5's `span_at` takes a span whose
        edge is at the centre), and the pads are each other's images."""
        head = Shape("poly", Rect(-38890, 1725, 38890, 2085), "g")
        gates = [
            Shape("poly", Rect(x, 1725, x + 350, 7405), "g")
            for x in (-38890, -38020, 37670, 38540)
        ]
        cuts = [
            Shape("contact", Rect(-38650, 1795, -38430, 2015), "g"),
            Shape("contact", Rect(38430, 1795, 38650, 2015), "g"),
        ]
        pads = [
            [
                pad.rect
                for _, pad in relaxed_rules.end_pad_candidates_at_cut(
                    GF, cut, [head, *gates]
                )
            ]
            for cut in cuts
        ]
        self.assertEqual(
            pads,
            [[Rect(-38960, 1725, -38470, 2085)], [Rect(38470, 1725, 38960, 2085)]],
        )

    def test_a_pad_reads_only_the_metal_joined_to_its_cut(self) -> None:
        cut = Shape("via1", Rect(0, 0, 260, 260), "a")
        landing = Shape("m1", Rect(-700, -70, 260, 330), "a")
        separate = Shape("m1", Rect(250, 900, 530, 2400), "a")
        candidates = relaxed_rules.end_pad_candidates_at_cut(
            GF, cut, [landing, separate]
        )
        self.assertEqual(
            [(line.layer, pad.rect) for line, pad in candidates],
            [("m1", Rect(-60, -130, 320, 390))],
        )
        bridge = Shape("m1", Rect(250, 330, 530, 900), "a")
        self.assertEqual(
            relaxed_rules.end_pad_candidates_at_cut(
                GF, cut, [landing, bridge, separate]
            ),
            [],
        )

    def test_a_pad_keeps_a_corner_overlap_wide(self) -> None:
        line = Shape("m2", Rect(0, 0, 1200, 280), "vss")
        pad = Shape("m2", Rect(-480, -320, 40, 70), "vss")
        cut = Shape("via1", Rect(-420, -180, -160, 80), "vss")
        outcome = _judged(
            cut, line, pad, [line], Room(GF, Rect(-2000, -2000, 2000, 2000))
        )
        self.assertEqual(outcome, EndPad(cut, line, None, "same-net corner neck"))

    def test_a_pad_keeps_the_box_and_the_abutment_margin(self) -> None:
        line = Shape("m1", Rect(0, -500, 230, 500), "a")
        pad = Shape("m1", Rect(0, -200, 500, 200), "a")
        cut = Shape("via1", Rect(100, -130, 360, 130), "a")
        box = Rect(-1000, -1000, 500, 1000)

        def why(room: Room) -> str:
            return _judged(cut, line, pad, [line], room).why

        self.assertEqual(why(Room(GF, box)), "")
        self.assertEqual(
            why(Room(GF, box, abutting={"right"})), "metal or cut spacing, or abutment"
        )
        self.assertEqual(why(Room(GF, Rect(-1000, -1000, 495, 1000))), "cell boundary")

    def test_a_same_net_corner_is_measured_from_corner_to_corner(self) -> None:
        """A piece of the pad's own net 200 nm beyond it along x and along
        y is 283 nm from it, beyond m2's 280: no notch."""
        cut = Shape("via1", Rect(70, 70, 330, 330), "a")
        line = Shape("m2", Rect(60, -1000, 340, 340), "a")
        pad = Shape("m2", Rect(0, 0, 400, 400), "a")
        corner = Shape("m2", Rect(600, 600, 900, 900), "a")
        outcome = _judged(cut, line, pad, [line, corner], Room(GF, BOX))
        self.assertEqual(outcome.pad, pad)

    def test_a_poly_pad_keeps_pl5as_space_from_comp(self) -> None:
        """A poly pad keeps the 110 nm at which the layout draws poly from
        diffusion and from taps (DFM.7 and DFM.8 beyond PL.5a's least, 100),
        and covers neither, which would make a gate; but a pad that the
        poly already covers isn't drawn, nor judged."""
        cut = Shape("contact", Rect(-110, -110, 110, 110), "a")
        line = Shape("poly", Rect(-140, -1000, 140, 170), "a")
        pad = Shape("poly", Rect(-210, -180, 210, 180), "a")
        room = Room(GF, Rect(-2000, -2000, 2000, 2000))
        for layer in ("diff", "tap"):
            for comp, why in (
                (Rect(320, -200, 600, 200), ""),
                (Rect(310, -200, 600, 200), relaxed_rules.POLY_TO_COMP),
                (Rect(250, -200, 600, 200), relaxed_rules.POLY_TO_COMP),
                (Rect(200, -200, 600, 200), relaxed_rules.POLY_TO_COMP),
            ):
                with self.subTest(layer=layer, comp=comp):
                    outcome = _judged(
                        cut, line, pad, [line, Shape(layer, comp, "")], room
                    )
                    self.assertEqual(outcome.why, why)
        covered = Shape("poly", pad.rect, "a")
        outcome = _judged(
            cut,
            line,
            pad,
            [line, covered, Shape("diff", Rect(250, -200, 600, 200), "")],
            room,
        )
        self.assertEqual(outcome.why, relaxed_rules.COVERED)


class EndPadsTest(unittest.TestCase):
    """The pad loop: mirrored cuts padded both or neither, whatever their
    order, and each cut's end judged once."""

    def _pads(
        self,
        net_shapes: Sequence[tuple[Shape, Shape]],
        others: Sequence[Shape] = (),
        **options: Any,
    ) -> list[EndPad]:
        cuts = [cut for cut, _ in net_shapes]
        shapes = [shape for pair in net_shapes for shape in pair] + list(others)
        return relaxed_rules.end_pads(GF, cuts, shapes, Room(GF, BOX), **options)

    def test_mirrored_cuts_are_padded_both_or_neither_in_either_order(
        self,
    ) -> None:
        images = {"p": "q", "q": "p"}
        p, q = _via1("p", -1000), _via1("q", 1000)
        near_q = Shape("m1", Rect(1210, -500, 1500, 500), "z")
        for order in ((p, q), (q, p)):
            free = self._pads(order, net_images=images)
            self.assertEqual(len(free), 2)
            self.assertTrue(all(pad.pad is not None for pad in free))
            assert free[0].pad is not None and free[1].pad is not None
            self.assertEqual(_reflected(free[0].pad.rect), free[1].pad.rect)
            blocked = self._pads(order, [near_q], net_images=images)
            self.assertEqual(
                [(pad.cut.net, pad.pad, pad.why) for pad in blocked],
                [
                    ("p", None, relaxed_rules.IMAGE_PAD_BLOCKED),
                    ("q", None, "metal or cut spacing, or abutment"),
                ],
            )

    def test_a_paired_nets_cut_without_a_mirrored_cut_takes_none(self) -> None:
        pads = self._pads([_via1("p", -1000)], net_images={"p": "q", "q": "p"})
        self.assertEqual(
            [(pad.pad, pad.why) for pad in pads],
            [(None, relaxed_rules.NO_IMAGE_PAD)],
        )
        alone = self._pads([_via1("p", -1000)])
        self.assertIsNotNone(alone[0].pad)

    def test_a_statement_keeps_a_cut_and_its_mirror_image_unpadded(self) -> None:
        pads = self._pads(
            [_via1("p", -1000), _via1("q", 1000)],
            net_images={"p": "q", "q": "p"},
            no_end_pads=[NoEndPads(("p",), ("m1",), "measured load")],
        )
        self.assertEqual(
            [(pad.cut.net, pad.why) for pad in pads],
            [("p", relaxed_rules.STATED_PADS), ("q", relaxed_rules.STATED_PADS)],
        )

    def test_a_statement_covers_no_foreign_cut(self) -> None:
        """A cut of a subcell that the cell places, which its own statements
        answer for, by the scope that it carries (`Shape.scope`): the
        cell's statement of its net covers it not, and its end is judged as
        unstated, padded where it has room; the cell's own cut on the net,
        beside it, is the statement's."""
        own, theirs = _via1("p", -1000), _theirs(_via1("p", 1000))
        stated = [NoEndPads(("p",), ("m1",), "measured load")]
        pads = self._pads([own, theirs], no_end_pads=stated)
        self.assertEqual(
            [(pad.cut, pad.pad is not None, pad.why) for pad in pads],
            [(own[0], False, relaxed_rules.STATED_PADS), (theirs[0], True, "")],
        )
        self.assertFalse(relaxed_rules.covers(stated[0], theirs[1], theirs[0], None))
        self.assertTrue(relaxed_rules.covers(stated[0], own[1], own[0], None))

    def test_a_foreign_mirror_image_is_kept_by_its_image(self) -> None:
        """q's cut, a subcell's (`Shape.scope`), the mirror image of p's,
        which the cell's statement keeps unpadded: q's is kept so by its
        image, which the outcome says apart from a statement's own
        coverage."""
        p, q = _via1("p", -1000), _theirs(_via1("q", 1000))
        pads = self._pads(
            [p, q],
            net_images={"p": "q", "q": "p"},
            no_end_pads=[NoEndPads(("p",), ("m1",), "measured load")],
        )
        self.assertEqual(
            [(pad.cut.net, pad.why) for pad in pads],
            [("p", relaxed_rules.STATED_PADS), ("q", relaxed_rules.IMAGE_STATED)],
        )
        # So too where q's cut is the cell's but its line a placed block's,
        # which the cell doesn't draw, by the scope that the line carries.
        q = _via1("q", 1000)
        pads = self._pads(
            [p, q],
            net_images={"p": "q", "q": "p"},
            no_end_pads=[NoEndPads(("p",), ("m1",), "measured load")],
            candidates=_theirs_lines(relaxed_rules.end_pad_candidates_at_cut, ("q",)),
        )
        self.assertEqual(
            [(pad.cut.net, pad.why) for pad in pads],
            [("p", relaxed_rules.STATED_PADS), ("q", relaxed_rules.IMAGE_STATED)],
        )

    def test_a_callers_reading_sees_and_keeps_each_drawings_shapes(self) -> None:
        """A caller's own reading gets its net's shapes as drawn, each with
        its drawing and its source, and its lines and pads come back as it
        gave them: a reading that answers only where a child's shape is
        among them pads the cut, its pad and line keeping their drawings and
        sources, and a pad that the child's metal covers is covered, as the
        old Python said (!1203's review)."""
        cut, line = _via1("a", 0)
        child = line.replace(scope="child", source=2)
        pad = Shape("m1", Rect(-200, -190, 200, 190), "a", source=3, scope="p")
        inside = Shape("m1", Rect(-100, -190, 100, 100), "a")

        def reading(
            answer: Shape,
        ) -> Callable[[Tech, Shape, Sequence[Shape]], list[tuple[Shape, Shape]]]:
            def read(
                tech: Tech, at: Shape, near: Sequence[Shape]
            ) -> list[tuple[Shape, Shape]]:
                if not any(s.scope == "child" and s.source == 2 for s in near):
                    return []
                return [(line.replace(scope="X1", source=4), answer)]

            return read

        (found,) = relaxed_rules.end_pads(
            GF, [cut], [cut, child], Room(GF, BOX), candidates=reading(pad)
        )
        assert found.pad is not None
        self.assertEqual((found.pad, found.pad.scope, found.pad.source), (pad, "p", 3))
        self.assertEqual((found.line.scope, found.line.source), ("X1", 4))
        (found,) = relaxed_rules.end_pads(
            GF, [cut], [cut, child], Room(GF, BOX), candidates=reading(inside)
        )
        self.assertEqual((found.pad, found.why), (None, relaxed_rules.COVERED))

    def test_each_cuts_end_is_judged_once(self) -> None:
        """One cut is padded, so the loop reads the cuts again; the other,
        blocked, keeps its one outcome."""
        crowd = Shape("m1", Rect(1210, -500, 1500, 500), "z")
        pads = self._pads([_via1("a", -1000), _via1("b", 1000)], [crowd])
        self.assertEqual(
            [(pad.cut.net, pad.pad is not None) for pad in pads],
            [("a", True), ("b", False)],
        )

    def test_two_pads_that_want_the_same_room_both_go_without(self) -> None:
        """a's and b's pads, each with room alone, 260 nm from the other's
        line, past m1's drawn space of 255 (`Tech.drawn_space`), would
        stand 200 nm apart, under it: neither is drawn, whichever cut
        comes first, and alike in a mirror of the cell. Judged one after
        the other, the first had taken its pad and left the second none.
        55 nm further apart, at m1's drawn 255, the pads meet the space,
        and both are drawn."""
        a, b = _via1("a", -300), _via1("b", 300)
        for order in ((a, b), (b, a)):
            pads = self._pads(order)
            self.assertEqual(
                [(pad.cut.net, pad.pad, pad.why) for pad in pads],
                [
                    ("a", None, relaxed_rules.CONTESTED_PAD),
                    ("b", None, relaxed_rules.CONTESTED_PAD),
                ],
            )
        for alone in (a, b):
            (pad,) = self._pads([alone])
            self.assertIsNotNone(pad.pad, alone[0].net)
        apart = (_via1("a", -330), _via1("b", 325))
        for order in (apart, apart[::-1]):
            pads = self._pads(order)
            self.assertEqual([pad.why for pad in pads], ["", ""])
            assert pads[0].pad is not None and pads[1].pad is not None
            self.assertEqual(pads[1].pad.rect.x0 - pads[0].pad.rect.x1, 255)

    def test_a_short_line_padded_at_both_ends_is_read_again(self) -> None:
        """Each end's pad changes the line that the other end reads, 500 nm
        on: each end is judged again, until the line there is wider than
        twice the cut's width, which the deck doesn't read as narrow; each
        end keeps one outcome, its latest."""
        line = Shape("m3", Rect(-140, 0, 140, 950), "a")
        cuts = [
            Shape("via2", Rect(-130, 10, 130, 270), "a"),
            Shape("via2", Rect(-130, 680, 130, 940), "a"),
        ]
        pads = relaxed_rules.end_pads(GF, cuts, [line, *cuts], Room(GF, BOX))
        self.assertEqual([pad.cut for pad in pads], cuts)
        widths = [pad.pad.rect.width if pad.pad else 0 for pad in pads]
        self.assertEqual(widths, [640, 640])
        shapes = [line, *cuts, *(pad.pad for pad in pads if pad.pad)]
        for cut in cuts:
            self.assertEqual(
                relaxed_rules.end_pad_candidates_at_cut(GF, cut, shapes), []
            )

    def test_an_end_that_a_later_pad_covers_keeps_no_outcome(self) -> None:
        """p's via2 and via3 stand at one place on the end of an m3 line,
        and q's via2 at its mirror image, without a via3: the first reading
        pads the via2s, a mirrored pair, and leaves p's via3 without, as it
        has no mirrored cut, but the via2's pad pads the via3's end on m3
        too, as the double tail's stacks have it. The finished drawing
        reads no end there, nor does the deck, so the via3 keeps no
        outcome of its m3, which would stand for an end that the cell
        doesn't have."""
        images = {"p": "q", "q": "p"}

        def stack(net: str, x: int, *layers: str) -> list[Shape]:
            cuts = [
                Shape(layer, Rect(x - 130, -130, x + 130, 130), net) for layer in layers
            ]
            return [*cuts, Shape("m3", Rect(x - 140, -1000, x + 140, 190), net)]

        shapes = [*stack("p", -1000, "via2", "via3"), *stack("q", 1000, "via2")]
        cuts = [s for s in shapes if s.layer.startswith("via")]
        alone = relaxed_rules.end_pads(
            GF,
            [c for c in cuts if c.layer == "via3"],
            shapes,
            Room(GF, BOX),
            net_images=images,
        )
        self.assertEqual(
            [(pad.cut.layer, pad.line.layer, pad.why) for pad in alone],
            [("via3", "m3", relaxed_rules.NO_IMAGE_PAD)],
        )
        pads = relaxed_rules.end_pads(
            GF, cuts, shapes, Room(GF, BOX), net_images=images
        )
        self.assertEqual(
            [(pad.cut.layer, pad.cut.net, pad.pad is not None) for pad in pads],
            [("via2", "p", True), ("via2", "q", True)],
        )
        drawn = [*shapes, *(pad.pad for pad in pads if pad.pad)]
        (via3,) = (c for c in cuts if c.layer == "via3")
        self.assertEqual(relaxed_rules.end_pad_candidates_at_cut(GF, via3, drawn), [])

    def test_a_pad_that_a_withdrawn_pad_covered_goes_without_too(self) -> None:
        """Two via1 cuts of a's along an m1 line, the lower beside a's
        relaxed enclosure of the contact below, and y's metal down to its
        right: the first reading pads both, filling the notch between
        them; the pads widen the line, and the second reads the lower cut
        on the wider line, whose pad y's metal leaves no room for, so that
        it goes without, and the upper on its own wider line, which takes a
        wider pad, judged against the first reading's lower pad and fill,
        which covered the gap to the enclosure. Without them it faces the
        enclosure 205 nm apart, under m1's 230, across a gap that nothing
        fills, the notch that `Layout.finish` refuses and DRC finds (met on
        the inverter at inverter_x3's widths with a well tap on gf180mcuD,
        its gate's access via standing 55 nm lower): the upper pad goes
        without too, and the drawing has no notch."""
        lower = Shape("via1", Rect(-130, -35, 130, 225), "a")
        upper = Shape("via1", Rect(-130, 485, 130, 745), "a")
        shapes = [
            lower,
            upper,
            Shape("m1", Rect(-130, -95, 130, 805), "a"),
            Shape("m1", Rect(-180, -95, 180, 220), "a", relaxed_strip=True),
            Shape("m1", Rect(270, -740, 530, -340), "y"),
        ]
        pads = relaxed_rules.end_pads(GF, [lower, upper], shapes, Room(GF, BOX))
        self.assertEqual(
            [(pad.cut, pad.pad, pad.why) for pad in pads],
            [
                (lower, None, "metal or cut spacing, or abutment"),
                (upper, None, relaxed_rules.UNCOVERED_NOTCH),
            ],
        )
        drawn = list(shapes)
        for pad in pads:
            drawn += [*((pad.pad,) if pad.pad else ()), *pad.fills]
        self.assertEqual(connectivity.notches(drawn, GF), [])
        # Without y's metal, the lower cut keeps its wider pad, which holds
        # the gap, and both are drawn.
        pads = relaxed_rules.end_pads(GF, [lower, upper], shapes[:-1], Room(GF, BOX))
        self.assertTrue(all(pad.pad is not None for pad in pads))


def _fill(net: str, rect: Rect, layer: str = "m1") -> Shape:
    return Shape(layer, rect, net, relaxed_strip=True)


def _placed(
    pair: tuple[Shape, Shape], net: str, dy: int = 0, reflected: bool = False
) -> tuple[Shape, Shape]:
    """A cut and its line on `net`, moved up by `dy`, after reflecting them
    about x = 0 where `reflected`."""
    cut, line = (
        Shape(
            s.layer,
            (_reflected(s.rect) if reflected else s.rect).moved(0, dy),
            net,
        )
        for s in pair
    )
    return cut, line


def _bar(net: str, x0: int, x1: int) -> Shape:
    """m1 below the ends of `_via1`'s lines, which joins those that it
    reaches on the layer."""
    return Shape("m1", Rect(x0, -1000, x1, -700), net)


class NotchFillTest(unittest.TestCase):
    """The same-net fill of the notches that end pads would leave: drawn
    where it keeps the PDK's rules, between metal that its layer joins,
    never toward another net, alike in a matched group and in a mirror of
    the cell, and left out where a block declines it."""

    def _pads(
        self,
        net_shapes: Sequence[tuple[Shape, Shape]],
        others: Sequence[Shape] = (),
        room: Room | None = None,
        **options: Any,
    ) -> list[EndPad]:
        cuts = [cut for cut, _ in net_shapes]
        shapes = [shape for pair in net_shapes for shape in pair] + list(others)
        return relaxed_rules.end_pads(
            GF, cuts, shapes, room or Room(GF, BOX), **options
        )

    def test_two_pads_of_one_net_that_leave_a_notch_are_filled(self) -> None:
        """a's two cuts' pads, 400 nm wide, would stand 180 nm apart, under
        m1's 230, a notch where their lines join below: both are drawn,
        whichever cut comes first, with the gap filled over the run along
        which they face each other, after which a's metal leaves no notch.
        They stand off the cell's mirror axes, two neighbours, not a
        mirrored pair (test_a_mirrored_cell_is_filled_as_its_mirror_image).
        Of two nets, they both go without (EndPadsTest)."""
        left, right = _via1("a", 710), _via1("a", 1290)
        bar = _bar("a", 570, 1430)
        fill = _fill("a", Rect(910, -190, 1090, 190))
        for order in ((left, right), (right, left)):
            pads = self._pads(order, [bar])
            self.assertEqual([(p.why, p.fills) for p in pads], [("", (fill,))] * 2)
            drawn = [*left, *right, bar, *(p.pad for p in pads if p.pad)]
            self.assertTrue(connectivity.notches(drawn, GF))
            self.assertEqual(connectivity.notches([*drawn, fill], GF), [])

    def test_metal_that_only_other_layers_join_isnt_filled(self) -> None:
        """Without the m1 that joins the two lines, which only other layers
        would join, a fill would join them on m1 too: both pads go
        without."""
        pads = self._pads([_via1("a", 710), _via1("a", 1290)])
        self.assertEqual(
            [(p.pad, p.fills, p.why) for p in pads],
            [
                (
                    None,
                    (),
                    relaxed_rules.NOTCH
                    + relaxed_rules.WITH_PAD
                    + relaxed_rules.FILL_APART,
                )
            ]
            * 2,
        )

    def test_a_pad_beside_more_of_its_net_is_filled_but_not_toward_another(
        self,
    ) -> None:
        """a's pad would stand 180 nm from more of a, which its line stands
        240 nm from and joins below, ending where it does: the gap beside
        the pad is filled.
        Where that metal is z's, the pad goes without, and nothing is
        filled toward z. Nor is the gap where it stands over a gate that
        keeps other nets' metal off."""
        cut, line = _via1("a", 0)
        beside = [Shape("m1", Rect(380, -1000, 660, 190), "a"), _bar("a", -140, 660)]
        (pad,) = self._pads([(cut, line)], beside)
        self.assertIsNotNone(pad.pad)
        self.assertEqual(pad.fills, (_fill("a", Rect(200, -190, 380, 190)),))
        (pad,) = self._pads([(cut, line)], [Shape("m1", beside[0].rect, "z")])
        self.assertEqual(
            (pad.pad, pad.fills, pad.why),
            (None, (), "metal or cut spacing, or abutment"),
        )
        gate = KeepOff(Rect(250, -100, 330, 100))
        (pad,) = self._pads([(cut, line)], beside, Room(GF, BOX, keep_off=[gate]))
        self.assertEqual(
            (pad.pad, pad.why), (None, relaxed_rules.NOTCH + relaxed_rules.FILL_ROOM)
        )

    def test_a_fill_keeps_off_a_transistors_gate(self) -> None:
        """The gap beside a's pad over poly that crosses diffusion, a gate
        that no statement keeps metal off, of the cell or a child's alike,
        as the pass reads them flat: the pad goes without, as a fill there
        would cover the gate, whose cover a matched group may need alike.
        Over poly alone, or diffusion alone, it is filled."""
        cut, line = _via1("a", 0)
        beside = [Shape("m1", Rect(380, -1000, 660, 190), "a"), _bar("a", -140, 660)]
        poly = Shape("poly", Rect(260, -150, 320, 150), "g")
        diff = Shape("diff", Rect(220, -60, 360, 60), "")
        (pad,) = self._pads([(cut, line)], [*beside, poly, diff])
        self.assertEqual(
            (pad.pad, pad.why), (None, relaxed_rules.NOTCH + relaxed_rules.FILL_GATE)
        )
        for alone in (poly, diff):
            (pad,) = self._pads([(cut, line)], [*beside, alone])
            self.assertEqual((pad.why, len(pad.fills)), ("", 1), alone.layer)

    def test_a_fill_joins_no_capacitors_bottom_plate(self) -> None:
        """Where the metal beside a's pad is a capacitor's bottom plate, a
        fill would join the pad, and the cut under it, to the plate: the
        pad goes without."""
        cut, line = _via1("a", 0)
        beside = [Shape("m1", Rect(380, -1000, 660, 190), "a"), _bar("a", -140, 660)]
        plate = Room(GF, BOX, capacitor_bases={("m1", beside[0].rect): 300})
        (pad,) = self._pads([(cut, line)], beside, plate)
        self.assertEqual(
            (pad.pad, pad.fills, pad.why),
            (None, (), relaxed_rules.NOTCH + relaxed_rules.FILL_PLATE),
        )

    def test_a_fill_keeps_another_nets_space_that_its_pad_keeps(self) -> None:
        """A sliver of z below the gap beside a's pad stands 265 nm from
        the pad, past m1's drawn space of 255 (`Tech.drawn_space`), and 250
        nm from the fill: the pad goes without. With every shape at least a line wide, metal of another
        net that faces a fill faces the pad or the metal that it fills
        toward as near, so a shape narrower than a line, as no drawing of
        Ledare's has, is what the fill alone stands too near. Without it
        the pad is drawn and filled."""
        cut = Shape("via1", Rect(-130, -130, 130, 130), "a")
        line = Shape("m1", Rect(-140, -190, 140, 1000), "a")
        beside = [
            Shape("m1", Rect(380, -190, 660, 1000), "a"),
            Shape("m1", Rect(-140, 1000, 660, 1300), "a"),
        ]
        sliver = Shape("m1", Rect(289, -442, 291, -440), "z")
        (pad,) = self._pads([(cut, line)], beside)
        self.assertEqual(pad.fills, (_fill("a", Rect(200, -190, 380, 190)),))
        (pad,) = self._pads([(cut, line)], [*beside, sliver])
        self.assertEqual(
            (pad.pad, pad.why), (None, relaxed_rules.NOTCH + relaxed_rules.FILL_ROOM)
        )

    def test_a_notch_too_short_to_fill_keeps_the_pad_out(self) -> None:
        """More of a beside the pad, ending below it, over a run of 100 nm,
        under m1's least width: a fill there would trade the notch for a
        width violation."""
        cut, line = _via1("a", 0)
        beside = [Shape("m1", Rect(380, -1000, 660, -90), "a"), _bar("a", -140, 660)]
        (pad,) = self._pads([(cut, line)], beside)
        self.assertEqual(
            (pad.pad, pad.why), (None, relaxed_rules.NOTCH + relaxed_rules.NARROW_NOTCH)
        )

    def test_a_matched_groups_pads_are_filled_alike_or_not_at_all(self) -> None:
        """p's and q's pads, of a matched pair's own nets, each beside more
        of its net: filled alike, as each stands about its pad, moved or
        mirrored. Where q's pad needs no fill, p's goes without, and q's is
        drawn."""
        group = [[{"p"}, {"q"}]]
        p, q = _via1("p", -2000), _via1("q", 1500)
        p_beside = [
            Shape("m1", Rect(-1620, -1000, -1340, 190), "p"),
            _bar("p", -2140, -1340),
        ]
        for q_beside in (
            [Shape("m1", Rect(1880, -1000, 2160, 190), "q"), _bar("q", 1360, 2160)],
            [Shape("m1", Rect(840, -1000, 1120, 190), "q"), _bar("q", 840, 1640)],
        ):
            pads = self._pads([p, q], [*p_beside, *q_beside], matched_groups=group)
            self.assertEqual([(x.why, len(x.fills)) for x in pads], [("", 1)] * 2)
        pads = self._pads([p, q], p_beside, matched_groups=group)
        self.assertEqual(
            [(x.cut.net, x.pad is not None, x.why) for x in pads],
            [("p", False, relaxed_rules.MATCHED_FILL), ("q", True, "")],
        )
        alone = self._pads([p, q], p_beside)
        self.assertTrue(all(x.pad is not None for x in alone))

    def test_matched_groups_withhold_together_in_any_order(self) -> None:
        """Mirrored pairs (p, q) and (r, s), r's and s's fill p's and q's
        moved up, in matched groups (p, r) and (q, t), where t's pad needs
        no fill. (q, t) isn't alike, which withholds (p, q); then (p, r)
        isn't, which withholds (r, s): neither pair is drawn, whichever
        group is judged first, rather than r filled and its partner p
        not."""
        images = {"p": "q", "q": "p", "r": "s", "s": "r"}
        p = _via1("p", -1500)
        p_beside = [
            Shape("m1", Rect(-1120, -1000, -840, 190), "p"),
            _bar("p", -1640, -840),
        ]
        q = _placed(p, "q", reflected=True)
        q_beside = [Shape(x.layer, _reflected(x.rect), "q") for x in p_beside]
        r = _placed(p, "r", 1500)
        s_ = _placed(q, "s", 1500)
        t = _placed(_via1("t", 0), "t", 1500)
        others = [
            *p_beside,
            *q_beside,
            *(Shape(x.layer, x.rect.moved(0, 1500), "r") for x in p_beside),
            *(Shape(x.layer, x.rect.moved(0, 1500), "s") for x in q_beside),
        ]
        groups = [[{"p"}, {"r"}], [{"q"}, {"t"}]]
        for order in (groups, groups[::-1]):
            pads = self._pads(
                [p, q, r, s_, t],
                others,
                net_images=images,
                matched_groups=order,
            )
            self.assertEqual(
                sorted((x.cut.net, x.pad is not None, x.why) for x in pads),
                [
                    ("p", False, relaxed_rules.MATCHED_FILL),
                    ("q", False, relaxed_rules.MATCHED_FILL),
                    ("r", False, relaxed_rules.MATCHED_FILL),
                    ("s", False, relaxed_rules.MATCHED_FILL),
                    ("t", True, ""),
                ],
            )
        alone = self._pads([p, q, r, s_, t], others, net_images=images)
        self.assertEqual([x.why for x in alone], [""] * 5)

    def test_a_mirrored_cell_is_filled_as_its_mirror_image(self) -> None:
        """A cell of two pads of a that leave a notch between them and, on
        one side alone, a pad beside more of b, and its mirror image, take
        mirrored pads and fills. A mirrored pair of cuts whose pads only
        one side's metal would fill takes neither; with the same metal
        beside both, each is filled with its own net's."""
        shapes = [_via1("a", -290), _via1("a", 290), _via1("b", 1500)]
        others = [
            _bar("a", -430, 430),
            Shape("m1", Rect(1880, -1000, 2160, 190), "b"),
            _bar("b", 1360, 2160),
        ]

        def reflected(shape: Shape) -> Shape:
            return Shape(shape.layer, _reflected(shape.rect), shape.net)

        def drawn(pads: Sequence[EndPad]) -> set[tuple[str, Rect]]:
            return {
                (shape.net, shape.rect)
                for pad in pads
                for shape in (*((pad.pad,) if pad.pad else ()), *pad.fills)
            }

        found = self._pads(shapes, others)
        mirrored = self._pads(
            [(reflected(c), reflected(l)) for c, l in shapes],
            [reflected(s) for s in others],
        )
        self.assertEqual(len(drawn(found)), 5)
        self.assertEqual(
            drawn(mirrored), {(net, _reflected(rect)) for net, rect in drawn(found)}
        )
        images = {"p": "q", "q": "p"}
        pairs = [_via1("p", -1500), _via1("q", 1500)]
        p_beside = [
            Shape("m1", Rect(-1120, -1000, -840, 190), "p"),
            _bar("p", -1640, -840),
        ]
        pads = self._pads(pairs, p_beside, net_images=images)
        self.assertEqual(
            [(x.pad, x.why) for x in pads], [(None, relaxed_rules.IMAGE_FILL)] * 2
        )
        q_beside = [Shape("m1", _reflected(s.rect), "q") for s in p_beside]
        pads = self._pads(pairs, [*p_beside, *q_beside], net_images=images)
        self.assertEqual([x.why for x in pads], ["", ""])
        self.assertEqual(
            [(x.cut.net, {f.net for f in x.fills}) for x in pads],
            [("p", {"p", "q"}), ("q", {"p", "q"})],
        )
        self.assertEqual(
            [f.rect for f in pads[1].fills if f.net == "q"],
            [_reflected(f.rect) for f in pads[0].fills if f.net == "p"],
        )

    def test_a_foreign_pad_that_needs_a_fill_is_its_own(self) -> None:
        """a's cut at 1290, a subcell's (`Shape.scope`), whose pad stands 90 nm
        from more of a's m1, a notch that a fill closes: the cell's
        `no_notch_fill` of m1 keeps it out not, and it is drawn with its
        fill. Joined by its fill to a pad of the cell's own, which the
        statement covers, it goes without by its partner."""
        stated = [NoNotchFill((), ("m1",), "measured load")]
        right = _via1("a", 1290)
        near = Shape("m1", Rect(700, -1000, 1000, 190), "a")
        bar = _bar("a", 570, 1430)
        (alone,) = self._pads([right], [near, bar], no_notch_fill=stated)
        self.assertEqual((alone.pad, alone.why), (None, relaxed_rules.STATED_FILL))
        right = _theirs(right)
        (theirs,) = self._pads([right], [near, bar], no_notch_fill=stated)
        self.assertIsNotNone(theirs.pad)
        self.assertTrue(theirs.fills)
        self.assertEqual(theirs.why, "")
        left = _via1("a", 710)
        pads = self._pads([left, right], [bar], no_notch_fill=stated)
        self.assertEqual(
            sorted((x.cut.rect.x0, x.pad is None, x.why) for x in pads),
            [
                (left[0].rect.x0, True, relaxed_rules.STATED_FILL),
                (right[0].rect.x0, True, relaxed_rules.PARTNER_FILL_STATED),
            ],
        )

    def test_a_mirrored_pair_in_a_stated_cluster_is_judged_member_by_member(
        self,
    ) -> None:
        """Two mirrored pairs of p and q, its image: p's cuts at -1290 and
        -710 and q's at 710 and 1290, each net's two pads joined by a fill
        of their notch, so that the pairs are one cluster. q's cut at 710,
        a subcell's (`Shape.scope`), stands in one proposal with p's at -710,
        the cell's own, which the cell's `no_notch_fill` of p covers: p's
        go without by the statement, and the cell's own q at 1290 by it
        too, as before, but the subcell's q by its partner, member by
        member, not by the proposal it shares."""
        cuts = [_via1("p", -1290), _via1("p", -710), _via1("q", 710), _via1("q", 1290)]
        bars = [_bar("p", -1430, -570), _bar("q", 570, 1430)]
        images = {"p": "q", "q": "p"}
        pads = self._pads(cuts, bars, net_images=images)
        self.assertEqual([(x.why, bool(x.fills)) for x in pads], [("", True)] * 4)
        stated = [NoNotchFill(("p",), ("m1",), "measured load")]
        cuts[2] = _theirs(cuts[2])
        pads = self._pads(cuts, bars, net_images=images, no_notch_fill=stated)
        self.assertEqual(
            sorted((x.cut.rect.x0, x.pad is None, x.why) for x in pads),
            [
                (-1420, True, relaxed_rules.STATED_FILL),
                (-840, True, relaxed_rules.STATED_FILL),
                (580, True, relaxed_rules.PARTNER_FILL_STATED),
                (1160, True, relaxed_rules.STATED_FILL),
            ],
        )

    def test_a_decline_keeps_out_the_pads_that_need_a_fill(self) -> None:
        """A `no_notch_fill` statement of a keeps a's two pads out, as they
        need a fill, but b's, which needs none, is drawn."""
        pads = self._pads(
            [_via1("a", 710), _via1("a", 1290), _via1("b", -1500)],
            [_bar("a", 570, 1430)],
            no_notch_fill=[NoNotchFill((), ("m1",), "measured load")],
        )
        self.assertEqual(
            [(x.cut.net, x.pad is not None, x.why) for x in pads],
            [
                ("b", True, ""),
                ("a", False, relaxed_rules.STATED_FILL),
                ("a", False, relaxed_rules.STATED_FILL),
            ],
        )


def _gate(net: str, x: int, head: bool = True) -> list[Shape]:
    """A gate of `net` at x across a channel from y = 0 to 1000, its poly
    the least end cap, 220 nm, past it at each end, and a head of its net
    on its top end where `head`, which leaves its bottom end free."""
    shapes = [
        Shape("poly", Rect(x - 140, -220, x + 140, 1220), net),
        Shape("diff", Rect(x - 140, 0, x + 140, 1000), ""),
        Shape("diff", Rect(x - 580, 0, x - 140, 1000), "s"),
        Shape("diff", Rect(x + 140, 0, x + 580, 1000), "d"),
        Shape("nplus", Rect(x - 800, -400, x + 800, 1400), ""),
    ]
    if head:
        shapes.append(Shape("poly", Rect(x - 180, 1220, x + 180, 1600), net))
    return shapes


def _caps(
    shapes: list[Shape], room: Room | None = None, **options: Any
) -> list[relaxed_rules.EndCap]:
    gates = [s for s in shapes if s.layer == "poly" and s.rect.height > 1000]
    return relaxed_rules.end_caps(GF, gates, shapes, room or Room(GF, BOX), **options)


# A net that is its own mirror image, as a block that states its symmetry
# gives the finishing it (`Layout._relax`), which pairs no pads or caps as
# mirror images where it states none.
_ITSELF = {"a": "a"}


def _mirrored(shapes: Sequence[Shape]) -> list[Shape]:
    """`shapes` mirrored about the box's vertical centre line, x = 0."""
    return [Shape(s.layer, _reflected(s.rect), s.net) for s in shapes]


def _flipped(shapes: Sequence[Shape], dy: int) -> list[Shape]:
    """`shapes` mirrored about y = 0, then moved up by `dy`."""
    return [
        Shape(
            s.layer, Rect(s.rect.x0, dy - s.rect.y1, s.rect.x1, dy - s.rect.y0), s.net
        )
        for s in shapes
    ]


def _moved(shapes: Sequence[Shape], dy: int) -> list[Shape]:
    return [
        Shape(
            s.layer, Rect(s.rect.x0, s.rect.y0 + dy, s.rect.x1, s.rect.y1 + dy), s.net
        )
        for s in shapes
    ]


def _long_gate(net: str, length: int, width: int) -> list[Shape]:
    """A gate of `net` at the origin, its channel `length` along x and
    `width` along y, from y = 0, its poly the least end cap past it at
    each end, with a head on its top end: a long channel's poly, as wide
    as its length, is wider than tall."""
    half = length // 2
    return [
        Shape("poly", Rect(-half, -220, half, width + 220), net),
        Shape("diff", Rect(-half, 0, half, width), ""),
        Shape("diff", Rect(-half - 440, 0, -half, width), "s"),
        Shape("diff", Rect(half, 0, half + 440, width), "d"),
        Shape("nplus", Rect(-half - 660, -400, half + 660, width + 400), ""),
        Shape("poly", Rect(-half, width + 220, half, width + 600), net),
    ]


class EndCapTest(unittest.TestCase):
    """G13's longer end caps, as DMF.6 asks: a gate's free end at the
    least end cap past the diffusion lengthened by the relaxed figure,
    where room allows, mirrored and matched gates alike, a decline
    honoured, and the check of the finished cell."""

    def test_a_cap_past_64_bits_names_its_edge(self) -> None:
        """A free end at the most that a Rect holds: its cap's strip passes
        64 bits, the OverflowError that names its edge, as Python's `Rect`
        named it (!1210's review)."""
        top = 2**63 - 1
        gate = Shape("poly", Rect(-140, top - 1440, 140, top), "a")
        diff = Shape("diff", Rect(-140, top - 1220, 140, top - 220), "")
        with self.assertRaises(OverflowError) as raised:
            relaxed_rules.end_cap_candidates(GF, [gate], [gate, diff])
        self.assertEqual(
            str(raised.exception),
            f"{top + 25}: an edge past the 64 bits that a Rect holds",
        )

    def test_a_free_end_is_lengthened_and_the_head_end_is_not(self) -> None:
        """PL.4's 220 nm, 10 % more rounded up to the grid, is 245 nm: the
        bottom end takes 25 nm of poly; the top end, which the head
        meets, takes none."""
        (cap,) = _caps(_gate("a", 0))
        self.assertEqual(GF.relaxed_end_cap(), 245)
        self.assertEqual((cap.end, cap.why), ("low", ""))
        assert cap.strip is not None
        self.assertEqual(cap.strip.rect, Rect(-140, -245, 140, -220))

    def test_a_cap_keeps_other_nets_poly_and_the_other_implant(self) -> None:
        """Other poly 240 nm below the end, PL.3a's space, leaves no room
        for 25 nm more; 265 nm below, it leaves room. The other implant
        over the strip, which may not touch a gate's poly near it, leaves
        none either."""
        near = Shape("poly", Rect(-140, -740, 140, -460), "z")
        (cap,) = _caps([*_gate("a", 0), near])
        self.assertEqual(
            (cap.strip, cap.why), (None, "poly or cut spacing, or abutment")
        )
        apart = Shape("poly", Rect(-140, -765, 140, -485), "z")
        (cap,) = _caps([*_gate("a", 0), apart])
        self.assertIsNotNone(cap.strip)
        other = Shape("pplus", Rect(-800, -1000, 800, -235), "")
        (cap,) = _caps([*_gate("a", 0), other])
        self.assertEqual((cap.strip, cap.why), (None, relaxed_rules.OTHER_IMPLANT))

    def test_mirrored_gates_alike_or_not_at_all_in_a_mirrored_cell(self) -> None:
        """Gates of p and q, mirror images: both lengthened, mirrored, in
        the cell and in its mirror image; poly crowding q's end alone
        keeps both at the least."""
        images = {"p": "q", "q": "p"}
        shapes = [*_gate("p", -1500), *_gate("q", 1500)]
        caps = _caps(shapes, net_images=images)
        self.assertEqual([c.why for c in caps], ["", ""])
        assert caps[0].strip is not None and caps[1].strip is not None
        self.assertEqual(_reflected(caps[0].strip.rect), caps[1].strip.rect)
        crowd = Shape("poly", Rect(1360, -740, 1640, -460), "z")
        caps = _caps([*shapes, crowd], net_images=images)
        self.assertEqual(
            sorted(c.why for c in caps),
            sorted(
                [relaxed_rules.IMAGE_CAP_BLOCKED, "poly or cut spacing, or abutment"]
            ),
        )

    def test_a_matched_groups_caps_all_or_none(self) -> None:
        """Gates of a matched group's two members: both lengthened, or,
        where poly crowds one, neither."""
        shapes = [*_gate("a", -1500), *_gate("b", 1500)]
        group = [{Rect(-1640, 0, -1360, 1000), Rect(1360, 0, 1640, 1000)}]
        self.assertEqual([c.why for c in _caps(shapes, matched=group)], ["", ""])
        crowd = Shape("poly", Rect(1360, -740, 1640, -460), "z")
        caps = _caps([*shapes, crowd], matched=group)
        self.assertEqual(
            [(c.gate.net, c.why) for c in caps],
            [
                ("a", relaxed_rules.MATCHED_CAP),
                ("b", "poly or cut spacing, or abutment"),
            ],
        )

    def test_a_cap_that_two_mirror_is_withheld_in_either_mirror(self) -> None:
        """Three gates of one net at three corners of a rectangle, the
        lower right one the lower left's mirror image about x = 0 and the
        upper left one its mirror image about y = 0, other poly crowding
        the upper left cap: the three aren't closed under the two mirrors,
        as the fourth corner is empty, so all three go without, in the
        cell and in its mirror image, rather than the pair that the order
        would choose, which drew one cap as drawn and two mirrored. The net
        is its own image, as a block that states its symmetry gives it."""
        lower = _moved(_gate("a", -1500), -2000)
        corners = [
            *lower,
            *_mirrored(lower),
            *_flipped(lower, 0),
            Shape("poly", Rect(-1640, 2460, -1360, 2740), "z"),
        ]
        for shapes in (corners, _mirrored(corners)):
            gates = [s for s in shapes if s.layer == "poly" and s.rect.height > 1000]
            caps = _caps(shapes, net_images=_ITSELF)
            self.assertEqual([c.why for c in caps], [relaxed_rules.AMBIGUOUS_IMAGE] * 3)
            self.assertEqual([c.strip for c in caps], [None] * 3)
            # Each has room for its cap alone, a finding that the pass's
            # outcome explains.
            findings = relaxed_rules.end_cap_findings(
                GF, gates, shapes, Room(GF, BOX), caps, []
            )
            self.assertEqual(len(findings), 2)
            self.assertTrue(
                all(f.why == relaxed_rules.AMBIGUOUS_IMAGE for f in findings)
            )

    def test_four_mirrored_caps_all_or_none_in_every_mirror(self) -> None:
        """Four gates of one net at the corners of a rectangle, each the
        others' images under the two mirrors, as a mirror bank's: all four
        caps are drawn, each the image of the others; with other poly
        crowding one, none is, the crowded one for its blocker and the
        rest for it; the cell as drawn and mirrored about either axis
        gives the same. The net is its own image, as a block that states its
        symmetry gives it; where none is stated, the crowded one alone goes
        without."""
        lower = _moved(_gate("a", -1500), -2000)
        upper = _flipped(lower, 0)
        corners = [*lower, *_mirrored(lower), *upper, *_mirrored(upper)]
        crowd = Shape("poly", Rect(-1640, 2460, -1360, 2740), "z")
        for name, view in (
            ("drawn", lambda shapes: list(shapes)),
            ("mirrored about x = 0", _mirrored),
            ("mirrored about y = 0", lambda shapes: _flipped(shapes, 0)),
        ):
            with self.subTest(view=name):
                caps = _caps(view(corners), net_images=_ITSELF)
                self.assertEqual([c.why for c in caps], [""] * 4)
                strips = {c.strip.rect for c in caps if c.strip}
                self.assertEqual(
                    strips,
                    {
                        Rect(-1640, -2245, -1360, -2220),
                        Rect(1360, -2245, 1640, -2220),
                        Rect(-1640, 2220, -1360, 2245),
                        Rect(1360, 2220, 1640, 2245),
                    },
                )
                caps = _caps(view([*corners, crowd]), net_images=_ITSELF)
                self.assertEqual([c.strip for c in caps], [None] * 4)
                self.assertEqual(
                    sorted(c.why for c in caps),
                    sorted(
                        [relaxed_rules.IMAGE_CAP_BLOCKED] * 3
                        + ["poly or cut spacing, or abutment"]
                    ),
                )
                caps = _caps(view([*corners, crowd]))
                self.assertEqual(
                    sorted(c.why for c in caps),
                    ["", "", "", "poly or cut spacing, or abutment"],
                )

    def test_a_long_channels_cap_is_read_along_the_channel(self) -> None:
        """A channel 2 um long and 0.44 um wide, its poly 2 um wide and
        0.88 um tall, and a square poly's, 0.88 um each way: each gate's
        free bottom end takes the 25 nm that its channel asks for, across
        the poly's whole length; other poly crowding it leaves a finding
        that the pass's outcome explains, none that nothing does."""
        for length in (2000, 880):
            with self.subTest(length=length):
                shapes = _long_gate("a", length, 440)
                gate = shapes[0]
                (cap,) = relaxed_rules.end_caps(GF, [gate], shapes, Room(GF, BOX))
                assert cap.strip is not None
                half = length // 2
                self.assertEqual(cap.strip.rect, Rect(-half, -245, half, -220))
                crowd = Shape("poly", Rect(-half, -740, half, -460), "z")
                caps = relaxed_rules.end_caps(
                    GF, [gate], [*shapes, crowd], Room(GF, BOX)
                )
                self.assertEqual([c.strip for c in caps], [None])
                # Another net's poly that leaves the cap room, 265 nm
                # below, and a matched partner crowded instead: the cap
                # is left out for its group, which the check names.
                apart = Shape("poly", Rect(-half, -765, half, -485), "z")
                partner = _moved(_long_gate("b", length, 440), 3000)
                crowded = [
                    *shapes,
                    apart,
                    *partner,
                    Shape("poly", Rect(-half, 2260, half, 2540), "z"),
                ]
                gates = [gate, partner[0]]
                group = [{shapes[1].rect, partner[1].rect}]
                # A box that holds both.
                room = Room(GF, Rect(-6000, -6000, 6000, 6000))
                caps = relaxed_rules.end_caps(GF, gates, crowded, room, matched=group)
                findings = relaxed_rules.end_cap_findings(
                    GF, gates, crowded, room, caps, []
                )
                self.assertEqual(
                    [(f.line, f.statement, f.why) for f in findings],
                    [(gate, relaxed_rules.OUTCOME, relaxed_rules.MATCHED_CAP)],
                )

    def test_a_decline_and_the_check_of_the_finished_cell(self) -> None:
        """A `least_end_caps` statement keeps the cap at the least, which
        the check finds with the statement's reason; a cap left out for
        its neighbour's is the check's finding with the pass's outcome;
        one that the pass never judged is unexplained."""
        stated = [LeastEndCaps(("a",), (), "measured gate load")]
        shapes = _gate("a", 0)
        gates = [shapes[0]]
        caps = _caps(shapes, least_end_caps=stated)
        self.assertEqual([c.why for c in caps], [relaxed_rules.STATED_CAPS])
        (finding,) = relaxed_rules.end_cap_findings(
            GF, gates, shapes, Room(GF, BOX), caps, stated
        )
        self.assertEqual(
            (finding.kind, finding.statement, finding.why),
            ("end_cap", relaxed_rules.STATED_CAPS, "measured gate load"),
        )
        (finding,) = relaxed_rules.end_cap_findings(
            GF, gates, shapes, Room(GF, BOX), [], []
        )
        self.assertEqual((finding.statement, finding.why), ("", ""))
        # Two gates' free ends facing each other 280 nm apart: each cap
        # alone keeps PL.3a's 240 nm, but not both.
        facing = [
            *_gate("a", 0, head=False),
            Shape("poly", Rect(-140, -1745, 140, -500), "b"),
            Shape("diff", Rect(-140, -1525, 140, -720), ""),
        ]
        caps = _caps(facing)
        self.assertIn(relaxed_rules.CONTESTED_CAP, [c.why for c in caps])
        finished = [*facing, *(c.strip for c in caps if c.strip)]
        findings = relaxed_rules.end_cap_findings(
            GF, [facing[0], facing[-2]], finished, Room(GF, BOX), caps, []
        )
        self.assertTrue(findings)
        self.assertTrue(all(f.statement == relaxed_rules.OUTCOME for f in findings))


def _via2(net: str, x: int, width: int = 280) -> tuple[Shape, Shape]:
    """A via2 at (x, 0) in a long m2 line `width` wide."""
    return (
        Shape("via2", Rect(x - 130, -130, x + 130, 130), net),
        Shape("m2", Rect(x - width // 2, -2000, x + width // 2, 2000), net),
    )


def _via2_at(net: str, x: int, y: int) -> tuple[Shape, Shape]:
    """A via2 at (x, y) in an m2 line 280 nm wide and 1.2 um long."""
    return (
        Shape("via2", Rect(x - 130, y - 130, x + 130, y + 130), net),
        Shape("m2", Rect(x - 140, y - 600, x + 140, y + 600), net),
    )


class EnclosureTest(unittest.TestCase):
    """G13's relaxed enclosures, as 5.3 item 3 asks: a cut's metal grown
    to the relaxed figure on its sides and at a pair of its ends, where
    room allows, by the end pads' rounds, a decline honoured, and the
    check of the finished cell."""

    def _pads(
        self,
        pairs: Sequence[tuple[Shape, Shape]],
        others: Sequence[Shape] = (),
        room: Room | None = None,
        **options: Any,
    ) -> list[EndPad]:
        cuts = [cut for cut, _ in pairs]
        shapes = [s for pair in pairs for s in pair] + list(others)
        return relaxed_rules.end_pads(
            GF,
            cuts,
            shapes,
            room or Room(GF, BOX),
            candidates=relaxed_rules.enclosure_candidates_at_cut,
            stated_why=relaxed_rules.STATED_ENCLOSURES,
            **options,
        )

    def test_a_cut_at_the_least_enclosure_is_relaxed(self) -> None:
        """m2's least enclosure of via2, 10 nm on the sides and 60 at the
        ends, relaxed, is 15 and 70. A via2 in a 280 nm line, 10 nm on each
        side, its ends far past: the pad grows the sides to 15 nm, as wide
        as the line along it within 70 nm of the cut, after which the cut
        is relaxed. In a 300 nm line it already is."""
        relaxed = GF.relaxed_enclosure("m2", "via2")
        assert relaxed is not None
        self.assertEqual((relaxed.sides, relaxed.ends), (15, 70))
        cut, line = _via2("a", 0)
        (pad,) = self._pads([(cut, line)])
        assert pad.pad is not None
        self.assertEqual(pad.pad.rect, Rect(-145, -200, 145, 200))
        self.assertEqual(
            relaxed_rules.enclosure_candidates_at_cut(GF, cut, [line, pad.pad]), []
        )
        self.assertEqual(self._pads([_via2("a", 0, width=300)]), [])

    def test_no_room_is_recorded_and_a_decline_honoured(self) -> None:
        """Another net's m2 275 nm from where the pad would reach, under
        m2's 280, leaves no room, which the pass records; a
        `least_enclosures` statement keeps the least, which the check names
        with its reason."""
        cut, line = _via2("a", 0)
        near = Shape("m2", Rect(420, -2000, 700, 2000), "z")
        (pad,) = self._pads([(cut, line)], [near])
        self.assertEqual(
            (pad.pad, pad.why), (None, "metal or cut spacing, or abutment")
        )
        stated = [LeastEnclosures(("a",), ("m2",), "measured coupling")]
        (pad,) = self._pads([(cut, line)], no_end_pads=stated)
        self.assertEqual(pad.why, relaxed_rules.STATED_ENCLOSURES)
        (finding,) = relaxed_rules.enclosure_findings(
            GF, [cut], [cut, line], Room(GF, BOX), [pad], stated
        )
        self.assertEqual(
            (
                finding.kind,
                finding.line.layer,
                finding.statement,
                finding.why,
            ),
            ("enclosure", "m2", relaxed_rules.STATED_ENCLOSURES, "measured coupling"),
        )
        (finding,) = relaxed_rules.enclosure_findings(
            GF, [cut], [cut, line], Room(GF, BOX), [], []
        )
        self.assertEqual((finding.statement, finding.why), ("", ""))
        # A subcell's cut (`Shape.scope`), which the cell's statement
        # explains not.
        theirs = cut.replace(scope="first")
        (finding,) = relaxed_rules.enclosure_findings(
            GF, [theirs], [theirs, line], Room(GF, BOX), [], stated
        )
        self.assertEqual((finding.statement, finding.why), ("", ""))
        # A landing that the cell doesn't draw, a placed block's at its
        # cut, by the scope that its line carries (`Layout._relax`), which
        # the cell's statement explains not either.
        (finding,) = relaxed_rules.enclosure_findings(
            GF,
            [cut],
            [cut, line],
            Room(GF, BOX),
            [],
            stated,
            _theirs_lines(relaxed_rules.enclosure_candidates_at_cut),
        )
        self.assertEqual((finding.statement, finding.why), ("", ""))

    def test_mirrored_cuts_relaxed_alike_in_a_mirrored_cell(self) -> None:
        """Cuts of p and q, mirror images, take mirrored pads; another
        net's metal crowding q's alone keeps both at the least."""
        images = {"p": "q", "q": "p"}
        pairs = [_via2("p", -1500), _via2("q", 1500)]
        pads = self._pads(pairs, net_images=images)
        assert pads[0].pad is not None and pads[1].pad is not None
        self.assertEqual(_reflected(pads[0].pad.rect), pads[1].pad.rect)
        crowd = Shape("m2", Rect(1920, -2000, 2200, 2000), "z")
        pads = self._pads(pairs, [crowd], net_images=images)
        self.assertEqual([p.pad for p in pads], [None, None])

    def test_four_mirrored_cuts_relaxed_all_or_none_in_every_mirror(
        self,
    ) -> None:
        """Via2s of one net at the corners of a rectangle, each in a short
        m2 line, each the others' images under the two mirrors: all four
        take their pads, each the image of the others; with another net's
        metal crowding one, none does; the cell as drawn and mirrored
        about either axis gives the same. The net is its own image, as a
        block that states its symmetry gives it; where none is stated, the
        crowded one alone goes without."""
        pairs = [_via2_at("a", x, y) for x in (-1500, 1500) for y in (-1500, 1500)]
        crowd = Shape("m2", Rect(1920, 900, 2200, 2100), "z")

        def flip_x(rect: Rect) -> Rect:
            return _reflected(rect)

        def flip_y(rect: Rect) -> Rect:
            return Rect(rect.x0, -rect.y1, rect.x1, -rect.y0)

        for name, flip in (
            ("drawn", lambda rect: rect),
            ("mirrored about x = 0", flip_x),
            ("mirrored about y = 0", flip_y),
        ):
            with self.subTest(view=name):
                seen = [
                    (
                        Shape(cut.layer, flip(cut.rect), cut.net),
                        Shape(line.layer, flip(line.rect), line.net),
                    )
                    for cut, line in pairs
                ]
                pads = self._pads(seen, net_images=_ITSELF)
                self.assertEqual([p.why for p in pads], [""] * 4)
                self.assertEqual(
                    {p.pad.rect for p in pads if p.pad},
                    {
                        Rect(x - 145, y - 200, x + 145, y + 200)
                        for x in (-1500, 1500)
                        for y in (-1500, 1500)
                    },
                )
                crowded = [Shape("m2", flip(crowd.rect), "z")]
                pads = self._pads(seen, crowded, net_images=_ITSELF)
                self.assertEqual([p.pad for p in pads], [None] * 4)
                self.assertEqual(
                    sorted(p.why for p in pads),
                    sorted(
                        [relaxed_rules.IMAGE_PAD_BLOCKED] * 3
                        + ["metal or cut spacing, or abutment"]
                    ),
                )
                pads = self._pads(seen, crowded)
                self.assertEqual(
                    sorted(p.why for p in pads),
                    ["", "", "", "metal or cut spacing, or abutment"],
                )

    def test_a_matched_groups_bare_pads_alike_or_not_at_all(self) -> None:
        """Via2 landings of a matched group's two private nets, moved
        copies, both m2 lines 280 nm wide, another net's metal crowding
        b's: a's pad, which needs no fill, goes without for its group, in
        the cell and in its mirror image; the end pads, which match fills
        alone, would draw it."""
        pairs = [_via2("a", -1500), _via2("b", 1500)]
        crowd = Shape("m2", Rect(1920, -2000, 2200, 2000), "z")
        group = [[{"a"}, {"b"}]]
        pads = self._pads(pairs, [crowd], matched_groups=group, match_pads=True)
        self.assertEqual(
            [(p.cut.net, p.pad, p.why) for p in pads],
            [
                ("a", None, relaxed_rules.MATCHED_PAD),
                ("b", None, "metal or cut spacing, or abutment"),
            ],
        )
        mirrored = [
            (
                Shape(c.layer, _reflected(c.rect), c.net),
                Shape(l.layer, _reflected(l.rect), l.net),
            )
            for c, l in pairs
        ]
        pads = self._pads(
            mirrored,
            [Shape("m2", _reflected(crowd.rect), "z")],
            matched_groups=group,
            match_pads=True,
        )
        self.assertEqual(
            sorted((p.cut.net, p.why) for p in pads),
            [
                ("a", relaxed_rules.MATCHED_PAD),
                ("b", "metal or cut spacing, or abutment"),
            ],
        )
        pads = self._pads(pairs, [crowd], matched_groups=group)
        self.assertIsNotNone(pads[0].pad)
        # Uncrowded, both take theirs alike.
        pads = self._pads(pairs, matched_groups=group, match_pads=True)
        assert pads[0].pad is not None and pads[1].pad is not None
        self.assertEqual(
            (pads[0].pad.rect.width, pads[0].pad.rect.height),
            (pads[1].pad.rect.width, pads[1].pad.rect.height),
        )

    def test_a_pad_over_its_nets_pin_is_kept_out(self) -> None:
        """Where `keep_pins`, a pad that would overlap a pin of its net on
        its layer, what a parent lands on, goes without (`ON_PIN`); its
        net's pin on another layer keeps nothing out, and without
        `keep_pins` the pad is drawn over its pin."""
        cut, line = _via2("a", 0)
        pin = Pin("a", "m2", Rect(-140, -200, 140, 200))
        room = Room(GF, BOX, pins=[pin])
        (pad,) = self._pads([(cut, line)], room=room, keep_pins=True)
        self.assertEqual((pad.pad, pad.why), (None, relaxed_rules.ON_PIN))
        (pad,) = self._pads(
            [(cut, line)],
            room=Room(GF, BOX, pins=[Pin("a", "m3", pin.rect)]),
            keep_pins=True,
        )
        self.assertIsNotNone(pad.pad)
        (pad,) = self._pads([(cut, line)], room=room)
        self.assertIsNotNone(pad.pad)


class SpaceTest(unittest.TestCase):
    """G13's check of the finished cell's spaces: two nets' metal nearer
    than Ledare's relaxed space, m3's 310 nm on gf180mcuD, though no
    nearer than the least, 280, with what explains it."""

    def _findings(self, gap: int, room: Room | None = None) -> list[G13Line]:
        a = Shape("m3", Rect(0, 0, 280, 3000), "a")
        b = Shape("m3", Rect(280 + gap, 0, 560 + gap, 3000), "b")
        return relaxed_rules.space_findings(
            GF, [("", a), ("", b)], room or Room(GF, BOX)
        )

    def test_a_pair_nearer_than_the_relaxed_space_is_found(self) -> None:
        """At 280 nm and at 305 the pair is a finding that nothing
        explains, its space the one it stands at; at 310 it isn't."""
        for gap in (280, 305):
            with self.subTest(gap=gap):
                (finding,) = self._findings(gap)
                self.assertEqual(
                    (finding.kind, finding.statement, finding.why),
                    ("space", "", ""),
                )
                self.assertEqual(
                    (finding.target_width_nm, finding.drawn_width_nm), (310, gap)
                )
        self.assertEqual(self._findings(310), [])

    def test_a_statement_explains_it(self) -> None:
        """A `least_spaces` statement that covers either net explains the
        pair with its reason; one of other nets doesn't."""
        stated = Room(GF, BOX, least_spaces=(LeastSpaces(("b",), (), "pinned"),))
        (finding,) = self._findings(280, stated)
        self.assertEqual(
            (finding.statement, finding.why), (relaxed_rules.STATED_SPACES, "pinned")
        )
        other = Room(GF, BOX, least_spaces=(LeastSpaces(("c",), (), "pinned"),))
        (finding,) = self._findings(280, other)
        self.assertEqual(finding.statement, "")

    def test_two_children_s_pairs_are_the_parent_s(self) -> None:
        """The parent's check finds a pair of two children's shapes, and
        one of its own against a child's, but not two shapes of one child,
        which that child's own check found."""
        a = Shape("m3", Rect(0, 0, 280, 3000), "a")
        b = Shape("m3", Rect(570, 0, 850, 3000), "b")
        room = Room(GF, BOX)
        for paths, found in (
            (("x", "y"), 1),
            (("", "y"), 1),
            (("x", "x"), 0),
        ):
            with self.subTest(paths=paths):
                placed = list(zip(paths, (a, b), strict=True))
                self.assertEqual(
                    len(relaxed_rules.space_findings(GF, placed, room)), found
                )


class LeastRowsTest(unittest.TestCase):
    """When a `Room` reads the tech's `least_rows`."""

    def test_a_room_reads_least_rows_when_it_is_made(self) -> None:
        """A poly pad 100 nm from diffusion stands nearer than the 110 nm
        at which the layout draws poly from it (`Tech.drawn_space`), but
        not than the least, where a block keeps the rows' poly at the least
        (`least_rows`). A room reads `least_rows` when it is made, as its
        contract says: a change after reaches no room made before it, and a
        room made after reads it (!1200's review)."""
        tech = Tech(pdk_lib.load("gf180mcuD"))
        pad = Shape("poly", Rect(-210, -180, 210, 180), "a")
        near = relaxed_rules._Near(
            [
                Shape("poly", Rect(-140, -1000, 140, 170), "a"),
                Shape("diff", Rect(310, -200, 600, 200), ""),
            ]
        )
        box = Rect(-2000, -2000, 2000, 2000)
        before = Room(tech, box)
        self.assertTrue(relaxed_rules._poly_blocked(before, pad, near))
        tech.least_rows.add("poly")
        self.assertTrue(relaxed_rules._poly_blocked(before, pad, near))
        self.assertFalse(relaxed_rules._poly_blocked(Room(tech, box), pad, near))


class PiecesTest(unittest.TestCase):
    """Which object stands for a piece of a net's metal, where equal
    `Shape`s, which differ only in their source, are several objects."""

    def test_the_joined_shape_that_the_pieces_chose_stands(self) -> None:
        a = Shape("m1", Rect(10, 0, 20, 10), "n")
        b = Shape("m1", Rect(0, 0, 10, 10), "n", source=1)
        alias = Shape("m1", Rect(0, 0, 10, 10), "n", source=2)
        d = Shape("m1", Rect(20, 0, 30, 10), "n")
        self.assertEqual(alias, b)
        joined = relaxed_rules._Joined(GF, [a, b])
        # `b`, the newest of the two that touch, stands for them both.
        self.assertIs(joined.piece(a), b)
        self.assertIs(joined.piece(alias), alias)
        # The fill's pieces, with `d` drawn, are the crate `relaxed_fill`'s,
        # which compares them by equality (joined_tests.rs).
        joined.add(d)
        self.assertIs(joined.piece(a), d)


class LandingReadsTest(unittest.TestCase):
    """A cell's finishing reads the landings at each of its cuts among the
    cut's net, which holds a capacitor's thousands of cuts: a reading walks
    the shapes given once, and none where it reads no conductor at the cut,
    as the shared readers of a sequence count every item taken from it
    (`_core.sequence_reads`)."""

    def setUp(self) -> None:
        # A MIM capacitor's array of cuts, 100 by 100, between its plates;
        # the m5 plate encloses the corner cut by m5's least end enclosure
        # of capm_via, 60 nm, on the left and below.
        pitch = 760
        far = 100 * pitch
        self.cuts = [
            Shape("capm_via", Rect(x, y, x + 260, y + 260), "top")
            for x in range(0, far, pitch)
            for y in range(0, far, pitch)
        ]
        self.plates = [
            Shape("capm", Rect(-1000, -1000, far, far), "top"),
            Shape("m5", Rect(-60, -60, far, far), "top"),
        ]
        self.shapes = [*self.cuts, *self.plates]
        self.cut = self.cuts[0]
        self.cell = Cell("array")
        for shape in self.shapes:
            self.cell.add(shape.layer, shape.rect, shape.net)

    def given(self) -> list[tuple[str, Any]]:
        """The shapes as a list, a tuple and the cell's own list."""
        return [
            ("list", self.shapes),
            ("tuple", tuple(self.shapes)),
            ("cell", self.cell.shapes),
        ]

    def read(self, read: Callable[[Any], object], shapes: Any, expected: object) -> int:
        """How many items `read` takes from a sequence, given `shapes`,
        which gives `expected`."""
        before = _core.sequence_reads()
        self.assertEqual(read(shapes), expected)
        return _core.sequence_reads() - before

    def test_a_cells_list_counts_each_item_that_it_yields(self) -> None:
        """Iterating a cell's own list counts each item, so that a copy of
        it before a reading, as `list(cell.shapes)`, counts too (!1207's
        re-check)."""
        before = _core.sequence_reads()
        self.assertEqual(len(list(self.cell.shapes)), len(self.shapes))
        self.assertEqual(_core.sequence_reads() - before, len(self.shapes))

    def test_the_end_pads_at_a_capacitors_cut_read_no_shape(self) -> None:
        """gf180mcuD's end-pad guideline names no conductor at capm_via."""
        self.assertEqual(GF.end_pad_layers("capm_via"), ())
        landings = relaxed_rules.Landings("end_pads", {}, False)
        reads: list[Callable[[Any], object]] = [
            lambda given: relaxed_rules.end_pad_candidates_at_cut(GF, self.cut, given),
            lambda given: landings(GF, self.cut, given),
        ]
        for kind, shapes in self.given():
            for read in reads:
                with self.subTest(kind=kind):
                    self.assertEqual(self.read(read, shapes, []), 0)

    def test_the_enclosures_at_a_capacitors_cut_read_each_shape_once(
        self,
    ) -> None:
        """They read the cut's net on its conductors, the plates: the m5
        plate encloses the corner cut by m5's least end enclosure, short of
        the relaxed figure, so that it takes a pad, as the old Python
        drew."""
        expected = [
            (
                Shape("m5", Rect(-60, -60, 76000, 76000), "top"),
                Shape("m5", Rect(-90, -85, 350, 355), "top"),
            )
        ]
        landings = relaxed_rules.Landings("enclosures", {}, False)
        reads: list[Callable[[Any], object]] = [
            lambda given: relaxed_rules.enclosure_candidates_at_cut(
                GF, self.cut, given
            ),
            lambda given: landings(GF, self.cut, given),
        ]
        for kind, shapes in self.given():
            for read in reads:
                with self.subTest(kind=kind):
                    self.assertEqual(
                        self.read(read, shapes, expected), len(self.shapes)
                    )

    def test_no_relaxed_enclosure_reads_no_shape(self) -> None:
        """sky130A gives no relaxed enclosure: its enclosures' reading at a
        via1 cut reads, and so refuses, none of the shapes given."""
        sky = Tech(pdk_lib.load("sky130A"))
        cut = Shape("via1", Rect(-75, -75, 75, 75), "a")
        landings = relaxed_rules.Landings("enclosures", {}, False)
        reads: list[Callable[[Any], object]] = [
            lambda given: relaxed_rules.enclosure_candidates_at_cut(sky, cut, given),
            lambda given: landings(sky, cut, given),
        ]
        for read in reads:
            self.assertEqual(self.read(read, [object()], []), 0)

    def test_the_names_read_are_text(self) -> None:
        """A reading reads each shape's layer, and on a landing conductor
        its net: a lone surrogate in either is a UnicodeEncodeError, before
        a later shape is read; a net off the landing conductors is never
        read."""
        cut = Shape("via1", Rect(-130, -130, 130, 130), "a")
        line = Rect(-140, -1000, 140, 190)
        odd: Any = object()
        for shapes in (
            [Shape("m1\udc80", line, "a"), odd],
            [Shape("m1", line, "a\udc80"), odd],
        ):
            with self.subTest(shape=shapes[0]):
                with self.assertRaises(UnicodeEncodeError):
                    relaxed_rules.end_pad_candidates_at_cut(GF, cut, shapes)
        self.assertEqual(
            relaxed_rules.end_pad_candidates_at_cut(
                GF, cut, [Shape("m3", line, "a\udc80")]
            ),
            [],
        )

    def test_a_cells_list_is_let_go_of_before_an_error(self) -> None:
        """A cell's own list, walked in place: a landing kept, then a shape
        whose layer holds a lone surrogate, is the UnicodeEncodeError. The
        landing's ref is dropped after the list is let go of, none while it
        is borrowed (`_core.walked_drops`), and the list holds its shapes as
        they were, and can be changed again (!1203's re-check; !1210's)."""
        cut = Shape("via1", Rect(-130, -130, 130, 130), "a")
        landing = Shape("m1", Rect(-140, -1000, 140, 190), "a")
        odd = Shape("m1\udc80", Rect(-140, -1000, 140, 190), "a")
        cell = Cell("walked")
        cell.shapes.append(landing)
        cell.shapes.append(odd)
        for read in (
            relaxed_rules.end_pad_candidates_at_cut,
            relaxed_rules.Landings("end_pads", {}, False),
        ):
            dropped = _core.walked_drops()
            with self.assertRaises(UnicodeEncodeError):
                read(GF, cut, cell.shapes)
            self.assertEqual(_core.walked_drops(), dropped)
            self.assertEqual(len(cell.shapes), 2)
            self.assertIs(cell.shapes[0], landing)
            self.assertIs(cell.shapes[1], odd)
        cell.shapes.append(cut)
        self.assertEqual(len(cell.shapes), 3)


class WordsTest(unittest.TestCase):
    """The words that the crates `relaxed_room`, `relaxed_widths` and
    `relaxed_fill` give are this module's constants of the same names,
    while both languages hold them."""

    def test_each_crates_words_are_the_modules(self) -> None:
        words = _core.relaxed_words()
        self.assertEqual(len(words), 48)
        for name, text in words:
            with self.subTest(name=name):
                self.assertEqual(getattr(relaxed_rules, name), text)


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class _Nameless(type):
    """A metaclass that raises on its classes' `__name__`, which a refusal
    must not read through it."""

    @property
    def __name__(cls) -> str:
        raise RuntimeError("no name")


class Odd(metaclass=_Nameless):
    """A value whose class's metaclass raises on `__name__`."""


class Indexed:
    """An int-like value whose `__index__` a refusal must not call: it
    counts its calls."""

    def __init__(self) -> None:
        self.calls = 0

    def __index__(self) -> int:
        self.calls += 1
        return 7


class Falsey:
    """A value that is false, whose truth a refusal must not ask: it
    counts its calls."""

    def __init__(self) -> None:
        self.calls = 0

    def __bool__(self) -> bool:
        self.calls += 1
        return False


class Untrue:
    """A value whose truth raises, which a refusal must not ask."""

    def __bool__(self) -> bool:
        raise RuntimeError("asked for its truth")


class ExactTypesTest(unittest.TestCase):
    """The room takes exactly what `Room` states, and `drawn_space` and
    `_Near` exactly what they state, each refused otherwise with a
    TypeError that names its type and calls nothing of it, names that are
    valid Unicode text and lengths of 64 bits (the crate `relaxed_room`,
    through `_core`)."""

    def test_each_value_of_another_type_is_refused(self) -> None:
        box = Rect(0, 0, 1000, 1000)
        odd: Any = Unprintable()

        def room(**fields: Any) -> Room:
            return Room(GF, box, **fields)

        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (TypeError, "tech must be a Tech, not Unprintable", lambda: Room(odd, box)),
            (TypeError, "box must be a Rect, not Unprintable", lambda: Room(GF, odd)),
            (
                TypeError,
                "pins must be a list or a tuple, not Unprintable",
                lambda: room(pins=odd),
            ),
            (TypeError, "pins must be Pins, not Unprintable", lambda: room(pins=[odd])),
            (
                TypeError,
                "abutting must be a frozenset, a set, a list or a tuple of strs, "
                "not Unprintable",
                lambda: room(abutting=odd),
            ),
            (
                TypeError,
                "an abutting side must be a str, not Unprintable",
                lambda: room(abutting=(odd,)),
            ),
            (
                TypeError,
                "allowed must be a dict of str to Shapes, not Unprintable",
                lambda: room(allowed=odd),
            ),
            (
                TypeError,
                "allowed's side must be a str, not Unprintable",
                lambda: room(allowed={odd: []}),
            ),
            (
                TypeError,
                "allowed's shapes must be Shapes, not Unprintable",
                lambda: room(allowed={"left": [odd]}),
            ),
            (
                TypeError,
                "separations must be a dict of tuples of strs to ints, not Unprintable",
                lambda: room(separations=odd),
            ),
            (
                TypeError,
                "separations' keys must be tuples of two nets and a layer, not "
                "Unprintable",
                lambda: room(separations={odd: 1}),
            ),
            (
                TypeError,
                "a separation's layer must be a str, not Unprintable",
                lambda: room(separations={("a", "b", odd): 1}),
            ),
            (
                TypeError,
                "a separation must be an int, not Unprintable",
                lambda: room(separations={("a", "b", "m2"): odd}),
            ),
            (
                TypeError,
                "keep_off must be KeepOffs, not Unprintable",
                lambda: room(keep_off=[odd]),
            ),
            (
                TypeError,
                "a KeepOff's rect must be a Rect, not Unprintable",
                lambda: room(keep_off=[KeepOff(odd)]),
            ),
            (
                TypeError,
                "a KeepOff's nets must be a frozenset of strs, not Unprintable",
                lambda: room(keep_off=[KeepOff(box, odd)]),
            ),
            (
                TypeError,
                "capacitor_bases' keys must be tuples of a layer and a Rect, not "
                "Unprintable",
                lambda: room(capacitor_bases={odd: 1}),
            ),
            (
                TypeError,
                "a capacitor base's rectangle must be a Rect, not Unprintable",
                lambda: room(capacitor_bases={("m4", odd): 1}),
            ),
            (
                TypeError,
                "least_spaces must be LeastSpacess, not Unprintable",
                lambda: room(least_spaces=[odd]),
            ),
            (
                TypeError,
                "a statement's nets must be a tuple of strs, not Unprintable",
                lambda: room(least_spaces=[LeastSpaces(odd, (), "why")]),
            ),
            (
                TypeError,
                "deck_plates must be DeckPlates, not Unprintable",
                lambda: room(deck_plates=[odd]),
            ),
            (
                TypeError,
                "a plate's space must be an int, not Unprintable",
                lambda: room(deck_plates=[spacing.DeckPlate("m4", odd, ())]),
            ),
            (
                TypeError,
                "a DeckPlate's parts must be tuples of a part and its reach, not "
                "Unprintable",
                lambda: room(deck_plates=[spacing.DeckPlate("m4", 1200, (odd,))]),
            ),
            (
                TypeError,
                "plate_metal must be Shapes, not Unprintable",
                lambda: room(plate_metal=[odd]),
            ),
            (
                TypeError,
                "layer must be a str, not Unprintable",
                lambda: relaxed_rules.drawn_space(room(), odd, "a", "b"),
            ),
            (
                TypeError,
                "_Near's shapes must be Shapes, not Unprintable",
                lambda: relaxed_rules._Near([odd]),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: relaxed_rules.drawn_space(room(), "m2", "\ud800", "b"),
            ),
            (
                OverflowError,
                "a separation is 18446744073709551616, past the 64 bits of a length "
                "in nm",
                lambda: room(separations={("a", "b", "m2"): 2**64}),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))

    def test_the_width_pass_takes_exactly_what_it_states(self) -> None:
        """`widen_lines`, `least_width_lines`, `full_width_room` and
        `room_findings` refuse a value of another type, naming its type,
        calling nothing of it (the crate `relaxed_widths`)."""
        box = Rect(0, 0, 1000, 1000)
        odd: Any = Unprintable()
        cell = _cell([("a", Rect(-140, -2000, 140, 2000))])
        line = Shape("m3", Rect(-140, -2000, 140, 2000), "a")
        room = Room(GF, box)

        def widen(**options: Any) -> object:
            return relaxed_rules.widen_lines(_cell([]), GF, [], **options)

        refused: list[tuple[str, Callable[[], object]]] = [
            (
                "cell must be a Cell, not Unprintable",
                lambda: relaxed_rules.widen_lines(odd, GF, []),
            ),
            (
                "tech must be a Tech, not Unprintable",
                lambda: relaxed_rules.widen_lines(cell, odd, []),
            ),
            (
                "obstacles must be Shapes, not Unprintable",
                lambda: relaxed_rules.widen_lines(cell, GF, [odd]),
            ),
            (
                "net_images must be a dict of str to str, not Unprintable",
                lambda: widen(net_images=odd),
            ),
            (
                "a net's image must be a str, not Unprintable",
                lambda: widen(net_images={"a": odd}),
            ),
            (
                "matched_nets must be a frozenset, a set, a list or a tuple of strs, not Unprintable",
                lambda: widen(matched_nets=odd),
            ),
            (
                "a matched net must be a str, not Unprintable",
                lambda: widen(matched_nets={odd}),
            ),
            (
                "least_widths must be LeastWidthss, not Unprintable",
                lambda: widen(least_widths=[odd]),
            ),
            (
                "a statement's layers must be a tuple of strs, not Unprintable",
                lambda: widen(least_widths=[LeastWidths(("a",), odd, "why")]),
            ),
            (
                "tech must be a Tech, not Unprintable",
                lambda: relaxed_rules.least_width_lines(odd, []),
            ),
            (
                "shapes must be Shapes, not Unprintable",
                lambda: relaxed_rules.least_width_lines(GF, [odd]),
            ),
            (
                "line must be Shapes, not Unprintable",
                lambda: relaxed_rules.full_width_room(GF, odd, [], room),
            ),
            (
                "obstacles must be Shapes, not Unprintable",
                lambda: relaxed_rules.full_width_room(GF, line, [odd], room),
            ),
            (
                "widenings must be Widenings, not Unprintable",
                lambda: relaxed_rules.room_findings(GF, [line], [odd], [], [], room),
            ),
            (
                "outcomes must be WidthOutcomes, not Unprintable",
                lambda: relaxed_rules.room_findings(GF, [line], [], [odd], [], room),
            ),
            (
                "finished must be Shapes, not Unprintable",
                lambda: relaxed_rules.room_findings(GF, [line], [], [], [odd], room),
            ),
            (
                "lines must be Shapes, not Unprintable",
                lambda: relaxed_rules.room_findings(GF, [odd], [], [], [], room),
            ),
        ]
        for words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(TypeError) as raised:
                    call()
                self.assertIn(words, str(raised.exception))

    def test_the_pads_take_exactly_what_they_state(self) -> None:
        """The landings at a cut, `Landings`, what stops a pad and the
        same-net fill refuse a value of another type, naming its type,
        calling nothing of it (the crate `relaxed_fill`)."""
        box = Rect(0, 0, 1000, 1000)
        odd: Any = Unprintable()
        room = Room(GF, box)
        near = relaxed_rules._Near()
        joined = relaxed_rules._Joined(GF)
        cut = Shape("via1", Rect(-130, -130, 130, 130), "p")
        pad = Shape("m1", Rect(-200, -200, 200, 200), "p")

        def landings(
            reading: Any = "end_pads", drawn: Any = None, directed: Any = True
        ) -> object:
            found = relaxed_rules.Landings(
                reading, {} if drawn is None else drawn, directed
            )
            return found(GF, cut, [cut])

        falsey = Falsey()
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "tech must be a Tech, not Unprintable",
                lambda: relaxed_rules.end_pad_candidates_at_cut(odd, cut, []),
            ),
            (
                TypeError,
                "cut must be Shapes, not Unprintable",
                lambda: relaxed_rules.end_pad_candidates_at_cut(GF, odd, []),
            ),
            (
                TypeError,
                "shapes must be Shapes, not Unprintable",
                lambda: relaxed_rules.end_pad_candidates_at_cut(GF, cut, [odd]),
            ),
            (
                TypeError,
                "tech must be a Tech, not Unprintable",
                lambda: relaxed_rules.enclosure_candidates_at_cut(odd, cut, []),
            ),
            (
                TypeError,
                "cut must be Shapes, not Unprintable",
                lambda: relaxed_rules.enclosure_candidates_at_cut(GF, odd, []),
            ),
            (
                TypeError,
                "shapes must be Shapes, not Unprintable",
                lambda: relaxed_rules.enclosure_candidates_at_cut(GF, cut, [odd]),
            ),
            (
                TypeError,
                "metal must be a Rect, not Unprintable",
                lambda: relaxed_rules.draws_end(odd, box, box),
            ),
            (
                TypeError,
                "line must be a Rect, not Unprintable",
                lambda: relaxed_rules.draws_end(box, odd, box),
            ),
            (
                TypeError,
                "cut must be a Rect, not Unprintable",
                lambda: relaxed_rules.draws_end(box, box, odd),
            ),
            (
                TypeError,
                "reading must be a str, not Unprintable",
                lambda: landings(odd),
            ),
            (
                ValueError,
                'reading must be "end_pads" or "enclosures"',
                lambda: landings("pads"),
            ),
            (
                TypeError,
                "drawn must be a dict of tuples of strs to lists, not Unprintable",
                lambda: landings(drawn=odd),
            ),
            (
                TypeError,
                "drawn's keys must be tuples of a layer and a net, not Unprintable",
                lambda: landings(drawn={odd: []}),
            ),
            (
                TypeError,
                "drawn's layer must be a str, not Unprintable",
                lambda: landings(drawn={(odd, "p"): []}),
            ),
            (
                TypeError,
                "drawn's pieces must be a list or a tuple, not Unprintable",
                lambda: landings(drawn={("m1", "p"): odd}),
            ),
            (
                TypeError,
                "drawn's pieces must be tuples of a path and a Rect, not Unprintable",
                lambda: landings(drawn={("m1", "p"): [odd]}),
            ),
            (
                TypeError,
                "a piece's rectangle must be a Rect, not Unprintable",
                lambda: landings(drawn={("m1", "p"): [("", odd)]}),
            ),
            (
                TypeError,
                "directed must be a bool, not Unprintable",
                lambda: landings(directed=odd),
            ),
            (
                TypeError,
                "directed must be a bool, not Falsey",
                lambda: landings(directed=falsey),
            ),
            (
                TypeError,
                "shapes must be Shapes, not Unprintable",
                lambda: relaxed_rules.Landings("end_pads", {}, True)(GF, cut, [odd]),
            ),
            (
                TypeError,
                "room must be a Room, not Unprintable",
                lambda: relaxed_rules._notched(odd, pad, pad, []),
            ),
            (
                TypeError,
                "a must be Shapes, not Unprintable",
                lambda: relaxed_rules._notched(room, odd, pad, []),
            ),
            (
                TypeError,
                "b must be Shapes, not Unprintable",
                lambda: relaxed_rules._notched(room, pad, odd, []),
            ),
            (
                TypeError,
                "metal must be a list or a tuple, not Unprintable",
                lambda: relaxed_rules._notched(room, pad, pad, odd),
            ),
            (
                TypeError,
                "metal must be a Rect, not Unprintable",
                lambda: relaxed_rules._notched(room, pad, pad, [odd]),
            ),
            (
                TypeError,
                "shape must be Shapes, not Unprintable",
                lambda: relaxed_rules._poly_blocked(room, odd, near),
            ),
            (
                TypeError,
                "new must be Shapes, not Unprintable",
                lambda: relaxed_rules._notch_fill(room, [odd], near, joined),
            ),
            (
                TypeError,
                "joined must be a _Joined, not Unprintable",
                lambda: relaxed_rules._notch_fill(room, [pad], near, odd),
            ),
            (
                TypeError,
                "room must be a Room, not Unprintable",
                lambda: relaxed_rules._notch_fill(odd, [pad], near, joined),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))
        self.assertEqual(falsey.calls, 0)
        # `near` must be a `_Near`, as PyO3 reads it.
        for call in (
            lambda: relaxed_rules._poly_blocked(room, pad, odd),
            lambda: relaxed_rules._notch_fill(room, [pad], odd, joined),
        ):
            with self.assertRaises(TypeError):
                call()

    def test_the_rounds_take_exactly_what_they_state(self) -> None:
        """`end_pads`, `enclosure_findings` and `covers` refuse a value of
        another type, naming its type, calling nothing of it (the crate
        `relaxed_pads`)."""
        odd: Any = Unprintable()
        room = Room(GF, BOX)
        cut, line = _via2("a", 0)
        falsey = Falsey()
        stated = NoEndPads(("a",), (), "why")

        def pads(**options: Any) -> object:
            return relaxed_rules.end_pads(GF, [cut], [cut, line], room, **options)

        def found(*args: Any) -> object:
            given = ([cut], [cut, line], room, [], [])
            return relaxed_rules.enclosure_findings(GF, *args, *given[len(args) :])

        refused: list[tuple[str, Callable[[], object]]] = [
            (
                "tech must be a Tech, not Unprintable",
                lambda: relaxed_rules.end_pads(odd, [], [], room),
            ),
            (
                "cuts must be Shapes, not Unprintable",
                lambda: relaxed_rules.end_pads(GF, [odd], [], room),
            ),
            (
                "obstacles must be Shapes, not Unprintable",
                lambda: relaxed_rules.end_pads(GF, [], [odd], room),
            ),
            (
                "room must be a Room, not Unprintable",
                lambda: relaxed_rules.end_pads(GF, [], [], odd),
            ),
            (
                "net_images must be a dict of str to str, not Unprintable",
                lambda: pads(net_images=odd),
            ),
            (
                "net_images must be a dict of str to str, not Falsey",
                lambda: pads(net_images=falsey),
            ),
            (
                "matched_groups must be a list or a tuple, not Unprintable",
                lambda: pads(matched_groups=odd),
            ),
            (
                "a matched group must be a list or a tuple, not Unprintable",
                lambda: pads(matched_groups=[odd]),
            ),
            (
                "a matched member's nets must be a frozenset, a set, a list or a tuple of strs, not Unprintable",
                lambda: pads(matched_groups=[[odd]]),
            ),
            (
                "a matched net must be a str, not Unprintable",
                lambda: pads(matched_groups=[[{odd}]]),
            ),
            (
                "no_end_pads must be NoEndPads or LeastEnclosures, not Unprintable",
                lambda: pads(no_end_pads=[odd]),
            ),
            (
                "no_end_pads must be NoEndPads or LeastEnclosures, not NoNotchFill",
                lambda: pads(no_end_pads=[NoNotchFill(("a",), (), "why")]),
            ),
            (
                "no_notch_fill must be NoNotchFill, not Unprintable",
                lambda: pads(no_notch_fill=[odd]),
            ),
            (
                "a statement's vias must be a tuple of strs, not Unprintable",
                lambda: pads(no_end_pads=[NoEndPads(("a",), (), "why", odd)]),
            ),
            (
                "candidates must be a Landings or callable, not Unprintable",
                lambda: pads(candidates=odd),
            ),
            ("stated_why must be a str, not Unprintable", lambda: pads(stated_why=odd)),
            ("keep_pins must be a bool, not Falsey", lambda: pads(keep_pins=falsey)),
            (
                "match_pads must be a bool, not Unprintable",
                lambda: pads(match_pads=odd),
            ),
            (
                "cut_vias must be a dict of tuples of a layer and a Rect to strs, not Unprintable",
                lambda: pads(cut_vias=odd),
            ),
            (
                "cut_vias' keys must be tuples of a layer and a Rect, not Unprintable",
                lambda: pads(cut_vias={odd: "v"}),
            ),
            (
                "a landing must be a tuple of a line and a pad, not Unprintable",
                lambda: pads(candidates=lambda tech, c, shapes: [odd]),
            ),
            (
                "a landing's pad must be Shapes, not Unprintable",
                lambda: pads(candidates=lambda tech, c, shapes: [(line, odd)]),
            ),
            ("cuts must be Shapes, not Unprintable", lambda: found([odd])),
            ("finished must be Shapes, not Unprintable", lambda: found([cut], [odd])),
            (
                "outcomes must be EndPads, not Unprintable",
                lambda: found([cut], [], room, [odd]),
            ),
            (
                "statements must be LeastEnclosures, not NoEndPads",
                lambda: found([cut], [], room, [], [stated]),
            ),
            (
                "statement must be NoEndPads or NoNotchFill or LeastEnclosures, not Unprintable",
                lambda: relaxed_rules.covers(odd, line, cut, None),
            ),
            (
                "line must be Shapes, not Unprintable",
                lambda: relaxed_rules.covers(stated, odd, cut, None),
            ),
            (
                "cut must be Shapes, not Unprintable",
                lambda: relaxed_rules.covers(stated, line, odd, None),
            ),
        ]
        for words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(TypeError) as raised:
                    call()
                self.assertIn(words, str(raised.exception))
        self.assertEqual(falsey.calls, 0)

    def test_the_caps_and_spaces_take_exactly_what_they_state(self) -> None:
        """`end_cap_candidates`, `end_caps`, `end_cap_findings` and
        `space_findings` refuse a value of another type, naming its type,
        calling nothing of it (the crate `relaxed_caps`)."""
        odd: Any = Unprintable()
        room = Room(GF, BOX)
        shapes = _gate("a", 0)
        gates = [shapes[0]]
        falsey = Falsey()

        def caps(**options: Any) -> object:
            return relaxed_rules.end_caps(GF, gates, shapes, room, **options)

        refused: list[tuple[str, Callable[[], object]]] = [
            (
                "tech must be a Tech, not Unprintable",
                lambda: relaxed_rules.end_cap_candidates(odd, gates, shapes),
            ),
            (
                "gates must be Shapes, not Unprintable",
                lambda: relaxed_rules.end_cap_candidates(GF, [odd], shapes),
            ),
            (
                "shapes must be Shapes, not Unprintable",
                lambda: relaxed_rules.end_cap_candidates(GF, gates, [odd]),
            ),
            (
                "obstacles must be Shapes, not Unprintable",
                lambda: relaxed_rules.end_caps(GF, gates, [odd], room),
            ),
            (
                "room must be a Room, not Unprintable",
                lambda: relaxed_rules.end_caps(GF, gates, shapes, odd),
            ),
            (
                "net_images must be a dict of str to str, not Falsey",
                lambda: caps(net_images=falsey),
            ),
            (
                "matched must be a list or a tuple, not Unprintable",
                lambda: caps(matched=odd),
            ),
            (
                "a matched group's channels must be a frozenset, a set, a list or a tuple of Rects, not Unprintable",
                lambda: caps(matched=[odd]),
            ),
            (
                "a matched channel must be a Rect, not Unprintable",
                lambda: caps(matched=[{odd}]),
            ),
            (
                "least_end_caps must be LeastEndCaps, not Unprintable",
                lambda: caps(least_end_caps=[odd]),
            ),
            (
                "finished must be Shapes, not Unprintable",
                lambda: relaxed_rules.end_cap_findings(GF, gates, [odd], room, [], []),
            ),
            (
                "outcomes must be EndCaps, not Unprintable",
                lambda: relaxed_rules.end_cap_findings(
                    GF, gates, shapes, room, [odd], []
                ),
            ),
            (
                "statements must be LeastEndCaps, not Unprintable",
                lambda: relaxed_rules.end_cap_findings(
                    GF, gates, shapes, room, [], [odd]
                ),
            ),
            (
                "tech must be a Tech, not Unprintable",
                lambda: relaxed_rules.space_findings(odd, [], room),
            ),
            (
                "placed must be tuples of a path and a Shape, not Unprintable",
                lambda: relaxed_rules.space_findings(GF, [odd], room),
            ),
            (
                "a placed shape's path must be a str, not Unprintable",
                lambda: relaxed_rules.space_findings(GF, [(odd, shapes[0])], room),
            ),
            (
                "placed must be Shapes, not Unprintable",
                lambda: relaxed_rules.space_findings(GF, [("", odd)], room),
            ),
        ]
        for words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(TypeError) as raised:
                    call()
                self.assertIn(words, str(raised.exception))
        self.assertEqual(falsey.calls, 0)

    def test_no_truth_is_asked_of_a_value_before_its_type_is_read(self) -> None:
        """`widen_lines` defaults `net_images`, `allowed` and `separations`
        only where they are None: a false value of another type, or one
        whose truth raises, is refused by its type, its truth never asked
        (!1199's review)."""

        def widen(**options: Any) -> object:
            return relaxed_rules.widen_lines(_cell([]), GF, [], **options)

        for name, words in (
            ("net_images", "net_images must be a dict of str to str, not"),
            ("allowed", "allowed must be a dict of str to Shapes, not"),
            (
                "separations",
                "separations must be a dict of tuples of strs to ints, not",
            ),
        ):
            falsey = Falsey()
            for value, kind in ((falsey, "Falsey"), (Untrue(), "Untrue")):
                with self.subTest(name=name, kind=kind):
                    with self.assertRaises(TypeError) as raised:
                        widen(**{name: value})
                    self.assertEqual(str(raised.exception), f"{words} {kind}")
            self.assertEqual(falsey.calls, 0)

    def test_the_spaces_read_no_least_rows(self) -> None:
        """A metal's relaxed space reads no least rows, so that the spaces'
        check reads none of a `Tech`'s `least_rows`, nor runs a hook of
        theirs, whatever it is given (!1210's review)."""
        ran: list[str] = []

        class Hooked(set[str]):
            def __len__(self) -> int:
                ran.append("__len__")
                return super().__len__()

            def __iter__(self) -> Iterator[str]:
                ran.append("__iter__")
                return super().__iter__()

        room = Room(GF, Rect(-3000, -3000, 3000, 3000))
        tech = Tech(pdk_lib.load("gf180mcuD"))
        tech.least_rows = Hooked()
        a = Shape("m3", Rect(0, 0, 280, 3000), "a")
        b = Shape("m3", Rect(560, 0, 840, 3000), "b")
        self.assertEqual(relaxed_rules.space_findings(tech, [], room), [])
        with self.assertRaises(TypeError):
            relaxed_rules.space_findings(tech, [cast(Any, object())], room)
        self.assertEqual(
            len(relaxed_rules.space_findings(tech, [("", a), ("", b)], room)), 1
        )
        self.assertEqual(ran, [])

    def test_a_list_subclass_is_refused_before_its_code_runs(self) -> None:
        """Shapes are exactly a list or a tuple of them, or a cell's own list
        (`Shapes`): a list's subclass is refused by its type, none of its
        hooks run, and so is an iterator, which the signatures took before
        !1203's review."""
        ran: list[str] = []

        class Hooked(list[Any]):
            def __iter__(self) -> Iterator[Any]:
                ran.append("__iter__")
                return super().__iter__()

            def __len__(self) -> int:
                ran.append("__len__")
                return super().__len__()

        line = Shape("m1", Rect(-115, -2000, 115, 2000), "a")
        cut = Shape("via1", Rect(-130, -130, 130, 130), "a")
        room = Room(GF, Rect(-3000, -3000, 3000, 3000))
        landings = relaxed_rules.Landings("enclosures", {}, False)
        calls: list[tuple[str, Callable[[Any], object]]] = [
            ("shapes", lambda given: relaxed_rules.least_width_lines(GF, given)),
            (
                "obstacles",
                lambda given: relaxed_rules.full_width_room(GF, line, given, room),
            ),
            (
                "shapes",
                lambda given: relaxed_rules.end_pad_candidates_at_cut(GF, cut, given),
            ),
            (
                "shapes",
                lambda given: relaxed_rules.enclosure_candidates_at_cut(GF, cut, given),
            ),
            ("shapes", lambda given: landings(GF, cut, given)),
            ("cuts", lambda given: relaxed_rules.end_pads(GF, given, [line], room)),
            (
                "cuts",
                lambda given: relaxed_rules.enclosure_findings(
                    GF, given, [line], room, [], []
                ),
            ),
            (
                "gates",
                lambda given: relaxed_rules.end_cap_candidates(GF, given, [line]),
            ),
            ("gates", lambda given: relaxed_rules.end_caps(GF, given, [line], room)),
            (
                "gates",
                lambda given: relaxed_rules.end_cap_findings(
                    GF, given, [line], room, [], []
                ),
            ),
            ("placed", lambda given: relaxed_rules.space_findings(GF, given, room)),
        ]
        for what, call in calls:
            for given, kind in (
                (Hooked([cut, line]), "Hooked"),
                (iter([cut, line]), "list_iterator"),
            ):
                with self.subTest(what=what, kind=kind):
                    ran.clear()
                    with self.assertRaises(TypeError) as raised:
                        call(given)
                    self.assertEqual(
                        str(raised.exception),
                        f"{what} must be a list or a tuple, not {kind}",
                    )
                    self.assertEqual(ran, [])

    def test_a_refusal_names_a_type_by_its_own_name(self) -> None:
        """The type's own name, which its metaclass doesn't answer for."""
        with self.assertRaises(TypeError) as raised:
            Room(cast(Any, Odd()), Rect(0, 0, 1000, 1000))
        self.assertEqual(str(raised.exception), "tech must be a Tech, not Odd")

    def test_an_int_is_an_int_whose_index_is_never_called(self) -> None:
        """The reach and the clearances take exactly an int: one that
        converts by `__index__` is refused before anything calls it."""
        box = Rect(0, 0, 1000, 1000)
        room = Room(GF, box)
        line = Shape("m2", Rect(100, 100, 380, 900), "a")
        index = Indexed()
        odd: Any = index
        for words, call in (
            (
                "clearance must be an int, not Indexed",
                lambda: relaxed_rules._reach(room, "m2", odd),
            ),
            (
                "reach must be an int, not Indexed",
                lambda: relaxed_rules._Near().indices(("m2",), box, odd),
            ),
            (
                "reach must be an int, not Indexed",
                lambda: relaxed_rules._Near().near(("m2",), box, odd),
            ),
            (
                "clearance must be an int, not Indexed",
                lambda: relaxed_rules._blocker(
                    room, line, (box,), relaxed_rules._Near(), odd
                ),
            ),
        ):
            with self.subTest(words=words):
                with self.assertRaises(TypeError) as raised:
                    call()
                self.assertIn(words, str(raised.exception))
        self.assertEqual(index.calls, 0)


if __name__ == "__main__":
    unittest.main()
