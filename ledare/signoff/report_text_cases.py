# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes the reports that report_files_test.py wrote, built field by field
as it built them, each one's bytes by protobuf's own serializer and its text
by protobuf's `text_format`, run by CPython, as a `ReportTextCases` protobuf
for `report_files_rust_test`, which holds the crate's text to them: a nested
electromigration report at its fields' edges, a net's amperes of -0.0, its
layer's known why of a non-ASCII letter, quotes and a newline and its
at_most NaN, the layer's worst wire of an infinite current and a judged one
of 0.0 set, and an over wire's shapes, one of a NUL and U+2028; a voltage
report of its cell; a sign-off report whose checked hazard holds a tab; and
an empty LVS report. Holds no judging code."""

from __future__ import annotations

import math
import sys
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message

from ledare.signoff import report_pb2, verification_pb2
from ledare.signoff.report_text_cases_pb2 import ReportTextCase, ReportTextCases
from ledare.signoff.voltages import voltages_report_pb2


def reports() -> list[Message]:
    """report_files_test.py's `test_reports_are_written_as_pythons`'s."""
    em = verification_pb2.ElectromigrationReport(cell="inv", pdk="gf180mcuD")
    net = em.nets.add(net="vdd", amperes=-0.0)
    layer = net.layers.add(layer="m1", known='é "quoted"\n', at_most=math.nan)
    layer.worst.value_ma = math.inf
    layer.worst.judged_value_ma = 0.0
    layer.over.add().shapes.extend(["(0, 0)-(1, 1) um", "\x00 "])
    voltages = voltages_report_pb2.VoltagesReport(cell="inv")
    signoff = report_pb2.SignoffReport(cell="inv", checked=["a\tb"])
    return [em, voltages, signoff, verification_pb2.LvsReport()]


def cases() -> ReportTextCases:
    written = ReportTextCases()
    for report in reports():
        descriptor = report.DESCRIPTOR
        assert descriptor is not None
        written.cases.append(
            ReportTextCase(
                name=descriptor.full_name,
                report=report.SerializeToString(),
                text=text_format.MessageToString(report),
            )
        )
    return written


if __name__ == "__main__":
    Path(sys.argv[1]).write_bytes(cases().SerializeToString())
