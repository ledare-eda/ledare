"""The separation proof between a routed shape and a shape drawn before the
routing of its own net (decisions/authored_routing.md, "The lowering fills
the gap between two shapes of one net ..."): it holds them a space apart,
as it holds two routed shapes of one net, unless it takes them as one
conductor by the joints of the shape drawn before (`native_joints`): the
pins on its native piece, what of the routing's own shapes, before any
fill, stands at them on its layer, one hop, and the landings of its net's
accesses; where it does, the lowering fills a notch between them
(`_joined_gaps`), and where it doesn't, the order
completion relates them (`_order_candidates`) and a via's larger pads take a
side of them (`near_sides`). A routed cut keeps the cut layer's space from
every cut drawn before it, of its net too."""

from __future__ import annotations

import unittest
from collections import defaultdict
from collections.abc import Mapping, Sequence
from dataclasses import replace
from functools import partial

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.graph import (
    Graph,
    Junction,
    NativeAccess,
    Pin,
    Segment,
    Via,
)
from ic.ledare.layout.routing.lowered import apply_lowering, request_of
from ic.ledare.layout.routing.lowering import Lack, Object, Unproven
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.failures import Unfilled
from ic.ledare.layout.routing.lowering.graph_order import Places
from ic.ledare.layout.routing.lowering.open_orders import _order_candidates
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint, at, fixed
from ic.ledare.layout.routing.lowering.proofs import lacks, native_joints, one_conductor
from ic.ledare.layout.routing.lowering.realization import _joined_gaps
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.results import Clusters, CutChoice
from ic.ledare.layout.routing.lowering.sides import near_sides
from ic.ledare.layout.routing.lowering.spacings import Asked
from ic.ledare.layout.routing.lowering.via_rows import OptionRows, choose_cuts
from ic.ledare.layout.routing.orders import SpatialOrder, bottom_to_top
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Netlist, ground, inout

_PDK = pdks.load("gf180mcuD")
_TECH = Tech(_PDK)
# m1's least space and width on gf180mcuD, and its grid.
SPACE, WIDTH, GRID = _TECH.space("m1"), _TECH.width("m1"), _TECH.grid
NET = "n"

# Pin a on piece A, which B touches; C another piece of the net apart from
# them; and pin b, from which access acc escapes to its landing.
A = Rect(0, 0, 1000, 400)
B = Rect(1000, 0, 1400, 2000)
C = Rect(3000, 0, 3400, 2000)
GRAPH = Graph(
    (
        Pin("a", "a"),
        Pin("b", "b"),
        Via("v", "m1", "m2", at="a"),
        Via("w", "m1", "m2"),
        Via("x", "m1", "m2"),
        Via("land", "m1", "m2"),
    ),
    (
        Segment("run", "m1", "a", "w", "up"),
        Segment("on", "m2", "w", "x", "right"),
        Segment("escape", "m1", "b", "land", "up"),
    ),
    accesses=(NativeAccess("acc", "b", "land", "up"),),
)
TERMINALS = {
    "a": Shape("m1", Rect(100, 100, 300, 300), NET),
    "b": Shape("m1", Rect(3100, 1500, 3300, 1700), "other"),
}


def _routed(
    owner: str, layer: str, rect: Rect, joins: frozenset[str], net: str = NET
) -> Footprint:
    """``rect`` on ``layer`` about its owner's point, ``owner.x`` and
    ``owner.y``, joining ``joins``."""
    return Footprint(
        owner,
        layer,
        net,
        Expr(owner + ".x", rect.x0),
        Expr(owner + ".y", rect.y0),
        Expr(owner + ".x", rect.x1),
        Expr(owner + ".y", rect.y1),
        joins,
    )


def _drawn(f: Footprint) -> Shape:
    """``f`` with every point at the origin."""
    return f.shape(defaultdict(int))


_ONE = partial(one_conductor, continued={}, sources={}, held={})


