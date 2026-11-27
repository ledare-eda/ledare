"""report_files.py's binding (report_files.rs): a report's text, as
Python's protobuf writes it, of reports of every kind that the tests read,
their fields at their edges, a field of a known number in another wire type
and unknown fields among them; a value that is no message of a generated
class refused; and the refusal of a report that names no cell."""

from __future__ import annotations

import math
import tempfile
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf import (
    any_pb2,
    descriptor_pb2,
    descriptor_pool,
    message_factory,
    text_format,
    type_pb2,
)

from ledare import parameters_pb2
from ledare.signoff import report_files, report_pb2, verification_pb2
from ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2
from ledare.signoff.voltages import voltages_report_pb2


def _generated(module: Any, name: str, *nested: str) -> Any:
    """The generated class of the message `name` of `module`, of a nested
    one's names after it. (The well-known types' modules have no stubs, as
    ledare/descriptor_set.py says.)"""
    descriptor = module.DESCRIPTOR.message_types_by_name[name]
    for inner in nested:
        descriptor = descriptor.nested_types_by_name[inner]
    return message_factory.GetMessageClass(descriptor)


class TextTest(unittest.TestCase):
    """Each report written as Python's protobuf writes it."""

    def assertWrittenAlike(self, report: object) -> None:  # noqa: N802
        self.assertEqual(
            report_files.text(report),  # ty: ignore[invalid-argument-type]
            text_format.MessageToString(report),
        )

    def test_reports_are_written_as_pythons(self) -> None:
        em = verification_pb2.ElectromigrationReport(cell="inv", pdk="gf180mcuD")
        net = em.nets.add(net="vdd", amperes=-0.0)
        layer = net.layers.add(layer="m1", known='é "quoted"\n', at_most=math.nan)
        layer.worst.value_ma = math.inf
        layer.worst.judged_value_ma = 0.0
        layer.over.add().shapes.extend(["(0, 0)-(1, 1) um", "\x00\u2028"])
        voltages = voltages_report_pb2.VoltagesReport(cell="inv")
        signoff = report_pb2.SignoffReport(cell="inv", checked=["a\tb"])
        for report in (em, voltages, signoff, verification_pb2.LvsReport()):
            with self.subTest(type(report).__name__):
                self.assertWrittenAlike(report)

    def test_unknown_fields_are_left_out(self) -> None:
        # A field of no number that the message knows, and one of a known
        # number in another wire type, which Python keeps as unknown.
        report = verification_pb2.ElectromigrationReport(cell="inv")
        report.MergeFromString(b"\xf8\xff\x7f\x01")
        report.MergeFromString(b"\x15\x00\x00\x00\x00")
        self.assertWrittenAlike(report)
        self.assertEqual(report_files.text(report), 'cell: "inv"\n')

    def test_a_value_that_is_no_generated_message_is_refused(self) -> None:
        # A generated class can't be subclassed; a value that holds a
        # message's descriptor and is no message is refused.
        class Report:
            DESCRIPTOR = verification_pb2.LvsReport.DESCRIPTOR

        for value in (Report(), "cell: x", None):
            with (
                self.subTest(value=value),
                self.assertRaisesRegex(TypeError, "a report is a message, not"),
            ):
                report_files.text(value)  # ty: ignore[invalid-argument-type]

    def test_a_disguised_value_is_refused_before_its_hooks_run(self) -> None:
        # A descriptor that claims Descriptor's class and names its owner as
        # its message's class, and a class whose metaclass makes its
        # descriptor: neither hook runs, and each is named by its own type.
        ran: list[str] = []

        class Disguised:
            @property
            def __class__(self) -> type:
                ran.append("__class__")
                return type(verification_pb2.LvsReport.DESCRIPTOR)

            full_name = "ledare.LvsReport"

        class Report:
            DESCRIPTOR = Disguised()

            def SerializeToString(self) -> bytes:  # noqa: N802
                ran.append("SerializeToString")
                return b""

        Disguised._concrete_class = Report  # ty: ignore[unresolved-attribute]

        class Making(type):
            @property
            def DESCRIPTOR(cls) -> object:  # noqa: N802
                ran.append("DESCRIPTOR")
                return verification_pb2.LvsReport.DESCRIPTOR

        class Made(metaclass=Making):
            pass

        for value, named in ((Report(), "Report"), (Made(), "Made")):
            with (
                self.subTest(named),
                self.assertRaisesRegex(
                    TypeError, f"^a report is a message, not {named}$"
                ),
            ):
                report_files.text(value)  # ty: ignore[invalid-argument-type]
        self.assertEqual(ran, [])

    def test_a_class_whose_descriptor_is_replaced_is_refused(self) -> None:
        # A generated class of a pool of the test's own, whose descriptor is
        # set again: to a value of another type, whose hooks don't run, and
        # to another message's, whose bytes these aren't.
        pool: Any = descriptor_pool.DescriptorPool()  # ty: ignore[possibly-missing-implicit-call]
        file = _generated(descriptor_pb2, "FileDescriptorProto")(
            name="replaced.proto", package="replaced", syntax="proto3"
        )
        message = file.message_type.add(name="Report")
        message.field.add(name="cell", number=1, type=9, label=1)
        pool.Add(file)
        kind: Any = message_factory.GetMessageClass(
            pool.FindMessageTypeByName("replaced.Report")
        )
        report = kind(cell="inv")
        self.assertEqual(report_files.text(report), 'cell: "inv"\n')
        ran: list[str] = []

        class Hooked:
            def __getattribute__(self, name: str) -> object:
                ran.append(name)
                return object.__getattribute__(self, name)

        # Each refused as the report's own type names it.
        for replaced, case in (
            (Hooked(), "another type"),
            (verification_pb2.LvsReport.DESCRIPTOR, "another message's"),
        ):
            kind.DESCRIPTOR = replaced
            with (
                self.subTest(case),
                self.assertRaisesRegex(
                    TypeError, "^a report is a message, not Report$"
                ),
            ):
                report_files.text(report)
        self.assertEqual(ran, [])

    def test_a_message_that_no_report_is_is_refused(self) -> None:
        # Python writes an Any expanded, a proto2 message's strings that
        # aren't UTF-8, and a required field, of proto2's or of an edition's,
        # as the crate doesn't: none is a report's, and each is refused, as
        # is a message that holds one.
        held = _generated(any_pb2, "Any")(
            type_url="type.googleapis.com/ledare.LvsReport",
            value=verification_pb2.LvsReport(cell="inv").SerializeToString(),
        )
        name_part = _generated(descriptor_pb2, "UninterpretedOption", "NamePart")()
        proto2 = _generated(descriptor_pb2, "FileDescriptorProto")()
        proto2.MergeFromString(b"\x0a\x02\xed\xb3")
        # A proto3 message that holds an Any, in an option of a field.
        holding = _generated(type_pb2, "Type")(name="t")
        for value, held_name in (
            (held, "google.protobuf.Any"),
            (name_part, "google.protobuf.UninterpretedOption.NamePart"),
            (proto2, "google.protobuf.FileDescriptorProto"),
            (holding, "google.protobuf.Any"),
            (parameters_pb2.MosfetSize(), "ledare.MosfetSize"),
        ):
            with (
                self.subTest(held_name),
                self.assertRaisesRegex(
                    TypeError,
                    "^a report holds no Any, no proto2 message, no required or "
                    f"delimited field and no extensions: {held_name} is or has one$",
                ),
            ):
                report_files.text(value)

    def test_a_message_of_extensions_is_refused(self) -> None:
        # An edition's message of an extension range, and another file's
        # extension of it, which Python writes and the crate, of the
        # report's file's descriptors, wouldn't know.
        pool: Any = descriptor_pool.DescriptorPool()  # ty: ignore[possibly-missing-implicit-call]
        files = _generated(descriptor_pb2, "FileDescriptorProto")
        base = files(name="extended.proto", package="extended", syntax="editions")
        base.edition = 1000
        message = base.message_type.add(name="Report")
        message.field.add(name="cell", number=1, type=9, label=1)
        message.extension_range.add(start=100, end=200)
        pool.Add(base)
        extending = files(
            name="extending.proto",
            package="extended",
            syntax="editions",
            dependency=["extended.proto"],
        )
        extending.edition = 1000
        extending.extension.add(
            name="ext", number=100, type=5, label=1, extendee=".extended.Report"
        )
        pool.Add(extending)
        kind: Any = message_factory.GetMessageClass(
            pool.FindMessageTypeByName("extended.Report")
        )
        report = kind(cell="inv")
        report.Extensions[pool.FindExtensionByName("extended.ext")] = 7
        with self.assertRaisesRegex(TypeError, "extended.Report is or has one$"):
            report_files.text(report)

    def test_every_report_is_written(self) -> None:
        # The supported scope: every report that a test reads, an edition's
        # messages among them (units.proto's `Quantity`).
        for kind in (
            verification_pb2.LvsReport,
            verification_pb2.DrcReport,
            verification_pb2.SymmetryReport,
            verification_pb2.MatchingReport,
            verification_pb2.ElectromigrationReport,
            voltages_report_pb2.VoltagesReport,
            high_voltage_wells_report_pb2.HighVoltageWellsReport,
            report_pb2.SignoffReport,
        ):
            with self.subTest(kind.__name__):
                self.assertWrittenAlike(kind(cell="inv"))

    def test_a_report_is_written_and_said(self) -> None:
        path = Path(tempfile.mkdtemp()) / "report.txtpb"
        with mock.patch("builtins.print") as said:
            report_files.write_report(verification_pb2.LvsReport(cell="inv"), path)
        self.assertEqual(path.read_text(), 'cell: "inv"\n')
        said.assert_called_once_with(f"Report: {path}")


