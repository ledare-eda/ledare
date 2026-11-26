"""Tests of the matching test's verdict on what a target takes of Ledare's
estimates that held its groups (`as_taken`), on reports made up for it; the
crate's copy of matching_rules.py, which the check's program keeps, held to
it; and a str that crosses to the binding as its code points."""

from __future__ import annotations

import itertools
import math
import random
import sys
import unittest
from collections.abc import Callable

from ledare import listing
from ledare.signoff import verification_pb2
from ledare.signoff.matching import _matching_reading, matching_reading, matching_rules

_ESTIMATE = "estimated_matched_sizes"


def _report(held: int = 1) -> verification_pb2.MatchingReport:
    """A moderate pair on sky130A that meets every rule but the non-minimum
    size of Ledare's estimate, twice the least, of which its L is 1.5
    times."""
    report = verification_pb2.MatchingReport(cell="pair", pdk="sky130A")
    group = report.groups.add(name="M1/M2", level="moderate", meets="minimal")
    for rule in matching_rules.RULES:
        if matching_rules.RULES[rule] in ("minimal", "moderate"):
            group.rules.add(rule=rule, passed=True)
    (size,) = [r for r in group.rules if r.rule == "non-minimum size"]
    size.value, size.limit, size.passed = 1.5, 2.0, False
    size.detail = "the L of M1 and M2, 0.225 um, 1.50 times the least: below 2 times"
    size.estimate = _ESTIMATE
    report.estimated.add(
        hazard="matching",
        field="sizes",
        estimate=_ESTIMATE,
        firmness="Ledare's rough estimate",
        held=held,
    )
    return report


def _taken(
    declined: tuple[str, ...] = (),
    overridden: tuple[str, ...] = (),
    figures: tuple[str, ...] = (),
) -> listing.Taken:
    return listing.taken(declined, overridden, figures, "sky130A")


class AsTakenTest(unittest.TestCase):
    def test_a_decline_drops_the_rule_and_its_level_is_met(self) -> None:
        report = _report()
        problems = matching_reading.as_taken(
            report, _taken(declined=(f"{_ESTIMATE}|a test's",))
        )
        self.assertEqual(problems, [])
        (group,) = report.groups
        self.assertNotIn("non-minimum size", [r.rule for r in group.rules])
        self.assertEqual(group.meets, "moderate")
        self.assertEqual(matching_reading.problems(report), [])

    def test_an_override_holds_the_rule_to_the_blocks_figure(self) -> None:
        """Its value, the least ratio, against the block's multiple, which
        its detail says, and its level met again."""
        report = _report()
        problems = matching_reading.as_taken(
            report,
            _taken(
                overridden=(f"sky130A|{_ESTIMATE}|a test's",),
                figures=(f"sky130A|{_ESTIMATE}||1.5",),
            ),
        )
        self.assertEqual(problems, [])
        (group,) = report.groups
        (size,) = [r for r in group.rules if r.rule == "non-minimum size"]
        self.assertEqual((size.limit, size.passed), (1.5, True))
        self.assertIn("held to 1.5 times, the block's own figure", size.detail)
        self.assertEqual(group.meets, "moderate")
        report = _report()
        matching_reading.as_taken(
            report,
            _taken(
                overridden=(f"sky130A|{_ESTIMATE}|a test's",),
                figures=(f"sky130A|{_ESTIMATE}||1.6",),
            ),
        )
        (size,) = [r for r in report.groups[0].rules if r.rule == "non-minimum size"]
        self.assertFalse(size.passed)

    def test_what_nothing_rests_on_is_refused(self) -> None:
        """A decline where the check held no group to the estimate, and an
        override of the estimate's own figure."""
        problems = matching_reading.as_taken(
            _report(held=0), _taken(declined=(f"{_ESTIMATE}|a test's",))
        )
        self.assertEqual(len(problems), 1)
        self.assertIn("held nothing in the block to it", problems[0])
        problems = matching_reading.as_taken(
            _report(),
            _taken(
                overridden=(f"sky130A|{_ESTIMATE}|a test's",),
                figures=(f"sky130A|{_ESTIMATE}||2",),
            ),
        )
        self.assertEqual(len(problems), 1)
        self.assertIn("own figure, 2", problems[0])


def _crate_normal_name(name: str) -> str:
    """The crate's `normal_name`, through the binding, raising its
    ValueError as the Python's does."""
    normal, refused = _matching_reading.normal_name(
        name.encode("utf-8", "surrogatepass")
    )
    if refused is not None:
        raise ValueError(refused)
    assert normal is not None
    return normal


def _outcome(call: Callable[[], object]) -> tuple[str, object]:
    """What `call` returns, or the words of the ValueError that it raises."""
    try:
        return ("value", call())
    except ValueError as error:
        return ("ValueError", str(error))


