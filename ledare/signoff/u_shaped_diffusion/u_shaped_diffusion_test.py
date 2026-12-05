# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off test's judgement (the answers program's `signoff`
mode, whose problems are the crate's `signoff_problems`) of the U-shaped
diffusion's finding of two Us on one
net, and of one, which a block's decline pins: the reports that the
sign-off program wrote of them (u_shaped_diffusion_fixtures.py, `hand_one`
and `hand_two`), the check's findings of them. The check's own tests are
Rust's, on the fixtures (u_shaped_diffusion_fixtures_test.rs), and the
program's reports of them are the golden test's."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import exceptions_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff import report_pb2
from ledare.signoff.reading_tests import processes

HAZARD = "u_shaped_diffusion"


def _findings(fixture: str) -> list[report_pb2.SignoffFinding]:
    """The check's findings in the report of `fixture` on gf180mcuD."""
    rlocation = own_path(
        f"ledare/signoff/u_shaped_diffusion/fixtures/{fixture}_gf180mcuD.report.binpb"
    )
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    whole = report_pb2.SignoffReport.FromString(Path(located).read_bytes())
    return [f for f in whole.findings if f.hazard == HAZARD]


def _signoff(report: report_pb2.SignoffReport, pinned: int) -> tuple[int, list[str]]:
    """The sign-off test's exit status and the problems that it printed
    (`_problems`), of `report`, its net n's Us declined at `pinned`, as the
    answers program gives them."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "signoff_report.binpb"
        path.write_bytes(report.SerializeToString())
        listed = Path(directory) / f"{HAZARD}.binpb"
        # A float, as the exceptions file's `at_most` is.
        listed.write_bytes(
            exceptions_pb2.CheckExceptions(
                check=HAZARD,
                items=[
                    exceptions_pb2.ExtractedItem(
                        name="n", at_most=float(pinned), why="a test's"
                    )
                ],
            ).SerializeToString()
        )
        code, printed = processes.run(
            processes.ANSWERS,
            [
                "signoff",
                f"--report={path}",
                f"--config={signoff_lib.tool_config_path(pdk_testing.load(report.pdk))}",
                f"--listed={HAZARD}|{listed}",
            ],
            directory,
        )
    return code, _problems(printed)


def _problems(printed: str) -> list[str]:
    """The problems that the sign-off test printed, in their order: each
    line, its indent taken off, under its heading, "The sign-off check
    fails:" (reading_tests/files.rs's `print_problems`); none where it
    printed none."""
    lines = printed.splitlines()
    if "The sign-off check fails:" not in lines:
        return []
    at = lines.index("The sign-off check fails:") + 1
    found: list[str] = []
    while at < len(lines) and lines[at].startswith("  "):
        found.append(lines[at][2:])
        at += 1
    return found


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
                    code, problems = _signoff(report, pinned)
                    if pinned == count:
                        self.assertEqual((code, problems), (0, []))
                    else:
                        self.assertEqual(code, 1, problems)
                        (problem,) = problems
                        self.assertIn(
                            f"has {count} U{'s' if count > 1 else ''}, not the "
                            f"{pinned} that its guideline_decline pins",
                            problem,
                        )


if __name__ == "__main__":
    unittest.main()
