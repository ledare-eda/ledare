"""The order completion's rule (`open_orders.COMPLETION`), which a test may
replace to lower under another (decisions/authored_routing.md, "The
separation proof holds whatever the solve prefers, ..."): today's offers
the relations that the picture draws, by line first, left to right
counting 1; and the objective's terms of the choices read any rule's, its
images under a correspondence matched by direction and, where a choice
offers both, by the sense that the transform gives, a straight run of
several segments one object whichever end a relation names
(`_order_terms`)."""

from __future__ import annotations

import unittest
from unittest import mock

from ic.ledare.layout.routing.graph import Correspondence, Graph, Segment
from ic.ledare.layout.routing.lowering import open_orders
from ic.ledare.layout.routing.lowering.graph_order import Places
from ic.ledare.layout.routing.lowering.open_orders import (
    COMPLETION,
    Completion,
    Opened,
    _order_terms,
)
from ic.ledare.layout.routing.orders import SpatialOrder


def _every(pair: tuple[str, str]) -> tuple[SpatialOrder, ...]:
    """Every relation of ``pair``: by line and left to right, each way
    round."""
    first, second = pair
    return tuple(
        SpatialOrder(direction, items)
        for direction in ("bottom_to_top", "left_to_right")
        for items in ((first, second), (second, first))
    )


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
    def test_today_s_rule_takes_by_line_first_and_counts_left_to_right(
        self,
    ) -> None:
        below = SpatialOrder("bottom_to_top", ("A", "B"))
        left = SpatialOrder("left_to_right", ("A", "B"))
        self.assertEqual(COMPLETION.offered((below, left), "A", "B"), (below, left))
        self.assertEqual(COMPLETION.offered((), "A", "B"), ())
        self.assertEqual([COMPLETION.counted(o) for o in (below, left)], [0, 1])
        # A pair's choice and its image's: by line first, left to right
        # counted, the image's binaries held to its own by direction.
        opened = Opened(
            choices=(
                _choice("ab", (below, left)),
                _choice(
                    "cd",
                    (
                        SpatialOrder("bottom_to_top", ("C", "D")),
                        SpatialOrder("left_to_right", ("D", "C")),
                    ),
                ),
            )
        )
        rows, preference, ties = _order_terms(opened, GRAPH, PLACES)
        self.assertEqual(preference, {"$z.ab.1": 1})
        self.assertEqual(ties, ["$z.ab.1"])
        self.assertEqual(
            sorted(r.terms for r in rows),
            [(("$z.ab.0", 1), ("$z.cd.0", -1)), (("$z.ab.1", 1), ("$z.cd.1", -1))],
        )

    def test_any_rule_s_images_match_by_their_sense(self) -> None:
        # Every relation of each pair, none counted: each of A and B's four
        # is held to its image's, the one of its direction whose sense the
        # mirror gives, by line as it is, left to right turned round.
        opened = Opened(
            choices=(
                _choice("ab", _every(("A", "B"))),
                _choice("cd", _every(("C", "D"))),
            )
        )
        with mock.patch.object(
            open_orders, "COMPLETION", Completion(COMPLETION.offered, lambda o: 0)
        ):
            rows, preference, ties = _order_terms(opened, GRAPH, PLACES)
        self.assertEqual(preference, {})
        self.assertEqual(ties, ["$z.ab.1", "$z.ab.2", "$z.ab.3"])
        self.assertEqual(
            sorted(r.terms for r in rows),
            [
                # A below B is C below D, B below A D below C.
                (("$z.ab.0", 1), ("$z.cd.0", -1)),
                (("$z.ab.1", 1), ("$z.cd.1", -1)),
                # A left of B is D left of C, B left of A C left of D.
                (("$z.ab.2", 1), ("$z.cd.3", -1)),
                (("$z.ab.3", 1), ("$z.cd.2", -1)),
            ],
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
        # Every relation of R and B, and of S and D, as the candidates name
        # them: across a run by its first segment, along it by the end that
        # faces the other object. R below B is S below D, B below R D below
        # S, R left of B (r1 left of B) D left of S, and B left of R S left
        # of D (s1 left of D), though r0's own image is s1 and r1's s0.
        # Matched by the names, the first relation's image, s1 below D,
        # named no choice, so the two weren't held alike.
        rb = _choice(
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
        with mock.patch.object(
            open_orders, "COMPLETION", Completion(COMPLETION.offered, lambda o: 0)
        ):
            rows, preference, ties = _order_terms(
                Opened(choices=(rb, sd)), RUN_GRAPH, places, RUNS
            )
            alone, _, _ = _order_terms(Opened(choices=(rb, sd)), RUN_GRAPH, places)
        self.assertEqual((preference, ties), ({}, ["$z.rb.1", "$z.rb.2", "$z.rb.3"]))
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
        self.assertEqual(alone, [])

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
        with mock.patch.object(
            open_orders, "COMPLETION", Completion(COMPLETION.offered, lambda o: 0)
        ):
            rows, _, ties = _order_terms(
                Opened(choices=(rb, sd)), PARTIAL_GRAPH, places, PARTIAL_RUNS
            )
        self.assertEqual(rows, [])
        self.assertEqual(
            ties, ["$z.rb.1", "$z.rb.2", "$z.rb.3", "$z.sd.1", "$z.sd.2", "$z.sd.3"]
        )


if __name__ == "__main__":
    unittest.main()
