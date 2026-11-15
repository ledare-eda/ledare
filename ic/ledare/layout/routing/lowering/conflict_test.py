"""An infeasible lowering reports the conflict that causes it: rows that
can't all hold, each of them needed, rather than every row of the solve."""

import unittest
from collections.abc import Sequence
from dataclasses import replace
from itertools import product
from typing import Any
from unittest.mock import patch

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.lowering import _cpsat, metric
from ic.ledare.layout.routing.lowering.constraints import (
    Constraints,
    _period,
    _positive_cycle,
)
from ic.ledare.layout.routing.lowering.metric import (
    BUDGET,
    Conflict,
    ConstraintError,
    IntegerMetric,
    Row,
    Unwritable,
)


def _holds(rows: Sequence[Row], span: range) -> bool:
    """Whether whole numbers in ``span`` meet ``rows``: an oracle apart from
    the solver, for the few variables of a conflict."""
    names = sorted({n for row in rows for n, _ in row.terms})
    for values in product(span, repeat=len(names)):
        point = dict(zip(names, values, strict=True))
        if all(
            row.lower <= row.value(point)
            and (row.upper is None or row.value(point) <= row.upper)
            for row in rows
        ):
            return True
    return False


def _bellman_ford(
    names: Sequence[str],
    befores: Sequence[int],
    afters: Sequence[int],
    distances: Sequence[int],
) -> tuple[list[int], int] | None:
    """Bellman-Ford's passes, one per variable, as _positive_cycle reports
    them, without its early stop."""
    values = [0] * len(names)
    parents = [-1] * len(names)
    last = names.index("$zero")
    for _ in names:
        changed = False
        for k, (b, a, d) in enumerate(zip(befores, afters, distances, strict=True)):
            if values[a] < values[b] + d:
                values[a] = values[b] + d
                parents[a] = k
                last, changed = a, True
        if not changed:
            return None
    return parents, last


