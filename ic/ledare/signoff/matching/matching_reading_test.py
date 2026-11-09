"""Tests of the matching test's verdict on what a target takes of Ledare's
estimates that held its groups (`as_taken`), on reports made up for it."""

from __future__ import annotations

import unittest

from ic.ledare import listing
from ic.ledare.signoff import verification_pb2
from ic.ledare.signoff.matching import matching_reading

_ESTIMATE = "estimated_matched_sizes"


def _report(held: int = 1) -> verification_pb2.MatchingReport:
    """A moderate pair on sky130A that meets every rule but the non-minimum
    size of Ledare's estimate, twice the least, of which its L is 1.5
    times."""
    report = verification_pb2.MatchingReport(cell="pair", pdk="sky130A")
    group = report.groups.add(name="M1/M2", level="moderate", meets="minimal")
    for rule in matching_reading.RULES:
        if matching_reading.RULES[rule] in ("minimal", "moderate"):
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


if __name__ == "__main__":
    unittest.main()
