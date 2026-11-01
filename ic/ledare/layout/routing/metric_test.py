"""Unbounded clearance queries must not be confused with infeasible routing."""

import unittest
from itertools import chain, repeat
from unittest.mock import DEFAULT, patch

from scipy.optimize import OptimizeResult, milp

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.constraints import Constraints
from ic.ledare.layout.routing.metric import (
    _SEEDS,
    BINARY,
    CHOICE,
    ConstraintError,
    IntegerMetric,
    Row,
    UnspecifiedGeometry,
    _relation,
    _Settled,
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

    def test_only_the_solver_without_presolve_calls_rows_infeasible_or_unbounded(
        self,
    ) -> None:
        # Presolve called one of the SKY130 bank's tie-breaks infeasible with
        # layered orders, though the tie-break before it had found a point
        # that met every row; without presolve, the solver found the optimum.
        # A wrong "unbounded" would leave a clearance unproven.
        rows = {
            "bounded": [Row((("a", 1),), 0, None, "a at least zero")],
            "contradictory": [
                Row((("a", 1),), 0, None, "a at least zero"),
                Row((("a", -1),), 1, None, "a at most minus one"),
            ],
            "unbounded": [Row((("a", -1),), 0, None, "a at most zero")],
        }
        # Presolve's verdict, the rows, and what the solver without it finds.
        cases: tuple[tuple[int, str, int | None], ...] = (
            (2, "bounded", 0),
            (2, "contradictory", None),
            (3, "bounded", 0),
            (3, "unbounded", None),
        )
        for status, kind, expected in cases:
            wrong = OptimizeResult(status=status, message="presolve's verdict")
            with (
                self.subTest(status=status, rows=kind),
                patch("ic.ledare.layout.routing.metric.monotonic", return_value=100),
                patch("ic.ledare.layout.routing.metric.process_time") as cpu,
                patch("ic.ledare.layout.routing.metric.milp", wraps=milp) as solve,
            ):
                # The CPU budget starts at 10 s; the first solve begins at 11,
                # with 59 s left, and the retry at 31, with 39.
                cpu.side_effect = chain([10, 11, 31], repeat(31))
                metric = IntegerMetric(("a",), rows[kind])
                solve.side_effect = [wrong, DEFAULT, DEFAULT]
                if kind == "contradictory":
                    with self.assertRaises(ConstraintError):
                        metric.minimum({"a": 1})
                else:
                    self.assertEqual(metric.minimum({"a": 1}), expected)
                first, retry = (c.kwargs["options"] for c in solve.call_args_list[:2])
                self.assertEqual(first["time_limit"], 59)
                self.assertFalse(retry["presolve"])
                self.assertEqual(retry["time_limit"], 39)

    def test_a_later_solve_called_infeasible_is_the_solvers_fault(self) -> None:
        # The point before the extent's solve and each tie-break meets all of
        # its rows, and the chosen point all of a clearance query's, so an
        # infeasible verdict there says nothing about the geometry.
        rows = [
            Row((("a", 1),), 0, None, "a at least zero"),
            Row((("b", 1), ("a", -1)), 0, None, "b at least a"),
        ]
        wrong = OptimizeResult(status=2, message="The problem is infeasible.")
        # Each verdict twice: with presolve and without; first at the
        # solver's seed, then at each of _SEEDS.
        verdicts = [wrong, wrong] * (1 + len(_SEEDS))
        for extent, what in ((None, "the tie-break for a"), ({"b": 1}, "extent")):
            metric = IntegerMetric(("a", "b"), rows)
            with (
                self.subTest(what=what),
                patch("ic.ledare.layout.routing.metric.milp", wraps=milp) as solve,
            ):
                solve.side_effect = [DEFAULT, *verdicts]
                with self.assertRaisesRegex(LayoutError, what) as caught:
                    metric.solve({"b": 1}, extent)
                self.assertNotIsInstance(caught.exception, ConstraintError)
                self.assertIn("with each of its seeds tried", str(caught.exception))
            # Called infeasible at its own seed but not at the first other,
            # the solve goes on.
            metric = IntegerMetric(("a", "b"), rows)
            with (
                self.subTest(what=what, seeds=True),
                patch("ic.ledare.layout.routing.metric.milp", wraps=milp) as solve,
            ):
                solve.side_effect = [DEFAULT, wrong, wrong, DEFAULT, DEFAULT, DEFAULT]
                self.assertEqual(metric.solve({"b": 1}, extent), {"a": 0, "b": 0})
                seeds = [
                    call.kwargs["options"].get("random_seed")
                    for call in solve.call_args_list
                ]
                self.assertEqual(seeds[:4], [None, None, None, _SEEDS[0]])
        constraints = Constraints(1)
        constraints.add("$zero", "a", 0, "a at least zero")
        constraints.add("a", "b", 1, "b after a")
        constraints.reflected("a", "b", 4, "a and b about two")
        constraints.solve()
        with (
            self.subTest(what="clearance query"),
            patch("ic.ledare.layout.routing.metric.milp", side_effect=[wrong, wrong]),
            self.assertRaisesRegex(LayoutError, "clearance query b - a") as caught,
        ):
            constraints.bound("a", "b")
        self.assertNotIsInstance(caught.exception, ConstraintError)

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

    def test_a_tie_in_the_objective_goes_to_the_smaller_cell(self) -> None:
        """A terminal t at 100, a via v beside it, its escape running out to
        v, and a pin from v back past t to the left edge (or, mirrored, the
        right), 20 long at least. The edge is at most 90, where the rest of
        the cell ends. While the pin's length sets the edge (v from 101 to
        111), moving v out lengthens the escape as much as it moves the edge
        in: the wire length ties. The extent takes the smaller cell, the
        edge at 90, on both sides; the tie-break alone takes each edge's
        least, which is the larger cell on the left."""
        for side, s in (("$left", 1), ("$right", -1)):
            rows = [
                Row((("$zero", 1),), 0, 0, "origin"),
                Row((("t", s), ("$zero", -s)), 100, 100, "terminal"),
                Row((("v", s), ("t", -s)), 1, None, "escape"),
                Row((("v", s), ("b", -s)), 20, None, "pin's minimum area"),
                Row(((side, s), ("b", -s)), -1, -1, "pin's end"),
                Row((("$zero", s), (side, -s)), -90, None, "rest of the cell"),
            ]
            names = ("$zero", side, "b", "t", "v")
            objective = {"v": s, "t": -s, side: -s}
            alone = (80, 101) if side == "$left" else (90, 111)
            for extent, (edge, via) in (({side: -s}, (90, 111)), (None, alone)):
                with self.subTest(side=side, extent=bool(extent)):
                    values = IntegerMetric(names, rows).solve(objective, extent)
                    self.assertEqual((s * values[side], s * values["v"]), (edge, via))

    def test_a_variable_that_an_equality_adds_up_to_nothing_isnt_fixed_by_it(
        self,
    ) -> None:
        # The wire length keeps a node between two collinear segments at 0:
        # -a + 0 z + b = 10 leaves z free whatever a and b are.
        rows = [Row((("a", -1), ("z", 0), ("b", 1)), 10, 10, "wire length")]
        settled = _Settled(rows, [])
        settled.fix("a")
        settled.fix("b")
        self.assertFalse(settled.fixes("z"))

    def test_a_report_shows_rows_of_binaries_that_arent_options_whole(
        self,
    ) -> None:
        # A choice's option shows the relation that it states there; a row
        # of other binaries shows both bounds, each binary a term, as a
        # length where its bounds are, as it is in a row of another unit,
        # and a row of binaries alone as a count.
        rows_and_texts = (
            (
                Row((("x", 1), (f"{CHOICE}k.1", -10)), -6, None, "option"),
                "x >= 0.02 um (option 2)",
            ),
            (
                Row((("p", 1), (f"{BINARY}0.1.2", -4)), 0, None, "place"),
                f"p - 0.02 um {BINARY}0.1.2 >= 0 um",
            ),
            (
                Row(
                    (("p", 1), ("q", -1), (f"{BINARY}b", 21)),
                    -85,
                    -69,
                    "shares",
                    unit="in 0.16 um2",
                ),
                f"-85 <= p - q + 21 {BINARY}b <= -69 (in 0.16 um2)",
            ),
            (
                Row(((f"{BINARY}a", 1), (f"{BINARY}b", 1)), 1, 1, "one"),
                f"{BINARY}a + {BINARY}b = 1",
            ),
        )
        for row, text in rows_and_texts:
            with self.subTest(row=row.reason):
                self.assertEqual(_relation(row, 0, 5), text)

    def test_variables_that_others_determine_are_fixed_with_them(self) -> None:
        # p and q, a place's binary and how far into it, follow from x and
        # r: fixed once both are, and not before; those of no coordinate
        # from the start.
        settled = _Settled([], [], [(("x", "r"), ("p", "q")), ((), ("s",))])
        self.assertTrue(settled.fixes("s"))
        settled.fix("x")
        self.assertFalse(settled.fixes("p"))
        settled.fix("r")
        self.assertTrue(settled.fixes("p") and settled.fixes("q"))

    def test_a_tie_break_is_given_what_its_fixed_coordinates_determine(
        self,
    ) -> None:
        # b, a binary that x decides (x >= 5 b, x <= 4 + 6 b), is no tie of
        # its own; once x's tie-break has fixed x, w's solve is given b, as
        # x stands, rather than solving it again.
        b = f"{BINARY}b"
        rows = [
            Row((("x", 1),), 0, 10, "x from 0 to 10"),
            Row((("x", 1), (b, -5)), 0, None, "x at least 5 where b"),
            Row((("x", -1), (b, 6)), -4, None, "x at most 4 elsewhere"),
            Row((("w", 1),), 0, None, "w at least 0"),
            Row((("z", 1),), 0, None, "z at least 0"),
        ]
        metric = IntegerMetric(
            ("w", "x", "z", b), rows, choices=[b], determined=[(("x",), (b,))]
        )
        with patch.object(
            IntegerMetric, "_optimize", autospec=True, wraps=IntegerMetric._optimize
        ) as optimize:
            values = metric.solve({"z": 1}, ties=["x", "w"])
        self.assertEqual((values["x"], values["w"], values[b]), (0, 0, 0))
        # The solves after the first: x's tie-break, then w's.
        given = [call.args[3] for call in optimize.call_args_list[1:]]
        self.assertEqual(len(given), 2)
        self.assertNotIn(b, given[0])
        self.assertEqual((given[1]["x"], given[1][b]), (0, 0))

    def test_a_tie_break_isnt_skipped_for_a_variable_that_the_wire_length_omits(
        self,
    ) -> None:
        # v0, v2 and v6 are 0 in the objective, so the wire length, once
        # the others are broken, leaves v0 anywhere from v7 + 4 to 50. Its
        # tie-break takes its least, 4, rather than where the solver's
        # point before it left it; without its lower bound, it has none.
        for bounded in (True, False):
            c = Constraints(1)
            for v in ("v1", "v2", "v7"):
                c.add("$zero", v, 0, f"{v} after the origin")
            if bounded:
                c.add("v7", "v0", 4, "v0 after v7")
            c.add("v6", "v5", 3, "v5 after v6")
            c.add("v6", "v3", -2, "v3 not far before v6")
            c.add("v7", "v4", 1, "v4 just after v7")
            c.add("v4", "v7", -1, "v4 just after v7")
            c.add("v1", "v6", 5, "v6 after v1")
            c.add("v0", "$zero", -50, "v0 before 50")
            c.reflected("v2", "v2", 0, "v2 on the axis")
            c.objective = {
                "v0": 0,
                "v1": 1,
                "v2": 0,
                "v3": 1,
                "v4": 1,
                "v5": 1,
                "v6": 0,
                "v7": -1,
            }
            c.ties = ["v5", "v1", "v3", "v7", "v6", "v2", "v0", "v4"]
            with self.subTest(bounded=bounded):
                if bounded:
                    self.assertEqual(c.solve()["v0"], 4)
                else:
                    with self.assertRaisesRegex(UnspecifiedGeometry, r"for \['v0'\]"):
                        c.solve()


if __name__ == "__main__":
    unittest.main()
