"""The bounds where several choices of vias' cuts meet hold the pads that the
options taken draw, never one option's or a baseline's, which minimum area
makes no way's need hold: on gf180mcuD, a cell's edge beside two vias'
unlanded m2 pads at one junction, which are 520 by 280 nm at one cut and 380
by 800 at two along y, the drawn edge as far past the junction as the pads
that the vias draw; and a run between two vias stated at one cut, each a
choice of one via (`one_cut`), as long as minimum area needs with both at
one cut. Each read from the drawing. The joint options' rows hold where each
of their choices takes its option, a choice of one option taking it, and bar
a combination that native metal rules out (`_joint_rows`); the least of the
options holds where any does only of the pairs that every option bounds
(`edge_bounds`). A many-membered group stated at one cut draws, as its model
grows in proportion to its vias, never as 3 to the power of them. What the
decide pass reads before its solve, by option, and how many ways a site's
bound couples, are the crate `via_rows`' (via_rows_tests.rs,
via_rows_choice_tests.rs), and the pads that the realization reads at a node
the crate `assembly`'s (assembly_tests.rs's
`the_junction_edge_and_both_drawn_pads_follow_the_selected_rooms`)."""

from __future__ import annotations

import unittest
from collections.abc import Mapping, Sequence

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, Stated, single_cuts, two_cuts
from ic.ledare.layout.routing import lowered, segment_cases
from ic.ledare.layout.routing.authoring import Design
from ic.ledare.layout.routing.graph import (
    Boundary,
    Export,
    Graph,
    Junction,
    Pin,
    Segment,
    Via,
)
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import (
    ConstraintError,
    Row,
    UnspecifiedGeometry,
)
from ic.ledare.layout.routing.lowering.via_rows import (
    OptionRows,
    _joint_rows,
    edge_bounds,
)
from ic.ledare.pdk import pdk as pdks


def junction(pdk_name: str) -> tuple[Layout, Graph, segment_cases.Prepared]:
    """An m1-m2 via and an m2-m3 via at one m2 junction, wires on m1 and
    m3 alone, so that minimum area pads their m2 pads, and an m3 wire to
    the cell's right edge."""
    prepared = segment_cases.prepare(pdks.load(pdk_name), "bend")
    graph = Graph(
        (
            Pin("a", "R0.a"),
            Junction("j", "m2"),
            Via("v1", "m1", "m2", at="j"),
            Via("v2", "m2", "m3", at="j"),
            Boundary("e", "m3", "right"),
        ),
        (
            Segment("rise", "m1", "a", "v1", "up"),
            Segment("out", "m3", "v2", "e", "right"),
        ),
        exports=(Export("link", "rise"),),
    )
    return prepared.layout, graph, prepared


class SiteBoundsTest(unittest.TestCase):
    def test_an_edge_holds_the_pads_that_the_ways_taken_draw(self) -> None:
        # Both vias at two cuts along y, their m2 pads 380 nm wide, as the
        # drawing draws them; the edge that they set past the junction is
        # SolvedBoundsTest's, on pins alone.
        layout, graph, prepared = junction("gf180mcuD")
        layout.state(two_cuts(("v1", "v2"), along="y"))
        drawn = lowered.apply_lowering(layout, graph, prepared.pins, prepared.objects)
        widths = {s.rect.width for _, s in drawn.shapes if s.layer == "m2"}
        self.assertEqual(widths, {380})