def _layout() -> Layout:
    """A layout of a block of net ``NET``, nothing drawn."""
    nets = Netlist()
    resistor = _PDK.resistor_class("poly_high").resistor(l=units.um(6))
    nets.add("R0", resistor, a=NET, b="m", body="vss")
    block = nets.build("own_net", [inout(NET), inout("m"), ground("vss")])
    return Layout(block, _PDK)


def _request() -> Request:
    return request_of(_layout().snapshot(), GRAPH, TERMINALS)


def _lacks(
    footprints: Sequence[Footprint],
    base: tuple[Shape, ...],
    *,
    graph: Graph = GRAPH,
    terminals: Mapping[str, Shape] = TERMINALS,
    placed: Sequence[str] = (),
) -> list[Lack]:
    """What the proof lacks of ``footprints``, every point at the origin,
    against ``base``: the points of ``placed`` fixed there, the others
    unrelated to anything."""
    constraints = Constraints(GRID)
    for point in placed:
        for axis in ("x", "y"):
            constraints.equal(point + "." + axis, "$zero", f"{point} placed", (point,))
    found, _ = lacks(
        _request(),
        constraints,
        defaultdict(int),
        footprints,
        base,
        native_joints(_TECH, graph, terminals, footprints, base),
        {},
        Places({}, {}, {}, {}),
        Asked(),
        Clusters(),
        _drawn,
        _ONE,
        tech=_TECH,
    )
    return [lack for lack, _ in found]


class NativeJointsTest(unittest.TestCase):
    def test_a_shape_joins_the_pins_on_its_piece(self) -> None:
        # A holds pin a, and B, which touches it, is of its piece; C, apart,
        # another net's metal touching A, and the net's m2 over A join none.
        base = (
            Shape("m1", A, NET),
            Shape("m1", B, NET),
            Shape("m1", C, NET),
            Shape("m1", Rect(0, 400, 1000, 800), "other"),
            Shape("m2", A, NET),
        )
        joints = native_joints(_TECH, Graph((Pin("a", "a"),), ()), TERMINALS, [], base)
        self.assertEqual(
            joints,
            [
                frozenset({"a"}),
                frozenset({"a"}),
                frozenset(),
                frozenset(),
                frozenset(),
            ],
        )

    def test_one_hop_joins_what_stands_at_a_pin_on_its_layer(self) -> None:
        # The run from pin a on m1 stands at it, and joins w; the via at a
        # stands at it too. The m2 from w on joins nothing of A's: it stands
        # at no pin of A's on m1, and on m2 one hop from the run.
        footprints = [
            _routed("v", "m1", Rect(-100, -100, 100, 100), frozenset({"a"})),
            _routed("run", "m1", Rect(-100, 0, 100, 1000), frozenset({"a", "w"})),
            _routed("on", "m2", Rect(0, -100, 2000, 100), frozenset({"w", "x"})),
            _routed("v", "m2", Rect(-100, -100, 100, 100), frozenset({"a"})),
        ]
        (joints,) = native_joints(
            _TECH, GRAPH, TERMINALS, footprints, (Shape("m1", A, NET),)
        )
        self.assertEqual(joints, {"a", "w"})

    def test_an_access_s_landing_joins_every_piece_of_its_net(self) -> None:
        # acc escapes from pin b, of net other, to its landing: every piece
        # of other on m1 joins the landing, its pad and its escape there
        # being one with it, as C holds b; n's pieces don't, A joining pin a
        # alone, nor other's on m2.
        base = (
            Shape("m1", C, "other"),
            Shape("m1", A, "other"),
            Shape("m1", A, NET),
            Shape("m2", A, "other"),
        )
        joints = native_joints(_TECH, GRAPH, TERMINALS, [], base)
        self.assertEqual(
            joints,
            [
                frozenset({"b", "land"}),
                frozenset({"land"}),
                frozenset({"a"}),
                frozenset(),
            ],
        )

    def test_a_cut_drawn_before_the_routing_joins_nothing(self) -> None:
        # No pin is on a cut layer; a terminal there would join no cut.
        cut = Shape("via1", Rect(100, 100, 360, 360), NET)
        graph = replace(GRAPH, nodes=(*GRAPH.nodes, Pin("p", "p")))
        self.assertEqual(
            native_joints(
                _TECH,
                graph,
                {**TERMINALS, "p": cut},
                [_routed("v", "via1", cut.rect, frozenset({"p"}))],
                (Shape("m1", A, NET), cut),
            ),
            [frozenset({"a"}), frozenset()],
        )


