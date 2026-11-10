"""Unbounded clearance queries must not be confused with infeasible routing."""

import unittest
from itertools import chain, repeat
from pathlib import Path
from unittest.mock import DEFAULT, patch

import numpy as np
from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing import metric_cases_pb2
from ic.ledare.layout.routing.constraints import Constraints
from ic.ledare.layout.routing.metric import (
    BINARY,
    CHOICE,
    Conflict,
    ConstraintError,
    IntegerMetric,
    Room,
    Row,
    UnspecifiedGeometry,
    _highs,
    _relation,
    _Settled,
    _Verdict,
)

_SOLVER = "ic.ledare.layout.routing.metric._highs"


def _fixture() -> metric_cases_pb2.MetricCases:
    """The rows that versions of HiGHS got wrong (metric_cases.txtpb)."""
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation("_main/ic/ledare/layout/routing/metric_cases.txtpb")
    assert path is not None
    text = Path(path).read_text()
    return text_format.Parse(text, metric_cases_pb2.MetricCases())


def _case(
    case: metric_cases_pb2.MetricCase,
) -> tuple[IntegerMetric, str, dict[str, int]]:
    """The case's solve, the variable that it minimizes, and its point."""
    names = [
        f"{BINARY}{i:04d}" if i < case.binaries else f"v{i:04d}"
        for i in range(case.variables)
    ]
    rows = [
        Row(
            tuple(
                (names[j], k) for j, k in zip(r.variables, r.coefficients, strict=True)
            ),
            r.lower,
            r.upper if r.HasField("upper") else None,
            f"row {n}",
        )
        for n, r in enumerate(case.rows)
    ]
    point = dict(zip(names, case.point, strict=True))
    return IntegerMetric(names, rows), names[case.objective], point


class MadeTest(unittest.TestCase):
    def test_the_errors_made_from_a_conflict_keep_its_lowerings_constraints(
        self,
    ) -> None:
        """A failed lowering's constraints, which the loops read, stay on
        the errors made from its: located, noted, or led by what can't hold
        whatever the gaps."""
        row = Row((("p.y", 1),), 0, None, "order.p.q: p below q")
        conflict = Conflict((row,), 5, None, 10, "")
        made = (Constraints(5), 0, lambda constraints: ([], []))
        error = ConstraintError(
            "rows can't hold", conflict, Room(None, conflict=conflict)
        )
        error.made = made
        for copied in (
            error.located(str.upper),
            error.noted("a note"),
            error.whatever_the_gaps(),
        ):
            self.assertIsNot(copied, error)
            self.assertIs(copied.made, made)


