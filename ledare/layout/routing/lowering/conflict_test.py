# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A conflict whose text can't be written is refused where its error is
made. That an infeasible lowering reports the conflict that causes it, rows
that can't all hold, each of them needed, is held by the crates' tests
(constraints_tests.rs, differences_tests.rs, certificates_tests.rs and
metric_tests.rs), and its text by conflict_format_test."""

import unittest
from dataclasses import replace

from ledare.layout.errors import LayoutError
from ledare.layout.routing.lowering.metric import (
    Conflict,
    ConstraintError,
    Row,
    Unwritable,
)


class ConflictTest(unittest.TestCase):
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


if __name__ == "__main__":
    unittest.main()
