"""Unbounded clearance queries must not be confused with infeasible routing."""

import unittest
from unittest.mock import DEFAULT, patch

from scipy.optimize import OptimizeResult, milp

from ic.ledare.layout.routing.metric import (
    ConstraintError,
    IntegerMetric,
    Row,
)


class MetricTest(unittest.TestCase):
    def test_ambiguous_presolve_status_is_resolved_without_artificial_bounds(
        self,
    ) -> None:
        for infeasible in (False, True):
            rows = [Row((("a", 1), ("b", 1)), 0, 0, "reflection")]
            if infeasible:
                rows.extend(
                    (
                        Row((("a", 1),), 1, None, "positive a"),
                        Row((("b", 1),), 1, None, "positive b"),
                    )
                )
            metric = IntegerMetric(("a", "b"), rows)
            # Force the presolver's documented ambiguous status, then use the
            # real solver without presolve to distinguish both possible cases.
            ambiguous = OptimizeResult(status=4, message="unbounded or infeasible")
            with patch("ic.ledare.layout.routing.metric.milp", wraps=milp) as solve:
                solve.side_effect = [ambiguous, DEFAULT]
                if infeasible:
                    with self.assertRaises(ConstraintError):
                        metric.minimum({"a": 1})
                else:
                    self.assertIsNone(metric.minimum({"a": 1}))
                self.assertEqual(solve.call_count, 2)
                self.assertFalse(solve.call_args.kwargs["options"]["presolve"])
                self.assertLessEqual(
                    solve.call_args.kwargs["options"]["time_limit"], 30
                )


if __name__ == "__main__":
    unittest.main()