class ConflictTest(unittest.TestCase):
    def assert_irreducible(self, conflict: Conflict, span: range) -> None:
        """The rows can't all hold, and without any one of them, the rest can."""
        rows = conflict.rows
        self.assertFalse(_holds(rows, span))
        for i, row in enumerate(rows):
            with self.subTest(without=row.reason):
                self.assertTrue(_holds(rows[:i] + rows[i + 1 :], span))

    def contradiction(self, constraints: Constraints) -> ConstraintError:
        with self.assertRaises(ConstraintError) as caught:
            constraints.solve()
        self.assertIsNotNone(caught.exception.conflict)
        return caught.exception

    def test_a_cycle_of_orders_is_reported_as_the_cycle(self) -> None:
        cycle: list[tuple[str, str, int, str, tuple[str, ...]]] = [
            ("$zero", "a", 10, "a after the origin", ("a",)),
            ("a", "b", 20, "b after a", ("b", "a")),
            ("b", "c", 5, "c after b", ("c", "b")),
            ("c", "$zero", -30, "c before 30", ("c",)),
        ]
        # In whatever order the cycle's edges come, and however many other
        # variables there are (which the walk to the cycle counts), it reads
        # from the origin.
        for k, others in product(range(len(cycle)), range(len(cycle))):
            c = Constraints(5)
            for edge in cycle[k:] + cycle[:k]:
                c.add(*edge)
            for i in range(others):
                c.add("$zero", f"g{i}", 0, f"g{i} after the origin")
            # Orders that hold, beside the cycle and joined to it.
            c.add("$zero", "d", 0, "d after the origin")
            c.add("d", "e", 100, "e after d")
            c.add("a", "d", -1000, "d not far before a")
            c.equal("e", "f", "e and f aligned")
            error = self.contradiction(c)
            self.assertEqual(
                str(error),
                "contradictory geometry constraints: these 4 can't all hold, as "
                "they add up to 0 >= 0.005 um:\n"
                "  a after the origin: a >= 0.01 um\n"
                "  b after a: b >= a + 0.02 um\n"
                "  c after b: c >= b + 0.005 um\n"
                "  c before 30: c <= 0.03 um",
            )
        conflict = error.conflict
        assert conflict is not None
        self.assertEqual((conflict.factors, conflict.excess), ((1, 1, 1, 1), 1))
        self.assertEqual(conflict.of, len(c.edges))
        self.assert_irreducible(conflict, range(-1, 9))
        # A picture names each object with where it draws it, as a word:
        # the a in "after" stays.
        located = error.located(lambda name: f"{name} (L1C{ord(name) - 96})")
        self.assertIn("  a (L1C1) after the origin: a >= 0.01 um\n", str(located))
        self.assertIn("  b (L1C2) after a (L1C1): b >= a + 0.02 um\n", str(located))

    def test_the_cycle_check_stops_only_where_the_rest_would_change_nothing(
        self,
    ) -> None:
        # Two cycles lead to x, a slow one through s0, by 1 a pass, and a
        # fast one through f0, by 2: x follows the slow one, by its 50, until
        # the fast one overtakes it in the 51st pass. The passes repeat from
        # the start, but the fast one's margin into x changes its sign by
        # the last pass, so the check mustn't stop until x follows it.
        names = ["$zero", "s0", "f0", "x", *(f"i{i}" for i in range(200))]
        index = {n: i for i, n in enumerate(names)}
        edges = (("s0", "s0", 1), ("f0", "f0", 2), ("s0", "x", 50), ("f0", "x", 0))
        befores = [index[b] for b, _, _ in edges]
        afters = [index[a] for _, a, _ in edges]
        distances = [d for _, _, d in edges]
        periods: list[int] = []

        def period(
            history: Sequence[tuple[list[int], list[int], list[int]]],
            passes: int,
            p: int,
            waiting: dict[int, int] | None = None,
        ) -> int:
            found = _period(history, passes, p, waiting)
            periods.append(found)
            return found

        with patch("ic.ledare.layout.routing.lowering.constraints._period", period):
            found = _positive_cycle(names, befores, afters, distances)
        self.assertTrue(any(periods), "the passes didn't stop early")
        self.assertEqual(found, _bellman_ford(names, befores, afters, distances))
        assert found is not None
        self.assertEqual(found[0][index["x"]], 3)

    def test_a_period_whose_margin_changes_sign_waits_for_the_pass_that_does(
        self,
    ) -> None:
        # As above: from the start the passes repeat every pass, but the
        # fast cycle's margin into x changes its sign. The check doesn't try
        # that period again before the pass at which x first follows the
        # fast cycle, which it finds from the margins' growth.
        names = ["$zero", "s0", "f0", "x", *(f"i{i}" for i in range(200))]
        index = {n: i for i, n in enumerate(names)}
        edges = (("s0", "s0", 1), ("f0", "f0", 2), ("s0", "x", 50), ("f0", "x", 0))
        befores = [index[b] for b, _, _ in edges]
        afters = [index[a] for _, a, _ in edges]
        distances = [d for _, _, d in edges]
        waits: list[dict[int, int]] = []

        def period(
            history: Sequence[tuple[list[int], list[int], list[int]]],
            passes: int,
            p: int,
            waiting: dict[int, int] | None = None,
        ) -> int:
            found = _period(history, passes, p, waiting)
            waits.append(dict(waiting or {}))
            return found

        with patch("ic.ledare.layout.routing.lowering.constraints._period", period):
            _positive_cycle(names, befores, afters, distances)
        values, parents = [0] * len(names), [-1] * len(names)
        follows = None
        for p in range(len(names)):
            for k, (b, a, d) in enumerate(zip(befores, afters, distances, strict=True)):
                if values[a] < values[b] + d:
                    values[a], parents[a] = values[b] + d, k
            if parents[index["x"]] == len(edges) - 1:
                follows = p
                break
        self.assertEqual(waits[-1], {1: follows})

    def test_a_margin_that_runs_out_at_the_last_pass_keeps_its_period(
        self,
    ) -> None:
        # The passes repeat every pass, s raising w by 44 over the faster f,
        # which gains 1 a pass on it: the margin of s's edge into w runs out
        # at the last pass, 43, which leaves w's predecessor f's edge. The
        # check takes no period while a margin changes its sign by then,
        # whatever pass it waits for.
        names = ["$zero", "s", "f", "w", *(f"i{i}" for i in range(40))]
        index = {n: i for i, n in enumerate(names)}
        edges = (("s", "s", 10), ("f", "f", 11), ("f", "w", 0), ("s", "w", 44))
        befores = [index[b] for b, _, _ in edges]
        afters = [index[a] for _, a, _ in edges]
        distances = [d for _, _, d in edges]
        found = _positive_cycle(names, befores, afters, distances)
        self.assertEqual(found, _bellman_ford(names, befores, afters, distances))
        assert found is not None
        self.assertEqual(found[0][index["w"]], 2)

    def test_a_period_waits_for_a_margin_that_runs_out_midway(self) -> None:
        # As above, s raising w by 20: f's edge into w relaxes it again from
        # pass 10, and s's last relaxes it in pass 18. The period waits for
        # the one, a margin that grows past nothing, then for the other, one
        # that falls to nothing, each pass found from the margins' growth as
        # the passes find it.
        names = ["$zero", "s", "f", "w", *(f"i{i}" for i in range(40))]
        index = {n: i for i, n in enumerate(names)}
        edges = (("s", "s", 10), ("f", "f", 11), ("f", "w", 0), ("s", "w", 20))
        befores = [index[b] for b, _, _ in edges]
        afters = [index[a] for _, a, _ in edges]
        distances = [d for _, _, d in edges]
        waits: list[int] = []

        def period(
            history: Sequence[tuple[list[int], list[int], list[int]]],
            passes: int,
            p: int,
            waiting: dict[int, int] | None = None,
        ) -> int:
            found = _period(history, passes, p, waiting)
            if waiting and (not waits or waits[-1] != waiting[1]):
                waits.append(waiting[1])
            return found

        with patch("ic.ledare.layout.routing.lowering.constraints._period", period):
            found = _positive_cycle(names, befores, afters, distances)
        self.assertEqual(found, _bellman_ford(names, befores, afters, distances))
        # Where f's edge relaxes w again, after the passes in which s's
        # took w past it, and where s's first doesn't relax it.
        values = [0] * len(names)
        idle = False
        starts = stops = None
        for p in range(len(names)):
            for k, (b, a, d) in enumerate(zip(befores, afters, distances, strict=True)):
                relaxes = values[a] < values[b] + d
                if relaxes:
                    values[a] = values[b] + d
                if k == 2 and not relaxes:
                    idle = True
                if k == 2 and relaxes and idle and starts is None:
                    starts = p
                if k == 3 and not relaxes and stops is None:
                    stops = p
        self.assertEqual((starts, stops), (10, 19))
        self.assertEqual(waits, [starts, stops])

    def test_the_cycle_check_stops_where_its_passes_repeat_with_a_period_of_six(
        self,
    ) -> None:
        # A cycle of seven, its edges listed against its way round, takes a
        # pass for each edge but the one from its last to its first, which
        # the pass that takes that one takes too: the passes repeat with a
        # period of six, as some of the folded cascode's contradictions do.
        # x follows it by its 60, until a faster cycle, through f0,
        # overtakes it, about the 70th pass: the check stops early, but not
        # before.
        names = ["$zero", "f0", "x", *(f"c{i}" for i in range(7))]
        names += [f"i{i}" for i in range(400)]
        index = {n: i for i, n in enumerate(names)}
        ring = [(f"c{i}", f"c{(i + 1) % 7}", 1 if i == 0 else 0) for i in range(7)]
        edges = (*reversed(ring), ("f0", "f0", 1), ("c3", "x", 60), ("f0", "x", 0))
        befores = [index[b] for b, _, _ in edges]
        afters = [index[a] for _, a, _ in edges]
        distances = [d for _, _, d in edges]
        periods: list[int] = []

        def period(
            history: Sequence[tuple[list[int], list[int], list[int]]],
            passes: int,
            p: int,
            waiting: dict[int, int] | None = None,
        ) -> int:
            found = _period(history, passes, p, waiting)
            periods.append(found)
            return found

        with patch("ic.ledare.layout.routing.lowering.constraints._period", period):
            found = _positive_cycle(names, befores, afters, distances)
        self.assertEqual(max(periods), 6)
        self.assertLess(len(periods), len(names) // 4, "the passes didn't stop early")
        self.assertEqual(found, _bellman_ford(names, befores, afters, distances))
        assert found is not None
        self.assertEqual(found[0][index["x"]], len(edges) - 1)

    def test_an_alignment_in_a_cycle_shows_as_an_equality(self) -> None:
        c = Constraints(1)
        c.add("$zero", "pin", 10, "pin window lower x", ("pin",))
        c.equal("via", "pin", "escape: up alignment", ("escape",))
        c.add("via", "$zero", -8, "order: escape left of row", ("escape", "row"))
        message = str(self.contradiction(c))
        self.assertIn("escape: up alignment: via = pin\n", message)
        self.assertIn("0 >= 0.002 um", message)

    def test_a_contradiction_only_on_the_grid(self) -> None:
        """Two points 5 nm apart reflected about a centre on the 5 nm grid:
        their linear relaxation holds, with the centre between grid points."""
        c = Constraints(5)
        for name, at in (("a", 0), ("b", 5)):
            c.add("$zero", name, at, f"{name} at {at}")
            c.add(name, "$zero", -at, f"{name} at {at}")
        c.reflected_about("a", "b", "m", "a and b about m", ("a", "b"))
        # Relations that hold, among the same variables and others.
        c.add("a", "s", 5, "s after a")
        c.add("m", "t", 0, "t after m")
        c.reflected("s", "u", 30, "s and u about 15")
        c.add("$zero", "p", 0, "p after the origin")
        c.reflected("p", "q", 10, "p and q about 5")
        error = self.contradiction(c)
        self.assertEqual(
            str(error),
            "contradictory geometry constraints: these 3 can't all hold on the "
            "5 nm grid, though they could off it:\n"
            "  a at 0: a = 0 um\n"
            "  a and b about m: a + b - 2 m = 0 um\n"
            "  b at 5: b = 0.005 um",
        )
        conflict = error.conflict
        assert conflict is not None
        self.assertIsNone(conflict.factors)
        self.assertTrue(conflict.off_grid)
        self.assert_irreducible(conflict, range(-3, 4))

    def test_an_equality_is_kept_or_dropped_whole(self) -> None:
        """The same, with the centre held at 5 nm or more: the relaxation
        can't hold then (a + b >= 10 nm), and its conflict needs the bound
        on the centre, but on the grid the equalities and the reflection
        already can't hold. Narrowed by halves of the equalities, the bound
        stayed, needed beside the halves but not beside the equalities."""
        c = Constraints(5)
        for name, at in (("a", 0), ("b", 5)):
            c.add("$zero", name, at, f"{name} at {at}")
            c.add(name, "$zero", -at, f"{name} at {at}")
        c.reflected_about("a", "b", "m", "a and b about m", ("a", "b"))
        c.add("$zero", "m", 5, "m past 5")
        error = self.contradiction(c)
        self.assertEqual(
            str(error),
            "contradictory geometry constraints: these 3 can't all hold on the "
            "5 nm grid, though they could off it:\n"
            "  a at 0: a = 0 um\n"
            "  a and b about m: a + b - 2 m = 0 um\n"
            "  b at 5: b = 0.005 um",
        )
        conflict = error.conflict
        assert conflict is not None
        self.assert_irreducible(conflict, range(-3, 4))

    def test_a_contradiction_through_a_correspondence(self) -> None:
        """a at 10 units or more, b 10 past it, and a and b reflected about
        10: b = 20 - a puts a at 5 or less."""
        c = Constraints(5)
        c.add("$zero", "a", 50, "a past 50", ("a",))
        c.add("a", "b", 50, "b past a", ("b", "a"))
        c.reflected("a", "b", 100, "a and b about 50", ("a", "b"))
        # Correspondences and orders that hold, joined to them.
        c.add("$zero", "p", 0, "p past 0")
        c.add("p", "$zero", -40, "p before 40")
        c.reflected("p", "q", 100, "p and q about 50")
        c.add("q", "r", 5, "r past q")
        c.add("r", "a", -1000, "a not far before r")
        c.objective = {"b": 1, "a": -1, "r": 1}
        error = self.contradiction(c)
        self.assertEqual(
            str(error),
            "contradictory geometry constraints: these 3 can't all hold, as they "
            "add up to 0 >= 0.05 um, each taken as many times as its number:\n"
            "  2 x a past 50: a >= 0.05 um\n"
            "  1 x b past a: b >= a + 0.05 um\n"
            "  1 x a and b about 50: a + b = 0.1 um",
        )
        conflict = error.conflict
        assert conflict is not None
        # The reflection's upper bound takes part: it is subtracted.
        self.assertEqual((conflict.factors, conflict.excess), ((2, 1, -1), 10))
        self.assert_irreducible(conflict, range(-2, 25))

    def test_rows_without_a_sum_of_their_own_are_eliminated_with_the_box(
        self,
    ) -> None:
        """Rows that can't hold in integers, each of them needed, and can't
        in rationals either, are an irreducible set of a linear system,
        whose rows add up to nothing in one way only, which _certificate
        finds; where it finds none, an exact elimination with the box's
        bounds (_in_the_box) tells whether they could hold off the grid,
        and finds the sum that they need where they can't, here their own,
        without the box."""
        c = Constraints(5)
        c.add("$zero", "a", 50, "a past 50", ("a",))
        c.add("a", "b", 50, "b past a", ("b", "a"))
        c.reflected("a", "b", 100, "a and b about 50", ("a", "b"))
        with patch(
            "ic.ledare.layout.routing.lowering.metric._certificate", return_value=None
        ):
            error = self.contradiction(c)
        conflict = error.conflict
        assert conflict is not None
        self.assertFalse(conflict.off_grid)
        self.assertEqual((conflict.factors, conflict.excess), ((2, 1, -1), 10))

    def test_a_row_beyond_the_box_needs_the_boxs_bound(self) -> None:
        """x >= the box's top + 1 holds over the rationals, and in integers,
        but not within the box that the solver's coordinates stand in, on
        the grid or off it: its conflict adds the box's bound to it, and
        their sum shows why."""
        metric = IntegerMetric(
            ("x",), [Row((("x", 1),), _cpsat.BOX + 1, None, "x past the box")]
        )
        with self.assertRaises(ConstraintError) as caught:
            metric.solve({"x": 1})
        conflict = caught.exception.conflict
        assert conflict is not None
        self.assertFalse(conflict.off_grid)
        self.assertEqual(
            str(caught.exception),
            "contradictory geometry constraints: these 2 can't all hold, as they "
            "add up to 0 >= 0.001 um:\n"
            "  x past the box: x >= 2147483.649 um\n"
            "  the box that the metric solver's coordinates stand in: x <= "
            "2147483.648 um",
        )

    def test_rows_that_could_hold_within_the_box_off_the_grid_say_so(
        self,
    ) -> None:
        """2 x = 1 can't hold in integers, but can off the grid, x at 1/2,
        within the box: the elimination proves it."""
        metric = IntegerMetric(("x",), [Row((("x", 2),), 1, 1, "x a half")], grid=5)
        with self.assertRaises(ConstraintError) as caught:
            metric.solve({"x": 1})
        conflict = caught.exception.conflict
        assert conflict is not None
        self.assertTrue(conflict.off_grid)
        self.assertIsNone(conflict.factors)

    def test_an_elimination_too_long_says_neither(self) -> None:
        """Five equalities in five variables near the box's top, which can't
        hold in integers but could off the grid within the box: telling so
        takes eliminating them, whose last step would build 2,572,816
        inequalities from 3,208, which took half a minute and hundreds of
        MiB, outside the solve's budget. The elimination counts them first
        and gives up, building no more than _MOST_KEPT at any step, and the
        conflict claims neither."""
        a = [
            [0, 5, 1, 7, -1],
            [0, 4, 2, 5, 0],
            [0, 0, 1, 0, 0],
            [-1, 3, 1, 3, 3],
            [-1, 8, 3, 9, 4],
        ]
        shift = _cpsat.BOX - 10
        rows = []
        for i, coefficients in enumerate(a):
            total = sum(coefficients) * shift + (i == 4)
            terms = tuple((f"x{j}", k) for j, k in enumerate(coefficients) if k)
            rows.append(Row(terms, total, total, f"row {i}"))
        built: list[int] = []
        original = metric._eliminated

        def eliminated(inequalities: Any, name: str) -> Any:
            made = original(inequalities, name)
            built.append(len(made))
            return made

        with patch.object(metric, "_eliminated", eliminated):
            with self.assertRaises(ConstraintError) as caught:
                IntegerMetric([f"x{j}" for j in range(5)], rows).solve({})
        conflict = caught.exception.conflict
        assert conflict is not None
        self.assertEqual(len(conflict.rows), 5)
        self.assertFalse(conflict.off_grid)
        self.assertIsNone(conflict.factors)
        self.assertEqual(
            str(caught.exception).split("\n")[0],
            "contradictory geometry constraints: these 5 can't all hold:",
        )
        self.assertTrue(built)
        self.assertLessEqual(max(built), metric._MOST_KEPT)

    def test_one_row_reads_as_one(self) -> None:
        # A row that has lost its variables to the origin.
        conflict = Conflict((Row((), 1, None, "the origin past 5"),), 5, (1,), 3)
        self.assertEqual(
            conflict.describe().split("\n")[0],
            "contradictory geometry constraints: this one can't hold, as it "
            "needs 0 >= 0.005 um:",
        )

    def test_a_conflict_whose_text_cant_be_written_is_refused(self) -> None:
        """Where its factors' excess is past a float's range in um, or a
        factor has more than 4300 digits, which its text writes, the error
        made of it is an Unwritable, a refusal that ends the lowering, in the
        words that the crate `conflicts` writes (conflicts_tests.rs): the
        excess first, as the text's head says it before its rows; and the
        error is made where the text can be written, a nm short of the
        excess's and one short of the digits, or says neither, of a held
        kind or without factors."""
        # The least length in nm whose um a float can't hold
        # (message_edits.py's `PAST_FLOAT`).
        past = 1000 * (2**1024 - 2**970)
        digits = 10**4300

        def conflict(factors: tuple[int, ...], lowers: tuple[int, ...]) -> Conflict:
            rows = tuple(Row((("a", 1),), lower, None, "r") for lower in lowers)
            return Conflict(rows, 1, factors, 2)

        excess = (
            "a conflict's factors add up to an excess past a float's range in "
            "um, in which its text says it"
        )
        factor = (
            "a conflict's factor 1: more than the 4300 digits that a factor may have"
        )
        for refused, said in (
            (conflict((past,), (1,)), excess),
            (conflict((1, digits), (1, 0)), factor),
            (conflict((1, -digits), (1, 0)), factor),
            (conflict((digits,), (1,)), excess),
        ):
            with self.subTest(said=said):
                self.assertEqual(refused.unwritable(), said)
                with self.assertRaises(Unwritable) as raised:
                    ConstraintError.of(refused)
                self.assertIsInstance(raised.exception, LayoutError)
                self.assertEqual(str(raised.exception), said)
        for written in (
            conflict((past - 1,), (1,)),
            # A negative factor takes its row's upper bound, none, so 0.
            conflict((-past,), (1,)),
            conflict((1, digits - 1), (1, 0)),
        ):
            with self.subTest(written=written.factors):
                self.assertEqual(written.unwritable(), "")
                self.assertTrue(str(ConstraintError.of(written)))
        stopped = replace(conflict((digits,), (1,)), stopped="stopped")
        unfactored = replace(conflict((digits,), (1,)), factors=None)
        off_grid = replace(conflict((digits,), (1,)), off_grid=True)
        chooses = replace(conflict((digits,), (1,)), chooses=True)
        for said_nothing in (stopped, unfactored, off_grid, chooses):
            self.assertEqual(said_nothing.unwritable(), "")
        # A held kind's error doesn't write its conflict.
        self.assertTrue(str(ConstraintError("unheld", conflict((digits,), (1,)))))

    def test_a_long_conflict_is_listed_whole(self) -> None:
        """A cycle of 35 orders: every one of them is needed for the sum,
        so none is cut."""
        c = Constraints(1)
        c.add("$zero", "v0", 1, "v0 past 1")
        for i in range(33):
            c.add(f"v{i}", f"v{i + 1}", 1, f"v{i + 1} past v{i}")
        c.add("v33", "$zero", -10, "v33 before 10")
        lines = str(self.contradiction(c)).split("\n")
        self.assertEqual(len(lines), 36)
        self.assertEqual(lines[-1], "  v33 before 10: v33 <= 0.01 um")

    def test_an_opposite_of_another_reason_is_no_equality(self) -> None:
        c = Constraints(1)
        c.add("$zero", "a", 10, "a past 10", ("a",))
        c.add("a", "b", 0, "b past a", ("b", "a"))
        c.add("b", "a", 0, "a past b", ("a", "b"))
        c.add("b", "$zero", -5, "b before 5", ("b",))
        message = str(self.contradiction(c))
        self.assertIn("  b past a: b >= a\n", message)

    def test_the_metric_solve_shows_an_equality_as_one(self) -> None:
        """A point at the origin, past its image about 20: the equality's
        upper half takes part, and shows as the equality."""
        c = Constraints(1)
        c.equal("$zero", "a", "a at the origin", ("a",))
        c.add("$zero", "b", 0, "b past the origin")
        c.reflected("a", "b", 40, "a and b about 20", ("a", "b"))
        c.add("b", "a", 0, "a past b", ("a", "b"))
        error = self.contradiction(c)
        self.assertEqual(
            str(error),
            "contradictory geometry constraints: these 3 can't all hold, as they "
            "add up to 0 >= 0.04 um, each taken as many times as its number:\n"
            "  2 x a at the origin: a = 0 um\n"
            "  1 x a past b: a >= b\n"
            "  1 x a and b about 20: a + b = 0.04 um",
        )
        conflict = error.conflict
        assert conflict is not None
        self.assert_irreducible(conflict, range(-5, 45))

    def test_a_large_solve_narrows_in_few_solves(self) -> None:
        """A conflict of three among some 600 rows that share its variables:
        CP-SAT's assumptions single out a few rows, so that the deletion
        filter solves a few times, not once per row's chunk."""
        c = Constraints(1)
        c.add("$zero", "a", 10, "a past 10", ("a",))
        c.add("a", "b", 10, "b past a", ("b", "a"))
        c.reflected("a", "b", 20, "a and b about 10", ("a", "b"))
        for i in range(200):
            c.add("a" if i == 0 else f"x{i - 1}", f"x{i}", 1, f"x{i} past its last")
            c.add(f"x{i}", "$zero", -1000, f"x{i} before 1000")
            c.reflected(f"x{i}", f"y{i}", 2000, f"x{i} and y{i} about 1000")
        narrowed: list[_cpsat.Conflict] = []
        native = _cpsat.narrow

        def narrow(*args: Any) -> tuple[str, _cpsat.Conflict]:
            result = native(*args)
            narrowed.append(result[1])
            return result

        with (
            patch("ic.ledare.layout.routing.lowering.metric._cpsat.narrow", narrow),
            self.assertRaises(ConstraintError) as caught,
        ):
            c.solve()
        conflict = caught.exception.conflict
        assert conflict is not None
        self.assertEqual(
            [row.reason for row in conflict.rows],
            ["a past 10", "b past a", "a and b about 10"],
        )
        (only,) = narrowed
        self.assertLess(only.solves, 25)

    def test_the_budget_running_out_reports_the_rows_so_far(self) -> None:
        rows = [Row((("$zero", 1),), 0, 0, "coordinate origin")]
        rows += [Row((("a", 1), ("$zero", -1)), 10, None, "a past 10")]
        rows += [Row((("a", 1), ("b", 1)), 0, 0, "a and b about 0")]
        rows += [Row((("b", 1),), 0, None, "b past 0")]
        rows += [
            Row(((f"x{i}", 1), (f"x{i + 1}", -1)), 0, None, f"x{i} past x{i + 1}")
            for i in range(40)
        ]
        names = sorted({n for row in rows for n, _ in row.terms})
        metric = IntegerMetric(names, rows, grid=5)
        metric.work = BUDGET
        conflict = metric.conflict()
        self.assertEqual(conflict.stopped, "the metric solve's budget ran out")
        self.assertEqual((len(conflict.rows), conflict.of), (43, 44))
        lines = conflict.describe().split("\n")
        self.assertEqual(
            lines[0],
            "contradictory geometry constraints: the metric solve's budget ran out "
            "while narrowing them down: these 43 of its 44 can't all hold, but not "
            "all of them may be needed:",
        )
        self.assertEqual(
            lines[1:4],
            [
                "  a past 10: a >= 0.05 um",
                "  a and b about 0: a + b = 0 um",
                "  b past 0: b >= 0 um",
            ],
        )
        self.assertEqual(lines[-1], "  and 13 more")
        self.assertEqual(len(lines), 32)


if __name__ == "__main__":
    unittest.main()
