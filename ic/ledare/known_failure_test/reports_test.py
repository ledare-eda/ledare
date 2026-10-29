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
# target's opt-out.
_MATCHING = [
    "M2/M1|common centroid|a test of known mismatches: the pair's halves side by side",
    "M2/M1|current direction|the pair shares its source, between its halves",
    "M2/M1|dummies|nothing beside the row's ends",
    "M2/M1|interdigitation|the same as common centroid, with $ and | and ' in its reason",
]
_SYMMETRY = [
    "M2/M1|same coupling|side by side, the halves' drains couple unalike to the source they share",
    "M2/M1|same drops|unchecked: a test block, whose spec refuses DC states",
]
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
        code, printed = test(*_MATCHING, "M1/M2|distance|why")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "M1/M2 meets distance, which known_mismatches lists as a shortfall",
            printed,
        )
        code, printed = test(*_MATCHING[1:])
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "M1/M2 falls short of common centroid, which known_mismatches doesn't list",
            printed,
        )

    def test_symmetry(self) -> None:
        def test(*known: str) -> tuple[int, str]:
            return _run(
                reading.main,
                "symmetry",
                f"--report={ARGS.symmetry}",
                *(f"--known={entry}" for entry in known),
            )

        code, printed = test(*_SYMMETRY)
        self.assertEqual(code, 0, printed)
        code, printed = test(_SYMMETRY[1])
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "M1/M2 falls short of same coupling, which known_mismatches doesn't list",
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
