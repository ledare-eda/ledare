"""Unbounded clearance queries must not be confused with infeasible routing."""

import unittest
from unittest.mock import DEFAULT, patch

from scipy.optimize import OptimizeResult, milp

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.metric import (
    ConstraintError,
    IntegerMetric,
    Row,
)


class MetricTest(unittest.TestCase):
    def test_scheduling_delay_does_not_exhaust_cpu_budget(self) -> None:
        with (
            patch("ic.ledare.layout.routing.metric.monotonic") as wall,
            patch("ic.ledare.layout.routing.metric.process_time") as cpu,
            patch("ic.ledare.layout.routing.metric.milp", wraps=milp) as solve,
        ):
            wall.return_value, cpu.return_value = 100, 10
            metric = IntegerMetric(("a",), [Row((("a", 1),), 0, None, "anchor")])
            wall.return_value, cpu.return_value = 200, 11
            self.assertEqual(metric.minimum({"a": 1}), 0)
            self.assertEqual(solve.call_args.kwargs["options"]["time_limit"], 59)

    def test_cpu_and_wall_budgets_each_stop_before_a_solver_call(self) -> None:
        for elapsed_wall, elapsed_cpu, reason in (
            (1, 61, "60 CPU-second"),
            (301, 1, "300 wall-second"),
        ):
            with (
                self.subTest(reason=reason),
                patch("ic.ledare.layout.routing.metric.monotonic") as wall,
                patch("ic.ledare.layout.routing.metric.process_time") as cpu,
                patch("ic.ledare.layout.routing.metric.milp") as solve,
            ):
                wall.return_value, cpu.return_value = 100, 10
                metric = IntegerMetric(("a",), [Row((("a", 1),), 0, None, "anchor")])
                wall.return_value, cpu.return_value = (
                    100 + elapsed_wall,
                    10 + elapsed_cpu,
                )
                with self.assertRaisesRegex(LayoutError, reason):
                    metric.minimum({"a": 1})
                solve.assert_not_called()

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
                    solve.call_args.kwargs["options"]["time_limit"], 60
                )

    def test_still_ambiguous_after_the_retry_asks_whether_it_is_feasible(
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
            ambiguous = OptimizeResult(status=4, message="unbounded or infeasible")
            with patch("ic.ledare.layout.routing.metric.milp", wraps=milp) as solve:
                solve.side_effect = [ambiguous, ambiguous, DEFAULT]
                if infeasible:
                    with self.assertRaises(ConstraintError):
                        metric.minimum({"a": 1})
                else:
                    self.assertIsNone(metric.minimum({"a": 1}))
                self.assertEqual(solve.call_count, 3)
                self.assertFalse(solve.call_args.args[0].any())

    def test_a_result_that_breaks_a_row_is_refused(self) -> None:
        rows = [
            Row((("a", 1),), 0, None, "a at least zero"),
            Row((("a", 1), ("b", -1)), 0, 2, "b within two of a"),
        ]
        for x, reason in (
            ((-1.0, -1.0), "a at least zero"),
            ((5.0, 1.0), "b within two of a"),
            ((0.0, 0.0), "tie-break"),
        ):
            with self.subTest(x=x):
                metric = IntegerMetric(("a", "b"), rows)
                broken = OptimizeResult(status=0, x=list(x), fun=0.0, message="")
                with (
                    patch("ic.ledare.layout.routing.metric.milp", return_value=broken),
                    self.assertRaisesRegex(LayoutError, f"invalid geometry: {reason}"),
                ):
                    fixed = (Row((("b", 1),), 1, 1, "tie-break"),)
                    metric._optimize({"a": 1}, fixed)


if __name__ == "__main__":
    unittest.main()
