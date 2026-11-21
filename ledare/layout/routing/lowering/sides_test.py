"""Tests the statement of a via's pads' side of an item's shapes (`side`,
`Sided`), as `Layout.state` and `Layout.finish` read it, and as the
lowering reads it and reports it. `Layout`'s: its record and its text; a
side of the same via, layer and item stated otherwise, which `state`
refuses, and the same one again, which it takes; one stated after the
lowering that draws its via, which it refuses, as the lowering has taken
its pads' sides; and one whose via no lowering's graph held, which
`finish` refuses (on `segment_cases.three_vias`). The lowering's, on two
vias joined on m2 between m1 pin windows (`_wire`): the sides that the
solve chose of two shapes of one item, each reported by its shape's
place and stated back exactly; the room that a side needs between native
rows, which the failure's room and the room needed read as the decide
pass does; and a side held in the decide pass, which widens the rows, and
not in the single-cut pass, whose one cut it would refuse. How the
lowering refuses what it can't read is held by the crate `passes`' tests
(`a_side_...`); that the sides that drawings report, stated back, draw
the same, by requests_test's `StatedBackTest`."""

from __future__ import annotations

import dataclasses
import unittest

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import LayoutError, Sided, side, single_cuts
from ledare.layout.routing import graph as g
from ledare.layout.routing import lowered, segment_cases
from ledare.layout.routing.lowered import apply_lowering
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.lowering.request import (
    Circuit,
    Drawing,
    Placed,
    Request,
    RoomRequest,
)
from ledare.layout.routing.lowering.results import Decision, Drawn, SideTaken
from ledare.layout.routing.lowering.rows import Object, Row, Rows
from ledare.layout.routing.pins import pinning
from ledare.layout.rows.placed import at_least
from ledare.layout.statements import Stated
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks


class SideStatementTest(unittest.TestCase):
    def test_a_side_is_a_via_an_item_a_relation_and_a_layer(self) -> None:
        # Written as `side` states it, each by its repr; a relation of
        # none of the four, or a via named as its own item, refused.
        stated = side("vp", "w", "below", layer="m2")
        self.assertEqual(stated, Sided("vp", "w", "below", "m2"))
        self.assertEqual(str(stated), "side('vp', 'w', 'below', layer='m2')")
        placed = side("vp", "g", "below", layer="m2", shape=1)
        self.assertEqual(placed, Sided("vp", "g", "below", "m2", 1))
        self.assertEqual(str(placed), "side('vp', 'g', 'below', layer='m2', shape=1)")
        with self.assertRaisesRegex(LayoutError, "shape=-1: name the item's shape"):
            side("vp", "g", "below", layer="m2", shape=-1)
        with self.assertRaisesRegex(LayoutError, "relate the via's pads"):
            side("vp", "w", "beside", layer="m2")
        with self.assertRaisesRegex(LayoutError, "names vp twice"):
            side("vp", "vp", "below", layer="m2")

    def test_a_side_stated_otherwise_again_is_refused_and_the_same_one_taken(
        self,
    ) -> None:
        # One side of a via's pads on a layer of an item's shape: another
        # relation of the same four is refused, naming the first; the same
        # statement again is taken, as the lowering reads it once; and a
        # side of another layer, another item or another shape is another
        # side.
        prepared, _ = segment_cases.three_vias(pdks.load("sky130A"))
        layout = prepared.layout
        layout.state(side("vp", "w", "below", layer="m2"))
        with self.assertRaisesRegex(
            LayoutError,
            r"side\('vp', 'w', 'above', layer='m2'\): the side is stated "
            r"already, by side\('vp', 'w', 'below', layer='m2'\)",
        ):
            layout.state(side("vp", "w", "above", layer="m2"))
        layout.state(
            side("vp", "w", "below", layer="m2"),
            side("vp", "w", "above", layer="m1"),
            side("vp", "u", "above", layer="m2"),
            side("vp", "existing geometry", "below", layer="m2", shape=0),
            side("vp", "existing geometry", "above", layer="m2", shape=1),
        )

    def test_a_side_stated_after_its_lowering_is_refused(self) -> None:
        # The lowering that drew the vias has taken their pads' sides.
        prepared, graph = segment_cases.three_vias(pdks.load("sky130A"))
        layout = prepared.layout
        apply_lowering(layout, graph, prepared.pins, prepared.objects)
        with self.assertRaisesRegex(
            LayoutError,
            r"state the vias' pads' sides before lowering the routing",
        ):
            layout.state(side("vp", "w", "below", layer="m2"))

    def test_a_side_whose_via_no_lowering_held_is_refused_at_finish(self) -> None:
        # A via that no lowering's graph holds, as a picture edit that
        # renames it leaves it: the lowering leaves the statement to another
        # graph's, and `finish`, which knows that none will hold it,
        # refuses it.
        prepared, graph = segment_cases.three_vias(pdks.load("sky130A"))
        layout = prepared.layout
        layout.state(side("vz", "vq", "left of", layer="m2"))
        apply_lowering(layout, graph, prepared.pins, prepared.objects)
        with self.assertRaisesRegex(
            LayoutError,
            r"side\('vz', 'vq', 'left of', layer='m2'\): vz is no via of the "
            r"layout's routing",
        ):
            layout.finish()


