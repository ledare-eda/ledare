"""Tests the sign-off test's verdict (signoff/answers_reading.py's
`signoff`) on the guard rings' findings: the report that the sign-off
program wrote of rings whose n-ring leaves room within it for another row of
contacts, on gf180mcuD (guard_rings_fixtures.py, `gap`). The check's own
tests are Rust's, on the fixtures (guard_rings_fixtures_test.rs), and the
program's reports of them are the golden test's."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare import exceptions_pb2
from ledare.signoff import answers_reading, report_pb2

REPORT = "_main/ledare/signoff/guard_rings/fixtures/gap_gf180mcuD.report.binpb"


def _report() -> bytes:
    files = runfiles.Create()
    located = files.Rlocation(REPORT) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{REPORT} is not in the runfiles")
    return Path(located).read_bytes()


class SignoffTestTest(unittest.TestCase):
    """The sign-off test (signoff/answers_reading.py's `signoff`) of a
    report whose ring has room within it: it fails, but where the block
    declines the item; a decline of an item that doesn't fall short is
    refused."""

    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = self.directory / "signoff_report.binpb"
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()
        self.report.write_bytes(_report())
        found = report_pb2.SignoffReport.FromString(_report())
        # The fixture's other shortfalls, its rows' unbutted sources, its
        # rings' metal at its least and the Us of their outlines, which
        # aren't the subject here.
        self.others: list[tuple[str, str, float | None, str]] = sorted(
            {
                (
                    f.hazard,
                    f.item,
                    float(round(f.value))
                    if f.hazard in answers_reading.COUNTED
                    else None,
                    "not the subject",
                )
                for f in found.findings
                if answers_reading.falls_short(f)
                and (f.hazard != "guard_rings" or f.item.endswith(" width"))
            },
            key=lambda e: (e[0], e[1]),
        )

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
            printed = io.StringIO()
            with (
                mock.patch.dict(
                    os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": str(self.outputs)}
                ),
                contextlib.redirect_stdout(printed),
            ):
                code = answers_reading.main(
                    ["signoff", f"--report={self.report}", *listed]
                )
        return code, " ".join(printed.getvalue().split())

    def test_an_undeclined_room_fails(self) -> None:
        code, printed = self._test()
        self.assertEqual(code, 1, printed)
        self.assertIn("guard_rings: nring: top room", printed)

    def test_a_declined_room_passes(self) -> None:
        code, printed = self._test(("guard_rings", "nring: top room", None, "a test's"))
        self.assertEqual(code, 0, printed)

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
