"""Tests the golden runner of the checks' fixtures' reports
(report_goldens.py) on reports made up for it: a report that `--update`
wrote passes on the same input, NaNs of any sign and payload among its
figures, as protobuf's text format writes every NaN alike; a field of the
report that the runner doesn't classify is refused, so that what it holds
is never left out of a part unseen; the hazards and records that a
package names are the catalogue's and the report's; and a report of
another type, a pool check's program's, is held whole, in the field of its
type, a field that its schema doesn't name refused."""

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
from ledare.signoff.resistor_currents import resistor_currents_report_pb2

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


RESISTORS = "ledare.ResistorCurrentsReport"


def _resistors() -> resistor_currents_report_pb2.ResistorCurrentsReport:
    """A resistor currents' report of R1 over its figure, NaN its width."""
    report = resistor_currents_report_pb2.ResistorCurrentsReport(
        cell="probe", pdk="sky130A", resistor_count=1, guideline=True
    )
    report.resistors.add(item="R1", width_um=NEGATIVE_NAN, ratio=1.5, over=True)
    return report


class WholeTest(unittest.TestCase):
    """A report of another type than the sign-off report's, held whole."""

    def _made(self, report: bytes, *flags: str) -> report_golden_pb2.ReportGoldens:
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        path = directory / "probe.binpb"
        path.write_bytes(report)
        args = report_goldens.parser().parse_args(
            [
                f"--source={SOURCE}",
                f"--target={TARGET}",
                f"--report=probe_sky130A={path}",
                f"--message={RESISTORS}",
                *flags,
            ]
        )
        return report_goldens.made(args.report, args.hazard, args.record, args.message)

    def test_a_report_held_whole(self) -> None:
        """Every field of it, in the field of its type, which `--update`
        writes and the same report then passes, a NaN among its figures."""
        new = self._made(_resistors().SerializeToString())
        (golden,) = new.reports
        self.assertEqual(golden.name, "probe_sky130A")
        self.assertFalse(golden.HasField("report"))
        self.assertEqual(
            golden.resistor_currents.SerializeToString(),
            _resistors().SerializeToString(),
        )
        workspace = self.enterContext(tempfile.TemporaryDirectory())
        args = report_goldens.parser().parse_args(
            [f"--source={SOURCE}", f"--target={TARGET}", f"--message={RESISTORS}"]
        )
        printed = io.StringIO()
        with (
            mock.patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": workspace}),
            contextlib.redirect_stdout(printed),
        ):
            args.update = True
            self.assertEqual(report_goldens.check(args, new, None), 0)
            args.update = False
            written = Path(workspace, SOURCE).read_text()
            self.assertEqual(report_goldens.check(args, new, written), 0)
        self.assertIn("whole, as their checks' programs wrote them", written)
        self.assertIn("resistor_currents {", written)

    def test_a_field_that_its_schema_doesnt_name_is_refused(self) -> None:
        """A field that the report's schema doesn't name, which the text
        would leave out: refused, not dropped."""
        unknown = _resistors().SerializeToString() + bytes([0xF8, 0x3E, 0x01])
        with self.assertRaisesRegex(ValueError, "schema doesn't name"):
            self._made(unknown)

    def test_a_whole_report_takes_no_hazards_or_records(self) -> None:
        for flag in ("--hazard=resistor_currents", "--record=stated"):
            with self.subTest(flag), self.assertRaisesRegex(ValueError, "whole"):
                self._made(_resistors().SerializeToString(), flag)

    def test_a_type_that_no_field_holds_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "holds 0 fields of ledare.Pdk"):
            report_goldens.field_of("ledare.Pdk")
        self.assertEqual(report_goldens.field_of(RESISTORS).name, "resistor_currents")
        self.assertEqual(
            report_goldens.field_of(report_goldens.SIGNOFF_REPORT).name, "report"
        )


if __name__ == "__main__":
    unittest.main()