def _wire(pdk: str = "sky130A") -> Request:
    """Two m1 pins of net x, p's window from (-1400, -400) to (-600, 400) and
    q's from (600, -400) to (1400, 400), each with a via up to m2, vp and
    vq, joined by an m2 wire, on ``pdk``; the cell's other net, y."""
    module = circuit_pb2.Module(name="wire", kind=circuit_pb2.Module.MANUFACTURABLE)
    module.ports.add(name="x", direction=circuit_pb2.Port.INOUT)
    module.ports.add(name="y", direction=circuit_pb2.Port.INOUT)
    module.netlist.nets.extend(["x", "y"])
    return Request(
        pdks.load(pdk).descriptor,
        Circuit("wire", module, {}),
        (),
        Placed((), None, frozenset(), {}, frozenset(), False, None),
        g.Graph(
            (
                g.Pin("p", "p", native_area=False),
                g.Pin("q", "q", native_area=False),
                g.Via("vp", "m1", "m2", at="p"),
                g.Via("vq", "m1", "m2", at="q"),
            ),
            (g.Segment("wire", "m2", "vp", "vq", "right"),),
        ),
        {
            "p": Shape("m1", Rect(-1400, -400, -600, 400), "x"),
            "q": Shape("m1", Rect(600, -400, 1400, 400), "x"),
        },
        {},
        True,
    )


def _drawn(request: Request) -> Drawn:
    found = lowered.first(request)
    assert isinstance(found, Drawn), found
    return found


def _box(drawn: Drawn, owner: str, layer: str) -> Rect:
    (rect,) = (s.rect for o, s in drawn.shapes if o == owner and s.layer == layer)
    return rect


def _on_rows(free: bool) -> Request:
    """`_wire`'s pins in an upper native row, from y = 1000 to 1320 where
    it stands, which the via's one cut's room, as `single_cuts` states it,
    stands in, and an m2 obstacle of net y, the object "obstacle", from
    (3000, 900) to (3200, 1000) in a lower row, which ends at y = 1000; the
    gap between the rows 0, ``free`` to widen; vp's m2 pads stated above the
    obstacle."""
    request = _wire()
    obstacle = Shape("m2", Rect(3000, 900, 3200, 1000), "y")
    pins = {
        "p": Shape("m1", Rect(-1400, 1000, -600, 1320), "x"),
        "q": Shape("m1", Rect(600, 1000, 1400, 1320), "x"),
    }
    objects = {
        "obstacle": Object(obstacle.rect, ("m2",), row="lower", role="metal", net="y")
    }
    rows = Rows(
        (
            Row("upper", 1000, Rect(-5000, 1000, 5000, 2000), "", None, (), 0),
            Row("lower", 0, Rect(-5000, 0, 5000, 1000), "", None, (), 0),
        ),
        (),
        pins,
        objects,
        {"p": "upper", "q": "upper", "obstacle": "lower"},
        {obstacle: "lower"},
        {},
        (),
        (),
        (1000,),
        (at_least(0) if free else 0,),
        (),
        None,
        (obstacle,),
    )
    return dataclasses.replace(
        request,
        pins=pins,
        objects=objects,
        placed=dataclasses.replace(
            request.placed, shapes=(obstacle,), native_rows=rows
        ),
        stated=(
            single_cuts("x", at=("vp", "vq"), why="one cut's room"),
            side("vp", "obstacle", "above", layer="m2"),
        ),
    )