class MetricTest(unittest.TestCase):
    def test_scheduling_delay_does_not_exhaust_cpu_budget(self) -> None:
        with (
            patch("ic.ledare.layout.routing.metric.monotonic") as wall,
            patch("ic.ledare.layout.routing.metric.process_time") as cpu,
            patch(_SOLVER, wraps=_highs) as solve,
        ):
            wall.return_value, cpu.return_value = 100, 10
            metric = IntegerMetric(("a",), [Row((("a", 1),), 0, None, "anchor")])
            wall.return_value, cpu.return_value = 200, 11
            self.assertEqual(metric.minimum({"a": 1}), 0)
            self.assertEqual(solve.call_args.kwargs["time_limit"], 59)

    def test_cpu_and_wall_budgets_each_stop_before_a_solver_call(self) -> None:
        for elapsed_wall, elapsed_cpu, reason in (
            (1, 61, "60 CPU-second"),
            (301, 1, "300 wall-second"),
        ):
            with (
                self.subTest(reason=reason),
                patch("ic.ledare.layout.routing.metric.monotonic") as wall,
                patch("ic.ledare.layout.routing.metric.process_time") as cpu,
                patch(_SOLVER) as solve,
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
            ambiguous = _Verdict("either")
            with patch(_SOLVER, wraps=_highs) as solve:
                solve.side_effect = [ambiguous, DEFAULT]
                if infeasible:
                    with self.assertRaises(ConstraintError):
                        metric.minimum({"a": 1})
                else:
                    self.assertIsNone(metric.minimum({"a": 1}))
                self.assertEqual(solve.call_count, 2)
                self.assertFalse(solve.call_args.kwargs["presolve"])
                self.assertLessEqual(solve.call_args.kwargs["time_limit"], 60)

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
        # An optimum without a bound that proves it is no verdict either:
        # HiGHS 1.8, started from a point, gave one where its presolve had
        # wrongly found the rows infeasible.
        unproven = _Verdict("optimal", np.array([5.0]), 5.0, proven=False)
        cases: tuple[tuple[_Verdict, str, int | None], ...] = (
            (_Verdict("infeasible"), "bounded", 0),
            (_Verdict("infeasible"), "contradictory", None),
            (_Verdict("unbounded"), "bounded", 0),
            (_Verdict("unbounded"), "unbounded", None),
            (unproven, "bounded", 0),
        )
        for wrong, kind, expected in cases:
            status = wrong.status if wrong.proven or wrong.x is None else "unproven"
            with (
                self.subTest(status=status, rows=kind),
                patch("ic.ledare.layout.routing.metric.monotonic", return_value=100),
                patch("ic.ledare.layout.routing.metric.process_time") as cpu,
                patch(_SOLVER, wraps=_highs) as solve,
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
                first, retry = (c.kwargs for c in solve.call_args_list[:2])
                self.assertEqual(first["time_limit"], 59)
                self.assertTrue(first["presolve"])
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
        wrong = _Verdict("infeasible")
        for extent, what in ((None, "the tie-break for a"), ({"b": 1}, "extent")):
            metric = IntegerMetric(("a", "b"), rows)
            with (
                self.subTest(what=what),
                patch(_SOLVER, wraps=_highs) as solve,
            ):
                # Called infeasible with presolve and without.
                solve.side_effect = [DEFAULT, wrong, wrong]
                with self.assertRaisesRegex(LayoutError, what) as caught:
                    metric.solve({"b": 1}, extent)
                self.assertNotIsInstance(caught.exception, ConstraintError)
                self.assertIn("a fault of the solver", str(caught.exception))
        constraints = Constraints(1)
        constraints.add("$zero", "a", 0, "a at least zero")
        constraints.add("a", "b", 1, "b after a")
        constraints.reflected("a", "b", 4, "a and b about two")
        constraints.solve()
        with (
            self.subTest(what="clearance query"),
            patch(_SOLVER, side_effect=[wrong, wrong]),
            self.assertRaisesRegex(LayoutError, "clearance query b - a") as caught,
        ):
            constraints.bound("a", "b")
        self.assertNotIsInstance(caught.exception, ConstraintError)

    def test_a_later_solve_starts_from_the_point_before_it(self) -> None:
        # The first solve has no point to start from; the extent's and each
        # tie-break's start from the point that the solve before found, on
        # the variables that they solve.
        rows = [
            Row((("a", 1),), 0, None, "a at least zero"),
            Row((("b", 1), ("a", -1)), 0, None, "b at least a"),
            Row((("c", 1), ("a", 1)), 4, 4, "a and c about two"),
        ]
        metric = IntegerMetric(("a", "b", "c"), rows)
        with patch(_SOLVER, wraps=_highs) as solve:
            values = metric.solve({"b": 1}, {"c": -1}, ties=("a",), rest=False)
        self.assertEqual(values, {"a": 0, "b": 0, "c": 4})
        starts = [call.kwargs["start"] for call in solve.call_args_list]
        self.assertIsNone(starts[0])
        self.assertTrue(all(start is not None for start in starts[1:]))
        self.assertGreater(len(starts), 1)

    def test_an_option_that_highs_refuses_is_an_error(self) -> None:
        # A version that renamed or dropped an option would otherwise solve
        # otherwise, without a word: output_flag is off.
        metric = IntegerMetric(("a",), [Row((("a", 1),), 0, None, "anchor")])
        options = (("output_flag", False), ("no_such_option", True))
        with (
            patch("ic.ledare.layout.routing.metric._OPTIONS", options),
            self.assertRaisesRegex(LayoutError, "refused the option no_such_option"),
        ):
            metric.minimum({"a": 1})

    def test_a_result_worse_than_its_start_is_refused(self) -> None:
        # The point that a solve after the first starts from meets its rows,
        # so its optimum is no larger; a larger one is the solver's fault.
        rows = [Row((("a", 1),), 0, 9, "a from zero to nine")]
        metric = IntegerMetric(("a",), rows)
        worse = _Verdict("optimal", np.array([7.0]), 7.0, proven=True)
        with (
            patch(_SOLVER, return_value=worse),
            self.assertRaisesRegex(LayoutError, "worse than the point"),
        ):
            metric._optimize({"a": 1}, start={"a": 3})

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
            ambiguous = _Verdict("either")
            with patch(_SOLVER, wraps=_highs) as solve:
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
                broken = _Verdict("optimal", np.array(x), 0.0, proven=True)
                with (
                    patch(_SOLVER, return_value=broken),
                    self.assertRaisesRegex(LayoutError, f"invalid geometry: {reason}"),
                ):
                    fixed = (Row((("b", 1),), 1, 1, "tie-break"),)
                    metric._optimize({"a": 1}, fixed)

    def test_rows_that_highs_1_8_called_infeasible_are_solved_with_presolve(
        self,
    ) -> None:
        """Tie-breaks of the folded cascode that HiGHS 1.8.0 called
        infeasible, though the point before each met its rows: by its
        presolve and without it, at its own seed (!324's head), which the
        seeds that metric.py tried then got round; and by its presolve
        alone, which a solve again without it got round in 2 to 2.7 s each,
        where the rest took milliseconds (!325's head). Each is solved by
        one solve with presolve, from nothing and from the point."""
        cases = _fixture().cases
        self.assertEqual(len(cases), 3)
        for case in cases:
            metric, objective, point = _case(case)
            for start in (None, point):
                with (
                    self.subTest(why=case.why[:40], start=start is not None),
                    patch(_SOLVER, wraps=_highs) as solve,
                ):
                    values = metric._optimize({objective: 1}, start=start)
                    assert values is not None
                    self.assertEqual(values[objective], case.least)
                    self.assertEqual(solve.call_count, 1)
                    self.assertTrue(solve.call_args.kwargs["presolve"])

    def test_a_rooms_solve_finds_the_least_that_a_known_point_holds(
        self,
    ) -> None:
        """First solves of the room between the rows (Constraints.lowest)
        at which HiGHS 1.12.0, 1.13.1, 1.14.0 and 1.15.1, with presolve,
        call a point optimal, with a bound that proves it, that is worse
        than the case's point, which meets every row: solved as lowest
        solves them, those versions return the worse point, which no check
        refuses (the bound proves it, and a first solve has no start), so
        the room's rows would stand elsewhere; in the draws' solves,
        replayed on those versions, the rooms differ (no layout was drawn
        on them). Narrowed, the rows are differences alone, which longest
        paths solve; in the room they came from, reflections joined them,
        and the narrowing kept the fault without them."""
        worse = _fixture().worse
        self.assertEqual(len(worse), 2)
        for case in worse:
            metric, objective, point = _case(case)
            with self.subTest(why=case.why[:48]):
                for row in metric.rows:
                    value = row.value(point)
                    self.assertTrue(
                        row.lower <= value
                        and (row.upper is None or value <= row.upper),
                        f"the case's point breaks {row.reason}",
                    )
                self.assertEqual(point[objective], case.least)
                values = metric.solve({objective: 1}, rest=False)
                self.assertEqual(
                    values[objective],
                    case.least,
                    f"the solver called {values[objective]} optimal, where the "
                    f"case's point, which meets every row, holds {case.least}: a "
                    "fault of HiGHS, as of 1.12.0 to 1.15.1",
                )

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

    def test_a_lower_bound_is_the_longest_path_of_differences_from_fixed_ones(
        self,
    ) -> None:
        # x >= y + 2 >= $zero + 3 bounds x through y, which isn't fixed; a
        # row from -10 to 2 of v - u bounds u by v; and once y is fixed, at
        # 5, x's bound is from it.
        rows = [
            Row((("$zero", 1),), 0, 0, "origin"),
            Row((("y", 1), ("$zero", -1)), 1, None, "y past the origin"),
            Row((("x", 1), ("y", -1)), 2, None, "x past y"),
            Row((("v", 1), ("u", -1)), -10, 2, "u near v"),
            Row((("v", 1), ("$zero", -1)), 9, 9, "v at nine"),
        ]
        values = {"$zero": 0, "y": 5, "x": 8, "u": 7, "v": 9}
        settled = _Settled(rows, [])
        self.assertEqual(settled.least("x", values), 3)
        self.assertEqual(settled.least("u", values), 7)
        self.assertIsNone(settled.least("v", values))
        settled.fix("y")
        self.assertEqual(settled.least("x", values), 7)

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
