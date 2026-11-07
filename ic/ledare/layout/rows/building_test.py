"""Tests drawing each transistor row in its own coordinates (`building`)."""

from __future__ import annotations

import itertools
import unittest

from ic.ledare.layout import mos, primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import building, planning, testing
from ic.ledare.layout.tech import Tech

# Along the middle of the fingers, 1 um wide.
_MIDDLE = 500


def _group(
    tech: Tech,
    device: str,
    s: str,
    d: str,
    g: str = "g",
    fingers: int = 1,
    length: int = 0,
) -> mos.Group:
    """`fingers` fingers 1 um wide of an NMOS transistor, of the PDK's least
    core length unless `length` is given."""
    mosfet = testing.mosfet(s, d, g=g)
    mosfet.length_nm = length or tech.pdk.device_class("core").min_length_nm
    return mos.Group(device, mosfet, fingers)


def _row(
    left: list[mos.Group], right: list[mos.Group] | None = None
) -> planning.MosRow:
    """A row of `left`, or a symmetric one of `left` and its images `right`
    (in the same order, before mirroring), as `planning.plan` makes it."""
    if right is None:
        return planning.MosRow("line 1", left, symmetric=False)
    return planning.MosRow("line 1", left, symmetric=True, images=right)


def _cases(tech: Tech) -> dict[str, planning.MosRow]:
    """Rows of each kind that `build_mos` draws: one that isn't mirrored,
    and symmetric ones whose halves meet at the axis in each way."""

    def pair(
        left: list[tuple[str, str, str, int]], right: list[tuple[str, str, str, int]]
    ) -> planning.MosRow:
        # Each group's source, drain, gate and fingers, unflipped.
        return _row(
            [
                _group(tech, f"L{i}", s, d, g, fingers)
                for i, (s, d, g, fingers) in enumerate(left)
            ],
            [
                _group(tech, f"R{i}", s, d, g, fingers)
                for i, (s, d, g, fingers) in enumerate(right)
            ],
        )

    return {
        "plain": _row([_group(tech, "M1", "a", "b", fingers=2)]),
        # Both halves end on t, with one gate net: one head across the axis.
        "joined": pair([("o1", "t", "g", 1)], [("o2", "t", "g", 1)]),
        # Both end on t, with a gate net each.
        "shared": pair([("o1", "t", "i1", 1)], [("o2", "t", "i2", 1)]),
        # One ends on o1, the other on o2.
        "apart": pair([("t", "o1", "g", 1)], [("t", "o2", "g", 1)]),
        # Halves that share diffusion alike, but with one head on the left
        # for two groups and on the right for one, as where gate nets have
        # no image (a current mirror's).
        "heads": pair(
            [("x", "n", "g", 1), ("n", "t", "g", 3)],
            [("x2", "n2", "h", 1), ("n2", "t", "g", 3)],
        ),
        # Halves that don't share diffusion alike: the left's groups share
        # n, the right's don't.
        "unlike": pair(
            [("x", "n", "g", 1), ("n", "t", "g", 3)],
            [("x2", "n2", "g", 1), ("k2", "t", "g", 3)],
        ),
    }


def _islands(shapes: list[Shape], layer: str, y: int) -> list[tuple[int, int]]:
    """The spans of x that `shapes` on `layer` cover along y, whatever
    their nets, from the left."""
    anonymous = [Shape(layer, s.rect) for s in shapes if s.layer == layer]
    return testing.along(anonymous, y).get("", [])


def _cuts(row: mos.Row) -> list[Rect]:
    """The row's nitride poly cuts."""
    return [s.rect for s in row.shapes if s.layer == "npc"]


def _across(shapes: list[Shape], layer: str) -> list[Shape]:
    """The shapes on `layer` that reach across the axis."""
    return [s for s in shapes if s.layer == layer and s.rect.x0 < 0 < s.rect.x1]