def _two_on_rows(
    request: Request,
    moving: Shape,
    staying: Shape,
    stated: tuple[Stated, ...],
    more: tuple[Shape, ...] = (),
) -> Request:
    """``request`` on two native rows, as `_on_rows` places them, its pins
    in the upper row, from y = 1000, the gap 0 and free to widen, with m2
    shapes of y that no object holds ("existing geometry"): ``moving``, and
    ``more`` after it, which the upper row draws and moves, and then
    ``staying``, which no row draws; stated ``stated``."""
    rows = Rows(
        (
            Row("upper", 1000, Rect(-5000, 1000, 5000, 2000), "", None, (), 0),
            Row("lower", 0, Rect(-5000, 0, 5000, 1000), "", None, (), 0),
        ),
        (),
        request.pins,
        {},
        {name: "upper" for name in request.pins},
        {shape: "upper" for shape in (moving, *more)},
        {},
        (),
        (),
        (1000,),
        (at_least(0),),
        (),
        None,
        (moving, *more, staying),
    )
    return dataclasses.replace(
        request,
        objects={},
        placed=dataclasses.replace(
            request.placed, shapes=rows.shapes, native_rows=rows
        ),
        stated=stated,
    )


def _up(shape: Shape, dy: int) -> Shape:
    rect = shape.rect
    return dataclasses.replace(
        shape, rect=Rect(rect.x0, rect.y0 + dy, rect.x1, rect.y1 + dy)
    )


def _placed_again(request: Request, decision: Decision) -> Drawing:
    """The drawing request of ``request`` and its ``decision``, the upper of
    `_two_on_rows`' rows placed again at the decision's offset, with the pins
    and the shape that it draws, as `Snapshot.widened` places them."""
    rows = request.placed.native_rows
    assert rows is not None
    dy = dict(decision.row_offsets)["upper"] - rows.rows[0].offset
    upper = rows.rows[0]
    again = dataclasses.replace(
        rows,
        rows=(
            dataclasses.replace(
                upper,
                offset=upper.offset + dy,
                envelope=_up(Shape("", upper.envelope, ""), dy).rect,
            ),
            rows.rows[1],
        ),
        pins={name: _up(pin, dy) for name, pin in rows.pins.items()},
        owners={_up(shape, dy): row for shape, row in rows.owners.items()},
        shapes=tuple(_up(s, dy) if s in rows.owners else s for s in rows.shapes),
    )
    return Drawing(request, decision, again, again.shapes, None)


def _first_and_drawn(request: Request) -> tuple[Decision, Drawn]:
    decision = lowered.first(request)
    assert isinstance(decision, Decision), decision
    drawn = lowered.drawing(_placed_again(request, decision))
    assert isinstance(drawn, Drawn), drawn
    return decision, drawn