class ProofTest(unittest.TestCase):
    def test_a_routed_shape_near_its_net_s_metal_is_held_apart(self) -> None:
        # w's pad, where the solve placed it, facing C, which holds no pin:
        # held m1's space apart, a grid step nearer lacks a separation, as
        # another net's metal would. With a pin on C that w stands at, the
        # two are one conductor, however near: touching, or a fill between
        # them (ProofTest's next tests hold a gap that nothing fills).
        for gap, lacking in ((SPACE, False), (SPACE - GRID, True)):
            with self.subTest(gap=gap):
                pad = Rect(C.x0 - gap - 400, 500, C.x0 - gap, 900)
                found = _lacks(
                    [_routed("w", "m1", pad, frozenset({"w"}))],
                    (Shape("m1", C, NET),),
                    placed=("w",),
                )
                self.assertEqual(
                    found,
                    [Lack("w", "m1", "existing geometry", "m1")] if lacking else [],
                )
        for gap in (0, SPACE - GRID):
            with self.subTest(gap=gap, one=True):
                pad = Rect(C.x0 - gap - 400, 500, C.x0 - gap, 900)
                footprints = [_routed("w", "m1", pad, frozenset({"c"}))]
                if gap:
                    fill = Rect(pad.x1, pad.y0, C.x0, pad.y1)
                    footprints.append(_routed("$fill", "m1", fill, frozenset({"c"})))
                found = _lacks(
                    footprints,
                    (Shape("m1", C, NET),),
                    graph=Graph((Pin("c", "c"),), ()),
                    terminals={"c": Shape("m1", Rect(3100, 100, 3300, 300), NET)},
                )
                self.assertEqual(found, [])

    def test_a_gap_of_one_conductor_that_no_fill_closes_is_lacked(self) -> None:
        # w's pad faces C, on which pin c stands that w stands at, a grid
        # step under m1's space: one conductor, which the proof doesn't hold
        # apart. Where nothing fills the gap between them, as their common
        # extent across it is a grid step under m1's width, it lacks the
        # gap, which finish would name; across m1's width, but with nothing
        # drawn in the gap, alike; and with the net's metal over it, no
        # more.
        gap = SPACE - GRID
        graph = Graph((Pin("c", "c"),), ())
        terminals = {"c": Shape("m1", Rect(3100, 100, 3300, 300), NET)}
        for across, covered, lacking in (
            (WIDTH - GRID, False, True),
            (WIDTH, False, True),
            (WIDTH - GRID, True, False),
        ):
            with self.subTest(across=across, covered=covered):
                pad = Rect(C.x0 - gap - 400, C.y1 - across, C.x0 - gap, C.y1 + 400)
                footprints = [_routed("w", "m1", pad, frozenset({"c"}))]
                if covered:
                    footprints.append(
                        _routed("over", "m1", Rect(0, 0, C.x1, C.y1), frozenset({"c"}))
                    )
                found = _lacks(
                    footprints,
                    (Shape("m1", C, NET),),
                    graph=graph,
                    terminals=terminals,
                )
                self.assertEqual(
                    found,
                    [Lack("w", "m1", "existing geometry", "m1")] if lacking else [],
                )

    def test_a_gap_beside_a_fill_is_lacked(self) -> None:
        # u and v, routed shapes of one conductor through joint j, a grid
        # step under m1's space apart, the gap between them filled; w, one
        # with them, below both as near, the gaps between it and each filled
        # too, as `_joined_gaps` would. The gap between w and the fill, as
        # between the two fills beside it, nothing fills, as a fill isn't
        # filled against other shapes in turn: the proof lacks it, naming
        # the fill's objects.
        gap = SPACE - GRID
        u = Rect(0, 0, 1000, 1000)
        v = Rect(1000 + gap, 0, 2000 + gap, 1000)
        w = Rect(u.x1 - WIDTH, -gap - 400, v.x0 + WIDTH, -gap)
        fill = Footprint(
            "$pad_join:u:v:0",
            "m1",
            NET,
            Expr("u.x", u.x1),
            Expr("u.y", u.y0),
            Expr("v.x", v.x0),
            Expr("v.y", v.y1),
            frozenset({"j"}),
            ("u", "v"),
        )
        joined = frozenset({"j"})
        found = _lacks(
            [
                _routed("u", "m1", u, joined),
                _routed("v", "m1", v, joined),
                fill,
                _routed("uw", "m1", Rect(w.x0, w.y1, u.x1, u.y0), joined),
                _routed("vw", "m1", Rect(v.x0, w.y1, w.x1, v.y0), joined),
                _routed("w", "m1", w, joined),
            ],
            (),
        )
        self.assertEqual(
            found,
            [
                Lack("u", "m1", "w", "m1", first_fill="$pad_join:u:v:0"),
                Lack("v", "m1", "w", "m1", first_fill="$pad_join:u:v:0"),
                Lack("uw", "m1", "vw", "m1"),
            ],
        )

    def test_a_fill_beside_the_piece_carries_its_joints_no_further(self) -> None:
        # Pin a on A2, n's m1, from which f rises to n and g runs left, past
        # A2's end, a grid step under m1's space above it: g is one with A2
        # through n, f's other end, and the gap between them is filled. h
        # falls from g's end at m beside A2's end, as near, to pin c on
        # another piece of n. The fill joins what g joins, m among it, but
        # h, which stands at m, is no more one with A2 for that: the proof,
        # the fills and the candidates read the joints of the routing's own
        # shapes, before any fill, and the proof lacks h's separation, where
        # it once read the fill's and let `finish` find the gap; and the gap
        # between h and the fill, which nothing fills.
        gap = SPACE - GRID
        layout = _layout()
        piece = Rect(0, 0, 4000, 400)
        layout.add("m1", piece, NET)
        layout.add("m1", Rect(-gap - WIDTH - 1000, -3000, -gap, -1500), NET)
        graph = Graph(
            (Pin("a", "a"), Pin("c", "c"), Junction("n", "m1"), Junction("m", "m1")),
            (
                Segment("f", "m1", "a", "n", "up"),
                Segment("g", "m1", "n", "m", "left"),
                Segment("h", "m1", "m", "c", "down"),
            ),
            # g as low as the floor lets it, its drawn space above.
            (bottom_to_top(["floor", "g"]),),
        )
        pins = {
            "a": Shape("m1", Rect(3600, 0, 3600 + WIDTH, 400), NET),
            "c": Shape("m1", Rect(-gap - WIDTH, -2000, -gap, -1500), NET),
        }
        floor = Rect(1000, -5000, 2000, piece.y1 + gap - _TECH.drawn_space("m1"))
        with self.assertRaises(Unproven) as raised:
            apply_lowering(layout, graph, pins, {"floor": Object(floor)})
        # h faces the fill at the same gap as A2: that fill cannot be
        # filled in turn. Its height is that gap too, narrower than WIDTH.
        self.assertEqual(
            raised.exception.lacking,
            Unfilled(
                "h", NET, "$native_fill:g:0", NET, "m1", gap, SPACE, True, gap, WIDTH
            ),
        )
        self.assertEqual(
            raised.exception.lacks,
            (
                Lack("h", "m1", "g", "m1", second_fill="$native_fill:g:0"),
                Lack("h", "m1", "existing geometry", "m1"),
            ),
        )

    def test_a_corner_gap_of_one_conductor_is_lacked(self) -> None:
        # u and v, routed shapes of one conductor through joint j, their
        # corners a grid step under m1's space apart both ways, nothing
        # between them, which DRC's space rule finds: the proof lacks them.
        # With the net's metal between the corners, or the corners the
        # space apart, it doesn't.
        joined = frozenset({"j"})
        u = Rect(0, 0, 1000, 1000)
        near = (SPACE - GRID) * 7 // 10 // GRID * GRID
        far = SPACE * 3 // 4 // GRID * GRID
        for apart, between, lacking in (
            (near, False, True),
            (near, True, False),
            (far, False, False),
        ):
            with self.subTest(apart=apart, between=between):
                v = Rect(1000 + apart, 1000 + apart, 2000 + apart, 2000 + apart)
                footprints = [
                    _routed("u", "m1", u, joined),
                    _routed("v", "m1", v, joined),
                ]
                if between:
                    # Over both corners, by m1's width both ways.
                    low, high = 1000 - WIDTH, 1000 + apart + WIDTH
                    cover = Rect(low, low, high, high)
                    footprints.append(_routed("w", "m1", cover, joined))
                self.assertEqual(
                    _lacks(footprints, ()),
                    [Lack("u", "m1", "v", "m1")] if lacking else [],
                )

    def test_a_neck_of_one_conductor_is_lacked(self) -> None:
        # u and v, of one conductor, overlapping at a corner by half m1's
        # width across and a quarter of it up, a junction narrower than the
        # width, which DRC's width rule finds: the proof lacks them. With
        # the net's metal at a concave corner of the junction, or an overlap
        # as wide as the width both ways, it doesn't.
        joined = frozenset({"j"})
        u = Rect(0, 0, 1000, 1000)
        across, up = WIDTH // 2 // GRID * GRID, WIDTH // 4 // GRID * GRID
        for overlap, held, lacking in (
            ((across, up), False, True),
            ((across, up), True, False),
            ((WIDTH, WIDTH), False, False),
        ):
            with self.subTest(overlap=overlap, held=held):
                ox, oy = overlap
                v = Rect(1000 - ox, 1000 - oy, 2000 - ox, 2000 - oy)
                footprints = [
                    _routed("u", "m1", u, joined),
                    _routed("v", "m1", v, joined),
                ]
                if held:
                    notch = Rect(1000 - ox - WIDTH, 1000 - oy, 1000 - ox, 1000 + WIDTH)
                    footprints.append(_routed("w", "m1", notch, joined))
                self.assertEqual(
                    _lacks(footprints, ()),
                    [Lack("u", "m1", "v", "m1")] if lacking else [],
                )

    def test_the_merged_metal_is_judged_not_its_pairs(self) -> None:
        # u and v overlapping at a corner across a junction under m1's width,
        # and w, m1's width across, over the concave corner where v's left
        # edge meets u's top, by a grid step: each pair's own junction is
        # held, but the merged metal's concave corners stand closer than the
        # width, which the decks find. And u and v touching at a corner, a
        # width and a space of none. The proof lacks both.
        joined = frozenset({"j"})
        u = Rect(0, 0, 1000, 1000)
        across, up = WIDTH // 2 // GRID * GRID, WIDTH // 4 // GRID * GRID
        v = Rect(1000 - across, 1000 - up, 2000 - across, 2000 - up)
        x, y = 1000 - across + GRID, 1000 + GRID
        w = Rect(x - WIDTH, y - WIDTH, x, y)
        self.assertEqual(
            _lacks(
                [
                    _routed("u", "m1", u, joined),
                    _routed("v", "m1", v, joined),
                    _routed("w", "m1", w, joined),
                ],
                (),
            ),
            [Lack("v", "m1", "u", "m1")],
        )
        touching = Rect(1000, 1000, 2000, 2000)
        self.assertEqual(
            _lacks(
                [_routed("u", "m1", u, joined), _routed("v", "m1", touching, joined)],
                (),
            ),
            [Lack("u", "m1", "v", "m1"), Lack("u", "m1", "v", "m1")],
        )

    def test_a_routed_cut_keeps_the_cut_space_from_its_net_s(self) -> None:
        # A via's cut at a cut of its net drawn before the routing, or a grid
        # step short of via1's space from it, lacks a separation: the proof
        # takes no cut drawn before the routing as one with a routed one. At
        # the space, it holds.
        cut = _TECH.cut_between("m1", "m2")
        drawn = Rect(0, 0, cut.size_nm, cut.size_nm)
        for apart, lacking in (
            (0, True),
            (cut.size_nm + cut.space_nm - GRID, True),
            (cut.size_nm + cut.space_nm, False),
        ):
            with self.subTest(apart=apart):
                found = _lacks(
                    [_routed("v", "via1", drawn.moved(apart, 0), frozenset({"a"}))],
                    (Shape("via1", drawn, NET),),
                    placed=("v",),
                )
                self.assertEqual(
                    found,
                    [Lack("v", "via1", "existing geometry", "via1")] if lacking else [],
                )


