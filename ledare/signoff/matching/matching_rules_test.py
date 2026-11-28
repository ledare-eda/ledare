"""The crate `matching_rules`, which the matching test's verdict reads, as a
copy of matching_rules.py, which the check's program keeps until it is Rust,
so that an edit of either fails here: its rules and their levels, the level
that a group meets and a group's name, of the crate's own program for the
test, matching_rules_probe.rs, as no binding of the crate's stands
(matching_reading_test.py held them through one until
proposals/layout_in_rust.md's step 16i-15j). A figure to three digits is
held so too, by matching_rules.py's outputs that three_digits_cases.py writes
for matching_reading_rust_test."""

from __future__ import annotations

import itertools
import random
import subprocess
import sys
import unittest
from collections.abc import Callable, Sequence

from python.runfiles import runfiles

from ledare.signoff.matching import matching_rules


def _probe(arguments: Sequence[str], stdin: str = "") -> list[str]:
    files = runfiles.Create()
    assert files is not None
    probe = files.Rlocation("_main/ledare/signoff/matching/matching_rules_probe")
    assert probe is not None
    return subprocess.run(
        [probe, *arguments],
        input=stdin,
        capture_output=True,
        check=True,
        text=True,
    ).stdout.splitlines()


def _crate_normal_names(names: Sequence[str], limit: int) -> list[tuple[str, str]]:
    """The crate's `normal_name` of each of `names`, of `limit`, Python's of
    an int's digits: `("value", name)`, or `("ValueError", words)`."""
    lines = "".join(
        name.encode("utf-8", "surrogatepass").hex() + "\n" for name in names
    )
    outcomes = []
    for line in _probe(["names", str(limit)], lines):
        kind, _, words = line.partition(" ")
        outcomes.append((kind, bytes.fromhex(words).decode("utf-8", "surrogatepass")))
    assert len(outcomes) == len(names)
    return outcomes


def _outcome(call: Callable[[], str]) -> tuple[str, str]:
    """What `call` returns, or the words of the ValueError that it raises."""
    try:
        return ("value", call())
    except ValueError as error:
        return ("ValueError", str(error))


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
            "moderate without dummies and same metal",
            "precise without unit devices, gate direction and distance",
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
        parts = ["M", "X1", "10", "9", "09", "٣", "²", "a²", "\udc80", "", ":", "/"]
        names = ["".join(p) for p in itertools.product(parts, repeat=3)]
        names += ["1" * 4300, "1" * 4301 + "/M1", "M1/" + "²" * 300]
        crate = _crate_normal_names(names, sys.get_int_max_str_digits())
        for name, outcome in zip(names, crate):
            self.assertEqual(
                outcome, _outcome(lambda: matching_rules.normal_name(name)), name
            )

    def test_a_group_s_name_within_python_s_limit(self) -> None:
        """A member's number is read within the limit of an int's digits
        that Python is set to at the call: its least, 640, none, 0, and its
        default."""
        default = sys.get_int_max_str_digits()
        names = ["M" + "1" * n + "/M2" for n in (640, 641, 4300, 4301, 5000)]
        try:
            for limit in (640, 0, default):
                sys.set_int_max_str_digits(limit)
                crate = _crate_normal_names(names, limit)
                for name, outcome in zip(names, crate):
                    self.assertEqual(
                        outcome,
                        _outcome(lambda: matching_rules.normal_name(name)),
                        (limit, len(name)),
                    )
        finally:
            sys.set_int_max_str_digits(default)


if __name__ == "__main__":
    unittest.main()
