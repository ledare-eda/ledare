"""The arrays' rule between the lowering's vias and the cuts drawn before
the routing (decisions/authored_routing.md, "Where the lowering's cuts
make a cluster ..."), on cuts of Ledare's own: the selection holds a via
apart from a group of those cuts where it would hold it apart from a via
of the routing's, by the placed objects that hold them, and holds no two
groups apart (`_array_rule`); the gap that it holds (`Clusters.before_gap`);
the proof, the order completion's candidates and a via's larger ways keep
it (`lacks`, `_order_candidates`, `near_sides`); and a lowering beside an
array drawn before, whose order with it keeps the gap, stands its via at
the array's space, where it stood within the decks' reach under it."""

from __future__ import annotations

import unittest
from collections import defaultdict
from collections.abc import Sequence
from functools import partial

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.graph import Graph, Junction, Pin, Segment, Via
from ic.ledare.layout.routing.lowering import Lack, apply_lowering
from ic.ledare.layout.routing.lowering.array_rule import _array_rule
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.graph_order import Places
from ic.ledare.layout.routing.lowering.open_orders import _order_candidates
from ic.ledare.layout.routing.lowering.passes import request_of
from ic.ledare.layout.routing.lowering.placing import Footprint, at, fixed
from ic.ledare.layout.routing.lowering.proofs import lacks, native_joints, one_conductor
from ic.ledare.layout.routing.lowering.results import Before, Clusters
from ic.ledare.layout.routing.lowering.sides import near_sides
from ic.ledare.layout.routing.lowering.spacings import Asked
from ic.ledare.layout.routing.orders import SpatialOrder, left_to_right
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Netlist, ground, inout

_PDK = pdks.load("gf180mcuD")
_TECH = Tech(_PDK)
GRID = _TECH.grid
_CUT = _TECH.cut("via1")
# via1's cut, its space, the array's space and its reach on gf180mcuD:
# 0.26, 0.26, 0.36 and 0.40 um.
SIZE, SPACE = _CUT.size_nm, _CUT.space_nm
ARRAY, REACH = _CUT.array_space_nm, _CUT.array_reach_nm
# A grid step past the reach, which parts two vias.
PAST = REACH + GRID
NET = "n"
_ONE = partial(one_conductor, continued={}, sources={}, held={})


def _grid(x: int, y: int, columns: int, rows: int, space: int) -> list[Shape]:
    """``columns`` x ``rows`` via1 cuts of ``NET``, ``space`` apart, from
    (x, y)."""
    return [
        Shape("via1", Rect(x0, y0, x0 + SIZE, y0 + SIZE), NET)
        for i in range(columns)
        for j in range(rows)
        for x0, y0 in ((x + i * (SIZE + space), y + j * (SIZE + space)),)
    ]


# A 4 x 4 array of via1 drawn before the routing, at the array's space,
# 2.12 um across from the origin.
ARRAY_CUTS = _grid(0, 0, 4, 4, ARRAY)
EDGE = 4 * SIZE + 3 * ARRAY


def _via(name: str, cuts: Sequence[Rect]) -> list[Footprint]:
    """Via ``name``'s ``cuts`` of via1, about its point."""
    return [at(name, name, Shape("via1", r, NET), frozenset({name})) for r in cuts]