class FillTest(unittest.TestCase):
    def test_a_notch_beside_metal_that_is_one_conductor_is_filled(self) -> None:
        # The run from pin a, its end well above A, faces B across a gap
        # under m1's space: B, of a's piece, is one with it, and the gap is
        # filled across their common extent; C, holding no pin, isn't, and
        # nothing is filled.
        gap = SPACE - GRID
        for native, one in ((B, True), (C, False)):
            with self.subTest(one=one):
                run = Rect(native.x0 - gap - WIDTH, 800, native.x0 - gap, 1800)
                footprints = [_routed("run", "m1", run, frozenset({"a", "w"}))]
                base = (Shape("m1", A, NET), Shape("m1", native, NET))
                joints = native_joints(_TECH, GRAPH, TERMINALS, footprints, base)
                fills = _joined_gaps(_TECH, footprints, base, joints, _ONE, _drawn)
                if not one:
                    self.assertEqual(fills, [])
                    continue
                (fill,) = fills
                self.assertEqual(
                    _drawn(fill).rect, Rect(run.x1, run.y0, native.x0, run.y1)
                )
                # It names the routing's object, and joins what both join.
                self.assertEqual(fill.of, ("run",))
                self.assertTrue(fill.owner.startswith("$native_fill:run"))
                self.assertEqual(fill.joins, frozenset({"a", "w"}))

    def test_a_fill_narrower_than_the_layer_s_width_is_left_open(self) -> None:
        # Their common extent across the gap a grid step under m1's width:
        # a fill as narrow would be a width violation.
        gap = SPACE - GRID
        run = Rect(B.x0 - gap - WIDTH, B.y1 - WIDTH + GRID, B.x0 - gap, 2500)
        footprints = [_routed("run", "m1", run, frozenset({"a", "w"}))]
        base = (Shape("m1", A, NET), Shape("m1", B, NET))
        joints = native_joints(_TECH, GRAPH, TERMINALS, footprints, base)
        self.assertEqual(
            _joined_gaps(_TECH, footprints, base, joints, _ONE, _drawn), []
        )


