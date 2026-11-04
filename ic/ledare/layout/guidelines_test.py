"""The guideline gate's output-count pins, provenance and intent scope."""

from __future__ import annotations

import unittest

from ic.drc import report_pb2 as package_report_pb2
from ic.drc import rules_pb2
from ic.ledare.layout import cell_pb2, drc_report_pb2, guidelines
from ic.ledare.layout.signoff import report_pb2


def _report(name: str, sources: list[int]) -> drc_report_pb2.DrcReport:
    found = drc_report_pb2.DrcReport(
        cell="top", pdk="gf180mcuD", guideline_findings=len(sources)
    )
    output = found.guidelines.add(name=name, kind=rules_pb2.guideline)
    output.purposes.append(rules_pb2.manufacturing_yield)
    for x, source in enumerate(sources):
        output.violations.add().places.add(
            cell="top",
            value=f"polygon: ({x},0;{x},1;{x + 1},1;{x + 1},0)",
            bounds_nm=package_report_pb2.Rect(x0=x, y0=0, x1=x + 1, y1=1),
        )
        found.guideline_origins.add(source=source)
    return found


class GuidelineGateTest(unittest.TestCase):
    def test_category_names_preserve_guideline_ids_with_underscores(self) -> None:
        self.assertEqual(
            guidelines.guideline_id("PRECISION_ROUTING_m2"), "PRECISION_ROUTING"
        )
        self.assertEqual(guidelines.guideline_id("G_HVNESD.3"), "G_HVNESD.3")
        self.assertEqual(guidelines.guideline_id("G_HVPESD.3"), "G_HVPESD.3")

    def test_decline_pins_each_output_count(self) -> None:
        report = _report("DFM.2_Metal3", [cell_pb2.Shape.BLOCK])
        accepted = guidelines.declines(
            ["DFM.2|DFM.2_Metal3=1|awaiting layout decision"]
        )
        self.assertEqual(guidelines.problems(report, accepted), [])
        report.guidelines[0].violations.add().places.add(
            cell="top", value="new metal place"
        )
        report.guideline_origins.add(source=cell_pb2.Shape.BLOCK)
        report.guideline_findings += 1
        error = " ".join(guidelines.problems(report, accepted))
        self.assertIn("differ", error)
        self.assertIn("new metal place", error)

    def test_undeclined_guideline_fails(self) -> None:
        error = " ".join(
            guidelines.problems(_report("DFM.2_Metal3", [cell_pb2.Shape.BLOCK]), {})
        )
        self.assertIn("undeclined", error)
        self.assertIn("DFM.2_Metal3: top", error)

    def test_decline_parse_errors(self) -> None:
        for line in (
            "DFM.2|DFM.2_Metal3=0|why",
            "DFM.2|DFM.2_Metal3=bad|why",
            "DFM.2|DMF.5_Via1_Metal1=1|why",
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
            guidelines.problems(
                _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.GENERATED]), {}
            ),
            [],
        )
        self.assertIn(
            "undeclined",
            " ".join(
                guidelines.problems(
                    _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.BLOCK]), {}
                )
            ),
        )
        unknown = " ".join(
            guidelines.problems(
                _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.UNKNOWN]), {}
            )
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
        self.assertEqual(guidelines.problems(report, {}, signoff), [])
        self.assertEqual(guidelines.scope(report, signoff)[0], {})
        signoff.matched_cut_guidelines[0].enclosure_nm = 120
        self.assertIn("disagree", " ".join(guidelines.problems(report, {}, signoff)))
        signoff.ClearField("matched_cut_guidelines")
        self.assertEqual(guidelines.scope(report, signoff)[0], {"CO.6iii": 1})

    def test_matched_cut_scope_counts_findings_outside_intent(self) -> None:
        report = _report("CO.6iii", [cell_pb2.Shape.UNKNOWN] * 3)
        signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        signoff.matched_cut_guidelines.add(
            output="CO.6iii",
            cut=cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1),
            enclosure_nm=100,
            required_nm=120,
        )
        self.assertEqual(guidelines.scope(report, signoff), ({"CO.6iii": 2}, []))

    def test_redundant_cut_deck_is_evidence_for_ledares_judge(self) -> None:
        report = _report("DMF.3_Via1", [cell_pb2.Shape.UNKNOWN])
        self.assertEqual(guidelines.problems(report, {}), [])
        self.assertIn(
            "decline has no findings",
            " ".join(
                guidelines.problems(report, {"DMF.3": ({"DMF.3_Via1": 1}, "reason")})
            ),
        )


if __name__ == "__main__":
    unittest.main()
