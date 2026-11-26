"""Tests the golden runner of the checks' fixtures' reports
(report_goldens.py) on reports made up for it: a report that `--update`
wrote passes on the same input, NaNs of any sign and payload among its
figures, as protobuf's text format writes every NaN alike; a field of the
report that the runner doesn't classify is refused, so that what it holds
is never left out of a part unseen; and the hazards and records that a
package names are the catalogue's and the report's."""

from __future__ import annotations

import contextlib
import io
import os
import struct
import tempfile
import unittest
from pathlib import Path
from typing import Any, cast
from unittest import mock

from google.protobuf import descriptor_pb2, descriptor_pool, text_format
from google.protobuf.descriptor import Descriptor

from ledare.signoff import report_golden_pb2, report_goldens, report_pb2

# descriptor_pb2 has no stubs.
_PROTOS: Any = descriptor_pb2

TARGET = "//ledare/signoff/probe:probe_reports_golden_test"
SOURCE = "ledare/signoff/probe/testdata/probe_reports_golden.txtpb"


def _float(bits: int) -> float:
    """The double of the IEEE 754 `bits`."""
    return struct.unpack("<d", struct.pack("<Q", bits))[0]


# A NaN of the sign bit set, and one of a payload.
NEGATIVE_NAN = _float(0xFFF8_0000_0000_0000)
PAYLOAD_NAN = _float(0x7FF8_0000_0000_0001)


def _goldens(value: float, ratio: float) -> report_golden_pb2.ReportGoldens:
    """One report of a tap contacts' finding of `value` and `ratio`."""
    goldens = report_golden_pb2.ReportGoldens()
    report = goldens.reports.add(name="probe_gf180mcuD").report
    report.cell, report.pdk = "probe", "gf180mcuD"
    report.findings.add(
        hazard="tap_contacts", item="substrate", value=value, ratio=ratio, limit=3.0
    )
    report.checked.append("tap_contacts")
    return goldens


def _check(
    new: report_golden_pb2.ReportGoldens, golden_text: str | None, *flags: str
) -> tuple[int, str]:
    args = report_goldens.parser().parse_args(
        [f"--source={SOURCE}", f"--target={TARGET}", *flags]
    )
    printed = io.StringIO()
    with contextlib.redirect_stdout(printed):
        code = report_goldens.check(args, new, golden_text)
    return code, printed.getvalue()


