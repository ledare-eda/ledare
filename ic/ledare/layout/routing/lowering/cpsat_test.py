"""The metric solve's native solver (cpsat.h) through its binding: its
optima, verdicts and work, its levels and their tie-breaks, and its
narrowing of a conflict."""

import ast
import os
import resource
import unittest
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import cast

import numpy as np
from python.runfiles import runfiles

from ic.ledare.layout.routing.lowering import _cpsat

_Rows = tuple[
    np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray
]

# A row: its terms, (column, coefficient), and its bounds, None for none.
_Row = tuple[Sequence[tuple[int, int]], int | None, int | None]


def _rows(rows: Sequence[_Row], columns: int, binaries: int = 0) -> _Rows:
    """``rows`` over ``columns`` columns, the last ``binaries`` of them from 0
    to 1, the rest free."""
    starts = np.cumsum([0, *(len(terms) for terms, _, _ in rows)]).astype(np.int64)
    lower = [_cpsat.NO_LOWER if lo is None else lo for _, lo, _ in rows]
    upper = [_cpsat.NO_UPPER if hi is None else hi for _, _, hi in rows]
    binary = np.arange(columns) >= columns - binaries
    return (
        starts,
        np.array([c for terms, _, _ in rows for c, _ in terms], dtype=np.int32),
        np.array([k for terms, _, _ in rows for _, k in terms], dtype=np.int64),
        np.array(lower, dtype=np.int64),
        np.array(upper, dtype=np.int64),
        np.where(binary, 0, _cpsat.NO_LOWER).astype(np.int64),
        np.where(binary, 1, _cpsat.NO_UPPER).astype(np.int64),
    )


def _minimize(
    rows: _Rows, objective: dict[int, int], hint: Sequence[int] = (), budget: float = 20
) -> tuple[str, _cpsat.Solution]:
    return _cpsat.minimize(
        *rows,
        np.array(list(objective), dtype=np.int32),
        np.array(list(objective.values()), dtype=np.int64),
        np.array(hint, dtype=np.int64),
        budget,
    )


def _groups(groups: Sequence[Sequence[int]]) -> tuple[np.ndarray, np.ndarray]:
    starts = np.cumsum([0, *(len(g) for g in groups)]).astype(np.int64)
    return starts, np.array([v for g in groups for v in g], dtype=np.int32)


def _solve(
    rows: _Rows,
    leads: Sequence[dict[int, int]],
    ties: Sequence[int],
    determined: Sequence[tuple[Sequence[int], Sequence[int]]] = (),
    budget: float = 20,
) -> tuple[str, _cpsat.Solved]:
    return _cpsat.solve(
        *rows,
        np.cumsum([0, *(len(lead) for lead in leads)]).astype(np.int64),
        np.array([c for lead in leads for c in lead], dtype=np.int32),
        np.array([k for lead in leads for k in lead.values()], dtype=np.int64),
        np.array(ties, dtype=np.int32),
        *_groups([b for b, _ in determined]),
        *_groups([a for _, a in determined]),
        budget,
    )


def _bounded(call: Callable[[], tuple[str, str, float]]) -> tuple[str, str, float]:
    """``call()``'s error, outcome's name and work, run in a child process
    whose address space may grow by a gibibyte at most, or to the hard limit
    that it inherits where that is less: a solve that runs away fails there,
    as ("MemoryError", "", 0.0), rather than taking the machine's memory. A
    child that can't set its limit, raises or ends without an answer fails
    the test saying so."""
    read, write = os.pipe()
    pid = os.fork()
    if pid == 0:
        # The child never returns into the test: whatever happens, it writes
        # its answer and exits.
        answer: tuple[str, object] = ("ended", "")
        try:
            os.close(read)
            try:
                with open("/proc/self/statm") as statm:
                    pages = int(statm.read().split()[0])
                most = pages * os.sysconf("SC_PAGE_SIZE") + (1 << 30)
                _, hard = resource.getrlimit(resource.RLIMIT_AS)
                if hard != resource.RLIM_INFINITY:
                    most = min(most, hard)
                resource.setrlimit(resource.RLIMIT_AS, (most, most))
            except (OSError, ValueError) as error:
                answer = ("couldn't set its limit", f"{type(error).__name__}: {error}")
            else:
                try:
                    answer = ("solved", call())
                except MemoryError:
                    answer = ("solved", ("MemoryError", "", 0.0))
        except BaseException as error:
            answer = ("raised", f"{type(error).__name__}: {error}")
        finally:
            os.write(write, repr(answer).encode())
            os._exit(0)
    os.close(write)
    with os.fdopen(read) as pipe:
        text = pipe.read()
    _, status = os.waitpid(pid, 0)
    if not text:
        raise AssertionError(f"the child ended without an answer, status {status}")
    kind, value = ast.literal_eval(text)
    if kind != "solved":
        raise AssertionError(f"the child {kind}: {value}")
    return cast(tuple[str, str, float], value)


