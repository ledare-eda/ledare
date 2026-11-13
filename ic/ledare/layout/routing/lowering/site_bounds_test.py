"""The bounds where several choices of vias' cuts meet hold the pads that the
options taken draw, never one option's or a baseline's, which minimum area
makes no way's need hold: on gf180mcuD, a cell's edge beside two vias'
unlanded m2 pads at one junction, which are 520 by 280 nm at one cut and 380
by 800 at two along y, each choice's pads bounding it alone; and a run
between the vias of a group stated at one cut, which the statement splits
into a choice of one via each (`one_cut`), as long as minimum area needs
with both at one cut, by each combination of its ends' options
(`site_picks`, `OptionRows`). Each read from the decide pass's rows where
its choices take the stated ways, and where the solve sets it, from the
solve's point and the drawing. The joint options' rows hold where each of
their choices takes its option, a choice of one option taking it, and bar a
combination that native metal rules out (`_joint_rows`). What the decide
pass reads before its solve, edges and windows by option among it, is the
same where a statement splits a group as open. A many-membered group stated
at one cut grows the model in proportion, never as 3 to the power of its
vias, and five groups at one pin bound its edges and window each alone. The
least of the options holds where any does only of the pairs that every option
bounds (`edge_bounds`). And after the solve, the realization reads the pads of
every via at a node."""

from __future__ import annotations

import unittest
from collections import Counter
from collections.abc import Iterator, Mapping, Sequence
from contextlib import contextmanager
from dataclasses import replace
from typing import Any, Literal
from unittest import mock

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, Stated, single_cuts, two_cuts
from ic.ledare.layout.routing import lowering, segment_cases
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
from ic.ledare.layout.routing.lowering import assembly, via_choices, via_rows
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

# A pass's choices and option rows, as `choose_cuts` takes them.
Taken = tuple[Sequence[Any], Any]


@contextmanager
def passes() -> Iterator[list[Taken]]:
    """The choices and option rows of each pass that chooses cuts within it."""
    found: list[Taken] = []
    choose = assembly.choose_cuts

    def taking(constraints: Any, graph: Any, choices: Any, rows: Any, *a: Any) -> Any:
        found.append((choices, rows))
        return choose(constraints, graph, choices, rows, *a)

    with mock.patch.object(assembly, "choose_cuts", taking):
        yield found


