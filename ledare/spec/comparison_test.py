"""comparison.py's tests, on the reports of Ledare's own fixture
(ledare/tests/spec_comparison_test): its Python spec's check and the same
check of its spec of data, in one shard and in two, which compare, records
whose conditions hold an axis of the block's own among them, and what
the comparison refuses of the spec of data's changed, each record named by
its test, condition and label, and its number among those where a report
holds several: a changed figure, a figure moved beyond its tolerance and one
moved within it, a listed figure that moves nowhere, a missing test, a
record that only one report holds, another order, an error of one, a
record of a name that a report repeats, an error more at a test and
condition, a summary that a merge would rebuild, the rest of a later
shard's report, and shards of another count.

Usage: comparison_test <the Python check's report> <the spec of data's>
    <the sharded Python check's two> <the sharded spec of data's two>
"""

from __future__ import annotations

import contextlib
import io
import math
import sys
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format

from ledare.spec import comparison, measurement_pb2, reading, spec_report_pb2

PYTHON: str = ""
DATA: str = ""
PYTHON_SHARDS: list[str] = []
DATA_SHARDS: list[str] = []

# The fixture's records, as a failure names them: its test of two corners,
# at tt, its test of an axis of the block's own, at tt and its first level,
# and its test of the nominal condition.
CURRENT_TT = "test_current at tt, 27 °C, vdd 3.3 V: current"
CURRENT_SS = "test_current at ss, 27 °C, vdd 3.3 V: current"
DRIVEN_TT = "test_driven at tt, 27 °C, vdd 3.3 V, level=0.25: driven"
FLOWING = "test_flowing at tt, 27 °C, vdd 3.3 V: flowing"


def written(
    directory: Path, name: str, reports: Sequence[spec_report_pb2.SpecReport]
) -> list[str]:
    """`reports`, a check's shards, written as a check writes them, as
    `<name>_report_<n>.txtpb` in `directory`."""
    paths = []
    for index, report in enumerate(reports):
        path = directory / f"{name}_report_{index}.txtpb"
        path.write_text(text_format.MessageToString(report))
        paths.append(str(path))
    return paths


def run(python: Sequence[str], data: Sequence[str]) -> tuple[int, str]:
    """The comparison's test of the reports at `python` and `data`: its
    verdict and what it prints."""
    printed = io.StringIO()
    with contextlib.redirect_stdout(printed):
        verdict = comparison.main(
            ["--check=held", "--python", *python, "--data", *data]
        )
    return verdict, printed.getvalue()


