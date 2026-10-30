"""Tests the mismatched block's checks' tests on the reports that its
actions wrote: each passes by what the block lists, and fails on a listed
shortfall that no longer falls short, and on one that falls short and isn't
listed, judging the report alone, which no listing reaches.

Usage: reports_test.py --drc=<rlocation> --symmetry=<rlocation>
    --matching=<rlocation> --electromigration=<rlocation>

KLayout's DRC report, `drc.lyrdb`, is beside DRC's report, in `<name>_drc_files`.
"""

from __future__ import annotations

import argparse
import contextlib
import io
import os
import sys
import tempfile
import unittest
from collections.abc import Callable, Sequence
from unittest import mock

from ic.ledare.layout import reading

# As in BUILD.bazel: the block's shortfalls, which its tests read, and its
# target's opt-outs.
_MATCHING = [
    "matching|M2/M1: common centroid||a test of known mismatches: the pair's "
    "halves side by side",
    "matching|M2/M1: current direction||the pair shares its source, between its halves",
    "matching|M2/M1: dummies||nothing beside the row's ends",
    "matching|M2/M1: interdigitation||the same as common centroid, with $ and | "
    "and ' in its reason",
]
_SYMMETRY = [
    "symmetry|M2/M1: same coupling||side by side, the halves' drains couple "
    "unalike to the source they share",
]
_NO_DROPS = (
    "a test block, whose spec refuses DC states, with $ and | and ' in its reason too"
)
_NO_ELECTROMIGRATION = (
    "a test block, whose spec refuses DC states, with $ and | and ' in its reason"
)

ARGS = argparse.Namespace()


def _run(main: Callable[[Sequence[str]], int], *argv: str) -> tuple[int, str]:
    """What a test's main returns and prints, with its outputs in a
    directory of their own."""
    printed = io.StringIO()
    outputs = tempfile.mkdtemp()
    with (
        mock.patch.dict(os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": outputs}),
        contextlib.redirect_stdout(printed),
    ):
        code = main(list(argv))
    return code, " ".join(printed.getvalue().split())


class ReportsTest(unittest.TestCase):
    def test_drc(self) -> None:
        files = ARGS.drc.replace("_drc_report.binarypb", "_drc_files")
        code, printed = _run(
            reading.main, "drc", f"--report={ARGS.drc}", f"--files={files}"
        )
        self.assertEqual(code, 0, printed)

    def test_matching(self) -> None:
        def test(*known: str) -> tuple[int, str]:
            return _run(
                reading.main,
                "matching",
                f"--report={ARGS.matching}",
                *(f"--known={entry}" for entry in known),
            )

        code, printed = test(*_MATCHING)
        self.assertEqual(code, 0, printed)
        code, printed = test(*_MATCHING, "matching|M1/M2: distance||why")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1/M2: distance for matching, which M1/M2 meets",
            printed,
        )
        code, printed = test(*_MATCHING[1:])
        self.assertEqual(code, 1, printed)
        # The item as known_violations takes it, which an author copies.
        self.assertIn(
            "M1/M2: common centroid falls short, which known_violations doesn't "
            "list for matching on gf180mcuD",
            printed,
        )
        code, printed = test(*_MATCHING, "matching|M1/M3: dummies||misspelt")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1/M3: dummies for matching, but M1/M3 is no "
            "matched group",
            printed,
        )

    def test_symmetry(self) -> None:
        """The parasitic rules but the drops, and the drops, which the
        target opts out of, as its spec refuses DC states and its group
        asks for them."""

        def test(*known: str, unchecked: str | None = _NO_DROPS) -> tuple[int, str]:
            return _run(
                reading.main,
                "symmetry",
                f"--report={ARGS.symmetry}",
                *([f"--unchecked=drops|{unchecked}"] if unchecked else []),
                *(f"--known={entry}" for entry in known),
            )

        code, printed = test(*_SYMMETRY)
        self.assertEqual(code, 0, printed)
        self.assertIn(f"same drops: unchecked: {_NO_DROPS}", printed)
        code, printed = test()
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "M1/M2: same coupling falls short, which known_violations doesn't list "
            "for symmetry on gf180mcuD",
            printed,
        )
        # A group in two orders is one item, which no target lists twice.
        with self.assertRaisesRegex(
            ValueError, "symmetry lists M1/M2: same coupling twice"
        ):
            test(*_SYMMETRY, "symmetry|M1/M2: same coupling||again")

        # Without the opt-out, the drops of the group, which asks for them,
        # have nothing to read: the test asks for it, by the spec's refusal
        # that the report records.
        code, printed = test(*_SYMMETRY, unchecked=None)
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "the block's spec declares no DC state (no_operating_point=", printed
        )
        self.assertIn(
            "so the drops of M1/M2 have nothing to read: its target says so, with "
            'why, in its BUILD.bazel: unchecked = {"drops": "why"}',
            printed,
        )
        # Nor can the group's drops be listed in its place.
        code, printed = test(*_SYMMETRY, "drops|M2/M1||clocked", unchecked=None)
        self.assertEqual(code, 1, printed)
        self.assertIn("so the drops of M1/M2 have nothing to read", printed)
        code, printed = test(*_SYMMETRY, "drops|M2/M1||clocked")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1/M2 for drops, but unchecked says that the "
            "drops have nothing to read",
            printed,
        )
        code, printed = test(*_SYMMETRY, "symmetry|capacitance between M9.d and s||x")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists capacitance between M9.d and s for symmetry, "
            "which names no parasitic",
            printed,
        )

    def test_electromigration(self) -> None:
        def test(*extra: str) -> tuple[int, str]:
            return _run(
                reading.main,
                "electromigration",
                f"--report={ARGS.electromigration}",
                "--block=//ic/ledare/known_failure_test:mismatched",
                *extra,
            )

        code, printed = test(f"--unchecked=electromigration|{_NO_ELECTROMIGRATION}")
        self.assertEqual(code, 0, printed)
        self.assertIn(f"unchecked: {_NO_ELECTROMIGRATION}", printed)
        code, printed = test()
        self.assertEqual(code, 1, printed)
        self.assertIn("so the electromigration check has nothing to read", printed)
        code, printed = test(
            f"--unchecked=electromigration|{_NO_ELECTROMIGRATION}",
            "--known=electromigration|s: m1|2|why",
        )
        self.assertEqual(code, 1, printed)
        self.assertIn("known_violations lists s: m1, which the check doesn't", printed)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for flag in ("drc", "symmetry", "matching", "electromigration"):
        parser.add_argument("--" + flag, required=True)
    ARGS, rest = parser.parse_known_args()
    unittest.main(argv=sys.argv[:1] + rest)