class BuildTest(unittest.TestCase):
    def test_a_row_is_centred_on_the_middle_of_its_diffusion(self) -> None:
        """A row that isn't mirrored is `mos`'s, moved along x by whole grid
        steps to put the middle of its diffusion on x = 0, rounded down to
        the grid. A finger a grid step longer makes the diffusion an odd
        number of grid steps long, its middle half a step off the grid."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            least = tech.pdk.device_class("core").min_length_nm
            for length in (least, least + tech.grid):
                with self.subTest(name, length=length):
                    groups = [_group(tech, "M1", "s", "d", length=length)]
                    drawn = mos.mos_row(tech, groups)
                    built = building.build_mos(tech, _row(groups))
                    dx = built.active.x0 - drawn.active.x0
                    self.assertEqual(dx % tech.grid, 0)
                    self.assertEqual(
                        built.shapes,
                        [
                            Shape(s.layer, s.rect.moved(dx, 0), s.net)
                            for s in drawn.shapes
                        ],
                    )
                    self.assertEqual(
                        built.terminals,
                        [
                            mos.Terminal(t.net, t.side, t.strap.moved(dx, 0))
                            for t in drawn.terminals
                        ],
                    )
                    self.assertEqual(
                        (built.bottom, built.top, built.kind, built.fingers),
                        (drawn.bottom, drawn.top, "nmos", {"M1": 1}),
                    )
                    # Its middle at x = 0, or half a grid step right of it.
                    self.assertIn(built.active.x0 + built.active.x1, (0, tech.grid))

    def test_the_halves_of_a_symmetric_row_are_mirror_images(self) -> None:
        """The pair's row is drawn half by half, the right half mirrored:
        its shapes and terminals are mirror images, each on its net's
        image."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                rows, _ = testing.planned(testing.PAIR, testing.pair(tech.pdk))
                # Bottom up: the tap, the tail, then the pair.
                row = rows[2]
                assert isinstance(row, planning.MosRow)
                built = building.build_mos(tech, row)
                shapes = set(built.shapes)
                self.assertEqual(
                    {testing.mirrored(s, testing.PAIR_IMAGE) for s in shapes}, shapes
                )
                terminals = {(t.net, t.side, t.strap) for t in built.terminals}
                self.assertEqual(
                    {
                        (
                            testing.PAIR_IMAGE.get(net, net),
                            side,
                            Rect(-r.x1, r.y0, -r.x0, r.y1),
                        )
                        for net, side, r in terminals
                    },
                    terminals,
                )

    def test_each_half_is_drawn_from_its_own_groups(self) -> None:
        """Where the halves don't share diffusion alike, they aren't mirror
        images: the left half's groups share n, in one diffusion with the
        right's last group across the axis, and the right half's first
        group is apart. Each half has its own nets."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                built = building.build_mos(tech, _cases(tech)["unlike"])
                shared, apart = _islands(built.shapes, "diff", _MIDDLE)
                self.assertLess(shared[0], 0)
                self.assertLess(0, shared[1])
                self.assertGreaterEqual(apart[0] - shared[1], tech.space("diff"))
                diff = [s for s in built.shapes if s.layer == "diff" and s.net]
                self.assertEqual(
                    {s.net for s in diff if s.rect.x1 <= 0}, {"x", "n", "t"}
                )
                self.assertEqual(
                    {s.net for s in diff if s.rect.x0 >= 0}, {"x2", "n2", "k2", "t"}
                )
                self.assertEqual(built.fingers, {"L0": 1, "L1": 3, "R0": 1, "R1": 3})

    def test_diffusion_is_shared_across_the_axis_where_both_halves_end_on_one_net(
        self,
    ) -> None:
        """Both halves end on t: its region is one, centred on the axis,
        with one strap there, and the diffusion is one from end to end."""
        for name in testing.PDKS:
            for case in ("joined", "shared"):
                with self.subTest(name, case=case):
                    tech = testing.tech(name)
                    built = building.build_mos(tech, _cases(tech)[case])
                    (region,) = _across(built.shapes, "diff")
                    self.assertEqual(
                        (region.net, region.rect.x0), ("t", -region.rect.x1)
                    )
                    (strap,) = [
                        t
                        for t in built.terminals
                        if t.side == "sd" and t.strap.x0 < 0 < t.strap.x1
                    ]
                    self.assertEqual(
                        (strap.net, strap.strap.x0), ("t", -strap.strap.x1)
                    )
                    self.assertEqual(
                        _islands(built.shapes, "diff", _MIDDLE),
                        [(built.active.x0, built.active.x1)],
                    )

    def test_halves_that_end_on_different_nets_keep_apart_from_the_axis(
        self,
    ) -> None:
        """The halves end on o1 and o2: their diffusion keeps the space of
        diffusion apart, and their straps nearest the axis keep
        `axis_clearance` from it, for their tracks to share a height."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                built = building.build_mos(tech, _cases(tech)["apart"])
                self.assertEqual(_across(built.shapes, "diff"), [])
                left, right = _islands(built.shapes, "diff", _MIDDLE)
                self.assertGreaterEqual(right[0] - left[1], tech.space("diff"))
                nearest = min(abs(t.strap.cx) for t in built.terminals)
                self.assertGreaterEqual(nearest, building.axis_clearance(tech))
                self.assertEqual(
                    {t.net for t in built.terminals if abs(t.strap.cx) == nearest},
                    {"o1", "o2"},
                )

    def test_heads_are_joined_where_both_halves_end_on_one_gate_net(self) -> None:
        """Both halves' last gates are on g: one head reaches across the
        axis, symmetric about it, with one strap on the axis."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                built = building.build_mos(tech, _cases(tech)["joined"])
                (head,) = _across(built.shapes, "poly")
                self.assertEqual((head.net, head.rect.x0), ("g", -head.rect.x1))
                (strap,) = [t for t in built.terminals if t.side == "gate"]
                self.assertEqual((strap.net, strap.strap.x0), ("g", -strap.strap.x1))

    def test_heads_on_different_gate_nets_keep_the_space_of_poly(self) -> None:
        """The halves' last gates are on i1 and i2: their heads don't reach
        the axis, and keep the space of poly from each other across it."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                built = building.build_mos(tech, _cases(tech)["shared"])
                self.assertEqual(_across(built.shapes, "poly"), [])
                poly = [s for s in built.shapes if s.layer == "poly"]
                for a, b in itertools.product(poly, poly):
                    if (a.net, b.net) == ("i1", "i2"):
                        self.assertGreaterEqual(
                            a.rect.distance(b.rect), tech.space("poly")
                        )

    def test_heads_are_joined_only_with_as_many_groups_on_either_side(
        self,
    ) -> None:
        """Both halves' last gates are on g, but the left's head is for two
        groups and the right's for one: a joined head, symmetric about the
        axis, would reach over the right's first gate, on h. The heads
        stay apart, and no shapes of different nets touch."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                built = building.build_mos(tech, _cases(tech)["heads"])
                self.assertEqual(_across(built.shapes, "poly"), [])
                self.assertEqual(testing.closer(built.shapes, 0), [])
                poly = [s for s in built.shapes if s.layer == "poly"]
                on_h = [s for s in poly if s.net == "h"]
                others = [s for s in poly if s.net != "h"]
                for a, b in itertools.product(on_h, others):
                    self.assertGreaterEqual(a.rect.distance(b.rect), tech.space("poly"))

    def test_no_shapes_of_different_nets_touch(self) -> None:
        for name in testing.PDKS:
            tech = testing.tech(name)
            for case, row in _cases(tech).items():
                with self.subTest(name, case=case):
                    built = building.build_mos(tech, row)
                    self.assertEqual(testing.closer(built.shapes, 0), [])

    def test_nitride_poly_cuts_are_merged_where_the_halves_would_be_too_close(
        self,
    ) -> None:
        """On sky130A (GF180MCU has no "npc"), each half's cut over its
        heads' contacts keeps clear of its own mirror image, but not of
        another half's. The unlike halves' cuts are closer than the space
        of "npc": they are one, over every head's contacts. The apart
        halves' cuts are far enough apart to stay two."""
        tech = testing.tech("sky130A")
        cases = _cases(tech)
        for case, count in (("unlike", 1), ("apart", 2), ("shared", 2)):
            with self.subTest(case):
                built = building.build_mos(tech, cases[case])
                cuts = _cuts(built)
                self.assertEqual(len(cuts), count)
                for a, b in itertools.combinations(cuts, 2):
                    if not a.touches(b):
                        self.assertGreaterEqual(a.distance(b), tech.space("npc"))
                # The contacts on poly, below the diffusion.
                for contact in built.shapes:
                    if contact.layer == "contact" and contact.rect.y1 < 0:
                        self.assertTrue(any(c.contains(contact.rect) for c in cuts))

    def test_nitride_poly_cuts_the_space_of_npc_apart_stay_two(self) -> None:
        """The apart halves' cuts on sky130A, with the space of "npc" just
        as far as they are apart: they keep it, so they stay two."""
        real = testing.tech("sky130A")
        cuts = _cuts(building.build_mos(real, _cases(real)["apart"]))
        space = int(cuts[0].distance(cuts[1]))
        tech = testing.varied("sky130A", {("npc", "min_space_nm"): space})
        self.assertEqual(_cuts(building.build_mos(tech, _cases(tech)["apart"])), cuts)

    def test_sources_and_drains_are_up_and_gates_down(self) -> None:
        """The straps of sources and drains end at the row's top, those of
        gates at its bottom, below the diffusion, which is from y = 0."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            for case, row in _cases(tech).items():
                with self.subTest(name, case=case):
                    built = building.build_mos(tech, row)
                    self.assertEqual(built.active.y0, 0)
                    for t in built.terminals:
                        if t.side == "sd":
                            self.assertEqual(t.strap.y1, built.top)
                        else:
                            self.assertEqual(t.side, "gate")
                            self.assertEqual(t.strap.y0, built.bottom)
                            self.assertLess(t.strap.y1, 0)

    def test_active_is_the_extent_of_the_diffusion_of_both_halves(self) -> None:
        """For implants and wells: in a symmetric row, the right half's
        diffusion too."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            for case, row in _cases(tech).items():
                with self.subTest(name, case=case):
                    built = building.build_mos(tech, row)
                    diff = [s.rect for s in built.shapes if s.layer == "diff"]
                    self.assertEqual(built.active, Rect.bounding(diff))

    def test_shapes_and_straps_on_the_axis_are_drawn_once(self) -> None:
        """The region and the head on the axis are in both halves, but
        drawn once, as are their straps."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                built = building.build_mos(tech, _cases(tech)["joined"])
                self.assertEqual(len(set(built.shapes)), len(built.shapes))
                self.assertEqual(len(set(built.terminals)), len(built.terminals))
                self.assertEqual(
                    sorted((t.net, t.side) for t in built.terminals),
                    [("g", "gate"), ("o1", "sd"), ("o2", "sd"), ("t", "sd")],
                )

    def test_fingers_are_counted_in_both_halves(self) -> None:
        """M0 is in both halves of the tail's row, a finger in each."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                rows, _ = testing.planned(testing.PAIR, testing.pair(tech.pdk))
                built = building.upright(tech, rows)
                self.assertEqual(built[1].fingers, {"M0": 2})
                self.assertEqual(built[2].fingers, {"M1": 2, "M2": 2})