class ReadTest(unittest.TestCase):
    """A report that names no cell is refused in the Python's words."""

    def test_a_report_of_no_cell_is_refused(self) -> None:
        path = Path(tempfile.mkdtemp()) / "lvs.binpb"
        path.write_bytes(verification_pb2.LvsReport().SerializeToString())
        with (
            mock.patch.object(report_files, "runfile", return_value=path),
            self.assertRaisesRegex(
                ValueError, "^_main/x/lvs.binpb is no LvsReport: it names no cell$"
            ),
        ):
            report_files.read_report(verification_pb2.LvsReport, "_main/x/lvs.binpb")

    def test_a_report_at_a_path_of_an_undecodable_byte(self) -> None:
        # A path's byte that isn't UTF-8 decodes as a lone surrogate, which
        # the words keep, as base's f-string kept it.
        path = Path(tempfile.mkdtemp()) / "lvs.binpb"
        path.write_bytes(verification_pb2.LvsReport().SerializeToString())
        rlocation = "_main/x/\udcff.binpb"
        with (
            mock.patch.object(report_files, "runfile", return_value=path),
            self.assertRaises(ValueError) as raised,
        ):
            report_files.read_report(verification_pb2.LvsReport, rlocation)
        self.assertEqual(
            str(raised.exception), f"{rlocation} is no LvsReport: it names no cell"
        )

    def test_a_disguised_rlocation_or_message_is_refused_before_its_hooks(
        self,
    ) -> None:
        ran: list[str] = []

        class Formatted(str):
            def __format__(self, spec: str) -> str:
                ran.append("__format__")
                return "formatted"

            def __bool__(self) -> bool:
                ran.append("__bool__")
                return True

        class Reading:
            @staticmethod
            def FromString(data: bytes) -> object:  # noqa: N802
                ran.append("FromString")
                return verification_pb2.LvsReport()

        with (
            mock.patch.object(report_files, "runfile") as located,
            self.assertRaisesRegex(
                TypeError, "^a report's rlocation is a str, not Formatted$"
            ),
        ):
            report_files.read_report(
                verification_pb2.LvsReport, Formatted("_main/x/lvs.binpb")
            )
        with (
            mock.patch.object(report_files, "runfile") as located,
            self.assertRaisesRegex(
                TypeError, "^a report's message is a generated class, not type$"
            ),
        ):
            report_files.read_report(
                Reading,  # ty: ignore[invalid-argument-type]
                "_main/x/lvs.binpb",
            )
        located.assert_not_called()
        self.assertEqual(ran, [])


if __name__ == "__main__":
    unittest.main()
