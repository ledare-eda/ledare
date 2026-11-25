"""Tests of a layout's sign-off report, on a catalogue of the test's own."""

from __future__ import annotations

import unittest
from types import SimpleNamespace
from typing import Any

from google.protobuf import text_format

from ledare.pdk import signoff_pb2
from ledare.signoff import report, report_pb2

# Some hazards answered each way, out of the catalogue's order, and others
# unanswered, which DescriptorTest finds and the report leaves out.
_TOY = """
aging { unchecked { reason: "toy publishes nothing" } }
antenna { deck { deck: KLAYOUT_DRC rules: "A.1" } }
tap_distance {
  source: "toy's manual"
  limits {
    rules {
      device_class: "core"
      steps { distance_nm: 10000 }
    }
  }
}
voltages { unchecked { reason: "not built (signoff.md, step 6)" } }
"""


class ReportTest(unittest.TestCase):
    def test_the_unchecked_hazards_with_their_reasons(self) -> None:
        """Those that the catalogue answers as unchecked, in the
        catalogue's order; none that a deck or figures answer."""
        toy = text_format.Parse(_TOY, signoff_pb2.Signoff())
        found = report.report("inverter", "toy", toy)
        self.assertEqual((found.cell, found.pdk), ("inverter", "toy"))
        self.assertEqual(
            [(u.hazard, u.reason) for u in found.unchecked],
            [
                ("voltages", "not built (signoff.md, step 6)"),
                ("aging", "toy publishes nothing"),
            ],
        )
        self.assertEqual(list(found.findings), [])

    def test_the_report_as_it_was_built_before_the_crate(self) -> None:
        """The same bytes as protobuf built it, of names that protobuf
        takes, `None` for unset and UTF-8 `bytes`, and the same errors of
        those it refuses, the answers' first."""
        toy = text_format.Parse(_TOY, signoff_pb2.Signoff())
        for cell, pdk in (("inverter", "toy"), (None, b"toy"), (b"inv\xc3\xa9", "")):
            with self.subTest(cell=cell, pdk=pdk):
                self.assertEqual(
                    _built(cell, pdk, toy).SerializeToString(),
                    report.report(cell, pdk, toy).SerializeToString(),  # ty: ignore[invalid-argument-type]
                )
        for cell, pdk, answers in (
            (3, "toy", toy),
            ("inv", b"\xff", toy),
            (3, "toy", None),
        ):
            with self.subTest(cell=cell, pdk=pdk, answers=answers):
                with self.assertRaises(Exception) as old:
                    _built(cell, pdk, answers)
                with self.assertRaises(Exception) as new:
                    report.report(cell, pdk, answers)  # ty: ignore[invalid-argument-type]
                self.assertIs(type(new.exception), type(old.exception))
                self.assertEqual(str(new.exception), str(old.exception))

    def test_what_the_report_reads_of_each_hazard(self) -> None:
        answers = signoff_pb2.Signoff()
        answers.voltages.unchecked.reason = "not built"
        answers.antenna.deck.rules.append("A.1")
        answers.aging.SetInParent()
        found = {name: (m, r) for name, m, r in report.answered(answers)}
        self.assertEqual(found["voltages"], ("unchecked", "not built"))
        self.assertEqual(found["antenna"], ("deck", ""))
        self.assertEqual(found["aging"], (None, ""))
        self.assertEqual(found["tap_distance"], (None, ""))

    def test_a_reason_as_protobuf_set_it(self) -> None:
        """Of a catalogue-shaped object, a reason of UTF-8 bytes, which
        protobuf takes, and one of other bytes, which it refuses, as the
        report was built before the crate, through `unchecked` and
        `report`."""
        for reason in (b"reason", b"caf\xc3\xa9", b"\xff"):
            with self.subTest(reason=reason):
                aging = SimpleNamespace(
                    WhichOneof=lambda _: "unchecked",
                    unchecked=SimpleNamespace(reason=reason),
                )
                answers = SimpleNamespace(
                    HasField=lambda name: name == "aging", aging=aging
                )
                try:
                    old = _built("inv", "toy", answers)
                except Exception as error:
                    for call in (
                        lambda: report.unchecked(answers),  # ty: ignore[invalid-argument-type]
                        lambda: report.report("inv", "toy", answers),  # ty: ignore[invalid-argument-type]
                    ):
                        with self.assertRaises(type(error)) as new:
                            call()
                        self.assertEqual(str(new.exception), str(error))
                    continue
                self.assertEqual(
                    report.report("inv", "toy", answers).SerializeToString(),  # ty: ignore[invalid-argument-type]
                    old.SerializeToString(),
                )
                self.assertEqual(
                    list(report.unchecked(answers)),  # ty: ignore[invalid-argument-type]
                    list(old.unchecked),
                )


def _built(cell: Any, pdk: Any, answers: Any) -> report_pb2.SignoffReport:
    """The report as report.py built it before the crate."""
    catalogue = signoff_pb2.Signoff.DESCRIPTOR
    assert catalogue is not None
    unchecked = []
    for field in catalogue.fields:
        message = field.message_type
        if message is None or "answer" not in message.oneofs_by_name:
            continue
        hazard = getattr(answers, field.name) if answers.HasField(field.name) else None
        if hazard is not None and hazard.WhichOneof("answer") == "unchecked":
            unchecked.append(
                report_pb2.UncheckedHazard(
                    hazard=field.name, reason=hazard.unchecked.reason
                )
            )
    return report_pb2.SignoffReport(cell=cell, pdk=pdk, unchecked=unchecked)


if __name__ == "__main__":
    unittest.main()
