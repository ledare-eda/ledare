"""The metric solve: its verdicts and their faults, its tie-breaks, and the
rows that versions of HiGHS got wrong."""

import unittest
from collections.abc import Callable
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import numpy as np
from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.lowering import _cpsat, metric_cases_pb2
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.least_gaps import across_rows
from ic.ledare.layout.routing.lowering.metric import (
    BINARY,
    BUDGET,
    CHOICE,
    Conflict,
    ConstraintError,
    IntegerMetric,
    Room,
    RoomUnfound,
    Row,
    Unanchored,
    UnspecifiedGeometry,
    _Arrays,
    _relation,
)
from ic.ledare.layout.routing.lowering.results import Band, Crossing
from ic.ledare.layout.routing.orders import SpatialOrder

_MINIMIZE = "ic.ledare.layout.routing.lowering.metric._cpsat.minimize"
_SOLVE = "ic.ledare.layout.routing.lowering.metric._cpsat.solve"


def _fixture() -> metric_cases_pb2.MetricCases:
    """The rows that versions of HiGHS got wrong (metric_cases.txtpb), which
    any solver must get right."""
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation("_main/ic/ledare/layout/routing/lowering/metric_cases.txtpb")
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


class CarriedTest(unittest.TestCase):
    def test_the_errors_made_from_a_conflict_keep_what_its_room_reads(
        self,
    ) -> None:
        """What the room's request reads of a failed lowering, the orders
        that it stated and the crossings that its discovery found
        (`passes.room_of`), stays on the errors made from its: located,
        noted, or led by what can't hold whatever the gaps."""
        row = Row((("p.y", 1),), 0, None, "order.p.q: p below q")
        conflict = Conflict((row,), 5, None, 10, "")
        error = ConstraintError.of(conflict, Room(None, conflict=conflict))
        error.orders = (SpatialOrder("left_to_right", ("p", "q")),)
        error.crossings = frozenset(
            {Crossing("p", "m2", Band("off", "$row.p", 0, 10, "$zero"))}
        )
        for copied in (
            error.located(str.upper),
            error.noted("a note"),
            error.whatever_the_gaps(),
        ):
            self.assertIsNot(copied, error)
            self.assertIs(copied.orders, error.orders)
            self.assertIs(copied.crossings, error.crossings)


class UnfoundTest(unittest.TestCase):
    def test_a_room_that_couldnt_be_found_is_said_where_it_says_why(self) -> None:
        # The room's function raises RoomUnfound: with why, the error says
        # so after its conflict; with nothing, it says its conflict alone,
        # as an error with no room does.
        row = Row((("p.y", 1),), 0, None, "order.p.q: p below q")
        conflict = Conflict((row,), 5, None, 10, "")
        said = conflict.describe()

        def unfound(why: str) -> Callable[[], Room | None]:
            def find() -> Room | None:
                raise RoomUnfound(why)

            return find

        self.assertEqual(str(ConstraintError.of(conflict, unfound(""))), said)
        self.assertEqual(
            str(ConstraintError.of(conflict, unfound("no rows"))),
            f"{said}\nThe room between the rows that they need couldn't be found: "
            "no rows",
        )


