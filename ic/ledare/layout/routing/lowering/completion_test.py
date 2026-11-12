"""The order completion's rule (`open_orders.COMPLETION`), which a test may
replace to lower under another (decisions/authored_routing.md, "The
separation proof holds whatever the solve prefers, ..."): today's offers
the relations that the picture draws, by line first, left to right
counting 1; and the objective's terms of the choices read any rule's, its
images under a correspondence matched by direction and, where a choice
offers both, by the sense that the transform gives (`_order_terms`)."""

from __future__ import annotations

import unittest
from unittest import mock

from ic.ledare.layout.routing.graph import Correspondence, Graph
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


if __name__ == "__main__":
    unittest.main()