class StepTest(unittest.TestCase):
    """Neighbours of two widths that a sharing mark joins share a region
    stepped between them: the wider group's end region, as long as at a
    diffusion's end lengthened to the drawn figure (`Tech.relaxed_step_end`,
    GF180MCU's DFM.11), its contacts as tall as its fingers, and the
    narrower width across the whole region, at least poly's drawn space to
    diffusion from the narrower gate; without the mark they keep apart, as
    do neighbours of one width that a break mark keeps apart."""

    def group(
        self,
        tech: Tech,
        device: str,
        s: str,
        d: str,
        width: int,
        g: str = "g",
        fingers: int = 1,
    ) -> mos.Group:
        group = _group(tech, device, s, d, g, fingers)
        group.mosfet.finger_width_nm = width
        return group

    def drawn(self, row: planning.MosRow, tech: Tech) -> mos.Row:
        return building.build_mos(tech, row)

    def test_a_stepped_region_on_each_pdk(self) -> None:
        for name in testing.PDKS:
            tech = testing.tech(name)
            d = mos.dimensions(tech, tech.pdk.device_class("core").min_length_nm)
            space = tech.drawn_space("poly", "diff")
            end = tech.relaxed_step_end(d.end)
            for widths, gates, fingers in itertools.product(
                ((1000, 500), (500, 1000)), (("g", "h"), ("g", "g")), (1, 2)
            ):
                with self.subTest(
                    pdk=name, widths=widths, gates=gates, fingers=fingers
                ):
                    # A's last region and B's first are on m.
                    ends = ("a", "m") if fingers == 1 else ("m", "a")
                    left = self.group(tech, "A", *ends, widths[0], gates[0], fingers)
                    right = self.group(
                        tech, "B", "m", "b", widths[1], gates[1], fingers
                    )
                    self.assertEqual(left.regions[-1], "m")
                    self.assertEqual(right.regions[0], "m")
                    row = planning.MosRow("line 1", [left, right], False, marks=("~",))
                    drawn = self.drawn(row, tech)
                    channels = sorted(
                        (
                            s.rect
                            for s in drawn.shapes
                            if s.layer == "diff" and not s.net
                        ),
                        key=lambda r: r.x0,
                    )
                    a = channels[fingers - 1]
                    b = channels[fingers]
                    regions = [
                        s.rect
                        for s in drawn.shapes
                        if s.layer == "diff" and s.net == "m"
                    ]
                    wide, narrow = max(widths), min(widths)
                    # The narrower width across the whole region.
                    self.assertTrue(
                        any(
                            r.x0 <= a.x1 and r.x1 >= b.x0 and r.height >= narrow
                            for r in regions
                        ),
                        regions,
                    )
                    # The wider group's end region, from its gate.
                    (tall,) = [
                        r
                        for r in regions
                        if r.height == wide and r.x0 >= a.x1 and r.x1 <= b.x0
                    ]
                    if widths[0] > widths[1]:
                        self.assertEqual((tall.x0, tall.x1 - tall.x0), (a.x1, end))
                        self.assertGreaterEqual(b.x0 - tall.x1, space)
                    else:
                        self.assertEqual((tall.x1, tall.x1 - tall.x0), (b.x0, end))
                        self.assertGreaterEqual(tall.x0 - a.x1, space)
                    # Its contacts as tall as the wider fingers.
                    contacts = [
                        c.rect
                        for c in drawn.shapes
                        if c.layer == "contact"
                        and c.net == "m"
                        and c.rect.x0 >= a.x1
                        and c.rect.x1 <= b.x0
                    ]
                    self.assertGreater(
                        max(c.y1 for c in contacts) - min(c.y0 for c in contacts),
                        narrow - 2 * d.diff_ends,
                    )
                    for c in contacts:
                        self.assertTrue(
                            c.x0 - tall.x0 >= d.diff_sides
                            and tall.x1 - c.x1 >= d.diff_sides
                        )

    def test_without_a_mark_two_widths_keep_apart(self) -> None:
        tech = testing.tech("sky130A")
        left = self.group(tech, "A", "a", "m", 1000)
        right = self.group(tech, "B", "m", "b", 500, "h")
        drawn = self.drawn(planning.MosRow("line 1", [left, right], False), tech)
        a, b = sorted(
            (s.rect for s in drawn.shapes if s.layer == "diff" and not s.net),
            key=lambda r: r.x0,
        )
        regions = [s.rect for s in drawn.shapes if s.layer == "diff" and s.net]
        self.assertFalse(any(r.touches(a) and r.touches(b) for r in regions))

    def test_a_break_mark_keeps_one_width_apart(self) -> None:
        tech = testing.tech("gf180mcuD")
        left = self.group(tech, "A", "a", "m", 1000)
        right = self.group(tech, "B", "m", "b", 1000, "h")
        for marks, shared in (((), True), (("/",), False)):
            with self.subTest(marks=marks):
                row = planning.MosRow("line 1", [left, right], False, marks=marks)
                drawn = self.drawn(row, tech)
                a, b = sorted(
                    (s.rect for s in drawn.shapes if s.layer == "diff" and not s.net),
                    key=lambda r: r.x0,
                )
                regions = [s.rect for s in drawn.shapes if s.layer == "diff" and s.net]
                self.assertEqual(
                    any(r.touches(a) and r.touches(b) for r in regions), shared
                )

    def test_a_sharing_mark_between_ends_on_two_nets(self) -> None:
        """Planning turns the groups to meet a "~", or refuses the row; a
        row whose groups face each other on two nets there is refused where
        it is drawn too."""
        tech = testing.tech("sky130A")
        left = self.group(tech, "A", "a", "m", 1000)
        right = self.group(tech, "B", "n", "b", 500, "h")
        row = planning.MosRow("line 1", [left, right], False, marks=("~",))
        with self.assertRaisesRegex(
            mos.MosError,
            "^A and B are marked to share diffusion, but their facing ends are "
            "on m and n$",
        ):
            self.drawn(row, tech)


