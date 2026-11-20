"""DecisionThreshold's brackets (decision_threshold.py), of scans whose
decisions the tests give: an undecided cycle widens the bracket, an
ambiguous scan gives none, and the scans about a fine bracket's ends refine
each end where they agree with it and with each other, and nothing where
they don't."""

from __future__ import annotations

import unittest

from blocks.strongarm.measurements.decision_threshold import (
    decision_bracket,
    offset_bracket,
    refined_bracket,
)
from ledare.quantity.quantity import value_in


class DecisionBracketTest(unittest.TestCase):
    def test_undecided_cycles_widen_the_reported_bracket(self) -> None:
        found = decision_bracket(
            [(-2e-3, -1), (-1e-3, -1), (0.0, 0), (0.5e-3, 0), (1e-3, 1), (2e-3, 1)]
        )
        self.assertEqual(found, offset_bracket(-1e-3, 1e-3, 2))
        self.assertEqual(value_in(found.midpoint, "V"), 0.0)
        self.assertEqual(value_in(found.half_width, "V"), 1e-3)

    def test_invalid_scans_do_not_produce_a_scalar_offset(self) -> None:
        cases = [
            ([], "no resolved"),
            ([(-1.0, 0), (1.0, 0)], "no resolved"),
            ([(-1.0, 1), (1.0, 1)], "no resolved"),
            ([(-1.0, -1), (0.0, 1), (1.0, -1)], "nonmonotonic"),
            ([(1.0, -1), (0.0, 1)], "strictly increasing"),
            ([(0.0, -1), (0.0, 1)], "strictly increasing"),
            ([(-1.0, -1), (float("nan"), 1)], "finite"),
            ([(-1.0, -1), (1.0, 2)], "invalid threshold decision"),
        ]
        for scan, message in cases:
            with self.subTest(scan=scan):
                with self.assertRaisesRegex(ValueError, message):
                    decision_bracket(scan)

    def test_edge_scans_refine_each_end_where_they_agree(self) -> None:
        """A fine bracket of 0 to 300 uV, 3 undecided cycles inside, and the
        scans about its ends, at 6.25 uV from a fine step below an end to
        one above: the last negative of the lower scan raises the lower
        end, the first positive of the upper scan lowers the upper end."""
        fine = offset_bracket(0.0, 300e-6, 3)
        lower = [(-25e-6, -1), (-12.5e-6, -1), (0.0, -1), (6.25e-6, -1), (12.5e-6, 0)]
        upper = [(281.25e-6, 0), (287.5e-6, 1), (300e-6, 1), (325e-6, 1)]
        self.assertEqual(
            refined_bracket(fine, lower, upper), offset_bracket(6.25e-6, 287.5e-6, 3)
        )
        undecided = [(0.0, 0), (6.25e-6, 0), (12.5e-6, 0)]
        self.assertEqual(refined_bracket(fine, undecided, undecided), fine)

    def test_contradicting_edge_scans_refine_nothing(self) -> None:
        """Of the bracket of 0 to 300 uV: a lower scan that decides positive
        at 6.25 uV and negative at 12.5 and 18.75 uV, out of order, keeps
        the lower end, as does one with a positive at or below it, and an
        upper scan with a negative at or above the upper end keeps that;
        where the two scans contradict each other, a negative of one at or
        above a positive of the other, both ends stay the fine scan's."""
        fine = offset_bracket(0.0, 300e-6, 3)
        agreeing_upper = [(287.5e-6, 0), (293.75e-6, 1)]
        narrow = offset_bracket(0.0, 25e-6, 0)
        cases = [
            (
                [(6.25e-6, 1), (12.5e-6, -1), (18.75e-6, -1)],
                agreeing_upper,
                fine,
                offset_bracket(0.0, 293.75e-6, 3),
            ),
            (
                [(-6.25e-6, 1), (6.25e-6, 1), (12.5e-6, 1)],
                agreeing_upper,
                fine,
                offset_bracket(0.0, 293.75e-6, 3),
            ),
            (
                [(0.0, -1), (6.25e-6, -1)],
                [(293.75e-6, 1), (306.25e-6, -1)],
                fine,
                offset_bracket(6.25e-6, 300e-6, 3),
            ),
            (
                [(0.0, -1), (6.25e-6, -1), (18.75e-6, -1)],
                [(12.5e-6, 1), (300e-6, 1)],
                fine,
                fine,
            ),
            (
                [(12.5e-6, -1), (18.75e-6, -1)],
                [(6.25e-6, 1), (12.5e-6, 1)],
                narrow,
                narrow,
            ),
        ]
        for lower, upper, bracket, expected in cases:
            with self.subTest(lower=lower, upper=upper):
                self.assertEqual(refined_bracket(bracket, lower, upper), expected)


if __name__ == "__main__":
    unittest.main()
