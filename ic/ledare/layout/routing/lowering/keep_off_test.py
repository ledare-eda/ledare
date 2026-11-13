"""Tests the conflict that propagating the discovery's choices finds
(`keep_off._propagated`): each row that it shows of the differences that
rule an option out keeps the graph's object that it comes from
(`Row.source`)."""

from __future__ import annotations

import unittest

from ic.ledare.layout.routing.lowering import keep_off
from ic.ledare.layout.routing.lowering.constraints import Constraints, Difference


class PropagatedTest(unittest.TestCase):
    def test_a_conflicts_rows_keep_their_source(self) -> None:
        # p and q alike, a correspondence's equality, and r and s each at
        # most 50 nm past p: a choice of r or s 100 nm past q has no option
        # left, and the conflict shows the paths that rule each out, through
        # the equality, which keeps its source.
        c = Constraints(5)
        c.equal("p", "q", "p, q alike", source="alike")
        c.add("r", "p", -50, "r at most 50 nm past p")
        c.add("s", "p", -50, "s at most 50 nm past p")
        r_past: Difference = ("q", "r", 100, "r past q", ())
        s_past: Difference = ("q", "s", 100, "s past q", ())
        options: list[tuple[Difference, ...]] = [(r_past,), (s_past,)]
        pending = [(options, "r or s past q", "owner")]
        alive, conflict = keep_off._propagated(c, pending, False)
        self.assertEqual(alive, [[]])
        assert conflict is not None
        sources = {r.reason: r.source for r in conflict.rows}
        self.assertEqual(sources["p, q alike"], "alike")
        self.assertEqual(sources["r at most 50 nm past p"], "")


if __name__ == "__main__":
    unittest.main()