def _one(name: str) -> list[Footprint]:
    """Via ``name``'s one cut, about its point."""
    return _via(name, [Rect(-SIZE // 2, -SIZE // 2, SIZE // 2, SIZE // 2)])


def _held(name: str, constraints: Constraints, x: int) -> None:
    """``name``'s point held at (``x``, the array's foot's centre)."""
    constraints.add("$zero", name + ".x", x, f"{name} at x", (name,))
    constraints.add(name + ".x", "$zero", -x, f"{name} at x", (name,))
    constraints.add("$zero", name + ".y", SIZE // 2, f"{name} at y", (name,))
    constraints.add(name + ".y", "$zero", -SIZE // 2, f"{name} at y", (name,))


def _rule(
    footprints: Sequence[Footprint],
    before: Sequence[tuple[str, Shape]],
    constraints: Constraints | None = None,
) -> Clusters:
    """The arrays' rule's selection of ``footprints`` and ``before``, each
    cut drawn before with the object that holds it, where the cuts drawn
    before stand."""
    return _array_rule(
        _TECH,
        constraints or Constraints(GRID),
        footprints,
        [(fixed(holder, s), s) for holder, s in before],
    )


class SelectionTest(unittest.TestCase):
    def test_a_via_that_may_stand_near_an_array_drawn_before_is_held(self) -> None:
        # One cut, which nothing relates to the array: it may stand within
        # the reach of it, as a via of the routing's would be held.
        clustered = _rule(_one("v"), [("arr", s) for s in ARRAY_CUTS])
        self.assertEqual(clustered.pairs, frozenset())
        self.assertEqual(
            dict(clustered.before),
            {("v", "via1"): Before(frozenset({"arr"}), False)},
        )

    def test_a_via_proven_past_the_reach_is_not_held(self) -> None:
        # Its one cut read at every room, a second cut's on either side,
        # whose left edge stands a grid step past the reach of the array's;
        # at the reach, it is held.
        grown = (SIZE + SPACE + 1) // 2
        constraints = Constraints(GRID)
        _held("v", constraints, EDGE + PAST + grown + SIZE // 2)
        clustered = _rule(_one("v"), [("arr", s) for s in ARRAY_CUTS], constraints)
        self.assertEqual(dict(clustered.before), {})
        _held("w", near := Constraints(GRID), EDGE + REACH + grown + SIZE // 2)
        clustered = _rule(_one("w"), [("arr", s) for s in ARRAY_CUTS], near)
        self.assertIn(("w", "via1"), clustered.before)

    def test_an_array_drawn_at_the_cut_space_is_crowded(self) -> None:
        clustered = _rule(_one("v"), [("arr", s) for s in _grid(0, 0, 4, 4, SPACE)])
        self.assertEqual(
            dict(clustered.before),
            {("v", "via1"): Before(frozenset({"arr"}), True)},
        )

    def test_a_sparse_group_is_no_array(self) -> None:
        # Four cuts drawn before on a diagonal, 0.26 um apart both ways, one
        # group within the reach, in four rows and four columns, and the
        # rim of a 4 x 4 grid at the cuts' space, twelve cuts: neither is an
        # array, as the decks count none in it, so a one-cut via beside it
        # isn't held, though their rows and columns are a 4 x 4 grid's.
        rim = [
            s
            for s in _grid(0, 0, 4, 4, SPACE)
            if s.rect.x0 in (0, 3 * (SIZE + SPACE))
            or s.rect.y0 in (0, 3 * (SIZE + SPACE))
        ]
        diagonal = [s for s in _grid(0, 0, 4, 4, SPACE) if s.rect.x0 == s.rect.y0]
        for name, cuts in (("diagonal", diagonal), ("rim", rim)):
            with self.subTest(name):
                clustered = _rule(_one("v"), [("arr", s) for s in cuts])
                self.assertEqual(dict(clustered.before), {})

    def test_neither_is_an_array_or_a_block(self) -> None:
        # A one-cut via near two cuts drawn before in a row: no array, and
        # neither a block of two by two.
        clustered = _rule(_one("v"), [("arr", s) for s in _grid(0, 0, 2, 1, SPACE)])
        self.assertEqual(dict(clustered.before), {})

    def test_blocks_drawn_before_join_the_routing_s_blocks(self) -> None:
        # A block of 2 x 4 cuts drawn before, and two vias of 2 x 2 cuts of
        # the routing's, which nothing relates: 16 cuts, which may make an
        # array together. Each via is held apart from the block, and the
        # two from each other; alone, the two vias' 8 cuts make none.
        cuts = [s.rect for s in _grid(0, 0, 2, 2, SPACE)]
        vias = [*_via("v", cuts), *_via("w", cuts)]
        drawn = [("blk", s) for s in _grid(0, 0, 2, 4, SPACE)]
        clustered = _rule(vias, drawn)
        self.assertEqual(clustered.pairs, frozenset({("via1", frozenset({"v", "w"}))}))
        self.assertEqual(
            dict(clustered.before),
            {
                ("v", "via1"): Before(frozenset({"blk"}), True),
                ("w", "via1"): Before(frozenset({"blk"}), True),
            },
        )
        self.assertEqual(_rule(vias, []).pairs, frozenset())

    def test_two_arrays_drawn_before_are_never_held_apart(self) -> None:
        # Two arrays drawn before, past the reach of each other, two groups,
        # which the lowering places neither of: the rule holds the via apart
        # from both, and neither from the other.
        drawn = [("a", s) for s in ARRAY_CUTS] + [
            ("b", s) for s in _grid(EDGE + 500, 0, 4, 4, ARRAY)
        ]
        clustered = _rule(_one("v"), drawn)
        self.assertEqual(clustered.pairs, frozenset())
        self.assertEqual(
            dict(clustered.before),
            {("v", "via1"): Before(frozenset({"a", "b"}), False)},
        )


def _clusters(crowded: bool = False, holder: str = "arr") -> Clusters:
    """The rule holding via v apart from the cuts that ``holder`` holds."""
    return Clusters(
        gaps={"via1": (ARRAY, PAST)},
        before={("v", "via1"): Before(frozenset({holder}), crowded)},
    )


class GapTest(unittest.TestCase):
    def test_the_gap_by_the_cuts_crowding(self) -> None:
        (v,) = _one("v")
        (w,) = _one("w")
        cut = fixed("arr", ARRAY_CUTS[0])
        self.assertEqual(_clusters().before_gap(v, cut), ARRAY)
        self.assertEqual(_clusters(crowded=True).before_gap(v, cut), PAST)
        # Held at a room of two, its own cuts are crowded.
        self.assertEqual(_clusters().before_gap(v, cut, (("v", "via1"),)), PAST)
        # Another via, another holder's cuts, or another layer: none.
        self.assertEqual(_clusters().before_gap(w, cut), 0)
        self.assertEqual(_clusters(holder="other").before_gap(v, cut), 0)
        m2 = fixed("arr", Shape("m2", ARRAY_CUTS[0].rect, NET))
        self.assertEqual(_clusters().before_gap(v, m2), 0)
        # A placed object's extent, of no layer, which holds the cuts.
        box = fixed("arr", Shape("", Rect(0, 0, EDGE, EDGE), ""))
        self.assertEqual(_clusters().before_gap(v, box), ARRAY)


def _layout() -> Layout:
    """A layout of a block of net ``NET``, nothing drawn."""
    nets = Netlist()
    resistor = _PDK.resistor_class("poly_high").resistor(l=units.um(6))
    nets.add("R0", resistor, a=NET, b="m", body="vss")
    block = nets.build("arrays_before", [inout(NET), inout("m"), ground("vss")])
    return Layout(block, _PDK)


class ProofTest(unittest.TestCase):
    def test_a_held_via_keeps_the_array_s_space_from_the_cuts(self) -> None:
        # v's one cut 0.35 um right of the array's corner cut, which the
        # rule holds it apart from, lacks a separation: the decks would
        # read it in the array under its space. At the array's space it
        # holds, and not held, the cut's space is enough.
        corner = ARRAY_CUTS[-4]
        for apart, clustered, lacking in (
            (ARRAY - GRID, _clusters(holder="existing geometry"), True),
            (ARRAY, _clusters(holder="existing geometry"), False),
            (ARRAY - GRID, Clusters(), False),
        ):
            with self.subTest(apart=apart, held=bool(clustered.before)):
                constraints = Constraints(GRID)
                for axis in ("x", "y"):
                    constraints.equal("v." + axis, "$zero", "v placed", ("v",))
                x = corner.rect.x1 + apart
                footprints = _via("v", [Rect(x, 0, x + SIZE, SIZE)])
                base = (corner,)
                found, _ = lacks(
                    request_of(_layout().snapshot(), Graph((), ()), {}),
                    constraints,
                    defaultdict(int),
                    footprints,
                    base,
                    native_joints(_TECH, Graph((), ()), {}, footprints, base),
                    {},
                    Places({}, {}, {}, {}),
                    Asked(),
                    clustered,
                    lambda f: f.shape(defaultdict(int)),
                    _ONE,
                    tech=_TECH,
                )
                self.assertEqual(
                    [lack for lack, _ in found],
                    [Lack("v", "via1", "existing geometry", "via1")] if lacking else [],
                )


class CandidatesTest(unittest.TestCase):
    def test_the_completion_relates_a_held_via_and_the_array_s_holder(self) -> None:
        # v's cut held 0.30 um right of the array's: the cut's space holds,
        # but the array's doesn't, so the completion relates v and the
        # array's holder where the rule holds the two apart.
        def relations(lack: Lack) -> tuple[SpatialOrder, ...]:
            return (
                SpatialOrder(
                    "left_to_right",
                    (lack.second, lack.first),
                    f"picture: {lack.second} left of {lack.first}",
                ),
            )

        for clustered, related in ((_clusters(), True), (Clusters(), False)):
            with self.subTest(held=related):
                constraints = Constraints(GRID)
                _held("v", constraints, EDGE + 300 + SIZE // 2)
                forced, choices = _order_candidates(
                    _TECH,
                    constraints,
                    _one("v"),
                    [fixed("arr", s) for s in ARRAY_CUTS],
                    {},
                    Asked(),
                    clustered,
                    _ONE,
                    [],
                    relations,
                    {},
                    # v, a graph object, before the array's holder, which
                    # no graph or row holds.
                    Places({"v": 0}, {}, {}, {}),
                )
                self.assertEqual(choices, [])
                self.assertEqual(
                    [(o.direction, o.items) for o in forced],
                    [("left_to_right", ("arr", "v"))] if related else [],
                )


class SidesTest(unittest.TestCase):
    def test_a_larger_way_takes_a_side_of_the_held_cuts(self) -> None:
        # Via v's cuts, which two along x make larger, the larger 0.30 um
        # right of the array's: they keep the cut's space, not the array's
        # that the rule holds, so the larger way takes a side of the cuts.
        half = SIZE // 2
        ways = {
            "v": {
                None: (Shape("via1", Rect(-half, -half, half, half), NET),),
                "x": (
                    Shape("via1", Rect(-half - SIZE - SPACE, -half, half, half), NET),
                ),
            }
        }
        pad = at("v", "v", ways["v"][None][0], frozenset({"v"}))
        corner = ARRAY_CUTS[-4]
        for clustered, near in ((_clusters(), True), (Clusters(), False)):
            with self.subTest(held=near):
                constraints = Constraints(GRID)
                _held("v", constraints, EDGE + 300 + SIZE + SPACE + half)
                found = near_sides(
                    _TECH,
                    constraints,
                    [pad],
                    [(fixed("arr", corner), corner)],
                    ways,
                    Asked(),
                    clustered,
                    partial(one_conductor, continued={}, sources={}),
                    ({}, {}),
                )
                self.assertEqual(
                    [(n.via, n.ways) for n in found],
                    [("v", frozenset({"x"}))] if near else [],
                )


class LoweringTest(unittest.TestCase):
    def test_a_via_ordered_beside_an_array_drawn_before_keeps_its_space(
        self,
    ) -> None:
        # A 4 x 4 array of n's via1 drawn before the routing, its m2 pad a
        # placed object, arr, and v at pin a on n's m1 right of it, which an
        # order keeps right of arr. The order kept the m2 pads' space, so
        # v's cut stood 0.35 um from the array's, within the decks' reach
        # under the array's space; it keeps the array's space from arr.
        layout = _layout()
        for shape in ARRAY_CUTS:
            layout.add(shape.layer, shape.rect, NET)
        box = Rect(0, 0, EDGE, EDGE)
        pad = Rect(box.x0 - 10, box.y0 - 60, box.x1 + 10, box.y1 + 60)
        layout.add("m2", pad, NET)
        x = box.x1 + 350
        layout.add(
            "m1", Rect(box.x0 - 60, box.y0 - 60, x + SIZE + 460, box.y1 + 60), NET
        )
        pin = Shape("m1", Rect(x, box.y0, x + SIZE + 400, box.y0 + SIZE + 120), NET)
        graph = Graph(
            (Pin("a", "a"), Via("v", "m1", "m2", at="a"), Junction("j", "m2")),
            (Segment("s", "m2", "v", "j", "right"),),
            (left_to_right(["arr", "v"]),),
        )
        drawn = apply_lowering(layout, graph, {"a": pin}, {"arr": pad}, {"arr": ["m2"]})
        (cut,) = (s.rect for _, s in drawn.shapes if s.layer == "via1")
        self.assertEqual(cut.x0 - pad.x1, ARRAY)


if __name__ == "__main__":
    unittest.main()