class CandidatesTest(unittest.TestCase):
    def test_the_completion_relates_its_net_s_metal_that_isn_t_one(self) -> None:
        # w's pad near C, which the proof doesn't take as one with it: a
        # candidate of the completion, as another net's metal would be; near
        # B, of a's piece, joined to w by the run, none.
        def relations(lack: Lack) -> tuple[SpatialOrder, ...]:
            return (
                SpatialOrder(
                    "left_to_right",
                    (lack.first, lack.second),
                    f"completed: {lack.first} left of {lack.second}",
                ),
            )

        for native, near in ((C, True), (B, False)):
            with self.subTest(near=near):
                pad = Rect(
                    native.x0 - SPACE + GRID - 400, 500, native.x0 - SPACE + GRID, 900
                )
                footprints = [
                    _routed("w", "m1", pad, frozenset({"w"})),
                    _routed(
                        "run", "m1", Rect(-100, 0, 100, 1000), frozenset({"a", "w"})
                    ),
                ]
                base = (Shape("m1", A, NET), Shape("m1", native, NET))
                joints = native_joints(_TECH, GRAPH, TERMINALS, footprints, base)
                forced, choices = _order_candidates(
                    _TECH,
                    Constraints(GRID),
                    footprints[:1],
                    [
                        replace(fixed(f"metal.{k}", s), joins=j)
                        for k, (s, j) in enumerate(zip(base, joints, strict=True))
                    ],
                    {},
                    Asked(),
                    Clusters(),
                    _ONE,
                    [],
                    relations,
                    {},
                    Places({"w": 0, "run": 1}, {}, {}, {}),
                )
                self.assertEqual(choices, [])
                self.assertEqual(
                    [(o.direction, o.items) for o in forced],
                    [("left_to_right", ("w", "metal.1"))] if near else [],
                )