class MetricTest(unittest.TestCase):
    def test_a_query_that_nothing_else_bounds_has_the_boxs_minimum(self) -> None:
        # Free coordinates stand within the box (cpsat.h), and a minimum is
        # over it, which bounds every drawing, as each lies in the box: one
        # that nothing else bounds is at the box's edge.
        metric = IntegerMetric(("a", "b"), [Row((("a", -1),), 0, None, "a <= 0")])
        self.assertEqual(metric.minimum({"a": 1}), -_cpsat.BOX)
        self.assertEqual(metric.minimum({"a": 1, "b": -1}), -2 * _cpsat.BOX)
        self.assertEqual(metric.minimum({"a": -1}), 0)

    def test_an_unanchored_error_gives_each_variable_as_a_point_and_an_axis(
        self,
    ) -> None:
        # A point's coordinate as the point, its name dotted as it may be,
        # and its axis, by its suffix, a free centre's among them; another
        # variable whole and with no axis: the lowering's own, its name begun
        # with $, the offset of a row named x as of a row named otherwise,
        # or one with nothing before its suffix.
        error = Unanchored(
            ["v.y", "end.C27.load+2.x", "$centre.pair.x", "$row.x", "$row.upper", "y"]
        )
        self.assertEqual(
            error.points,
            (
                ("$centre.pair", "x"),
                ("$row.upper", ""),
                ("$row.x", ""),
                ("end.C27.load+2", "x"),
                ("v", "y"),
                ("y", ""),
            ),
        )

    def test_a_row_gives_each_term_s_axis_and_edge(self) -> None:
        # Of each term, by its place: a point's coordinate's axis, a free
        # centre's among them; none for the lowering's other variables, a
        # row named x or y as any, a choice's binary and the origin; and
        # the cell's edge that a variable is.
        row = Row(
            (
                ("p.y", 1),
                ("$row.x", 1),
                ("$top", -1),
                ("$centre.c.x", 1),
                ("$choice.z.1", 5),
                ("$left", 1),
                ("$zero", 1),
            ),
            0,
            None,
            "a row of every kind of term",
        )
        self.assertEqual(row.axes, ("y", "", "", "x", "", "", ""))
        self.assertEqual(row.edges, ("", "", "top", "", "", "left", ""))

    def test_a_conflict_relates_across_the_rows_by_its_terms_axes(self) -> None:
        # A y, or the cell's top or bottom, relates across the rows; where
        # frames stand side by side, an x or the cell's left or right too.
        # A row's offset doesn't, whatever the row's name: a row named y is
        # no coordinate, which its name once read as.
        def conflict(*names: str) -> Conflict:
            row = Row(tuple((n, 1) for n in names), 0, None, "")
            return Conflict((row,), 5, None, 10, "")

        for names, framed, expected in (
            (("p.y",), False, True),
            (("$bottom",), False, True),
            (("p.x",), False, False),
            (("p.x",), True, True),
            (("$right",), False, False),
            (("$right",), True, True),
            (("$row.y",), False, False),
            (("$row.x",), True, False),
            (("$frame.y", "$row.upper"), True, False),
        ):
            with self.subTest(names=names, framed=framed):
                self.assertEqual(across_rows(conflict(*names), framed), expected)

    def test_a_query_bound_by_the_box_through_another_column(self) -> None:
        # x - t = 50000, y = 75000 t: the box on y bounds x's minimum at
        # 21367, which holds for every point that a solve gives, all in the
        # box; a solve whose level the box binds so is unanchored, naming y.
        rows = [
            Row((("x", 1), ("t", -1)), 50000, 50000, "x past t"),
            Row((("y", 1), ("t", -75000)), 0, 0, "y with t"),
        ]
        metric = IntegerMetric(("t", "x", "y"), rows)
        self.assertEqual(metric.minimum({"x": 1}), 21367)
        with self.assertRaisesRegex(Unanchored, r"\['y'\]"):
            metric.solve({"x": 1})
        # A solve that leaves y anywhere finds x at 21367 too, but no point
        # within half the box holds x there: the box decides it. One holds
        # x where t is 0, at 50000.
        self.assertEqual(metric.solve({"x": 1}, ties=["x"], rest=False)["x"], 21367)
        self.assertFalse(metric.anchored({"x": 21367}))
        self.assertTrue(metric.anchored({"x": 50000}))
        self.assertFalse(metric.anchored({"x": _cpsat.BOX // 2 + 1}))
        x = IntegerMetric(("x",), [Row((("x", 1),), -20000, -20000, "x")])
        self.assertEqual(x.minimum({"x": 75000}), -1_500_000_000)

    def test_an_infeasible_query_is_a_constraint_error(self) -> None:
        rows = [
            Row((("a", 1),), 0, None, "a at least zero"),
            Row((("a", -1),), 1, None, "a at most minus one"),
        ]
        with self.assertRaises(ConstraintError):
            IntegerMetric(("a",), rows).minimum({"a": 1})

    def test_the_budget_stops_before_a_solve(self) -> None:
        # The budget is CP-SAT's deterministic time, the same on every
        # machine, whatever the load.
        metric = IntegerMetric(("a",), [Row((("a", 1),), 0, None, "anchor")])
        self.assertEqual(metric.minimum({"a": 1}), 0)
        self.assertGreater(metric.work, 0)
        metric.work = BUDGET
        with self.assertRaisesRegex(LayoutError, f"budget of {BUDGET:g} of CP-SAT's"):
            metric.minimum({"a": 2})
        with self.assertRaisesRegex(LayoutError, "budget"):
            metric.solve({"a": 1})

    def test_a_solve_that_reaches_its_work_limit_proves_nothing(self) -> None:
        stopped = SimpleNamespace(
            outcome=_cpsat.Outcome.WORK_LIMIT, level=1, work=10.0, solves=2
        )
        metric = IntegerMetric(("a", "b"), [Row((("a", 1),), 0, None, "a >= 0")])
        with (
            patch(_SOLVE, return_value=("", stopped)),
            self.assertRaisesRegex(
                LayoutError, "the tie-break for a reached its work limit"
            ) as caught,
        ):
            metric.solve({"b": 1})
        self.assertNotIsInstance(caught.exception, ConstraintError)

    def test_a_later_solve_called_infeasible_is_the_solvers_fault(self) -> None:
        # The point before the extent's solve and each tie-break meets all of
        # its rows, and the chosen point all of a clearance query's, so an
        # infeasible verdict there says nothing about the geometry.
        rows = [
            Row((("a", 1),), 0, None, "a at least zero"),
            Row((("b", 1), ("a", -1)), 0, None, "b at least a"),
        ]
        for extent, level, what in (
            (None, 1, "the tie-break for a"),
            ({"b": 1}, 1, "the cell's extent"),
        ):
            metric = IntegerMetric(("a", "b"), rows)
            wrong = SimpleNamespace(
                outcome=_cpsat.Outcome.INFEASIBLE, level=level, work=0.0, solves=2
            )
            with (
                self.subTest(what=what),
                patch(_SOLVE, return_value=("", wrong)),
                self.assertRaisesRegex(LayoutError, what) as caught,
            ):
                metric.solve({"b": 1}, extent)
            self.assertNotIsInstance(caught.exception, ConstraintError)
            self.assertIn("a fault of the solver", str(caught.exception))
        constraints = Constraints(1)
        constraints.add("$zero", "a", 0, "a at least zero")
        constraints.add("a", "b", 1, "b after a")
        constraints.reflected("a", "b", 4, "a and b about two")
        constraints.solve()
        infeasible = SimpleNamespace(outcome=_cpsat.Outcome.INFEASIBLE, work=0.0)
        with (
            self.subTest(what="clearance query"),
            patch(_MINIMIZE, return_value=("", infeasible)),
            self.assertRaisesRegex(LayoutError, "clearance query b - a") as caught,
        ):
            constraints.bound("a", "b")
        self.assertNotIsInstance(caught.exception, ConstraintError)

    def test_a_result_that_breaks_a_row_is_refused(self) -> None:
        # Ledare checks the solver's point in exact integers itself, apart
        # from the solver's own check.
        rows = [
            Row((("a", 1),), 0, None, "a at least zero"),
            Row((("a", 1), ("b", -1)), 0, 2, "b within two of a"),
        ]
        for x, reason in (((-1, -1), "a at least zero"), ((5, 1), "b within two")):
            broken = SimpleNamespace(
                outcome=_cpsat.Outcome.OPTIMAL,
                objective=x[0],
                point=np.array(x, dtype=np.int64),
                work=0.0,
            )
            with (
                self.subTest(x=x),
                patch(_MINIMIZE, return_value=("", broken)),
                self.assertRaisesRegex(LayoutError, f"invalid geometry: {reason}"),
            ):
                IntegerMetric(("a", "b"), rows).minimum({"a": 1})

    def test_a_failure_of_the_solver_is_its_fault(self) -> None:
        metric = IntegerMetric(("a",), [Row((("a", 1),), 0, None, "anchor")])
        with (
            patch(_MINIMIZE, return_value=("CP-SAT's optimum breaks a row", None)),
            self.assertRaisesRegex(LayoutError, "optimum breaks a row: a fault"),
        ):
            metric.minimum({"a": 1})

    def test_rows_that_highs_1_8_called_infeasible_are_solved(self) -> None:
        """Tie-breaks of the folded cascode that HiGHS 1.8.0 called
        infeasible, though the point before each met its rows (!324's and
        !325's heads): solved from nothing and from the point."""
        cases = _fixture().cases
        self.assertEqual(len(cases), 3)
        for case in cases:
            metric, objective, point = _case(case)
            with self.subTest(why=case.why[:40]):
                self.assertEqual(metric.minimum({objective: 1}), case.least)
                start = np.array([point[n] for n in metric.names], dtype=np.int64)
                error, solution = _cpsat.minimize(
                    *_Arrays.of(metric.rows, metric.names).rows(),
                    np.array([metric.names.index(objective)], dtype=np.int32),
                    np.array([1], dtype=np.int64),
                    start,
                    BUDGET,
                )
                self.assertEqual(error, "")
                self.assertEqual(solution.objective, case.least)

    def test_a_rooms_solve_finds_the_least_that_a_known_point_holds(
        self,
    ) -> None:
        """First solves of the room between the rows (Constraints.lowest)
        at which HiGHS 1.12.0, 1.13.1, 1.14.0 and 1.15.1, with presolve,
        called a point optimal, with a bound that proves it, that is worse
        than the case's point, which meets every row: no check refuses such
        a point, as a first solve has no start, so the room's rows would
        stand elsewhere."""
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
                self.assertEqual(values[objective], case.least)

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
        # -a + 0 z + b = 10 leaves z free whatever a and b are, so its
        # tie-break takes its least.
        rows = [
            Row((("a", 1),), 0, None, "a at least zero"),
            Row((("a", -1), ("z", 0), ("b", 1)), 10, 10, "wire length"),
            Row((("z", 1),), 3, 100, "z from 3 to 100"),
        ]
        values = IntegerMetric(("a", "b", "z"), rows).solve({"a": 1}, ties=["a"])
        self.assertEqual(values, {"a": 0, "b": 10, "z": 3})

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

    def test_a_tie_that_a_path_of_differences_settles_takes_no_solve(
        self,
    ) -> None:
        # y >= $zero + 1 and x >= y + 2, and the objective's least, x + y =
        # 4, holds both at their least: y's tie stands at the bound that its
        # path from the origin gives, and the equality then fixes x, so the
        # first solve is the only one.
        rows = [
            Row((("$zero", 1),), 0, 0, "origin"),
            Row((("y", 1), ("$zero", -1)), 1, None, "y past the origin"),
            Row((("x", 1), ("y", -1)), 2, None, "x past y"),
        ]
        metric = IntegerMetric(("$zero", "x", "y"), rows)
        values = metric.solve({"x": 1, "y": 1}, ties=["y", "x"])
        self.assertEqual(values, {"$zero": 0, "x": 3, "y": 1})
        self.assertEqual(metric.solves, 1)

    def test_a_tie_break_is_given_what_its_fixed_coordinates_determine(
        self,
    ) -> None:
        # b, a binary that x decides (x >= 5 b, x <= 4 + 6 b), is no tie of
        # its own; once x's tie-break has fixed x, b is fixed with it, and
        # w's solve is the last: z, the objective's alone, is fixed by its
        # optimum. So three solves: the first, x's and w's.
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
        values = metric.solve({"z": 1}, ties=["x", "w"])
        self.assertEqual((values["x"], values["w"], values[b]), (0, 0, 0))
        self.assertEqual(metric.solves, 3)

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
