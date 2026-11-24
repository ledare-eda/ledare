"""The rooms of the end pads that the lowering keeps at its vias' cuts
where G13 would draw them (decisions/routing.md, "The lowering keeps
the room of the end pad ..."): on gf180mcuD, whose descriptor names a via's
metals for DMF.5's end pads, each room keeps the drawn space from a wall,
the lowering reports it and draws none of it; where no room fits, its
conflict names `no_end_pads`, which releases the rooms of its nets and
metals; mirror images keep mirrored rooms; no connection takes one cut for a
room; every pad that G13 proposes at the lowering's cuts lies within its
via's room, at the lines as drawn and as G13 widens them; and a cell's edge
that a boundary sets holds the rooms. On sky130A, whose descriptor names
none, nothing changes. The rooms' shapes are the crate `via_rows`'
(`end_room`, via_rows_tests.rs)."""

from __future__ import annotations

import unittest

from ledare.layout import cell_pb2, relaxed_rules
from ledare.layout.cell import Shape
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, Stated, no_end_pads, two_cuts
from ledare.layout.routing import lowered, segment_cases
from ledare.layout.routing.graph import (
    Boundary,
    Export,
    Graph,
    Junction,
    Pin,
    Segment,
    Via,
)
from ledare.layout.routing.lowering import Object
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks

_RELEASED = no_end_pads(why="the test's subject is the room that it releases")


def walled(
    pdk_name: str, above: int, *stated: Stated
) -> tuple[Tech, lowered.DrawnGraph, Rect]:
    """An m2 run right from a via at an m1 pin at the origin, m1 to m2, to a
    via from m2 to m3 that only the run holds, below another net's m2, a
    wall that a placed object holds, whose bottom stands `above` the run
    and which ends at x = 0.4 um, with `stated`: the rules, what the
    lowering drew, and the wall. The run ends on m2 at both vias, and the
    upper via's pad on m3 is a line of its own where it takes two cuts along
    the run."""
    pdk = pdks.load(pdk_name)
    fixture = segment_cases.prepare(pdk, "bend")
    tech = fixture.layout.tech
    layout = Layout(fixture.block, pdk)
    if stated:
        layout.state(*stated)
    wall = Rect(-3000, above, 400, above + 400)
    layout.cell.add("m2", wall, "b0", cell_pb2.Shape.BLOCK)
    low = primitives.via(tech, "m1", "m2", 0, 0, "link", landed={"m1", "m2"})
    pins = {"a": next(s for s in low if s.layer == "m1")}
    graph = Graph(
        (Pin("a", "a"), Via("va", "m1", "m2", "a"), Via("vb", "m2", "m3")),
        (Segment("link", "m2", "va", "vb", "right"),),
    )
    objects = {"wall": Object(wall)}
    return tech, lowered.apply_lowering(layout, graph, pins, objects), wall


# The height of `branched`'s pins, above everything that the bend's
# fixture draws.
_BRANCHED_Y = 20000


def branched(pdk_name: str, wall: int | None = None) -> tuple[Tech, lowered.DrawnGraph]:
    """Two m1 pins of link 630 nm apart, at `_BRANCHED_Y`, each with an
    m1-m2 via, vp and vq, joined on m2, and a branch up on m2 from vq to a
    junction, with another net's m2 a placed object holds `wall` above the
    pins' centre, from far left to x = 0.1 um, where given: the rules and
    what the lowering drew."""
    pdk = pdks.load(pdk_name)
    fixture = segment_cases.prepare(pdk, "bend")
    layout = Layout(fixture.block, pdk)
    y = _BRANCHED_Y
    pins = {
        "p": Shape("m1", Rect.centered(0, y, 380, 380), "link"),
        "q": Shape("m1", Rect.centered(630, y, 380, 380), "link"),
    }
    for shape in pins.values():
        layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.BLOCK)
    objects = {}
    if wall is not None:
        rect = Rect(-3000, y + wall, 100, y + wall + 400)
        layout.cell.add("m2", rect, "b0", cell_pb2.Shape.BLOCK)
        objects["wall"] = Object(rect)
    graph = Graph(
        (
            Pin("p", "p"),
            Pin("q", "q"),
            Via("vp", "m1", "m2", at="p"),
            Via("vq", "m1", "m2", at="q"),
            Junction("j", "m2"),
        ),
        (
            Segment("link.run", "m2", "vp", "vq", "right"),
            Segment("link.up", "m2", "vq", "j", "up"),
        ),
    )
    drawn = lowered.apply_lowering(layout, graph, pins, objects)
    return layout.tech, drawn