class UpdateTest(unittest.TestCase):
    def test_a_report_that_update_wrote_passes_on_the_same_input(self) -> None:
        """A finding whose value is a NaN of the sign bit and whose ratio is
        one of a payload: `--update` writes the file, and the test of the
        same reports against it passes, where the messages, whose NaNs the
        text can't keep apart, aren't equal."""
        new = _goldens(NEGATIVE_NAN, PAYLOAD_NAN)
        workspace = self.enterContext(tempfile.TemporaryDirectory())
        with mock.patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": workspace}):
            code, printed = _check(new, None, "--update")
        self.assertEqual(code, 0, printed)
        written = Path(workspace, SOURCE).read_text()
        self.assertIn("value: nan", written)
        parsed = text_format.Parse(written, report_golden_pb2.ReportGoldens())
        self.assertNotEqual(parsed, new)
        self.assertTrue(report_goldens.same(written, new))
        code, printed = _check(new, written)
        self.assertEqual(code, 0, printed)

    def test_a_report_that_differs_fails_with_its_diff(self) -> None:
        written = report_goldens.text(_goldens(1.5, 2.0), TARGET)
        outputs = self.enterContext(tempfile.TemporaryDirectory())
        with mock.patch.dict(os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": outputs}):
            code, printed = _check(_goldens(1.75, 2.0), written)
        self.assertEqual(code, 1, printed)
        self.assertIn("-      value: 1.5", printed)
        self.assertIn("+      value: 1.75", printed)
        self.assertTrue(Path(outputs, Path(SOURCE).name).exists())


def _report_type(extra: Any) -> Descriptor:
    """A report's type of a cell, a PDK, the hazards that ran and `extra`."""
    file = _PROTOS.FileDescriptorProto(
        name="probe/report.proto", package="probe", syntax="proto3"
    )
    message = file.message_type.add(name="Report")
    string = _PROTOS.FieldDescriptorProto.TYPE_STRING
    optional = _PROTOS.FieldDescriptorProto.LABEL_OPTIONAL
    repeated = _PROTOS.FieldDescriptorProto.LABEL_REPEATED
    message.field.add(name="cell", number=1, label=optional, type=string)
    message.field.add(name="pdk", number=2, label=optional, type=string)
    message.field.add(name="checked", number=3, label=repeated, type=string)
    message.field.append(extra)
    pool = cast(Any, descriptor_pool).DescriptorPool()
    pool.Add(file)
    return pool.FindMessageTypeByName("probe.Report")


class ClassifiedTest(unittest.TestCase):
    def test_every_field_of_the_report_is_classified(self) -> None:
        """The report's own fields, each placed, every record of RECORDS
        among them, so that RECORDS names none that the report lacks."""
        descriptor = report_pb2.SignoffReport.DESCRIPTOR
        assert descriptor is not None
        kinds = report_goldens.classified(descriptor)
        self.assertEqual(
            {name for name, kind in kinds.items() if kind == "record"},
            report_goldens.RECORDS,
        )
        self.assertEqual(
            {name for name, kind in kinds.items() if kind == "hazarded"},
            {"findings", "unchecked", "errors", "estimated"},
        )

    def test_a_field_that_isnt_classified_is_refused(self) -> None:
        """A check's new field, a list of strings or a singular field, which
        names no hazard and no record: refused, not left out."""
        string = _PROTOS.FieldDescriptorProto.TYPE_STRING
        for label in (
            _PROTOS.FieldDescriptorProto.LABEL_REPEATED,
            _PROTOS.FieldDescriptorProto.LABEL_OPTIONAL,
        ):
            with self.subTest(label=label):
                extra = _PROTOS.FieldDescriptorProto(
                    name="tap_observations", number=4, label=label, type=string
                )
                with self.assertRaisesRegex(ValueError, "tap_observations"):
                    report_goldens.classified(_report_type(extra))


class SelectorsTest(unittest.TestCase):
    def test_a_hazard_that_isnt_the_catalogues_is_refused(self) -> None:
        """`left_out`, a field of the catalogue that is no hazard, and a
        name that is no field of it."""
        for hazard in ("left_out", "matching", "no_such_hazard"):
            with self.subTest(hazard=hazard):
                with self.assertRaisesRegex(ValueError, "no hazard of the catalogue"):
                    report_goldens.part(report_pb2.SignoffReport(), [hazard], [])

    def test_a_record_that_isnt_the_reports_is_refused(self) -> None:
        """The cell, the hazards that ran, a hazard's list and a name that
        is no field, none a record."""
        for record in ("cell", "pdk", "checked", "findings", "no_such_record"):
            with self.subTest(record=record):
                with self.assertRaisesRegex(ValueError, "no record of the report"):
                    report_goldens.part(
                        report_pb2.SignoffReport(), ["tap_distance"], [record]
                    )

    def test_a_package_keeps_its_hazards_and_its_records(self) -> None:
        report = report_pb2.SignoffReport(cell="probe", pdk="gf180mcuD")
        report.findings.add(hazard="tap_distance", item="MN")
        report.findings.add(hazard="well_bias", item="MP")
        report.checked.extend(["tap_distance", "well_bias"])
        report.stated.add(item="via", cuts=1, why="a test's")
        kept = report_goldens.part(report, ["tap_distance"], ["stated"])
        self.assertEqual([f.item for f in kept.findings], ["MN"])
        self.assertEqual(list(kept.checked), ["tap_distance"])
        self.assertEqual(len(kept.stated), 1)
        self.assertEqual(
            len(report_goldens.part(report, ["tap_distance"], []).stated), 0
        )


if __name__ == "__main__":
    unittest.main()