class ComparisonTest(unittest.TestCase):
    def setUp(self) -> None:
        # Each as its check wrote it, of one shard, not merged.
        (self.python,) = reading.read([PYTHON])
        (self.data,) = reading.read([DATA])

    def compared(self, moved: dict[str, comparison.Moved] | None = None) -> list[str]:
        return comparison.compare(self.python, self.data, moved or {})

    def test_the_fixture_s_reports_compare(self) -> None:
        self.assertEqual(len(self.python.measurements), 7)
        self.assertEqual(self.compared(), [])

    def test_a_record_s_condition_holds_its_axes_of_the_block_s_own(self) -> None:
        driven = [m for m in self.data.measurements if m.test == "test_driven"]
        self.assertEqual(
            [reading.describe_condition(m.condition) for m in driven],
            [
                "tt, 27 °C, vdd 3.3 V, level=0.25",
                "tt, 27 °C, vdd 3.3 V, level=0.75",
                "ss, 27 °C, vdd 3.3 V, level=0.25",
                "ss, 27 °C, vdd 3.3 V, level=0.75",
            ],
        )
        # A level of another unit is another condition: the record of the
        # one, which the Python's has, and of the other, which it lacks.
        quantity = driven[0].condition.swept[0].quantity
        quantity.value, quantity.unit = 25, "%"
        self.assertEqual(
            self.compared(),
            [
                f"{DRIVEN_TT}: the spec of data's report records none",
                f"{DRIVEN_TT.replace('level=0.25', 'level=25 %')}: the Python "
                "spec's report records none",
            ],
        )

    def test_a_changed_figure_is_refused_by_its_record(self) -> None:
        # At tt, the worst of its test's two corners, which its summary holds.
        current = self.data.measurements[0]
        python = current.value
        current.value = math.nextafter(python, math.inf)
        self.data.expectations[0].worst.value = current.value
        refused = (
            f"{CURRENT_TT}: value is {current.value!r} in the spec of data's "
            f"report, {python!r} in the Python spec's; list it as moved, with "
            "its tolerance and why, or keep it"
        )
        self.assertEqual(
            self.compared(),
            [refused, f"current: current's summary's worst, {refused}"],
        )

    def test_a_figure_moved_within_its_tolerance_is_listed(self) -> None:
        for found in (self.data.measurements[0], self.data.expectations[0].worst):
            if found.condition == self.data.measurements[0].condition:
                found.value *= 1 + 1e-14
        moved = {"current: current": comparison.Moved(1e-12, "its last digits")}
        self.assertEqual(self.compared(moved), [])
        # Beyond it, refused, naming the tolerance.
        failures = self.compared(
            {"current: current": comparison.Moved(1e-15, "its last digits")}
        )
        self.assertTrue(failures)
        self.assertTrue(failures[0].startswith(f"{CURRENT_TT}: value is "), failures[0])
        self.assertIn("beyond its tolerance, 1e-15", failures[0])

    def test_a_figure_moved_to_an_infinity_is_beyond_any_tolerance(self) -> None:
        # A limit made infinite, which a relative tolerance alone would take,
        # as inf <= tolerance * inf for any tolerance.
        condition = self.data.measurements[0].condition
        for found in (self.data.measurements[0], self.data.expectations[0].worst):
            if found.condition == condition:
                kind = found.limit.WhichOneof("kind")
                self.assertIsNotNone(kind)
                if kind == "between":
                    found.limit.between.high = math.inf
                else:
                    setattr(found.limit, kind, math.inf)
        failures = self.compared(
            {"current: current": comparison.Moved(1e-12, "its last digits")}
        )
        self.assertTrue(failures)
        self.assertTrue(failures[0].startswith(f"{CURRENT_TT}: limit."), failures[0])
        self.assertIn("beyond its tolerance, 1e-12", failures[0])

    def test_a_moved_figure_s_other_fields_are_the_python_s(self) -> None:
        self.data.measurements[0].unit = "mA"
        failures = self.compared(
            {"current: current": comparison.Moved(1e-12, "its last digits")}
        )
        self.assertEqual(
            failures,
            [
                f"{CURRENT_TT}: unit is 'mA' in the spec of data's report, 'A' "
                "in the Python spec's"
            ],
        )

    def test_a_listed_figure_that_moves_nowhere_is_refused(self) -> None:
        self.assertEqual(
            self.compared({"flowing: flowing": comparison.Moved(1e-12, "a guess")}),
            [
                "flowing: flowing is listed as moved, and moves nowhere in this "
                "check: remove it from moved"
            ],
        )

    def test_a_missing_test_is_refused_by_its_records(self) -> None:
        for field in ("measurements", "expectations"):
            kept = [
                found
                for found in getattr(self.data, field)
                if found.test != "test_flowing"
            ]
            self.data.ClearField(field)
            getattr(self.data, field).extend(kept)
        self.assertEqual(
            self.compared(),
            [
                f"{FLOWING}: the spec of data's report records none",
                "flowing: flowing: the spec of data's report summarizes no such "
                "expectation",
            ],
        )

    def test_a_record_that_the_python_report_lacks_is_refused(self) -> None:
        last = self.data.measurements[-1]
        extra = self.data.measurements.add()
        extra.CopyFrom(last)
        extra.label = "other"
        self.assertEqual(
            self.compared(),
            [
                f"{FLOWING.removesuffix('flowing')}other: the Python spec's report records none"
            ],
        )

    def test_another_order_is_refused(self) -> None:
        first, second = (
            spec_report_pb2.SpecReport().measurements.add(),
            spec_report_pb2.SpecReport().measurements.add(),
        )
        first.CopyFrom(self.data.measurements[0])
        second.CopyFrom(self.data.measurements[1])
        self.data.measurements[0].CopyFrom(second)
        self.data.measurements[1].CopyFrom(first)
        self.assertEqual(
            self.compared(),
            [
                "the measurements are in another order: of those that both "
                f"reports hold, number 1 is {CURRENT_TT} in the Python spec's "
                f"report, {CURRENT_SS} in the spec of data's"
            ],
        )

    def test_an_error_of_one_report_is_refused_whatever_its_words(self) -> None:
        error = self.data.errors.add(
            test="test_flowing", message="test.spec:1:1: it raised"
        )
        error.condition.CopyFrom(self.data.measurements[-1].condition)
        self.assertEqual(
            self.compared(),
            [
                "test_flowing at tt, 27 °C, vdd 3.3 V: the spec of data's report "
                "records an error, which the Python spec's doesn't: "
                "test.spec:1:1: it raised"
            ],
        )
        # One of the same test and condition in each, in other words, is the
        # same error.
        other = self.python.errors.add(test="test_flowing", message="Traceback")
        other.condition.CopyFrom(error.condition)
        self.assertEqual(self.compared(), [])

    def test_an_error_without_a_condition_is_named_by_its_test(self) -> None:
        # The Determinism and Places cases record errors of no condition.
        self.python.errors.add(test="determinism", message="it differed")
        self.assertEqual(
            self.compared(),
            [
                "determinism: the Python spec's report records an error, which "
                "the spec of data's doesn't: it differed"
            ],
        )

    def test_the_rest_of_the_report_is_the_python_s(self) -> None:
        self.data.resting.append("with an estimate of nothing")
        self.assertEqual(
            self.compared(),
            [
                "the report: resting is ['with an estimate of nothing'] in the "
                "spec of data's report, unset in the Python spec's"
            ],
        )

    def test_a_repeated_record_is_compared_by_its_number(self) -> None:
        # Two measurements of one test, condition and label, as two supplies
        # that the cap makes one condition record: the spec of data's first
        # differs, its second, the summary's worst and the counts don't.
        for report in (self.python, self.data):
            again = measurement_pb2.Measurement()
            again.CopyFrom(report.measurements[0])
            report.measurements.insert(0, again)
        earlier = self.data.measurements[0]
        python = earlier.value
        earlier.value = python / 2
        self.assertEqual(
            self.compared(),
            [
                f"{CURRENT_TT} (record 1 of its test, condition and label): "
                f"value is {earlier.value!r} in the spec of data's report, "
                f"{python!r} in the Python spec's; list it as moved, with its "
                "tolerance and why, or keep it",
            ],
        )
        # And one record more of the name in one report is one that the
        # other lacks.
        self.data.measurements[0].value = python
        third = self.data.measurements.add()
        third.CopyFrom(self.data.measurements[0])
        self.assertEqual(
            self.compared(),
            [
                f"{CURRENT_TT} (record 3 of its test, condition and label): the "
                "Python spec's report records none"
            ],
        )

    def test_an_error_more_at_a_test_and_condition_is_refused(self) -> None:
        for report in (self.python, self.data):
            error = report.errors.add(test="test_flowing", message="it raised")
            error.condition.CopyFrom(report.measurements[-1].condition)
        self.assertEqual(self.compared(), [])
        again = self.data.errors.add()
        again.CopyFrom(self.data.errors[0])
        self.assertEqual(
            self.compared(),
            [
                "test_flowing at tt, 27 °C, vdd 3.3 V (record 2 of its test and "
                "condition): the spec of data's report records an error, which "
                "the Python spec's doesn't: it raised"
            ],
        )

    def test_a_summary_that_a_merge_would_rebuild_is_refused(self) -> None:
        # The spec of data's summary of `current` says it fails, once, at a
        # worse value, which its measurements don't: a merge rebuilds it of
        # them, as the comparison would have seen it, but each shard is held
        # as written.
        summary = self.data.expectations[0]
        summary.passed = False
        summary.failures = 1
        summary.worst.value *= 2
        with tempfile.TemporaryDirectory() as directory:
            python = written(Path(directory), "python", [self.python])
            data = written(Path(directory), "data", [self.data])
            self.assertEqual(
                comparison.compare(
                    comparison.merged(python), comparison.merged(data), {}
                ),
                [],
                "the merge rebuilds the summary of the measurements",
            )
            verdict, printed = run(python, data)
        self.assertEqual(verdict, 1, printed)
        self.assertIn(
            "current: current's summary: failures is 1 in the spec of data's "
            "report, unset in the Python spec's",
            printed,
        )
        self.assertIn(
            "current: current's summary: passed is unset in the spec of data's "
            "report, True in the Python spec's",
            printed,
        )
        self.assertIn(
            f"current: current's summary's worst, {CURRENT_TT}: value is", printed
        )

    def test_the_sharded_reports_compare_shard_by_shard(self) -> None:
        python = reading.read(PYTHON_SHARDS)
        data = reading.read(DATA_SHARDS)
        self.assertEqual(len(python), 2)
        self.assertEqual(comparison.compare_check(python, data, {}), [])
        verdict, printed = run(PYTHON_SHARDS, DATA_SHARDS)
        self.assertEqual(verdict, 0, printed)
        # Merged, two shards' measurements stand in another order than one
        # report's, so that a check of data in one shard against them would
        # fail on records that are the same.
        self.assertEqual(
            comparison.compare_check(python, [comparison.merged([DATA])], {}),
            [
                "the Python spec's check writes 2 shards and the spec of data's "
                "1: the check of data deals its cases among as many shards as "
                "the Python check, as runner.py deals them, only so is each "
                "shard the Python's, and their merged measurements in one order"
            ],
        )
        self.assertTrue(
            comparison.compare(
                comparison.merged(PYTHON_SHARDS), comparison.merged([DATA]), {}
            )[0].startswith("the measurements are in another order")
        )

    def test_a_later_shard_s_report_is_the_python_s(self) -> None:
        # What a merge keeps of the first shard alone, of the second.
        data = reading.read(DATA_SHARDS)
        data[1].resting.append("with an estimate of nothing")
        with tempfile.TemporaryDirectory() as directory:
            verdict, printed = run(
                PYTHON_SHARDS, written(Path(directory), "data", data)
            )
        self.assertEqual(verdict, 1, printed)
        self.assertIn(
            "shard 2 of 2: the report: resting is ['with an estimate of "
            "nothing'] in the spec of data's report",
            printed,
        )

    def test_main_reads_the_reports_and_the_listed_figures(self) -> None:
        self.assertEqual(run([PYTHON], [DATA])[0], 0)
        self.assertEqual(
            comparison.main(
                [
                    "--check=held",
                    "--python",
                    PYTHON,
                    "--data",
                    DATA,
                    "--moved=current: current",
                    "--tolerance=1e-12",
                    "--why=a guess",
                ]
            ),
            1,
        )


if __name__ == "__main__":
    PYTHON, DATA = sys.argv[1], sys.argv[2]
    PYTHON_SHARDS = sys.argv[3:5]
    DATA_SHARDS = sys.argv[5:7]
    unittest.main(argv=sys.argv[:1])