class AxisTest(unittest.TestCase):
    def test_mirror_images_tracks_keep_apart_at_the_axis(self) -> None:
        """Mirror images' straps `axis_clearance` from the axis, x and -x:
        "m2" tracks that reach half the widest via pad on "m2" past them
        towards it keep the drawn space of "m2" across it
        (`Tech.drawn_space`); a grid step nearer, they wouldn't. On the PDKs, and on rules whose space of "m2" is an
        odd number of grid steps, on its grid and on 1 nm."""
        odd = {("m2", "min_space_nm"): 205}
        techs = {name: testing.tech(name) for name in testing.PDKS}
        techs["sky130A, odd"] = testing.varied("sky130A", odd)
        techs["sky130A, odd, 1 nm grid"] = testing.varied("sky130A", odd, grid=1)
        for name, tech in techs.items():
            with self.subTest(name):
                pads = [
                    primitives.via_pad(tech, "m2", cut, horizontal=True)
                    for cut in ("via1", "via2")
                ]
                clearance = building.axis_clearance(tech)
                self.assertEqual(clearance % tech.grid, 0)
                end = clearance - max(p.width for p in pads) // 2
                self.assertGreaterEqual(2 * end, tech.drawn_space("m2"))
                self.assertLess(2 * (end - tech.grid), tech.drawn_space("m2"))


