# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off test's verdict (the answers program's
`signoff`) on the guard rings' findings: the report that the sign-off
program wrote of rings whose n-ring leaves room within it for another row of
contacts, on gf180mcuD (guard_rings_fixtures.py, `gap`). The check's own
tests are Rust's, on the fixtures (guard_rings_fixtures_test.rs), and the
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
from ledare.signoff.reading_tests import processes, shortfalls_pb2

REPORT = own_path("ledare/signoff/guard_rings/fixtures/gap_gf180mcuD.report.binpb")

# The hazards whose decline pins how many of what it counts its item names,
# its finding's value (answers_reading.rs's `COUNTED`): the Us of a net.
# Named here, as no output of the answers program says which hazards it
# counts. It guards the hazards that the fixture falls short of alone: one
# of them that the crate comes to count fails `test_a_declined_room_passes`,
# its decline pinning no count, until it is named here too; a hazard that
# the fixture doesn't fall short of passes whether it is named or not.
COUNTED = ("u_shaped_diffusion",)

# What the test says where a hazard that the crate counts isn't named.
UNNAMED = (
    "a hazard whose decline pins a count may be missing from this test's "
    "COUNTED, beside answers_reading.rs's COUNTED"
)


def _report() -> bytes:
    files = runfiles.Create()
    located = files.Rlocation(REPORT) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{REPORT} is not in the runfiles")
    return Path(located).read_bytes()


def _shortfalls(report: report_pb2.SignoffReport) -> list[str]:
    """The findings of `report` that fall short, each "<hazard>: <item>",
    as the answers program's `counts` mode writes them (answers_tests/
    counts.rs), whose judge is the sign-off test's."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "signoff_report.binpb"
        path.write_bytes(report.SerializeToString())
        out = Path(directory) / "shortfalls.binpb"
        code, _ = processes.run(
            processes.ANSWERS,
            ["counts", "--check=signoff", f"--report={path}", f"--out={out}"],
            directory,
        )
        assert code == 0, code
        return list(shortfalls_pb2.Shortfalls.FromString(out.read_bytes()).keys)


def _falls_short(finding: report_pb2.SignoffFinding, pdk: str) -> bool:
    """Whether `finding` falls short, as the answers program judges it of a
    report of it alone (`_shortfalls`)."""
    return bool(_shortfalls(report_pb2.SignoffReport(pdk=pdk, findings=[finding])))


def _others(
    found: report_pb2.SignoffReport,
) -> list[tuple[str, str, float | None, str]]:
    """The entries that list `found`'s shortfalls but the guard rings'
    rooms, the subject: each finding that falls short, judged alone, by its
    hazard and item; a counted hazard's by its own value, which its decline
    pins (`COUNTED`), the others' with no `at_most`; once each, sorted."""
    return sorted(
        {
            (
                f.hazard,
                f.item,
                float(round(f.value)) if f.hazard in COUNTED else None,
                "not the subject",
            )
            for f in found.findings
            if _falls_short(f, found.pdk)
            and (f.hazard != "guard_rings" or f.item.endswith(" width"))
        },
        key=lambda e: (e[0], e[1]),
    )


class OthersTest(unittest.TestCase):
    def test_a_count_is_pinned_of_the_findings_that_fall_short(self) -> None:
        """Of two findings of one item, a shortfall of 2 Us and then 1 U at
        its figure, which passes, the decline pins the shortfall's 2."""
        found = report_pb2.SignoffReport(pdk="gf180mcuD")
        for value in (2, 1):
            found.findings.add(
                hazard="u_shaped_diffusion",
                item="n",
                value=value,
                limit=1,
                ratio=value,
            )
        self.assertEqual(
            _others(found), [("u_shaped_diffusion", "n", 2.0, "not the subject")]
        )


class SignoffTestTest(unittest.TestCase):
    """The sign-off test (the answers program's `signoff`) of a
    report whose ring has room within it: it fails, but where the block
    declines the item; a decline of an item that doesn't fall short is
    refused."""

    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = self.directory / "signoff_report.binpb"
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()
        self.report.write_bytes(_report())
        # The fixture's other shortfalls, its rows' unbutted sources, its
        # rings' metal at its least and the Us of their outlines, which
        # aren't the subject here.
        self.others = _others(report_pb2.SignoffReport.FromString(_report()))

    def _test(self, *entries: tuple[str, str, float | None, str]) -> tuple[int, str]:
        by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
        for check, item, at_most, why in (*self.others, *entries):
            message = by_check.setdefault(
                check, exceptions_pb2.CheckExceptions(check=check)
            )
            added = message.items.add(name=item, why=why)
            if at_most is not None:
                added.at_most = at_most
        listed: list[str] = []
        with tempfile.TemporaryDirectory(dir=self.directory) as listed_dir:
            for check, message in by_check.items():
                path = Path(listed_dir) / f"{check}.binpb"
                path.write_bytes(message.SerializeToString())
                listed.append(f"--listed={check}|{path}")
            code, printed = processes.run(
                processes.ANSWERS,
                [
                    "signoff",
                    f"--report={self.report}",
                    f"--config={signoff_lib.tool_config_path(pdk_testing.load('gf180mcuD'))}",
                    *listed,
                ],
                self.outputs,
            )
        return code, " ".join(printed.split())

    def test_an_undeclined_room_fails(self) -> None:
        code, printed = self._test()
        self.assertEqual(code, 1, printed)
        self.assertIn("guard_rings: nring: top room", printed)

    def test_a_declined_room_passes(self) -> None:
        code, printed = self._test(("guard_rings", "nring: top room", None, "a test's"))
        self.assertEqual(code, 0, f"{printed}\n({UNNAMED})")

    def test_a_stale_decline_is_refused(self) -> None:
        code, printed = self._test(
            ("guard_rings", "nring: top room", None, "a test's"),
            ("guard_rings", "nring: left room", None, "a stale one"),
        )
        self.assertEqual(code, 1, printed)
        self.assertIn("guard_rings's nring: left room", printed)
        self.assertIn("doesn't fall short", printed)


if __name__ == "__main__":
    unittest.main()
