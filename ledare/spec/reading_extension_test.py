# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The expectation core's part of reading spec checks' reports, in Rust,
ledare.spec._reading (reading_extension.rs), imported as reading.py
imports it: reports cross as `ledare.SpecReport`'s bytes both ways, a
measurement, a limit and a condition as their messages' bytes, and words
as strs; the summary is printed through the caller's `print`, a line as
it is made; its errors are ValueErrors in the words that reading.py
raised, of a quantity the caller's error, and an `IndexError` and a
`KeyError` where reading.py raised them; and it is a library of its own,
apart from spec.py's extension and from reports.py's, which the runner
carries. reading_rust_test tests what the crate computes; and
reports_test, chosen_test and datasheet_test the Python API over it."""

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

    def test_words_cross_as_strs_of_their_messages_bytes(self) -> None:
        report = _report("p", 0.5)
        measurement = report.measurements[0]
        measurement.value = 0.015
        measurement.limit.at_most = 0.02
        self.assertEqual(
            _reading.describe_value(measurement.SerializeToString()), "0.015 V"
        )
        self.assertEqual(
            _reading.describe_margin(measurement.SerializeToString(), _Refused),
            "+50.0%",
        )
        self.assertEqual(
            _reading.describe_limit(measurement.limit.SerializeToString()), "<= 0.02"
        )
        self.assertEqual(_reading.item("test_delay", "energy"), "delay: energy")
        self.assertEqual(
            _reading.problems(
                report.SerializeToString(), [(("test_z", "z"), "why")], [], _Refused
            ),
            [
                "the spec before layout takes no entries, but the target lists z: z for it"
            ],
        )
        self.assertEqual(
            dict(_reading.unsimulated_kinds()),
            {
                "gradients": "under the gradients across the die",
                "monte_carlo": "of Monte Carlo samples",
            },
        )

    def test_a_quantity_that_cant_be_written_raises_the_callers_error(self) -> None:
        condition = spec_report_pb2.TestError().condition
        condition.corner = "ss"
        condition.temperature.unit = "degC"
        with self.assertRaisesRegex(_Refused, "^a quantity without its value$"):
            _reading.describe_condition(condition.SerializeToString(), _Refused)

    def test_a_groups_condition_says_the_axes_that_it_lacks(self) -> None:
        # A group of a reduction over conditions records the axes that it
        # keeps alone, which reading.py's words say as the runner's do.
        condition = spec_report_pb2.TestError().condition
        condition.corner = "ss"
        condition.vdd.value = 1.98
        condition.vdd.unit = "V"
        self.assertEqual(
            _reading.describe_condition(condition.SerializeToString(), _Refused),
            "ss, vdd 1.98 V, over temperature",
        )

    def test_an_empty_lists_last_and_an_unknown_kind_raise_as_python(self) -> None:
        report = _report("p", 0.5)
        report.supply_cap.capped.add(test="test_delay")
        with self.assertRaisesRegex(IndexError, "^list index out of range$"):
            _reading.describe_supply_cap(report.SerializeToString())
        with self.assertRaises(KeyError) as raised:
            _reading.describe_unsimulated([("noise", "why")])
        self.assertEqual(raised.exception.args, ("noise",))

    def test_the_summary_prints_each_line_as_it_is_made(self) -> None:
        report = _report("p", 0.5)
        report.expectations.add(test="t", label="x", passed=True, evaluations=1)
        worst = report.expectations[0].worst
        worst.CopyFrom(report.measurements[0])
        printed: list[str] = []
        _reading.print_summary(
            report.SerializeToString(), [], {}, _Refused, printed.append
        )
        self.assertEqual(
            printed,
            [
                "Spec report for b on p (m), before layout:",
                "  PASS t/x: worst 0 V (in [0, 0], margin +50.0%) over 1 conditions",
            ],
        )
        # What it printed before a line that can't be made stays printed.
        worst.no_relative_margin = True
        worst.unit = "volt"
        printed.clear()
        with self.assertRaises(_Refused):
            _reading.print_summary(
                report.SerializeToString(), [], {}, _Refused, printed.append
            )
        self.assertEqual(printed, ["Spec report for b on p (m), before layout:"])


class _Refused(ValueError):
    """The caller's error of a quantity, as reading.py gives quantity.py's
    `QuantityError`."""


if __name__ == "__main__":
    unittest.main()