class CopyTest(unittest.TestCase):
    """The crate `matching_rules` is a copy of matching_rules.py, which the
    check's program keeps until it is Rust: an edit of either fails here."""

    def test_the_rules_and_their_levels(self) -> None:
        self.assertEqual(_matching_reading.rules(), list(matching_rules.RULES.items()))

    def test_a_figure_to_three_digits(self) -> None:
        """At each place's rounding boundary, a half there and the floats
        either side of it, signed zeros, NaN, the infinities, and magnitudes
        from the least subnormal to the greatest float."""
        values = [0.0, -0.0, math.nan, math.inf, -math.inf, 5e-324, -5e-324]
        values += [sys.float_info.max, -sys.float_info.max, sys.float_info.min]
        for place in range(-320, 309):
            for digits in ("1.005", "1.235", "1.245", "9.995", "9.9995", "4.6412", "1"):
                try:
                    exact = float(f"{digits}e{place}")
                except OverflowError:
                    continue
                for value in (exact, -exact):
                    values += [
                        value,
                        math.nextafter(value, math.inf),
                        math.nextafter(value, -math.inf),
                    ]
        rng = random.Random(3)
        values += [
            rng.uniform(-1, 1) * 10.0 ** rng.randrange(-300, 300) for _ in range(3000)
        ]
        for value in values:
            self.assertEqual(
                _matching_reading.three_digits(value),
                matching_rules.three_digits(value),
                repr(value),
            )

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
        for _ in range(3000):
            passed = {
                r: rng.random() < 0.8 for r in rng.sample(rules, rng.randrange(19))
            }
            unmeasured = rng.sample(rules, rng.randrange(3))
            level = rng.choice(levels)
            self.assertEqual(
                _matching_reading.meets(list(passed.items()), level, unmeasured),
                matching_rules.meets(passed, level, unmeasured),
                (passed, level, unmeasured),
            )

    def test_a_group_s_name(self) -> None:
        parts = ["M", "X1", "10", "9", "09", "٣", "²", "a²", "\udc80", "", ":", "/"]
        names = ["".join(p) for p in itertools.product(parts, repeat=3)]
        names += ["1" * 4300, "1" * 4301 + "/M1", "M1/" + "²" * 300]
        for name in names:
            self.assertEqual(
                _outcome(lambda: _crate_normal_name(name)),
                _outcome(lambda: matching_rules.normal_name(name)),
                name,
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
                for name in names:
                    self.assertEqual(
                        _outcome(lambda: _crate_normal_name(name)),
                        _outcome(lambda: matching_rules.normal_name(name)),
                        (limit, len(name)),
                    )
        finally:
            sys.set_int_max_str_digits(default)


class UnknownFieldsTest(unittest.TestCase):
    """A field that Python's protobuf keeps as unknown, of the report or of
    a group, a varint at a string's number, is none to the binding, as it
    was none to the Python's verdict."""

    def test_of_the_report_and_of_a_group(self) -> None:
        def unknown() -> verification_pb2.MatchingReport:
            report = _report()
            report.MergeFromString(b"\x10\x01")
            report.groups[0].MergeFromString(b"\x08\x01")
            return report

        clean, report = _report(), unknown()
        self.assertEqual(
            matching_reading.summary(report), matching_reading.summary(clean)
        )
        self.assertEqual(
            matching_reading.problems(report), matching_reading.problems(clean)
        )
        self.assertEqual(
            [r.rule for r in matching_reading.shortfalls(report.groups[0])],
            [r.rule for r in matching_reading.shortfalls(clean.groups[0])],
        )
        known = {"M1/M2": {"non-minimum size": "why"}}
        matching_reading.mark_known(report, known)
        matching_reading.mark_known(clean, known)
        taken = _taken()
        self.assertEqual(
            matching_reading.as_taken(report, taken),
            matching_reading.as_taken(clean, taken),
        )
        expected = unknown()
        expected.CopyFrom(clean)
        expected.MergeFromString(b"\x10\x01")
        expected.groups[0].MergeFromString(b"\x08\x01")
        self.assertEqual(
            report.SerializeToString(deterministic=True),
            expected.SerializeToString(deterministic=True),
        )


class CrossingTest(unittest.TestCase):
    """A str crosses to the binding as its code points, a lone surrogate
    among them, as the Python held it."""

    def test_a_lone_surrogate(self) -> None:
        self.assertEqual(
            matching_reading.rules_of(
                {"M\udc80/M1: dummies": listing.Entry("\ud800", None)}
            ),
            {"M1/M\udc80": {"dummies": "\ud800"}},
        )
        # The message refuses the entry's words, as it refused the Python's,
        # after the marks before them.
        report = _report()
        with self.assertRaises(UnicodeEncodeError):
            matching_reading.mark_known(
                report,
                {"M2/M1": {"dummies": "on purpose", "same \ud800": "why"}},
            )
        (dummies,) = [r for r in report.groups[0].rules if r.rule == "dummies"]
        self.assertEqual(dummies.known, "on purpose")
        self.assertEqual(list(report.unknown), [])


if __name__ == "__main__":
    unittest.main()