def stacked(pdk_name: str, *stated: Stated) -> lowered.DrawnGraph:
    """An m1 pin of link at `_BRANCHED_Y`, 1.0 um wide and 1.4 um tall,
    with an m1-m2 via at it, vl, and an m2-m3 via, vu, landing on the
    track of vl alone, so at its point, as a stick diagram's column lands
    on the track of one gate's access: vl's cuts' line is the pin's longer
    side, along y, and vu's its track, along x, which the line ends' level
    keeps each along (decisions/routing.md, "The lowering's objective is
    lexicographic: ..."); with `stated`, what the lowering drew."""
    pdk = pdks.load(pdk_name)
    fixture = segment_cases.prepare(pdk, "bend")
    layout = Layout(fixture.block, pdk)
    if stated:
        layout.state(*stated)
    pins = {"p": Shape("m1", Rect.centered(0, _BRANCHED_Y, 1000, 1400), "link")}
    layout.cell.add("m1", pins["p"].rect, "link", cell_pb2.Shape.BLOCK)
    graph = Graph(
        (
            Pin("p", "p"),
            Via("vl", "m1", "m2", at="p"),
            Via("vu", "m2", "m3", on=("vl", "vl")),
        ),
        (),
    )
    return lowered.apply_lowering(layout, graph, pins)


def chained(pdk_name: str, *stated: Stated) -> lowered.DrawnGraph:
    """`stacked`'s pin with three vias in a chain of landings, each on the
    track of the one below alone: v1, m1-m2, at the pin, v2, m2-m3, on v1's
    track, and v3, m3-m4, on v2's, so that all three stand at the pin; with
    `stated`, what the lowering drew."""
    pdk = pdks.load(pdk_name)
    fixture = segment_cases.prepare(pdk, "bend")
    layout = Layout(fixture.block, pdk)
    if stated:
        layout.state(*stated)
    pins = {"p": Shape("m1", Rect.centered(0, _BRANCHED_Y, 1000, 1400), "link")}
    layout.cell.add("m1", pins["p"].rect, "link", cell_pb2.Shape.BLOCK)
    graph = Graph(
        (
            Pin("p", "p"),
            Via("v1", "m1", "m2", at="p"),
            Via("v2", "m2", "m3", on=("v1", "v1")),
            Via("v3", "m3", "m4", on=("v2", "v2")),
        ),
        (),
    )
    return lowered.apply_lowering(layout, graph, pins)


def collected(pdk_name: str, *stated: Stated) -> lowered.DrawnGraph:
    """Two m1 pins of link 3.4 um apart at `_BRANCHED_Y`, each with an
    m1-m2 via, a and b, joined by an m2 run, a track of two vias, an m2-m3
    via, vl, landing on it between them, which stands wherever the solve
    sets it, and an m3-m4 via, vu, landing on vl's track alone, so at vl's
    point; with `stated`, what the lowering drew."""
    pdk = pdks.load(pdk_name)
    fixture = segment_cases.prepare(pdk, "bend")
    layout = Layout(fixture.block, pdk)
    if stated:
        layout.state(*stated)
    y = _BRANCHED_Y
    pins = {
        "p": Shape("m1", Rect.centered(0, y, 380, 380), "link"),
        "q": Shape("m1", Rect.centered(3400, y, 380, 380), "link"),
    }
    for shape in pins.values():
        layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.BLOCK)
    graph = Graph(
        (
            Pin("p", "p"),
            Pin("q", "q"),
            Via("a", "m1", "m2", at="p"),
            Via("b", "m1", "m2", at="q"),
            Via("vl", "m2", "m3", on=("a", "b")),
            Via("vu", "m3", "m4", on=("vl", "vl")),
        ),
        (Segment("link.run", "m2", "a", "b", "right"),),
    )
    return lowered.apply_lowering(layout, graph, pins)


