# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The program of each spec check's `<check>_report_text_test`
(report_text.py): it passes a report in Python's text of what it holds,
and fails one in any other, naming its first line that differs."""

import unittest

from google.protobuf import text_format

from ledare.spec import measurement_pb2, report_text, spec_report_pb2


def _report() -> spec_report_pb2.SpecReport:
    report = spec_report_pb2.SpecReport(block="//b:b", pdk="sky130A")
    report.measurements.add(test="t", label="x", value=1e-5, unit="µm", margin=-0.0)
    report.measurements[0].limit.CopyFrom(measurement_pb2.Limit(at_least=0.0))
    return report


class ReportTextTest(unittest.TestCase):
    def test_pythons_text_passes(self) -> None:
        written = text_format.MessageToString(_report())
        self.assertEqual(report_text.problems("r", written), [])

    def test_a_double_written_otherwise_fails(self) -> None:
        written = text_format.MessageToString(_report()).replace("1e-05", "1e-5")
        self.assertEqual(
            report_text.problems("r", written),
            [
                "r isn't Python's text of what it holds, at line 6: "
                "'  value: 1e-5\\n' where Python writes '  value: 1e-05\\n'"
            ],
        )

    def test_fields_out_of_their_numbers_order_fail(self) -> None:
        written = 'pdk: "sky130A"\nblock: "//b:b"\n'
        self.assertEqual(
            report_text.problems("r", written),
            [
                "r isn't Python's text of what it holds, at line 1: "
                "'pdk: \"sky130A\"\\n' where Python writes 'block: \"//b:b\"\\n'"
            ],
        )

    def test_a_missing_or_extra_line_fails(self) -> None:
        written = text_format.MessageToString(_report())
        self.assertEqual(
            report_text.problems("r", written + "\n"),
            [
                "r isn't Python's text of what it holds, at line 13: "
                "'\\n', which Python doesn't write"
            ],
        )
        self.assertEqual(
            report_text.problems("r", written.removesuffix("\n")),
            [
                "r isn't Python's text of what it holds, at line 12: "
                "'}' where Python writes '}\\n'"
            ],
        )

    def test_no_report_fails(self) -> None:
        self.assertEqual(report_text.main([]), 1)


if __name__ == "__main__":
    unittest.main()
