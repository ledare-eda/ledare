"""The guideline gate's output-count pins, provenance and intent scope."""

from __future__ import annotations

import unittest

from ic.drc import report_pb2 as package_report_pb2
from ic.drc import rules_pb2
from ic.ledare.layout import cell_pb2, drc_report_pb2, guidelines
from ic.ledare.layout.signoff import report_pb2

# Of gf180mcuD's, the IDs that its sign-off file names (package_guidelines).
MATCHED = {"CO.6iii", "V1.3iii", "V1.4iii"}
JUDGED = MATCHED | {"DMF.3"}


def _report(name: str, sources: list[int]) -> drc_report_pb2.DrcReport:
    found = drc_report_pb2.DrcReport(
        cell="top", pdk="gf180mcuD", guideline_findings=len(sources)
    )
    # The ID as the package's report gives it, before a layer's suffix.
    output = found.guidelines.add(
        name=name, guideline=name.partition("_")[0], kind=rules_pb2.guideline
    )
    output.purposes.append(rules_pb2.manufacturing_yield)
    for x, source in enumerate(sources):
        output.violations.add().places.add(
            cell="top",
            value=f"polygon: ({x},0;{x},1;{x + 1},1;{x + 1},0)",
            bounds_nm=package_report_pb2.Rect(x0=x, y0=0, x1=x + 1, y1=1),
        )
        found.guideline_origins.add(source=source)
    return found


def _problems(
    report: drc_report_pb2.DrcReport,
    accepted: dict[str, tuple[dict[str, int], str]],
    signoff: report_pb2.SignoffReport | None = None,
) -> list[str]:
    return guidelines.problems(report, accepted, JUDGED, MATCHED, signoff)


class GuidelineGateTest(unittest.TestCase):
    def test_findings_are_grouped_by_the_reports_guideline_id(self) -> None:
        report = _report("PRECISION_ROUTING_m2", [cell_pb2.Shape.BLOCK])
        report.guidelines[0].guideline = "PRECISION_ROUTING"
        self.assertEqual(list(guidelines.grouped(report)), ["PRECISION_ROUTING"])
        report.guidelines[0].ClearField("guideline")
        with self.assertRaisesRegex(ValueError, "names no guideline ID"):
            guidelines.grouped(report)

    def test_a_decline_pins_outputs_of_its_guideline(self) -> None:
        report = _report("DFM.2_Metal3", [cell_pb2.Shape.BLOCK])
        accepted = guidelines.declines(["DFM.2|DMF.5_Via1_Metal1=1|why"])
        self.assertIn(
            "DMF.5_Via1_Metal1 is not an output of DFM.2",
            " ".join(_problems(report, accepted)),
        )

    def test_decline_pins_each_output_count(self) -> None:
        report = _report("DFM.2_Metal3", [cell_pb2.Shape.BLOCK])
        accepted = guidelines.declines(
            ["DFM.2|DFM.2_Metal3=1|awaiting layout decision"]
        )
        self.assertEqual(_problems(report, accepted), [])
        report.guidelines[0].violations.add().places.add(
            cell="top", value="new metal place"
        )
        report.guideline_origins.add(source=cell_pb2.Shape.BLOCK)
        report.guideline_findings += 1
        error = " ".join(_problems(report, accepted))
        self.assertIn("differ", error)
        self.assertIn("new metal place", error)

    def test_undeclined_guideline_fails(self) -> None:
        error = " ".join(_problems(_report("DFM.2_Metal3", [cell_pb2.Shape.BLOCK]), {}))
        self.assertIn("undeclined", error)
        self.assertIn("DFM.2_Metal3: top", error)

    def test_decline_parse_errors(self) -> None:
        for line in (
            "DFM.2|DFM.2_Metal3=0|why",
            "DFM.2|DFM.2_Metal3=bad|why",
            "DFM.2|DFM.2_Metal3=1,DFM.2_Metal3=2|why",
            "DFM.2|DFM.2_Metal3=1|",
        ):
            with self.subTest(line=line), self.assertRaises(ValueError):
                guidelines.declines([line])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            guidelines.declines(
                ["DFM.2|DFM.2_Metal3=1|why", "DFM.2|DFM.2_Metal3=1|why"]
            )

    def test_generated_route_reason_cannot_cover_a_hand_drawn_pad(self) -> None:
        self.assertEqual(
            _problems(_report("DMF.5_Via1_Metal1", [cell_pb2.Shape.GENERATED]), {}),
            [],
        )
        self.assertIn(
            "undeclined",
            " ".join(
                _problems(_report("DMF.5_Via1_Metal1", [cell_pb2.Shape.BLOCK]), {})
            ),
        )
        unknown = " ".join(
            _problems(_report("DMF.5_Via1_Metal1", [cell_pb2.Shape.UNKNOWN]), {})
        )
        self.assertIn("no recorded source", unknown)
        self.assertIn("DMF.5_Via1_Metal1: top", unknown)

    def test_matched_cut_judges_must_agree(self) -> None:
        report = _report("CO.6iii", [cell_pb2.Shape.UNKNOWN])
        signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        signoff.matched_cut_guidelines.add(
            output="CO.6iii",
            cut=cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1),
            enclosure_nm=100,
            required_nm=120,
        )
        self.assertEqual(_problems(report, {}, signoff), [])
        self.assertEqual(guidelines.scope(report, signoff, MATCHED)[0], {})
        signoff.matched_cut_guidelines[0].enclosure_nm = 120
        self.assertIn("disagree", " ".join(_problems(report, {}, signoff)))
        signoff.ClearField("matched_cut_guidelines")
        self.assertEqual(guidelines.scope(report, signoff, MATCHED)[0], {"CO.6iii": 1})
        # Another PDK's matched cuts' check judges no CO.6iii.
        self.assertEqual(guidelines.scope(report, signoff, set())[0], {})

    def test_matched_cut_scope_counts_findings_outside_intent(self) -> None:
        report = _report("CO.6iii", [cell_pb2.Shape.UNKNOWN] * 3)
        signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        signoff.matched_cut_guidelines.add(
            output="CO.6iii",
            cut=cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1),
            enclosure_nm=100,
            required_nm=120,
        )
        self.assertEqual(
            guidelines.scope(report, signoff, MATCHED), ({"CO.6iii": 2}, [])
        )

    def test_redundant_cut_deck_is_evidence_for_ledares_judge(self) -> None:
        report = _report("DMF.3_Via1", [cell_pb2.Shape.UNKNOWN])
        self.assertEqual(_problems(report, {}), [])
        self.assertIn(
            "decline has no findings",
            " ".join(_problems(report, {"DMF.3": ({"DMF.3_Via1": 1}, "reason")})),
        )
        # Where no check of Ledare's judges it, the deck's finding is the block's.
        self.assertIn(
            "undeclined",
            " ".join(guidelines.problems(report, {}, set(), set())),
        )


if __name__ == "__main__":
    unittest.main()
