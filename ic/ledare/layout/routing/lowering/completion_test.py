"""The order completion's rule (`open_orders.COMPLETION`): the IR's, every
relation that keeps two objects apart, none preferred, by line first, by line
the earlier in the graph's order above the later first, left to right the
earlier left of the later first; and its reverse, which a request may name
to lower under it (`Request.completion`, `open_orders.RULES`), as the
soundness test does (decisions/authored_routing.md, "The separation proof
holds whatever the solve prefers, ..."); and the objective's terms of the
choices,
which prefer no relation, a choice's images under a correspondence held to it
relation by relation, by the sense that the transform gives, under any rule,
a straight run of several segments one object whichever end a relation names,
where the correspondence maps it whole (`_order_terms`)."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ic.ledare import units
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing import segment_cases
from ic.ledare.layout.routing.graph import (
    Correspondence,
    Graph,
    Junction,
    Pin,
    Segment,
    Via,
)
from ic.ledare.layout.routing.lowered import apply_lowering
from ic.ledare.layout.routing.lowering import Unproven, graph_rows
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.failures import Unseparated
from ic.ledare.layout.routing.lowering.graph_order import UNHELD, Places
from ic.ledare.layout.routing.lowering.open_orders import (
    COMPLETION,
    RULES,
    Completion,
    Opened,
    _open_orders,
    _order_terms,
    order_options,
)
from ic.ledare.layout.routing.lowering.results import Lack
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Netlist, ground, inout


def _choice(
    name: str, options: tuple[SpatialOrder, ...]
) -> tuple[tuple[str, SpatialOrder], ...]:
    return tuple((f"$z.{name}.{k}", o) for k, o in enumerate(options))


# B's image under a mirror about x is D, A's C: A below B is C below D, A
# left of B is D left of C.
GRAPH = Graph(
    (),
    (),
    correspondences=(
        Correspondence("mirror", (("A", "C"), ("B", "D")), ("A", "C"), "mirror_x"),
    ),
)
PLACES = Places({"A": 0, "B": 1, "C": 2, "D": 3}, {}, {}, {})


class CompletionTest(unittest.TestCase):
    def test_the_ir_s_rule_offers_every_relation_by_line_first(self) -> None:
        self.assertEqual(
            [(o.direction, o.items) for o in COMPLETION.offered("A", "B")],
            [
                ("bottom_to_top", ("B", "A")),
                ("bottom_to_top", ("A", "B")),
                ("left_to_right", ("A", "B")),
                ("left_to_right", ("B", "A")),
            ],
        )

    def test_a_choice_and_its_image_s_prefer_none_and_tie_as_offered(
        self,
    ) -> None:
        # Each of A and B's four relations is held to its image's, the one
        # of its direction whose sense the mirror gives, by line as it is,
        # left to right turned round; none is preferred, and the tie takes
        # the first as offered.
        opened = Opened(
            choices=(
                _choice("ab", COMPLETION.offered("A", "B")),
                _choice("cd", COMPLETION.offered("C", "D")),
            )
        )
        rows, ties = _order_terms(opened, GRAPH, PLACES)
        self.assertEqual(sorted(ties), ["$z.ab.1", "$z.ab.2", "$z.ab.3"])
        self.assertEqual(
            sorted(r.terms for r in rows),
            [
                # B below A is D below C, A below B C below D.
                (("$z.ab.0", 1), ("$z.cd.0", -1)),
                (("$z.ab.1", 1), ("$z.cd.1", -1)),
                # A left of B is D left of C, B left of A C left of D.
                (("$z.ab.2", 1), ("$z.cd.3", -1)),
                (("$z.ab.3", 1), ("$z.cd.2", -1)),
            ],
        )

    def test_another_rule_s_choices_hold_alike_by_their_sense(self) -> None:
        # The rule's relations reversed, as the soundness test perturbs it:
        # the images are held to them all the same.
        reversed_rule = RULES["reversed"]
        opened = Opened(
            choices=(
                _choice("ab", reversed_rule.offered("A", "B")),
                _choice("cd", reversed_rule.offered("C", "D")),
            )
        )
        rows, ties = _order_terms(opened, GRAPH, PLACES)
        self.assertEqual(sorted(ties), ["$z.ab.1", "$z.ab.2", "$z.ab.3"])
        self.assertEqual(
            sorted(r.terms for r in rows),
            [
                # B left of A is C left of D, A left of B D left of C.
                (("$z.ab.0", 1), ("$z.cd.1", -1)),
                (("$z.ab.1", 1), ("$z.cd.0", -1)),
                # A below B is C below D, B below A D below C.
                (("$z.ab.2", 1), ("$z.cd.2", -1)),
                (("$z.ab.3", 1), ("$z.cd.3", -1)),
            ],
        )


def _taken(costly: tuple[int, ...], rule: Completion = COMPLETION) -> SpatialOrder:
    """The relation that the solve takes between A and B, two points free
    in a box 1000 nm square, kept 100 nm apart by the relations of the
    completion's ``rule``, the IR's unless given, A the earlier in the
    graph's order, where an objective before the ties costs 1 for each
    relation of ``costly``, by its place among the rule's: the choice's tie
    takes the first that costs nothing."""
    constraints = Constraints(1)
    names = ("A.x", "A.y", "B.x", "B.y")
    for name in names:
        constraints.add("$zero", name, 0, f"{name} from 0")
        constraints.add(name, "$zero", -1000, f"{name} up to 1000")

    def differences(
        order: SpatialOrder,
    ) -> list[tuple[str, str, int, str, tuple[str, ...]]]:
        axis = "y" if order.direction == "bottom_to_top" else "x"
        low, high = order.items
        return [
            (f"{low}.{axis}", f"{high}.{axis}", 100, order.labelled(0), order.items)
        ]

    offered = rule.offered("A", "B")
    opened = _open_orders(constraints, [], [offered], differences, 10_000, choose=True)
    rows, ties = _order_terms(
        opened, Graph((), ()), Places({"A": 0, "B": 1}, {}, {}, {})
    )
    constraints.transient((*opened.rows, *rows), opened.binaries, ())
    (options,) = opened.choices
    constraints.objective = {options[k][0]: 1 for k in costly}
    constraints.ties = [*ties, *names]
    solved = constraints.solve()
    (taken,) = (o for z, o in options if solved[z] > 0)
    return taken


class JoinedTest(unittest.TestCase):
    def test_a_segment_joins_the_two_vias_that_end_it(self) -> None:
        # A, B and C stand on a column of m3, A and B joined on m2 too, and
        # A at a pin's m1: a segment joins its two vias on its layer, and
        # neither two vias farther apart along a run nor a via and a pin or
        # a junction.
        nodes = {
            n.name: n
            for n in (
                Via("A", "m1", "m3"),
                Via("B", "m2", "m3"),
                Via("C", "m2", "m3"),
                Pin("P", "row.d.0"),
                Junction("J", "m2"),
            )
        }
        segments = (
            Segment("ab", "m3", "A", "B", "up"),
            Segment("bc", "m3", "B", "C", "up"),
            Segment("ab2", "m2", "A", "B", "up"),
            Segment("pa", "m1", "P", "A", "right"),
            Segment("bj", "m2", "B", "J", "right"),
        )
        joined = graph_rows.joined(nodes, segments, {})
        self.assertEqual(
            joined,
            {
                frozenset("AB"): frozenset({"m2", "m3"}),
                frozenset("BC"): frozenset({"m3"}),
            },
        )
        # An order of A's and B's via2 cuts keeps their cuts apart, not their
        # m2 and m3 pads, which are one conductor; B's and C's keeps m2's.
        tech = Tech(pdks.load("gf180mcuD"))
        a_b = order_options(tech, joined, Lack("A", "via2", "B", "via2"))
        b_c = order_options(tech, joined, Lack("B", "via2", "C", "via2"))
        self.assertEqual({o.layers for o in a_b}, {("via2",)})
        self.assertEqual({o.layers for o in b_c}, {("via2", "m2")})

    def test_a_landing_is_joined_on_its_track_to_its_vias_and_landings(
        self,
    ) -> None:
        # A track of m2 from T0 through T1 to T2, and L and M landing on it
        # between T0 and T2: wherever along the track each stands, its pad
        # on m2 is the track's metal, joined to the track's vias and to the
        # other landing; only the segments join T0, T1 and T2 to each other.
        graph = Graph(
            (
                Via("T0", "m1", "m2"),
                Via("T1", "m1", "m2"),
                Via("T2", "m1", "m2"),
                Via("L", "m2", "m3", on=("T0", "T2")),
                Via("M", "m2", "m3", on=("T0", "T2")),
            ),
            (
                Segment("t01", "m2", "T0", "T1", "right"),
                Segment("t12", "m2", "T1", "T2", "right"),
            ),
        )
        joined = graph_rows.joined_of(graph)
        m2 = frozenset({"m2"})
        self.assertEqual(
            joined,
            dict.fromkeys(
                (
                    frozenset(pair)
                    for pair in (
                        ("T0", "T1"),
                        ("T1", "T2"),
                        ("L", "T0"),
                        ("L", "T1"),
                        ("L", "T2"),
                        ("M", "T0"),
                        ("M", "T1"),
                        ("M", "T2"),
                        ("L", "M"),
                    )
                ),
                m2,
            ),
        )


class UnheldTest(unittest.TestCase):
    def test_no_order_keeps_apart_a_shape_that_no_object_holds(self) -> None:
        # w rises on m1 from pin a to pin c, a grid step under m1's space
        # beside a piece of another net's m1, drawn before the routing,
        # which no object holds. An order names objects, so the completion
        # relates none with that piece (offered one, the lowering couldn't
        # read its differences: KeyError: 'existing geometry'), and the
        # proof, which nothing else lets keep the two apart, lacks them.
        pdk = pdks.load("gf180mcuD")
        nets = Netlist()
        resistor = pdk.resistor_class("poly_high").resistor(l=units.um(6))
        nets.add("R0", resistor, a="n", b="m", body="vss")
        block = nets.build("unheld", [inout("n"), inout("m"), ground("vss")])
        layout = Layout(block, pdk)
        tech = layout.tech
        width, near = tech.width("m1"), tech.width("m1") + tech.space("m1") - tech.grid
        layout.add("m1", Rect(near, 0, near + 1000, 3000), "m")
        graph = Graph(
            (Pin("a", "a"), Pin("c", "c")), (Segment("w", "m1", "a", "c", "up"),)
        )
        pins = {
            "a": Shape("m1", Rect(0, 0, width, width), "n"),
            "c": Shape("m1", Rect(0, 3000 - width, width, 3000), "n"),
        }
        with self.assertRaises(Unproven) as raised:
            apply_lowering(layout, graph, pins, {})
        self.assertEqual(
            raised.exception.lacks, (Lack("w", "m1", "existing geometry", "m1"),)
        )
        # No named object holds m's piece, so no completed order can prove
        # w apart from it at the layout's drawn space for two nets' m1.
        self.assertEqual(
            raised.exception.lacking,
            Unseparated(
                "w",
                "m1",
                "n",
                "existing geometry",
                "m1",
                "m",
                by="spacing",
                gap=tech.drawn_space("m1"),
                statement="Ledare's relaxed space, which least_spaces(...) "
                "would let stand at the least",
            ),
        )

    def test_an_item_or_an_object_named_as_the_unheld_shapes_is_refused(
        self,
    ) -> None:
        # The owners of shapes and lacks are names, one namespace with
        # UNHELD: the dogleg without its order completes the spine left of
        # R1, but named so, the spine would be taken for shapes that no
        # object holds, which no order can name. The lowering refuses it, as
        # an object keyed so.
        pdk = pdks.load("gf180mcuD")
        graph = replace(segment_cases.program("dogleg"), orders=())
        renamed = replace(
            graph,
            segments=tuple(
                replace(s, name=UNHELD) if s.name == "link.spine" else s
                for s in graph.segments
            ),
        )
        f = segment_cases.prepare(pdk, "dogleg")
        with self.assertRaisesRegex(
            LayoutError, f"^segment '{UNHELD}': the name is the lowering's own"
        ):
            apply_lowering(f.layout, renamed, f.pins, f.objects)
        f = segment_cases.prepare(pdk, "dogleg")
        objects = {**f.objects, UNHELD: f.objects["R1"]}
        with self.assertRaisesRegex(
            LayoutError, f"^object '{UNHELD}': the name is the lowering's own"
        ):
            apply_lowering(f.layout, graph, f.pins, objects)


class TieTest(unittest.TestCase):
    def test_the_tie_takes_the_first_relation_that_the_terms_before_allow(
        self,
    ) -> None:
        # A above B, A below B, A left of B, B left of A: where the
        # objective costs the first k, the solve takes the next. Each
        # non-first binary held low in turn from the first, the solve
        # took B left of A where both relations by line cost 1.
        offered = COMPLETION.offered("A", "B")
        for k in range(4):
            with self.subTest(costly=k):
                self.assertEqual(_taken(tuple(range(k))), offered[k])

    def test_the_rule_reversed_takes_them_the_other_way_round(self) -> None:
        # As the soundness test lowers under it (`PERTURBED`): B left of A
        # first, then A left of B, then A below B, then B below A.
        for k in range(4):
            with self.subTest(costly=k):
                self.assertEqual(
                    _taken(tuple(range(k)), RULES["reversed"]),
                    COMPLETION.offered("A", "B")[3 - k],
                )


# Two runs of two segments, each mirrored about x onto the other: R, r0 then
# r1, left of the axis, and its image S, s0 then s1, whose first segment is
# r1's image, as the mirror reverses them; B's image is D.
RUNS = (
    (
        Segment("r0", "m2", "p0", "p1", "right"),
        Segment("r1", "m2", "p1", "p2", "right"),
    ),
    (
        Segment("s0", "m2", "q0", "q1", "right"),
        Segment("s1", "m2", "q1", "q2", "right"),
    ),
)
RUN_GRAPH = Graph(
    (),
    tuple(s for run in RUNS for s in run),
    correspondences=(
        Correspondence(
            "mirror",
            (("p0", "q2"), ("p1", "q1"), ("p2", "q0"), ("B", "D")),
            ("B", "D"),
            "mirror_x",
        ),
    ),
)


# Two runs of three segments, R's middle one mirrored onto S's but not their
# ends: the correspondence maps the runs in part.
PARTIAL_RUNS = (
    tuple(Segment(f"r{i}", "m2", f"p{i}", f"p{i + 1}", "right") for i in range(3)),
    tuple(Segment(f"s{i}", "m2", f"q{i}", f"q{i + 1}", "right") for i in range(3)),
)
PARTIAL_GRAPH = Graph(
    (),
    tuple(s for run in PARTIAL_RUNS for s in run),
    correspondences=(
        Correspondence(
            "mirror", (("p1", "q2"), ("p2", "q1"), ("B", "D")), ("B", "D"), "mirror_x"
        ),
    ),
)


def _run_choices(
    first: str, last: str, other: str, name: str
) -> tuple[tuple[str, SpatialOrder], ...]:
    """Every relation between a run, its ``first`` and ``last`` segments,
    and ``other``, as the candidates name them: by line by its first, left
    to right by the end that faces ``other``."""
    return _choice(
        name,
        (
            SpatialOrder("bottom_to_top", (first, other)),
            SpatialOrder("bottom_to_top", (other, first)),
            SpatialOrder("left_to_right", (last, other)),
            SpatialOrder("left_to_right", (other, first)),
        ),
    )


class RunImageTest(unittest.TestCase):
    def test_a_run_s_choice_is_held_to_its_image_s_whichever_end_it_names(
        self,
    ) -> None:
        # Each choice's relations as the candidates name them: across a run,
        # by its first segment; along it, by the end that faces the other
        # object. R below B is S below D, B below R D below S, R left of B
        # (r1 left of B) D left of S, and B left of R S left of D (s1 left
        # of D), though r0's own image is s1.
        rs = _choice(
            "rb",
            (
                SpatialOrder("bottom_to_top", ("r0", "B")),
                SpatialOrder("bottom_to_top", ("B", "r0")),
                SpatialOrder("left_to_right", ("r1", "B")),
                SpatialOrder("left_to_right", ("B", "r0")),
            ),
        )
        sd = _choice(
            "sd",
            (
                SpatialOrder("bottom_to_top", ("s0", "D")),
                SpatialOrder("bottom_to_top", ("D", "s0")),
                SpatialOrder("left_to_right", ("s1", "D")),
                SpatialOrder("left_to_right", ("D", "s0")),
            ),
        )
        places = Places(
            {"r0": 0, "r1": 1, "s0": 2, "s1": 3, "B": 4, "D": 5}, {}, {}, {}
        )
        rows, ties = _order_terms(Opened(choices=(rs, sd)), RUN_GRAPH, places, RUNS)
        self.assertEqual(sorted(ties), ["$z.rb.1", "$z.rb.2", "$z.rb.3"])
        self.assertEqual(
            sorted(r.terms for r in rows),
            [
                (("$z.rb.0", 1), ("$z.sd.0", -1)),
                (("$z.rb.1", 1), ("$z.sd.1", -1)),
                (("$z.rb.2", 1), ("$z.sd.3", -1)),
                (("$z.rb.3", 1), ("$z.sd.2", -1)),
            ],
        )
        # Without the runs, r0 and r1 are objects of their own, and the
        # choices aren't each other's images.
        rows, ties = _order_terms(Opened(choices=(rs, sd)), RUN_GRAPH, places)
        self.assertEqual(rows, [])

    def test_a_run_mapped_in_part_is_held_to_no_image(self) -> None:
        # R's middle segment is S's middle one's image, but their ends are
        # no one's: R may keep apart from B by relations that S can't from
        # D, so the two choices stay apart, each breaking its own ties.
        rb = _run_choices("r0", "r2", "B", "rb")
        sd = _run_choices("s0", "s2", "D", "sd")
        places = Places(
            {f"{r}{i}": 3 * k + i for k, r in enumerate("rs") for i in range(3)}
            | {"B": 6, "D": 7},
            {},
            {},
            {},
        )
        rows, ties = _order_terms(
            Opened(choices=(rb, sd)), PARTIAL_GRAPH, places, PARTIAL_RUNS
        )
        self.assertEqual(rows, [])
        self.assertEqual(
            sorted(ties),
            ["$z.rb.1", "$z.rb.2", "$z.rb.3", "$z.sd.1", "$z.sd.2", "$z.sd.3"],
        )


if __name__ == "__main__":
    unittest.main()