# x - y >= 1 and y - x >= 1, over two free columns.
_APART = _rows([([(0, 1), (1, -1)], 1, None), ([(0, -1), (1, 1)], 1, None)], 2)


class MinimizeTest(unittest.TestCase):
    def test_an_optimum_and_its_point(self) -> None:
        # x >= 3, y >= x + 2: x + y is least at 3 and 5.
        rows = _rows([([(0, 1)], 3, None), ([(1, 1), (0, -1)], 2, None)], 2)
        error, solution = _minimize(rows, {0: 1, 1: 1})
        self.assertEqual(error, "")
        self.assertEqual(solution.outcome, _cpsat.Outcome.OPTIMAL)
        self.assertEqual(solution.objective, 8)
        self.assertEqual(solution.point.tolist(), [3, 5])
        self.assertGreater(solution.work, 0)

    def test_a_minimum_that_nothing_else_bounds_is_the_boxs(self) -> None:
        # Every solve ranges over the box, so its minimum bounds every point
        # that a solve gives: x <= 0 alone leaves x at the box's bottom.
        rows = _rows([([(0, 1)], None, 0)], 1)
        error, solution = _minimize(rows, {0: 1})
        self.assertEqual((error, solution.outcome), ("", _cpsat.Outcome.OPTIMAL))
        self.assertEqual(solution.objective, -_cpsat.BOX)

    def test_a_box_on_an_auxiliary_column_bounds_the_minimum(self) -> None:
        # x - t = 50000 and y = 75000 t: over the box, y's bounds hold t to
        # 28633 at most, so x's minimum is 21367, which bounds every point
        # in the box, though without the box x has none. A level that the
        # box binds so puts y beyond half the box: nothing anchors it.
        rows = _rows(
            [([(0, 1), (1, -1)], 50000, 50000), ([(2, 1), (1, -75000)], 0, 0)], 3
        )
        error, solution = _minimize(rows, {0: 1})
        self.assertEqual((error, solution.outcome), ("", _cpsat.Outcome.OPTIMAL))
        self.assertEqual(solution.objective, 21367)
        error, solved = _solve(rows, [{0: 1}], [0, 1, 2])
        self.assertEqual(error, "")
        self.assertEqual(solved.outcome, _cpsat.Outcome.UNANCHORED)
        self.assertLess(solved.point[2], -_cpsat.BOX // 2)

    def test_a_minimum_below_half_the_box_is_a_minimum(self) -> None:
        # x = -20000: 75000 x's minimum, -1,500,000,000, lies beyond half the
        # box, but no column does.
        rows = _rows([([(0, 1)], -20000, -20000)], 1)
        error, solution = _minimize(rows, {0: 75000})
        self.assertEqual((error, solution.outcome), ("", _cpsat.Outcome.OPTIMAL))
        self.assertEqual(solution.objective, -1_500_000_000)

    def test_an_optimum_counts_only_where_the_bound_proves_it_exactly(self) -> None:
        # x = 2^28 and y from 0 to 1, minimizing 2^28 x + y from (2^28, 1):
        # 2^56 + 1 and 2^56 are one double, and CP-SAT's default absolute gap
        # let it stop at the hint.
        rows = _rows([([(0, 1)], 2**28, 2**28), ([(1, 1)], 0, 1)], 2)
        objective = {0: 2**28, 1: 1}
        error, solution = _minimize(rows, objective, (2**28, 1))
        self.assertEqual((error, solution.outcome), ("", _cpsat.Outcome.OPTIMAL))
        self.assertEqual(solution.objective, 2**56)
        # A solve's second level, from the first's point.
        error, solved = _solve(rows, [{1: -1}, objective], [])
        self.assertEqual(error, "")
        self.assertEqual(solved.outcome, _cpsat.Outcome.OPTIMAL)
        error, solved = _solve(rows, [{0: 1}, objective], [])
        self.assertEqual(error, "")
        self.assertEqual(solved.optima.tolist(), [2**28, 2**56])
        self.assertEqual(solved.point.tolist(), [2**28, 0])

    def test_rows_that_cant_hold_are_infeasible(self) -> None:
        error, solution = _minimize(_APART, {0: 1})
        self.assertEqual((error, solution.outcome), ("", _cpsat.Outcome.INFEASIBLE))

    def test_a_row_without_terms_that_cant_hold_is_infeasible(self) -> None:
        # 0 >= 1: a row whose terms add up to nothing, as a lowering's row
        # that the origin left without variables.
        rows = _rows([([(0, 1)], 0, None), ([], 1, None)], 1)
        error, solution = _minimize(rows, {0: 1})
        self.assertEqual((error, solution.outcome), ("", _cpsat.Outcome.INFEASIBLE))
        error, solved = _solve(rows, [{0: 1}], [0])
        self.assertEqual((error, solved.outcome), ("", _cpsat.Outcome.INFEASIBLE))

    def test_a_budget_that_is_gone_solves_nothing(self) -> None:
        error, solution = _minimize(_APART, {0: 1}, budget=0)
        self.assertEqual((error, solution.outcome), ("", _cpsat.Outcome.BUDGET))
        self.assertEqual(solution.work, 0)

    def test_a_hint_gives_the_same_optimum(self) -> None:
        rows = _rows([([(0, 1)], 3, 10), ([(1, 1), (0, -1)], 2, None)], 2)
        for hint in ((), (10, 20), (3, 5)):
            with self.subTest(hint=hint):
                _, solution = _minimize(rows, {1: 1}, hint)
                self.assertEqual(solution.objective, 5)

    def test_arrays_that_disagree_are_refused(self) -> None:
        starts, columns, coefficients, lower, upper, cl, cu = _APART
        error, _ = _cpsat.minimize(
            starts,
            columns,
            coefficients,
            lower[:1],
            upper,
            cl,
            cu,
            np.zeros(0, dtype=np.int32),
            np.zeros(0, dtype=np.int64),
            np.zeros(0, dtype=np.int64),
            20,
        )
        self.assertIn("different numbers of rows", error)
        error, _ = _minimize(_APART, {5: 1})
        self.assertIn("has no column 5", error)

    def test_a_row_that_could_overflow_at_the_box_is_refused(self) -> None:
        rows = _rows([([(0, 2**40)], 0, None)], 1)
        error, _ = _minimize(rows, {0: 1})
        self.assertIn("overflow", error)

    def test_a_model_whose_search_climbed_a_domain_solves_at_once(self) -> None:
        # x0 - x1 >= 118 and x0 + x1 = 0 among five free columns: without
        # presolve, CP-SAT's search tried x0's values from the box's bottom
        # one conflict at a time, which its deterministic time hardly
        # counted (third_party/ortools/README.md); presolve's affine
        # relations solve it at once, as a solve and as a narrowing's.
        rows = _rows([([(0, 1), (1, -1)], 118, None), ([(1, 1), (0, 1)], 0, 0)], 5)
        error, solution = _minimize(rows, {})
        self.assertEqual((error, solution.outcome), ("", _cpsat.Outcome.OPTIMAL))
        self.assertLess(solution.work, 0.01)
        error, conflict = _cpsat.narrow(*rows, 20)
        self.assertEqual((error, conflict.outcome), ("", _cpsat.Outcome.OPTIMAL))
        self.assertLess(conflict.work, 0.01)

    def test_rows_whose_propagation_creeps_across_the_box_are_infeasible(
        self,
    ) -> None:
        # x >= y, y >= z + 2 and x + y = 2z add up to 0 >= 4, and raise each
        # other's lower bounds by 2 a round: CP-SAT's level-zero propagation
        # crept across the box, keeping a reason for each bound, until it ran
        # out of memory (third_party/ortools/README.md).
        rows = _rows(
            [
                ([(0, 1), (1, -1)], 0, None),
                ([(1, 1), (2, -1)], 2, None),
                ([(0, 1), (1, 1), (2, -2)], 0, 0),
            ],
            3,
        )

        def minimized() -> tuple[str, str, float]:
            error, solution = _minimize(rows, {})
            return error, solution.outcome.name, solution.work

        error, outcome, work = _bounded(minimized)
        self.assertEqual((error, outcome), ("", "INFEASIBLE"))
        self.assertLess(work, 1)

    def test_the_same_model_gives_the_same_point(self) -> None:
        # One worker and a fixed seed: the point among the optima is the
        # same every time, as is its work.
        rows = _rows([([(0, 1), (1, 1)], 10, None), ([(0, 1)], 0, 10)], 2)
        results = [_minimize(rows, {0: 1, 1: 1})[1] for _ in range(3)]
        self.assertEqual({tuple(r.point.tolist()) for r in results}, {(0, 10)})
        self.assertEqual(len({r.work for r in results}), 1)


class SolveTest(unittest.TestCase):
    def test_each_level_holds_the_optima_before_it(self) -> None:
        # x + y >= 10, both from 0 to 10: x + y's least, 10, then x's
        # least among those, 0, then y's, 10.
        rows = _rows(
            [([(0, 1), (1, 1)], 10, None), ([(0, 1)], 0, 10), ([(1, 1)], 0, 10)], 2
        )
        error, solved = _solve(rows, [{0: 1, 1: 1}], [0, 1])
        self.assertEqual(error, "")
        self.assertEqual(solved.outcome, _cpsat.Outcome.OPTIMAL)
        self.assertEqual(solved.optima.tolist(), [10])
        self.assertEqual(solved.point.tolist(), [0, 10])
        # The first, then x's: x's least and the optimum fix y.
        self.assertEqual(solved.solves, 2)

    def test_the_first_level_that_cant_hold_is_infeasible(self) -> None:
        error, solved = _solve(_APART, [{0: 1}], [0, 1])
        self.assertEqual(error, "")
        self.assertEqual((solved.outcome, solved.level), (_cpsat.Outcome.INFEASIBLE, 0))

    def test_a_row_bound_less_the_fixed_columns_doesnt_wrap(self) -> None:
        # x = 5, y from 0 to 10, x + y >= INT64_MIN + 1: with x fixed, y's
        # tie-break has the row's bound less 5, which wrapped in int64.
        rows = _rows(
            [
                ([(0, 1)], 5, 5),
                ([(1, 1)], 0, 10),
                ([(0, 1), (1, 1)], -(2**63) + 1, None),
            ],
            2,
        )
        error, solved = _solve(rows, [{}], [1])
        self.assertEqual(error, "")
        self.assertEqual(solved.outcome, _cpsat.Outcome.OPTIMAL)
        self.assertEqual(solved.point.tolist(), [5, 0])

    def test_a_row_without_bounds_settles_no_tie(self) -> None:
        # Columns x, z, y: x = 0, z and y from 0 to 10, z + y >= 10, and x -
        # y and y - x each without bounds. Negating the sentinel of no lower
        # bound wrapped to itself, which took the two for x = y, and y,
        # fixed with x, kept the first level's value instead of its least.
        rows = _rows(
            [
                ([(0, 1)], 0, 0),
                ([(1, 1)], 0, 10),
                ([(2, 1)], 0, 10),
                ([(1, 1), (2, 1)], 10, None),
                ([(0, 1), (2, -1)], None, None),
                ([(0, -1), (2, 1)], None, None),
            ],
            3,
        )
        error, solved = _solve(rows, [{}], [2, 1])
        self.assertEqual(error, "")
        self.assertEqual(solved.outcome, _cpsat.Outcome.OPTIMAL)
        self.assertEqual(solved.point.tolist(), [0, 10, 0])

    def test_a_columns_coefficients_add_up_in_128_bits(self) -> None:
        # x + 2^62 c + 2^62 c + 2^62 c + 2^62 c = 5, c fixed at 0, which
        # lets its coefficients be any: added up in int64 they wrapped to
        # 0, which left c out, and the row read as x = 5 alone, which fixed
        # x, so that its tie-break took no solve. Kept, c is open in the
        # equality, as nothing fixes it among the ties, and x's tie-break
        # is solved.
        rows = _rows([([(0, 1), *[(1, 2**62)] * 4], 5, 5)], 2)
        rows[5][1] = rows[6][1] = 0
        error, solved = _solve(rows, [{}], [0])
        self.assertEqual(error, "")
        self.assertEqual(solved.outcome, _cpsat.Outcome.OPTIMAL)
        self.assertEqual(solved.point.tolist(), [5, 0])
        self.assertEqual(solved.solves, 2)

    def test_an_unanchored_tie_is_a_fault_of_the_model(self) -> None:
        # z appears in no row: its tie-break takes it to the box's bottom,
        # beyond half the box, where nothing anchors it. A column that is no
        # result, neither a tie nor an objective's, may stand anywhere.
        rows = _rows([([(0, 1)], 0, None), ([(1, 1), (0, -1)], 0, None)], 3)
        error, solved = _solve(rows, [{1: 1}], [0, 1, 2])
        self.assertEqual(error, "")
        self.assertEqual(solved.outcome, _cpsat.Outcome.UNANCHORED)
        self.assertEqual(solved.point.tolist()[:2], [0, 0])
        self.assertLess(solved.point[2], -_cpsat.BOX // 2)
        error, solved = _solve(rows, [{1: 1}], [0, 1])
        self.assertEqual(error, "")
        self.assertEqual(solved.outcome, _cpsat.Outcome.OPTIMAL)

    def test_a_determined_group_is_fixed_with_its_columns(self) -> None:
        # b (column 2), which x decides, is fixed once x is.
        rows = _rows(
            [
                ([(0, 1)], 0, 10),
                ([(0, 1), (2, -5)], 0, None),
                ([(0, -1), (2, 6)], -4, None),
                ([(1, 1)], 0, None),
            ],
            3,
            binaries=1,
        )
        error, solved = _solve(rows, [{1: 1}], [0, 2], determined=[([0], [2])])
        self.assertEqual(error, "")
        self.assertEqual(solved.point.tolist(), [0, 0, 0])
        self.assertEqual(solved.solves, 2)

    def test_the_budget_stops_at_a_level(self) -> None:
        rows = _rows([([(0, 1)], 0, 10), ([(1, 1)], 0, 10)], 2)
        error, solved = _solve(rows, [{0: 1}], [1], budget=0)
        self.assertEqual(error, "")
        self.assertEqual((solved.outcome, solved.level), (_cpsat.Outcome.BUDGET, 0))


class NarrowTest(unittest.TestCase):
    def test_a_conflict_is_the_rows_each_needed(self) -> None:
        # Apart from a group that holds: x >= 10, y >= x + 10, x + y = 20,
        # and a row that isn't needed.
        rows = _rows(
            [
                ([(3, 1), (4, -1)], 0, None),
                ([(0, 1)], 10, None),
                ([(1, 1), (0, -1)], 10, None),
                ([(1, 1)], -100, None),
                ([(0, 1), (1, 1)], 20, 20),
            ],
            5,
        )
        error, conflict = _cpsat.narrow(*rows, 20)
        self.assertEqual(error, "")
        self.assertEqual(conflict.outcome, _cpsat.Outcome.INFEASIBLE)
        self.assertEqual(conflict.rows.tolist(), [1, 2, 4])

    def test_a_narrowing_whose_trials_could_climb_a_domain_finishes(self) -> None:
        # x0 - x1 >= 118 and x0 + x1 = 0 put x0 at 59 at least, which x2 =
        # -x0, x3 <= x2, x4 <= x3 and x4 >= 0 contradict: the filter's trials
        # hold the shape of the model above among free columns.
        rows = _rows(
            [
                ([(0, 1), (1, -1)], 118, None),
                ([(1, 1), (0, 1)], 0, 0),
                ([(0, 1), (2, 1)], 0, 0),
                ([(2, 1), (3, -1)], 0, None),
                ([(3, 1), (4, -1)], 0, None),
                ([(4, 1)], 0, None),
            ],
            5,
        )
        error, conflict = _cpsat.narrow(*rows, 20)
        self.assertEqual(error, "")
        self.assertEqual(conflict.outcome, _cpsat.Outcome.INFEASIBLE)
        self.assertEqual(conflict.rows.tolist(), [0, 1, 2, 3, 4, 5])
        self.assertLess(conflict.work, 1)

    def test_rows_that_hold_are_no_conflict(self) -> None:
        rows = _rows([([(0, 1)], 0, None)], 1)
        error, conflict = _cpsat.narrow(*rows, 20)
        self.assertEqual((error, conflict.outcome), ("", _cpsat.Outcome.OPTIMAL))

    def test_a_budget_that_is_gone_keeps_every_row(self) -> None:
        error, conflict = _cpsat.narrow(*_APART, 0)
        self.assertEqual((error, conflict.outcome), ("", _cpsat.Outcome.BUDGET))
        self.assertEqual(conflict.rows.tolist(), [0, 1])

    def test_assumptions_hold_where_the_lp_solution_is_integral(self) -> None:
        """The narrowing's first solve assumes a literal for each row, which
        enforces it: two rows that can't both hold, x - y >= 1 and y - x >=
        1. At linearization level 2, OR-Tools' main from 13 May 2026 (96d56eaac)
        reports an integral LP solution after checking only the model's
        constraints, which every literal at 0 meets, and so answered
        OPTIMAL with every assumption broken, which the narrowing refused as
        a point that breaks a row; third_party/ortools'
        lp_solution_assumptions.patch checks the assumptions too."""
        error, conflict = _cpsat.narrow(*_APART, 20)
        self.assertEqual(error, "")
        self.assertEqual(conflict.outcome, _cpsat.Outcome.INFEASIBLE)
        self.assertEqual(conflict.rows.tolist(), [0, 1])


class StubTest(unittest.TestCase):
    def test_the_stub_names_what_the_extension_defines(self) -> None:
        """_cpsat.pyi, which ty reads for the extension, names each of its
        constants, classes and functions, and each class's members, and no
        more."""
        files = runfiles.Create()
        assert files is not None
        path = files.Rlocation("_main/ic/ledare/layout/routing/lowering/_cpsat.pyi")
        assert path is not None
        tree = ast.parse(Path(path).read_text())
        stubbed: dict[str, set[str]] = {}
        for node in tree.body:
            if isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name):
                stubbed[node.target.id] = set()
            elif isinstance(node, ast.FunctionDef):
                stubbed[node.name] = set()
            elif isinstance(node, ast.ClassDef):
                stubbed[node.name] = {
                    n.name for n in node.body if isinstance(n, ast.FunctionDef)
                } | {
                    t.id
                    for n in node.body
                    if isinstance(n, ast.Assign)
                    for t in n.targets
                    if isinstance(t, ast.Name)
                }
        defined = {n for n in dir(_cpsat) if not n.startswith("_")}
        self.assertEqual(set(stubbed), defined)
        for name, members in stubbed.items():
            if members:
                with self.subTest(name=name):
                    own = {
                        n for n in dir(getattr(_cpsat, name)) if not n.startswith("_")
                    }
                    self.assertLessEqual(members, own)
                    if name != "Outcome":
                        self.assertEqual(members, own)


if __name__ == "__main__":
    unittest.main()