def cut_way(drawn: lowered.DrawnGraph, via: str) -> str:
    """The way that `via`'s cuts stand in what `drawn` drew: "x" for a row
    of cuts, "y" for a column, "one" for a single cut."""
    rects = [s.rect for o, s in drawn.shapes if o == via and s.layer.startswith("via")]
    if len(rects) == 1:
        return "one"
    if len({(r.y0, r.y1) for r in rects}) == 1:
        return "x"
    assert len({(r.x0, r.x1) for r in rects}) == 1, rects
    return "y"


def apart(a: Rect, b: Rect) -> int:
    """How far apart two rectangles stand, along x or y, as the proof
    keeps them: the larger of their gaps."""
    return max(b.x0 - a.x1, a.x0 - b.x1, b.y0 - a.y1, a.y0 - b.y1)


def rooms_of(drawn: lowered.DrawnGraph, via: str) -> list[Shape]:
    return [s for o, s in drawn.end_rooms if o == via]


# The wall's heights above the run, on gf180mcuD, whose m2 stands 0.31 um
# from another net's: where every room fits, and where the lower via's pad
# at the pin, at one cut, 0.14 um past its point, does and its room there,
# 0.23 um, the pad that G13 would draw at the run's end with the 15 nm that
# G13 widens each edge of another net's line, doesn't.
_ROOMY, _TIGHT = 600, 500