class MoveTest(unittest.TestCase):
    """Rows turned over and moved, with all they hold."""

    def _rows(self, tech: Tech) -> dict[str, mos.Row]:
        """An unlike symmetric row, and tap rows with a rail, of one row of
        contacts and of three."""
        return {
            "nmos": building.build_mos(tech, _cases(tech)["unlike"]),
            "ptap": mos.tap_row(tech, "ptap", "vss", -1000, 1000),
            "ptap of three rows": mos.tap_row(
                tech, "ptap", "vss", -1000, 1000, contact_rows=3
            ),
        }

    def test_turned_turns_a_row_over(self) -> None:
        """y to -y: its shapes, terminals, diffusion and rail, so that its
        sources and drains are down and its gates up."""

        def flip(r: Rect) -> Rect:
            return Rect(r.x0, -r.y1, r.x1, -r.y0)

        for name in testing.PDKS:
            tech = testing.tech(name)
            for kind, row in self._rows(tech).items():
                with self.subTest(name, kind=kind):
                    turned = building.turned(row)
                    self.assertEqual(
                        turned.shapes,
                        [Shape(s.layer, flip(s.rect), s.net) for s in row.shapes],
                    )
                    self.assertEqual(
                        turned.terminals,
                        [
                            mos.Terminal(t.net, t.side, flip(t.strap))
                            for t in row.terminals
                        ],
                    )
                    self.assertEqual(
                        (turned.bottom, turned.top, turned.active),
                        (-row.top, -row.bottom, flip(row.active)),
                    )
                    self.assertEqual(turned.rail, flip(row.rail) if row.rail else None)
                    # Every other field as it was: a tap's rows of contacts,
                    # which stacking reads (`_tap_array_gap`), among them.
                    self.assertEqual(
                        (
                            turned.kind,
                            turned.net,
                            turned.fingers,
                            turned.dummies,
                            turned.contact_rows,
                            turned.end,
                        ),
                        (
                            row.kind,
                            row.net,
                            row.fingers,
                            row.dummies,
                            row.contact_rows,
                            row.end,
                        ),
                    )
                    for t in turned.terminals:
                        if t.side == "sd":
                            self.assertEqual(t.strap.y0, turned.bottom)
                        else:
                            self.assertEqual(t.strap.y1, turned.top)
                    self.assertEqual(building.turned(turned), row)

    def test_shifted_moves_a_row(self) -> None:
        for name in testing.PDKS:
            tech = testing.tech(name)
            for kind, row in self._rows(tech).items():
                with self.subTest(name, kind=kind):
                    moved = building.shifted(row, 30, -500)
                    self.assertEqual(
                        moved.shapes,
                        [
                            Shape(s.layer, s.rect.moved(30, -500), s.net)
                            for s in row.shapes
                        ],
                    )
                    self.assertEqual(
                        moved.terminals,
                        [
                            mos.Terminal(t.net, t.side, t.strap.moved(30, -500))
                            for t in row.terminals
                        ],
                    )
                    self.assertEqual(
                        (moved.bottom, moved.top, moved.active),
                        (row.bottom - 500, row.top - 500, row.active.moved(30, -500)),
                    )
                    self.assertEqual(
                        moved.rail, row.rail.moved(30, -500) if row.rail else None
                    )
                    self.assertEqual(
                        (
                            moved.kind,
                            moved.net,
                            moved.fingers,
                            moved.dummies,
                            moved.contact_rows,
                            moved.end,
                        ),
                        (
                            row.kind,
                            row.net,
                            row.fingers,
                            row.dummies,
                            row.contact_rows,
                            row.end + 30,
                        ),
                    )
                    # Along x only, by default.
                    along = building.shifted(row, 30)
                    self.assertEqual((along.bottom, along.top), (row.bottom, row.top))