def drawn_alone(
    graph: Graph, pins: Mapping[str, Shape], statement: Stated
) -> tuple[Layout, lowered.DrawnGraph]:
    """``graph`` lowered on gf180mcuD on ``pins`` alone, with ``statement``:
    the layout, and what it drew."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(segment_cases.prepare(pdk, "bend").block, pdk)
    for shape in pins.values():
        layout.add(shape.layer, shape.rect, shape.net)
    layout.state(statement)
    return layout, lowered.apply_lowering(layout, graph, pins)


class SolvedBoundsTest(unittest.TestCase):
    """Where the bounds set the solve's point: a cell's edge that the
    junction's pads set, and a run from a via on a pin to one whose x is
    free, which minimum area sets; in the drawing."""

    def test_the_junctions_pads_set_the_edge(self) -> None:
        # The m1 wire of another pin to the right edge, below, which the
        # junction's m2 pads reach past: 190 nm both at y, 260 at one cut.
        pins = {
            "a": Shape("m1", Rect(-120, 0, 120, 2000), "link"),
            "b": Shape("m1", Rect(-4000, -3000, -3000, -2760), "link"),
        }
        graph = Graph(
            (
                Pin("a", "a"),
                Pin("b", "b"),
                Junction("j", "m2"),
                Via("v1", "m1", "m2", at="j"),
                Via("v2", "m2", "m3", at="j"),
                Boundary("w", "m3", "left"),
                Boundary("e", "m1", "right"),
            ),
            (
                Segment("rise", "m1", "a", "v1", "up"),
                Segment("back", "m3", "v2", "w", "left"),
                Segment("out", "m1", "b", "e", "right"),
            ),
            exports=(Export("link", "rise"),),
        )
        for statement, reach in (
            (two_cuts(("v1", "v2"), along="y"), 190),
            (single_cuts("link", at=("v1", "v2"), why="the test's subject"), 260),
        ):
            with self.subTest(statement=statement):
                layout, drawn = drawn_alone(graph, pins, statement)
                j = next(x for n, x, _ in drawn.points if n == "j")
                self.assertEqual(layout.cell.bbox.x1 - j, reach)

    def test_minimum_area_sets_the_run_between_two_choices(self) -> None:
        # Both at one cut, 140 nm, as minimum area needs.
        pins = {"p": Shape("m1", Rect(-400, 0, 400, 2000), "link")}
        graph = Graph(
            (Pin("p", "p"), Via("vp", "m1", "m2", at="p"), Via("vq", "m2", "m3")),
            (Segment("run", "m2", "vp", "vq", "right"),),
            exports=(Export("link", "run"),),
        )
        statement = single_cuts("link", at=("vp", "vq"), why="the test's subject")
        _, drawn = drawn_alone(graph, pins, statement)
        x = {n: x for n, x, _ in drawn.points}
        self.assertEqual(x["vq"] - x["vp"], 140)


class JointRowsTest(unittest.TestCase):
    """A joint option's rows, solved: b at least 190 past a where choices c1
    and c2 take option 1 each, else at least 5, b as low as it can be."""

    def solved(
        self,
        taken: Mapping[str, int],
        kept: Mapping[str, Sequence[int]],
        barred: bool = False,
    ) -> int:
        c = Constraints(5)
        c.add("$zero", "a", 0, "a at the origin")
        c.add("a", "$zero", 0, "a at the origin")
        c.add("a", "b", 5, "b past a")
        c.objective["b"] = 1
        rows = OptionRows({name: [[], [], []] for name in kept})
        pick = {"c1": 1, "c2": 1}
        if barred:
            rows.barred.append((pick, "native metal"))
        else:
            rows.joint.append((pick, [("a", "b", 190, "both at 1", ())]))
        out = {
            name: {k: (f"$binary.cuts.{name}.{k}", []) for k in ks}
            for name, ks in kept.items()
        }
        open_ = {name: options for name, options in out.items() if len(options) > 1}
        binaries = [z for options in open_.values() for z, _ in options.values()]
        joint = _joint_rows(c, rows, out, 1000)
        one = [
            Row(tuple((z, 1) for z, _ in options.values()), 1, 1, f"{name}: one")
            for name, options in open_.items()
        ]
        chosen = [
            Row(((open_[name][k][0], 1),), 1, 1, f"{name} takes {k}")
            for name, k in taken.items()
            if name in open_
        ]
        c.transient([*joint, *one, *chosen], binaries)
        values = c.solve()
        return values["b"] - values["a"]

    def test_the_rows_hold_where_every_option_is_taken(self) -> None:
        self.assertEqual(
            self.solved({"c1": 1, "c2": 1}, {"c1": [0, 1], "c2": [0, 1]}), 190
        )

    def test_the_rows_are_relaxed_where_one_is_not(self) -> None:
        for taken in ({"c1": 0, "c2": 1}, {"c1": 1, "c2": 0}, {"c1": 0, "c2": 0}):
            with self.subTest(taken=taken):
                self.assertEqual(self.solved(taken, {"c1": [0, 1], "c2": [0, 1]}), 5)

    def test_a_choice_of_one_option_takes_it(self) -> None:
        # c2 keeps option 1 alone: the rows hold where c1 takes 1; c2
        # keeping 0 alone, never.
        for taken, kept, distance in (
            ({"c1": 1}, {"c1": [0, 1], "c2": [1]}, 190),
            ({"c1": 0}, {"c1": [0, 1], "c2": [1]}, 5),
            ({"c1": 1}, {"c1": [0, 1], "c2": [0]}, 5),
            ({}, {"c1": [1], "c2": [1]}, 190),
        ):
            with self.subTest(taken=taken, kept=kept):
                self.assertEqual(self.solved(taken, kept), distance)

    def test_a_barred_combination_is_never_taken(self) -> None:
        self.assertEqual(
            self.solved({"c1": 1, "c2": 0}, {"c1": [0, 1], "c2": [0, 1]}, True), 5
        )
        with self.assertRaises(ConstraintError):
            self.solved({"c1": 1, "c2": 1}, {"c1": [0, 1], "c2": [0, 1]}, True)
        with self.assertRaisesRegex(UnspecifiedGeometry, "native metal"):
            self.solved({}, {"c1": [1], "c2": [1]}, True)


class EdgeBoundsTest(unittest.TestCase):
    def test_a_pair_that_an_option_leaves_free_is_bound_by_none(self) -> None:
        # Both options bound a to b, by 9 and 5: by 5 wherever either holds.
        # One bounds a to c by 7, which the other leaves free: not at all,
        # as 7 would bind the other. An option that bounds nothing leaves
        # every pair free.
        one = [("a", "b", 9, "one", ()), ("a", "c", 7, "one", ())]
        other = [("a", "b", 5, "other", ())]
        least = [("a", "b", 5, "other", ())]
        self.assertEqual(edge_bounds([one, other]), least)
        self.assertEqual(edge_bounds([other, one]), least)
        self.assertEqual(edge_bounds([one]), one)
        self.assertEqual(edge_bounds([one, []]), [])


class ManyMembersTest(unittest.TestCase):
    def test_a_whole_group_stated_at_one_cut_grows_the_model_in_proportion(
        self,
    ) -> None:
        # A collector of 3, 6 and 12 contacts on one m2 track, every access's
        # envelope all of its vias, one group, stated at one cut, which
        # splits it into a choice each: each draws, as the decide pass's
        # rows and joint options grow by as many for each via, never as 3
        # to the power of the vias (531,441 combinations of twelve), which
        # the crate `via_rows`' tests hold (via_rows_choice_tests.rs).
        pdk = pdks.load("gf180mcuD")
        block = segment_cases.prepare(pdk, "bend").block
        # Each pin as wide as its escape's m1, so that its lane holds.
        tech = Layout(block, pdk).tech
        half = -(-tech.width("m1") // (2 * tech.grid)) * tech.grid
        for n in (3, 6, 12):
            pins = {
                f"p{i}": Shape(
                    "m1", Rect(2000 * i - half, 0, 2000 * i + half, 2000), "link"
                )
                for i in range(n)
            }
            d = Design("collector")
            d.collect(
                "collector",
                d.bundle("terminals", sources=tuple(pins), layer="m1"),
                layer="m2",
                side="up",
            )
            graph = d.finish().graph()
            layout = Layout(block, pdk)
            for shape in pins.values():
                layout.add(shape.layer, shape.rect, shape.net)
            vias = tuple(v.name for v in graph.nodes if ".via" in v.name)
            self.assertEqual(len(vias), n)
            layout.state(single_cuts("link", at=vias, why="the test's subject"))
            with self.subTest(contacts=n):
                drawn = lowered.apply_lowering(layout, graph, pins)
                # One cut at each, as stated.
                cuts = [s for _, s in drawn.shapes if s.layer == "via1"]
                self.assertEqual(len(cuts), n)


if __name__ == "__main__":
    unittest.main()