class EndRoomsTest(unittest.TestCase):
    def test_the_rooms_keep_the_drawn_space_and_are_drawn_by_none(self) -> None:
        tech, kept, wall = walled("gf180mcuD", _ROOMY)
        self.assertEqual({o for o, _ in kept.end_rooms}, {"va", "vb"})
        space = tech.drawn_space("m2")
        for owner, room in kept.end_rooms:
            # Each room holds its via's pads on its metal and reaches past
            # them, as the pad that G13 would draw there.
            pads = [
                s.rect for o, s in kept.shapes if o == owner and s.layer == room.layer
            ]
            self.assertTrue(all(room.rect.contains(p) for p in pads))
            self.assertNotIn(room.rect, pads)
            if room.layer == "m2":
                self.assertGreaterEqual(apart(room.rect, wall), space, (owner, room))
        drawn = [s for _, s in kept.shapes]
        for _, room in kept.end_rooms:
            self.assertNotIn(room, drawn)

    def test_where_no_room_fits_the_conflict_names_no_end_pads(self) -> None:
        # The wall stands where the pads fit below it and no room does: the
        # lowering says what would release the room, as the relaxed space's
        # words name least_spaces; with the rooms released it draws.
        with self.assertRaisesRegex(
            ValueError,
            r"room of va's end pad on m2, which no_end_pads\('link', layers='m2', "
            r"at='va', ",
        ):
            walled("gf180mcuD", _TIGHT)
        _, released, _ = walled("gf180mcuD", _TIGHT, _RELEASED)
        self.assertEqual(released.end_rooms, ())

    def test_no_end_pads_releases_the_rooms_of_its_nets_and_metals(self) -> None:
        _, kept, _ = walled("gf180mcuD", _ROOMY)
        _, released, _ = walled("gf180mcuD", _ROOMY, _RELEASED)
        self.assertEqual(released.end_rooms, ())
        _, m3, _ = walled("gf180mcuD", _ROOMY, no_end_pads(layers="m3", why="its m3"))
        self.assertEqual(
            m3.end_rooms, tuple((o, s) for o, s in kept.end_rooms if s.layer != "m3")
        )
        _, other, _ = walled("gf180mcuD", _ROOMY, no_end_pads("b0", why="another net"))
        self.assertEqual(other.end_rooms, kept.end_rooms)

    def test_no_end_pads_at_a_via_releases_its_rooms_alone(self) -> None:
        # Named by the routing's name, the upper via keeps no room on any
        # metal, the lower its own; a name of the routing's that isn't a
        # via is refused.
        at_vb = no_end_pads("link", at="vb", why="the test's via")
        _, drawn, _ = walled("gf180mcuD", _ROOMY, at_vb)
        self.assertEqual({o for o, _ in drawn.end_rooms}, {"va"})
        with self.assertRaisesRegex(ValueError, "a is a pin of the routing, not a via"):
            walled("gf180mcuD", _ROOMY, no_end_pads("link", at="a", why="a pin"))

    def test_a_statement_at_vias_covers_the_cuts_that_they_drew(self) -> None:
        # G13 reads which via drew a cut from the cell's named cuts.
        line = Shape("m2", Rect(0, 0, 2000, 280), "link")
        cut = Shape("via1", Rect(0, 10, 260, 270), "link")
        other = Shape("via1", Rect(1700, 10, 1960, 270), "link")
        vias = {(cut.layer, cut.rect): "va", (other.layer, other.rect): "vb"}
        stated = no_end_pads("link", at="va", why="the test's via")
        self.assertTrue(relaxed_rules.covers(stated, line, cut, vias))
        self.assertFalse(relaxed_rules.covers(stated, line, other, vias))
        whole = no_end_pads("link", why="every via")
        self.assertTrue(relaxed_rules.covers(whole, line, other, vias))

    def test_sky130A_keeps_no_room_and_draws_as_before(self) -> None:
        _, kept, _ = walled("sky130A", _TIGHT)
        _, released, _ = walled("sky130A", _TIGHT, _RELEASED)
        self.assertEqual(kept.end_rooms, ())
        self.assertEqual(kept.points, released.points)
        self.assertEqual(kept.shapes, released.shapes)

    def test_images_keep_mirrored_rooms_and_no_second_cut_is_lost(self) -> None:
        # Two vias mirrored about x = 0, on pads of m1 either side, each the
        # end of an m2 run toward the axis: their rooms mirror each other.
        # The connections by one cut are as many as with the rooms
        # released: those of the two vias on their pads, which no second
        # cut's pad fits.
        def drawn(*stated: Stated) -> lowered.DrawnGraph:
            prepared, graph = segment_cases.three_vias(
                pdks.load("gf180mcuD"), mirrored=True
            )
            if stated:
                prepared.layout.state(*stated)
            return lowered.apply_lowering(
                prepared.layout, graph, prepared.pins, prepared.objects
            )

        kept = drawn()
        (p,) = rooms_of(kept, "vp")
        (q,) = rooms_of(kept, "vq")
        self.assertEqual(p.layer, q.layer)
        self.assertEqual(
            (p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1),
            (-q.rect.x1, q.rect.y0, -q.rect.x0, q.rect.y1),
        )
        released = drawn(_RELEASED)
        self.assertEqual(
            kept.objective.connections_by_one_cut,
            released.objective.connections_by_one_cut,
        )
        # Each image named, but released on unalike metals: refused, as G13
        # would spread the release of vp's m2 pads to vq's.
        with self.assertRaisesRegex(
            ValueError,
            r"no_end_pads releases the rooms of the end pads of mirror images on "
            r"unalike metals: vp on m2 by no_end_pads\(layers=.m2., at=.vp., .*; "
            r"vq on none",
        ):
            drawn(
                no_end_pads(layers="m2", at="vp", why="the m2 of vp"),
                no_end_pads(layers="m3", at="vq", why="the m3 of vq"),
            )
        # Alike, each image by a statement of its own: drawn, with vj's room
        # kept alone.
        alike = drawn(
            no_end_pads(layers="m2", at="vp", why="the m2 of vp"),
            no_end_pads(layers="m2", at="vq", why="the m2 of vq"),
        )
        self.assertEqual(
            alike.end_rooms, tuple((o, s) for o, s in kept.end_rooms if o == "vj")
        )

    def test_every_pad_that_g13_proposes_lies_within_the_room(self) -> None:
        # G13's candidates at each cut that the lowering drew, at the run as
        # drawn and as G13's width pass widens it to the relaxed width: each
        # pad on a metal above m1 within a room of its via's on its metal.
        tech, kept, _ = walled("gf180mcuD", _ROOMY)
        self.assertGreater(self.within_rooms(tech, kept), 0)

    def test_a_branch_at_the_far_station_stands_within_the_room(self) -> None:
        # Two via1s 630 nm apart on m1 pins, joined on m2, and a branch up
        # from the second: G13's far station, past the first via's cut,
        # holds the branch, whose span its pad covers, 0.34 um up; the
        # first via's room holds it. Below a wall of another net 0.54 um
        # up, which held the room before it did, the lowering says so.
        tech, kept = branched("gf180mcuD")
        self.assertGreater(self.within_rooms(tech, kept), 0)
        (room,) = rooms_of(kept, "vp")
        self.assertGreaterEqual(room.rect.y1 - _BRANCHED_Y, 340)
        with self.assertRaisesRegex(
            ValueError, r"room of vp's end pad on m2, which no_end_pads\('link'"
        ):
            branched("gf180mcuD", wall=540)

    def within_rooms(self, tech: Tech, kept: lowered.DrawnGraph) -> int:
        """How many pads G13 proposes at the cuts that `kept` drew, at its
        lines as drawn and as G13 widens them, each asserted within a room
        of its via's on its metal, but m1's, where no room is kept."""
        drawn = [(o, s) for o, s in kept.shapes]
        proposed = 0
        for widened in (False, True):
            shapes = [widen(tech, s) if widened else s for _, s in drawn]
            for owner, cut in drawn:
                if not tech.is_cut(cut.layer):
                    continue
                for _, pad in relaxed_rules.end_pad_candidates_at_cut(
                    tech, cut, shapes
                ):
                    if pad.layer == tech.metals[0]:
                        continue
                    proposed += 1
                    rooms = [r for r in rooms_of(kept, owner) if r.layer == pad.layer]
                    self.assertTrue(
                        any(r.rect.contains(pad.rect) for r in rooms),
                        (owner, pad, rooms),
                    )
        return proposed

    def test_an_edge_that_a_boundary_sets_holds_the_rooms(self) -> None:
        # An m1-m2 via and an m2-m3 via at one junction, two cuts along y,
        # the m3 wire up to the top edge and an m1 wire to the right edge:
        # the m3 line ends at the upper via's lower cut, whose room there
        # reaches across it, along x, past its pads, and the right edge
        # stands at it, so that G13's pad stays inside the cell's box.
        pdk = pdks.load("gf180mcuD")
        prepared = segment_cases.prepare(pdk, "bend")
        layout = Layout(prepared.block, pdk)
        pins = {
            "a": Shape("m1", Rect(-120, 0, 120, 2000), "link"),
            "b": Shape("m1", Rect(-4000, -3000, -3000, -2760), "link"),
        }
        for shape in pins.values():
            layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.BLOCK)
        layout.state(two_cuts(("v1", "v2"), along="y"))
        graph = Graph(
            (
                Pin("a", "a"),
                Pin("b", "b"),
                Junction("j", "m2"),
                Via("v1", "m1", "m2", at="j"),
                Via("v2", "m2", "m3", at="j"),
                Boundary("n", "m3", "top"),
                Boundary("e", "m1", "right"),
            ),
            (
                Segment("rise", "m1", "a", "v1", "up"),
                Segment("up", "m3", "v2", "n", "up"),
                Segment("out", "m1", "b", "e", "right"),
            ),
            exports=(Export("link", "rise"),),
        )
        drawn = lowered.apply_lowering(layout, graph, pins)
        rooms = rooms_of(drawn, "v2")
        self.assertTrue(rooms)
        box = Rect.bounding([s.rect for _, s in drawn.shapes])
        tech = layout.tech
        # The edge holds each room but what it keeps for another net's line
        # that G13 widens toward the pad, which nothing past the edge is:
        # G13's pad, past the via's pads.
        reach = box.x0
        for room in rooms:
            least = tech.width(room.layer)
            relaxed = tech.relaxed_width(room.layer)
            assert relaxed is not None
            by = -(-(relaxed - least) // 2 // tech.grid) * tech.grid
            r = room.rect
            pad = Rect(r.x0 + by, r.y0 + by, r.x1 - by, r.y1 - by)
            self.assertTrue(box.contains(pad), (pad, box))
            reach = max(reach, pad.x1)
        self.assertEqual(box.x1, reach)
        pads = [s.rect for o, s in drawn.shapes if o == "v2" and s.layer == "m3"]
        self.assertGreater(box.x1, max(p.x1 for p in pads))


class CrossedStacksTest(unittest.TestCase):
    """A via's room of its end pads holds the via stacked on it to its
    own axis (`stacked`), released by `no_end_pads`
    (docs/proposals/done/lowering_objective.md, step 8)."""

    def test_the_room_keeps_a_stack_from_crossing(self) -> None:
        # Released, as the lowering drew every stack before the room held
        # it, vl's two cuts stand along y and vu's along x: their m2 pads
        # cross, and G13 can pad the ends of neither line. Kept, they stand
        # along one axis, with no connection more by one cut.
        released = stacked(
            "gf180mcuD", no_end_pads("link", layers="m2", at="vl", why="the cross")
        )
        self.assertEqual((cut_way(released, "vl"), cut_way(released, "vu")), ("y", "x"))
        kept = stacked("gf180mcuD")
        self.assertIn(
            (cut_way(kept, "vl"), cut_way(kept, "vu")), {("x", "x"), ("y", "y")}
        )
        self.assertEqual(
            kept.objective.connections_by_one_cut,
            released.objective.connections_by_one_cut,
        )

    def test_no_end_pads_releases_it_at_every_via_that_keeps_a_room(self) -> None:
        # vu, a landing, keeps no room on its track's metal, so a statement
        # of vu's alone leaves vl's room holding the stack; one of the net
        # on m2 releases it, as one of vl's does.
        at_vu = stacked(
            "gf180mcuD", no_end_pads("link", layers="m2", at="vu", why="the landing")
        )
        self.assertEqual(cut_way(at_vu, "vl"), cut_way(at_vu, "vu"))
        whole = stacked("gf180mcuD", no_end_pads("link", layers="m2", why="the net"))
        self.assertEqual((cut_way(whole, "vl"), cut_way(whole, "vu")), ("y", "x"))
        # On m3 the rooms stay, and the stack with them.
        m3 = stacked("gf180mcuD", no_end_pads("link", layers="m3", why="its m3"))
        self.assertEqual(cut_way(m3, "vl"), cut_way(m3, "vu"))

    def test_a_cross_that_statements_give_names_the_release(self) -> None:
        crossed = (two_cuts("vl", along="y"), two_cuts("vu", along="x"))
        with self.assertRaisesRegex(
            ValueError,
            r"vl and vu, stacked at one point, take their cuts along one axis on m2, "
            r".*which no_end_pads\('link', layers='m2', at='vl', why=\.\.\.\) would "
            r"release",
        ):
            stacked("gf180mcuD", *crossed)
        released = stacked(
            "gf180mcuD",
            *crossed,
            no_end_pads("link", layers="m2", at="vl", why="the cross"),
        )
        self.assertEqual((cut_way(released, "vl"), cut_way(released, "vu")), ("y", "x"))

    def test_sky130A_keeps_no_room_and_draws_the_stack_as_before(self) -> None:
        kept = stacked("sky130A")
        released = stacked("sky130A", _RELEASED)
        self.assertEqual(kept.end_rooms, ())
        self.assertEqual(kept.points, released.points)
        self.assertEqual(kept.shapes, released.shapes)

    def test_a_chain_of_landings_stands_at_its_first_vias_point(self) -> None:
        # v3 lands on v2's track, which lands on v1's: v2 and v3 stand at
        # the pin, as v1 does, and v2 keeps its room on m3, so the solve
        # crosses them no more than v1 and v2, and statements that cross
        # them on m3 are refused until v2's room there is released.
        kept = chained("gf180mcuD")
        for lower, upper in (("v1", "v2"), ("v2", "v3")):
            ways = {cut_way(kept, lower), cut_way(kept, upper)}
            self.assertNotEqual(ways, {"x", "y"}, (lower, upper))
        crossed = (
            two_cuts("v1", along="y"),
            two_cuts("v2", along="y"),
            two_cuts("v3", along="x"),
        )
        with self.assertRaisesRegex(
            ValueError,
            r"v2 and v3, stacked at one point, take their cuts along one axis on m3, "
            r".*which no_end_pads\('link', layers='m3', at='v2', why=\.\.\.\) would "
            r"release",
        ):
            chained("gf180mcuD", *crossed)
        released = chained(
            "gf180mcuD",
            *crossed,
            no_end_pads("link", layers="m3", at="v2", why="the cross"),
        )
        self.assertEqual(
            [cut_way(released, v) for v in ("v1", "v2", "v3")], ["y", "y", "x"]
        )

    def test_a_stack_on_a_landing_between_contacts_is_held(self) -> None:
        # vl lands on a track of two vias, wherever between them the solve
        # stands it, and vu on vl's track alone: vu stands at vl's point,
        # which is vl's own, and vl keeps its room on m3, so the two are
        # held as a stack at one point is.
        kept = collected("gf180mcuD")
        self.assertNotEqual({cut_way(kept, "vl"), cut_way(kept, "vu")}, {"x", "y"})
        crossed = (two_cuts("vl", along="y"), two_cuts("vu", along="x"))
        with self.assertRaisesRegex(
            ValueError,
            r"vl and vu, stacked at one point, take their cuts along one axis on m3, "
            r".*which no_end_pads\('link', layers='m3', at='vl', why=\.\.\.\) would "
            r"release",
        ):
            collected("gf180mcuD", *crossed)
        released = collected(
            "gf180mcuD",
            *crossed,
            no_end_pads("link", layers="m3", at="vl", why="the cross"),
        )
        self.assertEqual((cut_way(released, "vl"), cut_way(released, "vu")), ("y", "x"))


class BoxWithoutBoundaryTest(unittest.TestCase):
    def test_the_cells_box_holds_the_rooms_where_no_boundary_reaches(self) -> None:
        # Two m1 pads of link above everything that the bend's fixture
        # draws, each with an m1-m2 via on it, joined on m2 by a run along
        # x, and no boundary: the run's ends' pads reach above and below
        # the vias' pads, past the box of what is drawn, and the box that a
        # later lowering reads, and G13 too, holds them.
        pdk = pdks.load("gf180mcuD")
        prepared = segment_cases.prepare(pdk, "bend")
        layout = prepared.layout
        tech = layout.tech
        top = layout.snapshot().extent
        assert top is not None
        y = top.y1 + 4000
        pins = {
            "p": Shape("m1", Rect.centered(0, y, 380, 380), "link"),
            "q": Shape("m1", Rect.centered(4000, y, 380, 380), "link"),
        }
        for shape in pins.values():
            layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.BLOCK)
        graph = Graph(
            (
                Pin("p", "p"),
                Pin("q", "q"),
                Via("vp", "m1", "m2", at="p"),
                Via("vq", "m1", "m2", at="q"),
            ),
            (Segment("link.run", "m2", "vp", "vq", "right"),),
        )
        drawn = lowered.apply_lowering(layout, graph, pins)
        self.assertEqual({o for o, _ in drawn.end_rooms}, {"vp", "vq"})
        shapes = [s for _, s in drawn.shapes]
        held = layout.snapshot().extent
        assert held is not None
        proposed = [
            pad
            for _, cut in drawn.shapes
            if tech.is_cut(cut.layer)
            for _, pad in relaxed_rules.end_pad_candidates_at_cut(
                tech, cut, [widen(tech, s) for s in shapes]
            )
            if pad.layer != tech.metals[0]
        ]
        self.assertTrue(proposed)
        # Past what is drawn, which alone would leave them out for the
        # cell's boundary, and within the box that the layout holds.
        self.assertFalse(all(layout.cell.bbox.contains(p.rect) for p in proposed))
        for pad in proposed:
            self.assertTrue(held.contains(pad.rect), (pad, held))


def widen(tech: Tech, shape: Shape) -> Shape:
    """`shape`, a line at its layer's least width on a metal above m1,
    widened to the relaxed width about its centre, as G13's width pass
    widens it where it has room; else as it is."""
    relaxed = tech.relaxed_width(shape.layer)
    if shape.layer not in tech.metals[1:] or relaxed is None:
        return shape
    least = tech.width(shape.layer)
    r = shape.rect
    if r.height == least and r.width > least:
        return Shape(
            shape.layer, Rect.centered(r.cx, r.cy, r.width, relaxed), shape.net
        )
    if r.width == least and r.height > least:
        return Shape(
            shape.layer, Rect.centered(r.cx, r.cy, relaxed, r.height), shape.net
        )
    return shape


if __name__ == "__main__":
    unittest.main()