class LoweredSideTest(unittest.TestCase):
    def test_two_shapes_of_one_item_are_two_sides_each_stated_back(self) -> None:
        # `_wire` with two m2 shapes of y that no object holds ("existing
        # geometry"), from x = -900 to -500, one from y = -700 to -500 and
        # one from 500 to 700, over p's window, where vp's m2 pad, larger
        # at two cuts, comes near each; the solve draws the pad between
        # them, so that it is above the lower and below the upper, and
        # neither left of nor right of either, their x spans overlapping:
        # two choices of one item, each its own side. They are reported by
        # each shape's place among the item's on m2, which no row draws, so
        # by their rectangles, the lower first (bottom edge -700 before
        # 500): above shape 0,
        # below shape 1. A report keyed by the item alone would have no side
        # of both. Stated back, the same points and shapes, no side left to
        # report; stated of the item without a place, or of a place past its
        # two shapes, refused.
        space = Tech(pdks.load("sky130A")).drawn_space("m2")
        lower = Shape("m2", Rect(-900, -700, -500, -500), "y")
        upper = Shape("m2", Rect(-900, 500, -500, 700), "y")
        request = _wire()
        request = dataclasses.replace(
            request,
            placed=dataclasses.replace(request.placed, shapes=(upper, lower)),
        )
        drawn = _drawn(request)
        pad = _box(drawn, "vp", "m2")
        self.assertGreaterEqual(pad.y0 - lower.rect.y1, space)
        self.assertGreaterEqual(upper.rect.y0 - pad.y1, space)
        self.assertLess(pad.x0, lower.rect.x1)
        self.assertGreater(pad.x1, lower.rect.x0)
        self.assertEqual(
            drawn.choices.sides,
            (
                SideTaken("vp", "m2", "existing geometry", "above", 0),
                SideTaken("vp", "m2", "existing geometry", "below", 1),
            ),
        )
        pins = pinning(drawn.choices, why="the solve's choice")
        again = _drawn(dataclasses.replace(request, stated=pins.statements))
        self.assertEqual((again.points, again.shapes), (drawn.points, drawn.shapes))
        self.assertEqual(again.choices.sides, ())
        for stated, words in (
            (
                side("vp", "existing geometry", "above", layer="m2"),
                "existing geometry holds 2 shapes on m2, or on a layer that the "
                "rules keep a space from it: name one by its place among them, "
                "shape=0 to 1",
            ),
            (
                side("vp", "existing geometry", "above", layer="m2", shape=2),
                "existing geometry holds 2 shapes on m2, or on a layer that the "
                "rules keep a space from it, at places 0 to 1",
            ),
        ):
            with self.subTest(str(stated)):
                with self.assertRaises(LayoutError) as raised:
                    lowered.first(dataclasses.replace(request, stated=(stated,)))
                self.assertIn(words, str(raised.exception))

    def test_a_rooms_builds_hold_the_stated_side(self) -> None:
        # `_on_rows` with the gap pinned at 0: vp's one-cut m2 pad, 130 nm
        # about its point, which stands in the middle of p's window, 160 nm
        # above the upper row's bottom, has its bottom 30 nm above the
        # row's; stated above the obstacle, whose top is the lower row's,
        # it needs m2's space, 140 nm, above it, so the upper row 110 nm
        # above the lower: the request fails, naming the side, and the room
        # that the failure needs, which builds without a solve, reads the
        # side and gives 110, where a build without it gives 0. The room
        # needed, of the gaps free, gives 110 too; of the gaps as the layout
        # pins them, it holds the pin with the side, which can't both hold,
        # and says so.
        request = _on_rows(free=False)
        side_text = "side('vp', 'obstacle', 'above', layer='m2')"
        with self.assertRaises(ConstraintError) as raised:
            lowered.first(request)
        failed = raised.exception
        self.assertIn(side_text, str(failed))
        assert failed.conflict is not None and failed.crossings is not None
        room = lowered.room_of(
            RoomRequest(request, failed.conflict, failed.orders, failed.crossings)
        )
        assert room is not None and room.gaps is not None
        self.assertEqual([gap.least for gap in room.gaps], [110])
        needed = lowered.needed_room(_on_rows(free=True))
        assert needed is not None and needed.gaps is not None
        self.assertEqual([gap.least for gap in needed.gaps], [110])
        pinned = lowered.needed_room(request)
        assert pinned is not None and pinned.conflict is not None
        self.assertIsNone(pinned.gaps)
        self.assertIn(side_text, [row.reason for row in pinned.conflict.rows])

    def test_the_decide_pass_holds_a_side_and_widens_the_rows_for_it(self) -> None:
        # `_on_rows` with the gap free: the decide pass holds the side, as
        # the room's builds do, and so places the upper row 110 nm above
        # the lower, at offset 1110, where a decide pass without it would
        # leave the rows as placed, 0 apart, which the draw pass, holding
        # it, could not draw on.
        decided = lowered.first(_on_rows(free=True))
        assert isinstance(decided, Decision), decided
        self.assertEqual(decided.gaps, (110,))
        self.assertEqual(dict(decided.row_offsets), {"upper": 1110})

    def test_the_single_cut_pass_holds_no_side_where_one_cut_cant(self) -> None:
        # gf180mcuD: vp alone, its m1 window from (-1400, -1000) to (-600,
        # 1000), and an m2 shape of y from x = -735, far above; vp's pads
        # stated left of it. m2's space between two nets as the layout
        # draws it, 310 nm, Ledare's relaxed space, which the side keeps as
        # its choice would, puts their right edge at most -1045. The window
        # holds vp's point at least 130 nm in from its left edge, x >=
        # -1270, where its one cut's m1 pad stands; its one cut's m2 pad,
        # 520 nm wide, reaches -1010 at least, too far right, but its room
        # of two cuts along y, 380 nm wide, -1080: the lowering draws that.
        # A single-cut pass that held the side, every via at one cut, would
        # refuse a request that draws.
        request = _wire("gf180mcuD")
        far = Shape("m2", Rect(-735, 5000, -535, 5200), "y")
        request = dataclasses.replace(
            request,
            graph=g.Graph(
                (g.Pin("p", "p", native_area=False), g.Via("vp", "m1", "m2", at="p")),
                (),
            ),
            pins={"p": Shape("m1", Rect(-1400, -1000, -600, 1000), "x")},
            placed=dataclasses.replace(request.placed, shapes=(far,)),
            stated=(side("vp", "existing geometry", "left of", layer="m2"),),
        )
        space = Tech(pdks.load("gf180mcuD")).drawn_space("m2")
        drawn = _drawn(request)
        pad = _box(drawn, "vp", "m2")
        self.assertLessEqual(pad.x1, far.rect.x0 - space)
        self.assertEqual(far.rect.x0 - space, -1045)
        self.assertEqual(pad.x1 - pad.x0, 380)
        self.assertEqual(
            [(r.choice, r.way) for r in drawn.choices.rooms], [("vp", "y")]
        )

    def test_a_place_names_one_shape_however_the_rows_move_it(self) -> None:
        # `_wire` on rows, its vias at one cut, with two shapes of the
        # existing geometry at x = 3000: shape 0, the upper row's, from
        # y = 1500 to 1600, and shape 1, which no row draws, from 2200 to
        # 2300; vp's pads stated below shape 0 and above shape 1. The first
        # request moves the upper row up 1410 nm, so that vp's pad clears
        # shape 1, and shape 0 with it, to y = 2910, past shape 1: a place
        # by the shapes' rectangles alone would name shape 1 in the drawing
        # request what it named shape 0 in the first, and contradict. Row
        # by row, the drawing holds the pad above shape 1 and below shape 0
        # where the row stands it, each by m2's space.
        space = Tech(pdks.load("sky130A")).drawn_space("m2")
        moving = Shape("m2", Rect(3000, 1500, 3200, 1600), "y")
        staying = Shape("m2", Rect(3000, 2200, 3200, 2300), "y")
        request = _two_on_rows(
            dataclasses.replace(
                _wire(),
                pins={
                    "p": Shape("m1", Rect(-1400, 1000, -600, 1320), "x"),
                    "q": Shape("m1", Rect(600, 1000, 1400, 1320), "x"),
                },
            ),
            moving,
            staying,
            (
                single_cuts("x", at=("vp", "vq"), why="one cut's room"),
                side("vp", "existing geometry", "below", layer="m2", shape=0),
                side("vp", "existing geometry", "above", layer="m2", shape=1),
            ),
        )
        decision, drawn = _first_and_drawn(request)
        (dy,) = decision.gaps
        self.assertEqual(dict(decision.row_offsets), {"upper": 1000 + dy})
        self.assertGreater(moving.rect.y0 + dy, staying.rect.y0)
        pad = _box(drawn, "vp", "m2")
        self.assertGreaterEqual(pad.y0 - staying.rect.y1, space)
        self.assertGreaterEqual(moving.rect.y0 + dy - pad.y1, space)
        self.assertEqual(drawn.choices.sides, ())

    def test_a_reported_place_names_the_shape_in_the_first_request_too(
        self,
    ) -> None:
        # vp alone, its m1 window in the upper row from y = 1300 to 1700,
        # with two shapes of the existing geometry from x = -560 to -260:
        # shape 0, the upper row's, from y = 1100 to 1200, beside the
        # window's lower right corner, and shape 1, which no row draws, from
        # 2000 to 2500; vp's pads stated above shape 1, which moves the
        # upper row up past it. vp's pad comes near shape 0, and may stand
        # left of it or, the window's top 80 nm higher than its point needs
        # for it, above it: the decide pass takes left of, the first of the
        # two, which the drawing request holds and reports by shape 0's
        # place, which shape 0 holds in the first request too, though there
        # it stands below shape 1 and in the drawing request above. Stated
        # back, the first request decides the same and the drawing request
        # draws the same, no side left to report.
        space = Tech(pdks.load("sky130A")).drawn_space("m2")
        moving = Shape("m2", Rect(-560, 1100, -260, 1200), "y")
        staying = Shape("m2", Rect(-560, 2000, -260, 2500), "y")
        pins = {"p": Shape("m1", Rect(-1400, 1300, -600, 1700), "x")}
        request = _two_on_rows(
            dataclasses.replace(
                _wire(),
                graph=g.Graph(
                    (
                        g.Pin("p", "p", native_area=False),
                        g.Via("vp", "m1", "m2", at="p"),
                    ),
                    (),
                ),
                pins=pins,
            ),
            moving,
            staying,
            (side("vp", "existing geometry", "above", layer="m2", shape=1),),
        )
        decision, drawn = _first_and_drawn(request)
        (dy,) = decision.gaps
        self.assertGreater(moving.rect.y0 + dy, staying.rect.y0)
        pad = _box(drawn, "vp", "m2")
        self.assertGreaterEqual(pad.y0 - staying.rect.y1, space)
        self.assertGreaterEqual(moving.rect.x0 - pad.x1, space)
        self.assertEqual(
            drawn.choices.sides,
            (SideTaken("vp", "m2", "existing geometry", "left of", 0),),
        )
        pins_of = pinning(drawn.choices, why="the solve's choice")
        again = dataclasses.replace(request, stated=request.stated + pins_of.statements)
        decided_again, drawn_again = _first_and_drawn(again)
        self.assertEqual(
            (decided_again.gaps, dict(decided_again.row_offsets)),
            (decision.gaps, dict(decision.row_offsets)),
        )
        self.assertEqual(
            (drawn_again.points, drawn_again.shapes), (drawn.points, drawn.shapes)
        )
        self.assertEqual(drawn_again.choices.sides, ())

    def test_a_place_holds_where_the_placement_stretches_a_rows_piece(
        self,
    ) -> None:
        # vp alone, its m1 window in the upper row from y = 1300 to 1620,
        # with three shapes of the existing geometry: shape 0 and shape 1,
        # the upper row's, from x = 3000 to 3200 and from the row's bottom,
        # y = 1000, to 1100 and to 1150, and shape 2, which no row draws,
        # from x = -560 to -260 and y = 2000 to 2500; vp's pads stated above
        # shape 2, which moves the upper row up, and above shape 1. Where
        # the rows' placement draws the upper row again, it draws shape 0
        # as a guard ring draws its column's piece in a row, from the row's
        # bottom to the next row's, here 600 nm taller than as the row
        # moved it, past shape 1's top: a place by the top edges would name
        # shape 0 in the drawing request what it named shape 1 in the
        # first, and contradict (vp's pad can't clear shape 0's new top).
        # By left, bottom and right edges, then the request's order, shape
        # 1 is shape 1 in both: the drawing holds the pad above it and above
        # shape 2, each by m2's space.
        space = Tech(pdks.load("sky130A")).drawn_space("m2")
        stretched = Shape("m2", Rect(3000, 1000, 3200, 1100), "y")
        rigid = Shape("m2", Rect(3000, 1000, 3200, 1150), "y")
        staying = Shape("m2", Rect(-560, 2000, -260, 2500), "y")
        request = _two_on_rows(
            dataclasses.replace(
                _wire(),
                graph=g.Graph(
                    (
                        g.Pin("p", "p", native_area=False),
                        g.Via("vp", "m1", "m2", at="p"),
                    ),
                    (),
                ),
                pins={"p": Shape("m1", Rect(-1400, 1300, -600, 1620), "x")},
            ),
            stretched,
            staying,
            (
                side("vp", "existing geometry", "above", layer="m2", shape=2),
                side("vp", "existing geometry", "above", layer="m2", shape=1),
            ),
            (rigid,),
        )
        decision = lowered.first(request)
        assert isinstance(decision, Decision), decision
        (dy,) = decision.gaps
        drawing = _placed_again(request, decision)
        moved = _up(stretched, dy)
        taller = Shape("m2", Rect(3000, 1000 + dy, 3200, 1700 + dy), "y")
        self.assertGreater(taller.rect.y1, _up(rigid, dy).rect.y1)
        rows = dataclasses.replace(
            drawing.native_rows,
            owners={
                (taller if shape == moved else shape): row
                for shape, row in drawing.native_rows.owners.items()
            },
            shapes=tuple(
                taller if shape == moved else shape
                for shape in drawing.native_rows.shapes
            ),
        )
        drawn = lowered.drawing(
            dataclasses.replace(drawing, native_rows=rows, shapes=rows.shapes)
        )
        assert isinstance(drawn, Drawn), drawn
        pad = _box(drawn, "vp", "m2")
        self.assertGreaterEqual(pad.y0 - (rigid.rect.y1 + dy), space)
        self.assertGreaterEqual(pad.y0 - staying.rect.y1, space)
        self.assertLess(pad.y0 - taller.rect.y1, space)
        self.assertEqual(drawn.choices.sides, ())


if __name__ == "__main__":
    unittest.main()
