# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crate `matching_rules`, which the matching test's verdict reads, as a
copy of matching_rules.py, which the check's program keeps until it is Rust,
so that an edit of either fails here: its rules and their levels, the level
that a group meets and a group's name, of the crate's own program for the
test, matching_rules_probe.rs, as no binding of the crate's stands
(matching_reading_test.py held them through one until
proposals/done/layout_in_rust.md's step 16i-15j). A figure to three digits is
held so too, by matching_rules.py's outputs that three_digits_cases.py writes
for matching_reading_rust_test."""

from __future__ import annotations

import itertools
import random
import subprocess
import sys
import unittest
from collections.abc import Sequence

from python.runfiles import runfiles

from ledare.runfiles import own_path
from ledare.signoff.matching import matching_rules


def _run_probe(
    arguments: Sequence[str], stdin: str = ""
) -> subprocess.CompletedProcess[str]:
    files = runfiles.Create()
    assert files is not None
    probe = files.Rlocation(own_path("ledare/signoff/matching/matching_rules_probe"))
    assert probe is not None
    return subprocess.run(
        [probe, *arguments],
        input=stdin,
        capture_output=True,
        check=False,
        text=True,
    )


def _probe(arguments: Sequence[str], stdin: str = "") -> list[str]:
    done = _run_probe(arguments, stdin)
    done.check_returncode()
    return done.stdout.splitlines()


def _crate_normal_names(names: Sequence[str]) -> list[str]:
    """The crate's `normal_name` of each of `names`."""
    lines = "".join(name.encode("utf-8").hex() + "\n" for name in names)
    outcomes = [
        bytes.fromhex(line).decode("utf-8") for line in _probe(["names"], lines)
    ]
    assert len(outcomes) == len(names)
    return outcomes


class CopyTest(unittest.TestCase):
    def test_the_rules_and_their_levels(self) -> None:
        crate = [tuple(line.split("\t")) for line in _probe(["rules"])]
        self.assertEqual(crate, list(matching_rules.RULES.items()))

    def test_the_level_met(self) -> None:
        rng = random.Random(16)
        rules = list(matching_rules.RULES)
        levels = [
            *matching_rules.LEVELS,
            "custom",
            "minimal without same well",
            "moderate without end dummies and equal metal coverage",
            "precise without unit devices, gate direction and proximity",
        ]
        cases = []
        for _ in range(3000):
            passed = {
                r: rng.random() < 0.8 for r in rng.sample(rules, rng.randrange(19))
            }
            unmeasured = rng.sample(rules, rng.randrange(3))
            cases.append((passed, rng.choice(levels), unmeasured))
        lines = "".join(
            "\t".join(
                [
                    level,
                    "|".join(f"{r}={int(p)}" for r, p in passed.items()),
                    "|".join(unmeasured),
                ]
            )
            + "\n"
            for passed, level, unmeasured in cases
        )
        crate = _probe(["meets"], lines)
        self.assertEqual(len(crate), len(cases))
        for met, (passed, level, unmeasured) in zip(crate, cases):
            self.assertEqual(
                met,
                matching_rules.meets(passed, level, unmeasured),
                (passed, level, unmeasured),
            )

    def test_a_group_s_name(self) -> None:
        parts = ["M", "X1", "10", "9", "09", "٣", "²", "a²", "α", "", ":", "/"]
        names = ["".join(p) for p in itertools.product(parts, repeat=3)]
        names += ["1" * 4300, "1" * 4301 + "/M1", "M1/" + "²" * 300]
        crate = _crate_normal_names(names)
        for name, outcome in zip(names, crate):
            self.assertEqual(outcome, matching_rules.normal_name(name), name)

    def test_a_group_s_name_ignores_python_s_int_digit_limit(self) -> None:
        """ASCII natural ordering has no 4300-digit cap in either Rust or
        Python, even when `sys.set_int_max_str_digits` is lowered."""
        default = sys.get_int_max_str_digits()
        names = ["M" + "1" * n + "/M2" for n in (640, 641, 4300, 4301, 5000)]
        crate = _crate_normal_names(names)
        try:
            sys.set_int_max_str_digits(640)
            for name, outcome in zip(names, crate):
                self.assertEqual(outcome, matching_rules.normal_name(name), len(name))
        finally:
            sys.set_int_max_str_digits(default)

    def test_names_refuses_invalid_input(self) -> None:
        """Invalid UTF-8 or non-ASCII/malformed hex exits nonzero with a
        diagnostic rather than panicking."""
        for stdin, expected in (
            ("ff\n", "invalid UTF-8"),
            ("eda080\n", "invalid UTF-8"),
            ("aé\n", "invalid hex"),
            ("a\n", "invalid hex"),
            ("+1\n", "invalid hex"),
        ):
            done = _run_probe(["names"], stdin)
            self.assertEqual(done.returncode, 1, (stdin, done.stderr))
            self.assertIn(expected, done.stderr, stdin)
            self.assertNotIn("panicked", done.stderr, stdin)


if __name__ == "__main__":
    unittest.main()
