# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the adapter's wrapper, drc_check.py's `adapt`, with the wrapper's
dependencies alone, as a caller that depends on it alone runs it: the cells'
refusal raised as its own class, CellError; the system's errors of the
adapter's files in Python's classes, their errno and their file's name; a
temporary directory whose name isn't UTF-8; and a report's unknown fields
kept as protobuf's Python kept them."""

from __future__ import annotations

import errno
import os
import subprocess
import sys
import unittest
from unittest import mock

from ledare.layout import cell_pb2
from ledare.signoff import programs
from ledare.signoff.drc import drc_check
from third_party.drc import report_pb2, rules_pb2


def _varint(value: int) -> bytes:
    written = bytearray()
    while value >= 0x80:
        written.append(value & 0x7F | 0x80)
        value >>= 7
    written.append(value)
    return bytes(written)


def _takes_undecodable_names(directory: bytes) -> bool:
    """Whether the file system takes, in `directory`, a name that holds a
    byte of no UTF-8, found by making one. Linux's file systems take any
    bytes, so there a refusal fails the test rather than skipping its case,
    which a skip's pass would hide. Elsewhere a refusal is the name's
    encoding only where an ASCII name in the same place is made and the
    other is refused with EPERM, as APFS refuses it, or EILSEQ, as a file
    system that holds names to UTF-8 does; any other error is raised."""
    plain = directory + b"/probe-ascii"
    os.mkdir(plain)
    os.rmdir(plain)
    undecodable = directory + b"/probe-\xff"
    try:
        os.mkdir(undecodable)
    except OSError as refused:
        if sys.platform.startswith("linux"):
            raise
        if refused.errno in (errno.EPERM, errno.EILSEQ):
            return False
        raise
    os.rmdir(undecodable)
    return True


class WrapperTest(unittest.TestCase):
    def test_the_cells_refusal_is_a_cell_error(self) -> None:
        with self.assertRaises(drc_check.CELL_ERROR) as raised:
            drc_check.adapt(report_pb2.Report(), cell_pb2.Library(top="absent"))
        self.assertEqual(type(raised.exception).__module__, "ledare.layout.cell")
        self.assertEqual(str(raised.exception), "the library has no cell absent")

    def test_a_missing_file_is_python_s_file_not_found_error(self) -> None:
        missing = f"{os.environ['TEST_TMPDIR']}//missing/./cells.binpb"
        with self.assertRaises(FileNotFoundError) as raised:
            programs.run(
                drc_check.ADAPTER,
                ["--report={report}", f"--cells={missing}", "--drc={drc}"],
                {"report": report_pb2.Report().SerializeToString()},
                ["drc"],
            )
        self.assertEqual(
            str(raised.exception),
            f"{missing}: No such file or directory (os error 2)",
        )

    def test_errno_like_path_is_not_misread_as_legacy_errno(self) -> None:
        missing = "[Errno 123] missing"
        with self.assertRaises(FileNotFoundError) as raised:
            programs.run(
                drc_check.ADAPTER,
                ["--report={report}", f"--cells={missing}", "--drc={drc}"],
                {"report": report_pb2.Report().SerializeToString()},
                ["drc"],
            )
        self.assertEqual(
            str(raised.exception),
            f"{missing}: No such file or directory (os error 2)",
        )
        self.assertIsNone(raised.exception.errno)
        self.assertIsNone(raised.exception.filename)

    def test_unrecognized_non_utf8_argument_uses_lossy_utf8(self) -> None:
        done = subprocess.run(
            [os.fsencode(programs.located(drc_check.ADAPTER)), b"--bad\xff\narg"],
            capture_output=True,
            check=False,
        )
        self.assertEqual(done.returncode, 2)
        self.assertEqual(
            done.stderr.decode("utf-8"),
            "usage: drc_adapt --report=<path> [--cells=<path>] --drc=<path> "
            "[--run-files=<dir> --files=<dir>]\n"
            'drc_adapt: error: unexpected option "--bad\ufffd\\narg"\n',
        )

    def test_a_command_line_is_read_strictly_each_option_once(self) -> None:
        usage = (
            "usage: drc_adapt --report=<path> [--cells=<path>] --drc=<path> "
            "[--run-files=<dir> --files=<dir>]\n"
        )
        for argv, why in [
            (["--report=a", "--report=b", "--drc=d"], "--report given twice"),
            (["--report", "a", "--drc=d"], "--report requires --report=<value>"),
            (["--report=a", "--drc=d", "-h"], 'unexpected option "-h"'),
            (["--report=a", "--drc=d", "--", "x"], 'unexpected argument "--"'),
            (
                ["--report=a", "--drc=d", "--run-files=r"],
                "--run-files and --files go together",
            ),
            (["--drc=d"], "missing --report"),
        ]:
            with self.subTest(argv=argv):
                done = subprocess.run(
                    [programs.located(drc_check.ADAPTER), *argv],
                    capture_output=True,
                    check=False,
                )
                self.assertEqual(done.returncode, 2)
                self.assertEqual(
                    done.stderr.decode("utf-8"), f"{usage}drc_adapt: error: {why}\n"
                )

    def test_a_temporary_directory_of_a_byte_that_isn_t_utf_8(self) -> None:
        base = os.fsencode(os.environ["TEST_TMPDIR"])
        if not _takes_undecodable_names(base):
            self.skipTest(
                "the file system refuses a name that isn't UTF-8, as APFS "
                "does, where Linux's take any bytes, and takes an ASCII one"
            )
        where = base + b"/tmp\xff"
        os.makedirs(where, exist_ok=True)
        with mock.patch.dict(os.environ, {"TEST_TMPDIR": os.fsdecode(where)}):
            found = drc_check.adapt(report_pb2.Report(cell="top"))
        self.assertEqual(found.cell, "top")

    def test_a_guideline_s_unknown_fields_are_kept(self) -> None:
        rule = report_pb2.Rule(name="G.1", kind=rules_pb2.guideline)
        unknown = (_varint(100 << 3) + b"\x01") * 1_000_001
        rule.MergeFromString(unknown)
        report = report_pb2.Report(cell="top", guideline_findings=0)
        deck = report.decks.add()
        deck.configuration.id = "guidelines"
        deck.rules.append(rule)
        found = drc_check.adapt(report)
        self.assertEqual(
            found.guidelines[0].SerializeToString(), rule.SerializeToString()
        )


if __name__ == "__main__":
    unittest.main()
