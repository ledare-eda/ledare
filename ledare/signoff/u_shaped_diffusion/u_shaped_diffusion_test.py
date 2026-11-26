"""Tests the sign-off test's judgement (signoff/answers_reading.py's
`signoff_problems`) of the U-shaped diffusion's finding of two Us on one
net, and of one, which a block's decline pins: the reports that the
sign-off program wrote of them (u_shaped_diffusion_fixtures.py, `hand_one`
and `hand_two`), the check's findings of them. The check's own tests are
Rust's, on the fixtures (u_shaped_diffusion_fixtures_test.rs), and the
program's reports of them are the golden test's."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import listing
from ledare.signoff import answers_reading, report_pb2

HAZARD = "u_shaped_diffusion"


def _findings(fixture: str) -> list[report_pb2.SignoffFinding]:
    """The check's findings in the report of `fixture` on gf180mcuD."""
    rlocation = f"_main/ledare/signoff/u_shaped_diffusion/fixtures/{fixture}_gf180mcuD.report.binpb"
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    whole = report_pb2.SignoffReport.FromString(Path(located).read_bytes())
    return [f for f in whole.findings if f.hazard == HAZARD]


class DeclineTest(unittest.TestCase):
    def test_a_decline_is_of_as_many_us_as_it_states(self) -> None:
        """Two Us on one net, each named by it, are one finding of two Us,
        which a decline of one U refuses and one of two accepts; one U more
        under a declined item fails the decline."""
        for fixture, count in (("hand_one", 1), ("hand_two", 2)):
            with self.subTest(count=count):
                found = _findings(fixture)
                self.assertEqual([(f.item, f.value) for f in found], [("n", count)])
                report = report_pb2.SignoffReport(
                    cell="hand", pdk="gf180mcuD", findings=found
                )
                for pinned in (1, 2):
                    # A float, as the exceptions file's `at_most` is.
                    known = {HAZARD: {"n": listing.Entry("a test's", float(pinned))}}
                    problems = answers_reading.signoff_problems(report, known)
                    if pinned == count:
                        self.assertEqual(problems, [])
                    else:
                        (problem,) = problems
                        self.assertIn(
                            f"has {count} U{'s' if count > 1 else ''}, not the "
                            f"{pinned} that its guideline_decline pins",
                            problem,
                        )


if __name__ == "__main__":
    unittest.main()