def held(taken: Taken, ways: Mapping[str, str | None]) -> list[tuple[str, str, int]]:
    """The differences that hold where each via of ``ways`` takes its way:
    its choice's option's, and each joint option's of those ways."""
    choices, rows = taken
    at = {
        c.name: next(
            k for k, o in enumerate(c.options) if via_choices.way(o) == ways[v]
        )
        for c in choices
        for v, _ in c.members
        if v in ways
    }
    found = [d for name, k in at.items() for d in rows.by[name][k]]
    found += [
        d
        for pick, differences in rows.joint
        if all(at.get(name) == k for name, k in pick.items())
        for d in differences
    ]
    return [(a, b, distance) for a, b, distance, _, _ in found]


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
        # Both vias at two cuts along y, their m2 pads 380 nm wide: the
        # right edge 190 nm past the junction, not the 260 that either's
        # one cut's 520 nm pad would ask beside the other's.
        layout, graph, prepared = junction("gf180mcuD")
        layout.state(two_cuts(("v1", "v2"), along="y"))
        with passes() as taken:
            drawn = lowering.apply_lowering(
                layout, graph, prepared.pins, prepared.objects
            )
        widths = {s.rect.width for owner, s in drawn.shapes if s.layer == "m2"}
        self.assertEqual(widths, {380})
        decide = taken[1]
        edge = [d for a, b, d in held(decide, {"v1": "y", "v2": "y"}) if a == "j.x"]
        self.assertEqual(max(edge), 190)
        # Of one cut at both, the 520 nm pads' 260.
        edge = [d for a, b, d in held(decide, {"v1": None, "v2": None}) if a == "j.x"]
        self.assertEqual(max(edge), 260)

    def test_a_group_stated_at_one_cut_keeps_its_runs_least_length(self) -> None:
        # three_vias' mirror images, the ends of one m2 run: open, the
        # group's one cut holds the run 140 nm long, as minimum area needs;
        # stated at one cut, the two choices of one via each hold it so
        # too, as the draw pass does, not the 5 nm that two cuts along x,
        # the first option, would need.
        pdk = pdks.load("gf180mcuD")
        lengths = []
        for stated in (False, True):
            prepared, graph = segment_cases.three_vias(pdk, mirrored=True)
            if stated:
                prepared.layout.state(
                    single_cuts("link", at=("vp", "vq"), why="the test's subject")
                )
            with passes() as taken:
                lowering.apply_lowering(
                    prepared.layout, graph, prepared.pins, prepared.objects
                )
            for one in (taken[1], taken[2]):
                lengths.append(
                    max(
                        d
                        for a, b, d in held(one, {"vp": None, "vq": None})
                        if (a, b) == ("vp.x", "vq.x")
                    )
                )
            first = [
                d
                for a, b, d in held(taken[1], {"vp": "x", "vq": "x"})
                if (a, b) == ("vp.x", "vq.x")
            ]
            # Stated, the solve's rows read the ways that the statement
            # keeps alone, and two cuts along x is none of them.
            self.assertEqual(first, [] if stated else [5])
        self.assertEqual(lengths, [140] * 4)

    def test_what_is_read_before_the_solve_is_the_same_split_or_open(
        self,
    ) -> None:
        # three_vias' mirror images, the ends of one m2 run, and an m1 wire
        # from q to the cell's right edge: named whole by single_cuts, the
        # group is a choice a via, which the decide pass reads before its
        # solve by the group that they form without the statement
        # (`free_groups`), each way alike, so that every relation that it
        # holds when the solve starts, the run's least length among them,
        # is the open group's, statements barring options in the solve
        # alone. At q, where vq's choice is the group's split, each way's
        # rows for the edge and the window are the group's way's too: two
        # cuts along x reach the edge 390 nm past q, one cut 140, the least.
        # One group meets at q, which reading each group alone and reading
        # every combination of the groups' ways bound alike; ManyGroupsTest
        # reads several.
        pdk = pdks.load("gf180mcuD")
        captured: list[tuple[Counter[tuple[object, ...]], Taken]] = []
        choose = assembly.choose_cuts

        def holding(
            constraints: Constraints, graph: Any, choices: Any, rows: Any, *a: Any
        ) -> Any:
            if not captured and any(len(c.options) > 1 for c in choices):
                before: Counter[tuple[object, ...]] = Counter(
                    (b[0], b[1], b[2]) for m, b in constraints.added if m == "add"
                )
                captured.append((before, (choices, rows)))
            return choose(constraints, graph, choices, rows, *a)

        found: list[tuple[Counter[tuple[object, ...]], dict[Any, Any]]] = []
        for stated in (False, True):
            prepared, graph = segment_cases.three_vias(pdk, mirrored=True)
            graph = replace(
                graph,
                nodes=(*graph.nodes, Boundary("e", "m1", "right")),
                segments=(*graph.segments, Segment("out", "m1", "q", "e", "right")),
            )
            if stated:
                prepared.layout.state(
                    single_cuts("link", at=("vp", "vq"), why="the test's subject")
                )
            captured.clear()
            with mock.patch.object(assembly, "choose_cuts", holding):
                lowering.apply_lowering(
                    prepared.layout, graph, prepared.pins, prepared.objects
                )
            before, taken = captured[0]
            ways: dict[str | None, dict[tuple[str, str], int]] = {}
            for way in ("x", "y", None):
                # The edge's and the window's, against $right and $zero.
                rows: dict[tuple[str, str], int] = {}
                for a, b, d in held(taken, {"vq": way}):
                    if {a, b} & {"$right", "$zero"} and {a, b} & {"q.x", "q.y"}:
                        rows[a, b] = max(rows.get((a, b), d), d)
                ways[way] = rows
            found.append((before, ways))
        self.assertEqual(found[1], found[0])
        before, ways = found[0]
        self.assertIn(("vp.x", "vq.x", 5), before)
        self.assertEqual(
            [ways[way][("q.x", "$right")] for way in ("x", "y", None)], [390, 140, 140]
        )
        self.assertIn(("q.x", "$right", 140), before)

    def test_the_realization_reads_every_vias_pads_at_a_node(self) -> None:
        # After the solve, the pads at a node are those that each of its
        # vias' options taken draws: both m2 pads at the junction, the
        # realization's (`filled`), not the last via's alone.
        layout, graph, prepared = junction("gf180mcuD")
        layout.state(two_cuts(("v1", "v2"), along="y"))
        found: list[list[Any]] = []
        filled = assembly.filled

        def reading(*args: Any, **kwargs: Any) -> Any:
            found.append(list(args[5]["j"]))
            return filled(*args, **kwargs)

        with mock.patch.object(assembly, "filled", reading):
            lowering.apply_lowering(layout, graph, prepared.pins, prepared.objects)
        self.assertEqual(
            [sum(s.layer == "m2" for s in pads) for pads in found], [2] * len(found)
        )


@contextmanager
def decided() -> Iterator[list[dict[str, int]]]:
    """The points at which each solve within it decided its choices
    (`Constraints.decide`)."""
    found: list[dict[str, int]] = []
    decide = Constraints.decide

    def deciding(self: Constraints, *a: Any, **k: Any) -> dict[str, int]:
        found.append(decide(self, *a, **k))
        return found[-1]

    with mock.patch.object(Constraints, "decide", deciding):
        yield found