class TapRowTest(unittest.TestCase):
    """A tap row's strips carry as many cuts between them as fit
    (`mos._strip_cuts`)."""

    def test_a_tap_one_contact_long_gets_two_mcons(self) -> None:
        """sky130A's inverter's tap, 0.68 um long, one licon, whose li and
        m1 strips have room for two mcons, not the stack's one."""
        tech = testing.tech("sky130A")
        row = mos.tap_row(tech, "ptap", "vss", -340, 340)
        layers = [shape.layer for shape in row.shapes]
        self.assertEqual(layers.count("contact"), 1)
        self.assertEqual(layers.count("mcon"), 2)

    def test_each_mcon_is_within_both_strips(self) -> None:
        """At every length up to 5 um, each mcon is within the li strip and
        the m1 rail by their enclosures of it, its ends along the tap, and
        there are at least as many as fit along them, or the stack's over
        the contacts where it put more."""
        tech = testing.tech("sky130A")
        m1 = tech.enclosure("m1", "mcon")
        ends = max(tech.enclosure(layer, "mcon").ends for layer in ("li", "m1"))
        for half in range(340, 2500, 35):
            row = mos.tap_row(tech, "ptap", "vss", -half, half)
            with self.subTest(length=2 * half):
                (li,) = [s.rect for s in row.shapes if s.layer == "li"]
                (rail,) = [s.rect for s in row.shapes if s.layer == "m1"]
                cuts = [s.rect for s in row.shapes if s.layer == "mcon"]
                for cut in cuts:
                    self.assertTrue(li.contains(cut))
                    self.assertGreaterEqual(cut.x0 - rail.x0, ends)
                    self.assertGreaterEqual(rail.x1 - cut.x1, ends)
                    self.assertGreaterEqual(cut.y0 - rail.y0, m1.sides)
                    self.assertGreaterEqual(rail.y1 - cut.y1, m1.sides)
                room = tech.snap_down(min(li.x1, rail.x1) - ends) - tech.snap_up(
                    max(li.x0, rail.x0) + ends
                )
                self.assertGreaterEqual(
                    len(cuts), primitives.cut_count(tech, "mcon", room)
                )

    def test_a_short_tap_of_three_rows_gets_every_mcon_that_fits(self) -> None:
        """sky130A's tap 0.70 um long, three rows of licons, whose stack puts
        two rows of mcons over its contacts, one each: its strips hold two a
        row, four, as many as fit between them by their enclosures, where
        comparing one row's room with every row's cuts kept the stack's
        two."""
        tech = testing.tech("sky130A")
        row = mos.tap_row(tech, "ptap", "vss", -350, 350, contact_rows=3)
        cuts = [s.rect for s in row.shapes if s.layer == "mcon"]
        self.assertEqual(len({c.y0 for c in cuts}), 2)
        self.assertEqual(len(cuts), 4)
        (li,) = [s.rect for s in row.shapes if s.layer == "li"]
        (rail,) = [s.rect for s in row.shapes if s.layer == "m1"]
        m1 = tech.enclosure("m1", "mcon")
        for cut in cuts:
            self.assertTrue(li.contains(cut))
            self.assertTrue(rail.grown(-m1.sides).contains(cut))

    def test_four_rows_are_an_array_only_where_its_columns_fit(self) -> None:
        """On gf180mcuD, four rows on a tap 1.80 um long, whose contacts fit
        four columns at CO.2a's 0.25 um and three at CO.2b's 0.28 um, are
        three columns at 0.25 um, no array, the tap 1.77 um tall, where
        three at 0.28 um would take 1.86 um; on a tap 2.0 um long, four
        columns at 0.28 um, an array; three rows always keep 0.25 um."""
        tech = testing.tech("gf180mcuD")
        cut = tech.cut("contact")
        for half, rows, space, columns, height in (
            (900, 4, cut.space_nm, 3, 1770),
            (1000, 4, cut.array_space_nm, 4, 1860),
            (1000, 3, cut.space_nm, 4, 1300),
        ):
            with self.subTest(length=2 * half, rows=rows):
                row = mos.tap_row(tech, "ptap", "vss", -half, half, contact_rows=rows)
                contacts = [s.rect for s in row.shapes if s.layer == "contact"]
                xs = sorted({c.x0 for c in contacts})
                ys = sorted({c.y0 for c in contacts})
                self.assertEqual((len(xs), len(ys)), (columns, rows))
                self.assertEqual(xs[1] - xs[0], cut.size_nm + space)
                self.assertEqual(ys[1] - ys[0], cut.size_nm + space)
                self.assertEqual(row.active.height, height)

    def test_strips_without_room_keep_their_cuts(self) -> None:
        """A tap whose strips hold no more cuts than it has keeps them where
        they are: filling a tap's strips twice changes nothing."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            for half in (340, 1000, 2210):
                row = mos.tap_row(tech, "ptap", "vss", -half, half)
                d = mos.dimensions(tech, tech.width("poly"))
                with self.subTest(name, length=2 * half):
                    self.assertEqual(
                        mos._strip_cuts(tech, row.shapes, d.straps, "vss"),
                        row.shapes,
                    )


class MatchedRoomTest(unittest.TestCase):
    def test_a_matched_top_strap_keeps_room_for_its_first_via_s_pad(
        self,
    ) -> None:
        """On gf180mcuD a matched group's top strap, m1, keeps its
        neighbours as far as a first via1's pad at the figure, 0.50 um, and
        a mirrored row's halves keep that pad's drawn m2 space across the
        axis (`Tech.drawn_space`)."""
        tech = testing.tech("gf180mcuD")
        length = tech.pdk.device_class("core").min_length_nm
        d = mos.dimensions(tech, length)
        self.assertEqual(mos._matched_dimensions(tech, d, length).room, {"m1": 500})
        plain = building.axis_clearance(tech)
        held = building.axis_clearance(tech, matched=True)
        self.assertEqual(held, tech.snap_up(250 + -(-tech.drawn_space("m2") // 2)))
        self.assertGreater(held, plain)
        sky = testing.tech("sky130A")
        self.assertEqual(
            building.axis_clearance(sky, matched=True), building.axis_clearance(sky)
        )


if __name__ == "__main__":
    unittest.main()


def _enclosure(cut: Rect, shapes: list[Shape], layer: str, net: str) -> int:
    """How far the row's `layer` of `net` reaches past `cut` on its
    narrowest side, each side measured where one shape covers it whole, as
    the rows draw a pad over each run of contacts."""
    reaches = [
        min(cut.x0 - r.x0, r.x1 - cut.x1, cut.y0 - r.y0, r.y1 - cut.y1)
        for r in (s.rect for s in shapes if s.layer == layer and s.net == net)
        if r.contains(cut)
    ]
    return max(reaches, default=0)


class MatchedTest(unittest.TestCase):
    def test_a_matched_group_s_contacts_are_enclosed_by_the_figure(self) -> None:
        """On gf180mcuD, whose CO.6iii asks for 0.12 um of Metal1 around a
        contact, a matched group's sources', drains' and gates' contacts have
        it, also a region that it shares with an unmatched group; that
        group's own region and head keep the least that DRC allows, and the
        groups that don't share diffusion stand far enough apart for the
        matched straps."""
        tech = testing.tech("gf180mcuD")
        figure = tech.matched_enclosure("m1", "contact")
        self.assertEqual(figure, 120)
        matched = mos.Group("M1", testing.mosfet("a", "b", g="g1"), 2, matched=True)
        plain = mos.Group("M2", testing.mosfet("b", "c", g="g2"), 1)
        for group in (matched, plain):
            group.mosfet.length_nm = tech.pdk.device_class("core").min_length_nm
        drawn = mos.mos_row(tech, [matched, plain])
        for shape in drawn.shapes:
            if shape.layer != "contact":
                continue
            reach = _enclosure(shape.rect, drawn.shapes, "m1", shape.net)
            with self.subTest(net=shape.net, at=str(shape.rect)):
                if shape.net in ("a", "b", "g1"):
                    self.assertGreaterEqual(reach, figure)
                else:
                    self.assertLess(reach, figure)
        apart = mos.mos_row(
            tech,
            [
                matched,
                mos.Group("M3", testing.mosfet("x", "y", g="g3"), 1, matched=True),
            ],
        )
        m1 = sorted(
            (s.rect for s in apart.shapes if s.layer == "m1" and s.net in ("b", "x")),
            key=lambda r: r.x0,
        )
        gaps = [b.x0 - a.x1 for a, b in itertools.pairwise(m1) if b.x0 > a.x1]
        self.assertGreaterEqual(min(gaps), tech.space("m1"))

    def test_a_pdk_that_holds_no_figure_draws_them_as_any_other_s(self) -> None:
        """sky130A answers the hazard unchecked: a matched group draws the
        same shapes as an unmatched one."""
        tech = testing.tech("sky130A")
        self.assertFalse(tech.holds_matched_cuts())
        mosfet = testing.mosfet("a", "b", g="g")
        mosfet.length_nm = tech.pdk.device_class("core").min_length_nm
        self.assertEqual(
            mos.mos_row(tech, [mos.Group("M1", mosfet, 2, matched=True)]).shapes,
            mos.mos_row(tech, [mos.Group("M1", mosfet, 2)]).shapes,
        )
