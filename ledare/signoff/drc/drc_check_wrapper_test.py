"""Tests the adapter's wrapper, drc_check.py's `adapt`, with the wrapper's
dependencies alone, as a caller that depends on it alone runs it: the cells'
refusal raised as its own class, CellError; the system's errors of the
adapter's files in Python's classes, their errno and their file's name; a
temporary directory whose name isn't UTF-8; and a report's unknown fields
kept as protobuf's Python kept them."""

from __future__ import annotations

import os
import unittest
from pathlib import Path
from unittest import mock

from drc import report_pb2, rules_pb2
from ledare.layout import cell_pb2
from ledare.signoff import programs
from ledare.signoff.drc import drc_check


def _varint(value: int) -> bytes:
    written = bytearray()
    while value >= 0x80:
        written.append(value & 0x7F | 0x80)
        value >>= 7
    written.append(value)
    return bytes(written)


class WrapperTest(unittest.TestCase):
    def test_the_cells_refusal_is_a_cell_error(self) -> None:
        with self.assertRaises(drc_check.CELL_ERROR) as raised:
            drc_check.adapt(report_pb2.Report(), cell_pb2.Library(top="absent"))
        self.assertEqual(type(raised.exception).__module__, "ledare.layout.cell")
        self.assertEqual(str(raised.exception), "the library has no cell absent")

    def test_a_missing_file_is_python_s_file_not_found_error(self) -> None:
        missing = Path(os.environ["TEST_TMPDIR"]) / "missing" / "cells.binpb"
        with self.assertRaises(FileNotFoundError) as raised:
            programs.run(
                drc_check.ADAPTER,
                ["--report={report}", f"--cells={missing}", "--drc={drc}"],
                {"report": report_pb2.Report().SerializeToString()},
                ["drc"],
            )
        self.assertEqual(raised.exception.args, (2, "No such file or directory"))
        self.assertEqual(raised.exception.filename, str(missing))

    def test_a_temporary_directory_of_a_byte_that_isn_t_utf_8(self) -> None:
        where = os.fsencode(os.environ["TEST_TMPDIR"]) + b"/tmp\xff"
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