def drawn_alone(
    graph: Graph, pins: Mapping[str, Shape], statement: Stated
) -> tuple[Layout, lowering.DrawnGraph, list[dict[str, int]]]:
    """``graph`` lowered on gf180mcuD on ``pins`` alone, with ``statement``,
    the layout, what it drew, and the decide pass's point."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(segment_cases.prepare(pdk, "bend").block, pdk)
    for shape in pins.values():
        layout.add(shape.layer, shape.rect, shape.net)
    layout.state(statement)
    with decided() as points:
        drawn = lowering.apply_lowering(layout, graph, pins)
    return layout, drawn, points


class SolvedBoundsTest(unittest.TestCase):
    """Where the bounds set the solve's point: a cell's edge that the
    junction's pads set, and a run from a via on a pin to one whose x is
    free, which minimum area sets; in the decide pass's point, which reads
    the rows, and in the drawing."""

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
                layout, drawn, points = drawn_alone(graph, pins, statement)
                (point,) = points
                self.assertEqual(point["$right"] - point["j.x"], reach)
                j = next(x for n, x, _ in drawn.points if n == "j")
                self.assertEqual(layout.cell.bbox.x1 - j, reach)

    def test_minimum_area_sets_the_run_between_two_choices(self) -> None:
        # Both at one cut, 140 nm, as minimum area needs, in the decide
        # pass as in the drawing.
        pins = {"p": Shape("m1", Rect(-400, 0, 400, 2000), "link")}
        graph = Graph(
            (Pin("p", "p"), Via("vp", "m1", "m2", at="p"), Via("vq", "m2", "m3")),
            (Segment("run", "m2", "vp", "vq", "right"),),
            exports=(Export("link", "run"),),
        )
        statement = single_cuts("link", at=("vp", "vq"), why="the test's subject")
        _, drawn, points = drawn_alone(graph, pins, statement)
        (point,) = points
        self.assertEqual(point["vq.x"] - point["vp.x"], 140)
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
        # splits it into a choice each: the decide pass's rows and joint
        # options grow by as many for each via, never as 3 to the power of
        # the vias (531,441 combinations of twelve).
        pdk = pdks.load("gf180mcuD")
        block = segment_cases.prepare(pdk, "bend").block
        # Each pin as wide as its escape's m1, so that its lane holds.
        tech = Layout(block, pdk).tech
        half = -(-tech.width("m1") // (2 * tech.grid)) * tech.grid
        sizes = []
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
            with passes() as taken:
                lowering.apply_lowering(layout, graph, pins)
            rows = taken[1][1]
            sizes.append(
                (
                    sum(len(r) for options in rows.by.values() for r in options)
                    + sum(len(r) for _, r in rows.joint),
                    len(rows.joint),
                )
            )
        (r3, j3), (r6, j6), (r12, j12) = sizes
        self.assertEqual((r12 - r6, j12 - j6), (2 * (r6 - r3), 2 * (j6 - j3)))


class ManyGroupsTest(unittest.TestCase):
    def test_five_groups_at_one_pin_bound_its_edges_and_window_each_alone(
        self,
    ) -> None:
        # Five vias from an m1 pin, up to m2, m3, m4, m5 and m2 again, each
        # its own group, 243 combinations of their ways: the cell's edges
        # and the pin's window, a max or a min of their pads, hold each
        # group's least alone (`free_groups`), never reading the 243, so
        # that the lowering draws. No lowering makes so many targets at a
        # node: the vias at a point share every cut but the highest one's
        # top cut, the one that a connection makes alone, so that at most
        # one target stands there above its layer and one below
        # (`room_targets`); the test makes each via a target of its top cut.
        tops: tuple[tuple[str, Literal["right", "left", "up"]], ...] = (
            ("m2", "right"),
            ("m3", "left"),
            ("m4", "right"),
            ("m5", "left"),
            ("m2", "up"),
        )
        sides: dict[str, Literal["left", "right", "top"]] = {
            "right": "right",
            "left": "left",
            "up": "top",
        }
        pins = {"a": Shape("m1", Rect(-2000, -2000, 2000, 2000), "link")}
        graph = Graph(
            (
                Pin("a", "a"),
                *(Via(f"v{i}", "m1", top, at="a") for i, (top, _) in enumerate(tops)),
                *(Boundary(f"e{i}", top, sides[d]) for i, (top, d) in enumerate(tops)),
            ),
            tuple(
                Segment(f"out{i}", top, f"v{i}", f"e{i}", d)
                for i, (top, d) in enumerate(tops)
            ),
            exports=(Export("link", "out0"),),
        )

        def targets(tech: Any, graph: Graph, *a: Any) -> dict[str, set[str]]:
            return {
                v.name: {tech.stack(v.bottom, v.top)[-1].name}
                for v in graph.nodes
                if isinstance(v, Via)
            }

        pdk = pdks.load("gf180mcuD")
        layout = Layout(segment_cases.prepare(pdk, "bend").block, pdk)
        layout.add("m1", pins["a"].rect, "link")
        with (
            mock.patch(
                "ic.ledare.layout.routing.lowering.passes.room_targets", targets
            ),
            passes() as taken,
        ):
            lowering.apply_lowering(layout, graph, pins)
        choices = taken[1][0]
        self.assertEqual(len({c.free for c in choices}), 5)
        self.assertGreater(3 ** len(choices), via_rows._JOINT)
        self.assertEqual(set(layout._cuts_chosen), {f"v{i}" for i in range(5)})


if __name__ == "__main__":
    unittest.main()