class SidesTest(unittest.TestCase):
    def test_a_larger_way_takes_a_side_of_its_net_s_metal_that_isn_t_one(
        self,
    ) -> None:
        # Via v's pad at pin a, which two cuts along x make larger, nothing
        # relating its point to the metal drawn before: near C, which holds
        # no pin of the routing, the way takes a side of it, as near another
        # net's metal; near A, which holds a, none.
        ways = {
            "v": {
                None: (Shape("m1", Rect(-180, -180, 180, 180), NET),),
                "x": (Shape("m1", Rect(-450, -180, 450, 180), NET),),
            }
        }
        pad = at("v", "v", ways["v"][None][0], frozenset({"a"}))
        for native, near in ((C, True), (A, False)):
            with self.subTest(near=near):
                base = (Shape("m1", native, NET),)
                (joints,) = native_joints(_TECH, GRAPH, TERMINALS, [pad], base)
                found = near_sides(
                    _TECH,
                    Constraints(GRID),
                    [pad],
                    [(replace(fixed("metal", base[0]), joins=joints), base[0])],
                    ways,
                    Asked(),
                    Clusters(),
                    partial(one_conductor, continued={}, sources={}),
                    ({}, {}),
                )
                self.assertEqual(
                    [(n.via, n.ways) for n in found],
                    [("v", frozenset({"x"}))] if near else [],
                )

    def test_a_pad_s_side_breaks_no_tie_in_the_decide_pass(self) -> None:
        # Near C, v's larger way takes a side of it, a choice of the solve's
        # whose binaries `choose_cuts` states, but among the ties of its cuts
        # alone: the decide pass decides no side, which the draw pass takes
        # (`sides.side_choice`), and a side's tie, broken before the orders
        # and the gaps, held them to a side that a pin of v's room, which
        # states it, leaves open, so that the pin changed them.
        ways = {
            "v": {
                None: (Shape("m1", Rect(-180, -180, 180, 180), NET),),
                "x": (Shape("m1", Rect(-450, -180, 450, 180), NET),),
            }
        }
        pad = at("v", "v", ways["v"][None][0], frozenset({"a"}))
        base = (Shape("m1", C, NET),)
        (joints,) = native_joints(_TECH, GRAPH, TERMINALS, [pad], base)
        constraints = Constraints(GRID)
        (pair,) = near_sides(
            _TECH,
            constraints,
            [pad],
            [(replace(fixed("metal", base[0]), joins=joints), base[0])],
            ways,
            Asked(),
            Clusters(),
            partial(one_conductor, continued={}, sources={}),
            ({}, {}),
        )
        choice = CutChoice(
            "v", (("v", frozenset({"via1"})),), ((("via1", "x"),), (("via1", None),))
        )
        decision = choose_cuts(
            constraints, GRAPH, [choice], OptionRows({"v": [[], []]}), {}, [pair], 10**6
        )
        sides = [z for _, binaries in decision.sides for _, z in binaries]
        self.assertTrue(sides)
        self.assertEqual(decision.ties, ("$binary.cuts.v.1",))
        self.assertFalse(set(sides) & set(decision.ties))


if __name__ == "__main__":
    unittest.main()
