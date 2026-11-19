"""The expectation core's part of reading spec checks' reports, in Rust,
ledare.spec._reading (reading_extension.rs), imported as reading.py
imports it: reports cross as `ledare.SpecReport`'s bytes both ways; its
errors are ValueErrors in the words that reading.py raised; and it is a
library of its own, apart from spec.py's extension and from reports.py's,
which the runner carries. reading_rust_test tests what the crate computes,
and spec_test, reports_test and datasheet_test the Python API over it."""

import math
import sys
import unittest

from ledare.spec import _reading, spec_report_pb2


def _report(pdk: str, relative: float) -> spec_report_pb2.SpecReport:
    report = spec_report_pb2.SpecReport(block="b", pdk=pdk, module="m")
    report.measurements.add(
        test="t", label="x", unit="V", relative_margin=relative, passed=relative > 0
    )
    return report


def _merged(*reports: spec_report_pb2.SpecReport) -> list[spec_report_pb2.SpecReport]:
    return [
        spec_report_pb2.SpecReport.FromString(merged)
        for merged in _reading.merge([r.SerializeToString() for r in reports])
    ]


class ReadingExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_reading.__file__.endswith("ledare/spec/_reading.so"))

    def test_it_is_apart_from_the_other_extensions(self) -> None:
        self.assertNotIn("ledare.spec._expectations", sys.modules)
        self.assertNotIn("ledare.spec._reports", sys.modules)
        self.assertNotIn("ledare.layout._core", sys.modules)
        self.assertNotIn("ledare.quantity._quantity", sys.modules)

    def test_merged_reports_cross_as_their_bytes(self) -> None:
        first = _report("p", 0.5)
        first.supply_cap.SetInParent()
        merged = _merged(first, _report("q", 0.75), _report("p", -0.0))
        self.assertEqual([r.pdk for r in merged], ["p", "q"])
        (summary,) = merged[0].expectations
        self.assertEqual((summary.evaluations, summary.failures), (2, 1))
        # The failing -0 is the worst, its sign kept.
        self.assertEqual(math.copysign(1.0, summary.worst.relative_margin), -1.0)
        # The first shard's other fields, a message set empty too.
        self.assertTrue(merged[0].HasField("supply_cap"))
        self.assertEqual(_reading.merge([]), [])

    def test_a_large_merged_report_reads_again(self) -> None:
        """A merge of many shards decodes when it is read again, past
        buffa's default budget of the memory that a report's repeated
        fields expand into, as Python's protobuf reads it."""
        shard = _report("p", 0.5)
        for _ in range(4999):
            shard.measurements.add().CopyFrom(shard.measurements[0])
        (merged,) = _reading.merge([shard.SerializeToString()] * 20)
        (again,) = _merged(spec_report_pb2.SpecReport.FromString(merged))
        self.assertEqual(len(again.measurements), 100_000)
        self.assertEqual(again.expectations[0].evaluations, 100_000)

    def test_its_errors_are_value_errors_in_reading_pys_words(self) -> None:
        other = _report("p", 0.25)
        other.lvs.gds_sha256 = "a"
        with self.assertRaisesRegex(
            ValueError, "^cannot combine shards with different LVS reports$"
        ):
            _merged(_report("p", 0.5), other)
        with self.assertRaisesRegex(ValueError, "^a report doesn't decode"):
            _reading.merge([b"\xff"])


if __name__ == "__main__":
    unittest.main()
