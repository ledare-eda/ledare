"""The guideline gate's output-count pins, provenance and intent scope."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Iterator
from pathlib import Path
from unittest import mock

from drc import report_pb2 as package_report_pb2
from drc import rules_pb2
from ledare import exceptions_pb2
from ledare.layout import cell_pb2
from ledare.signoff import report_pb2
from ledare.signoff.drc import drc_report_pb2
from ledare.signoff.guidelines import _guidelines, guidelines

# Of gf180mcuD's, the IDs that its sign-off file names (package_guidelines).
MATCHED = {"CO.6iii", "V1.3iii", "V1.4iii"}
JUDGED = MATCHED | {"DMF.3"}
RELAXED_WIDTHS = {"DFM.2"}
END_PADS = {"DMF.5"}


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


def _marker(report: drc_report_pb2.DrcReport, name: str, x: int = 0) -> None:
    """Adds to `report` a generated landing's marker of the output `name`
    over (x, 0) to (x + 1, 1), after its others."""
    output = report.guidelines.add(
        name=name, guideline=name.partition("_")[0], kind=rules_pb2.guideline
    )
    output.purposes.append(rules_pb2.manufacturing_yield)
    output.violations.add().places.add(
        cell="top",
        value=f"polygon: ({x},0;{x},1;{x + 1},1;{x + 1},0)",
        bounds_nm=package_report_pb2.Rect(x0=x, y0=0, x1=x + 1, y1=1),
    )
    report.guideline_origins.add(source=cell_pb2.Shape.GENERATED)
    report.guideline_findings += 1


def _problems(
    report: drc_report_pb2.DrcReport,
    accepted: dict[str, tuple[dict[str, int], str]],
    signoff: report_pb2.SignoffReport | None = None,
    relaxed_widths: set[str] = RELAXED_WIDTHS,
    end_pads: set[str] = END_PADS,
) -> list[str]:
    return guidelines.problems(
        report, accepted, JUDGED, MATCHED, signoff, relaxed_widths, end_pads
    )


def _stated(cell: str = "top") -> report_pb2.SignoffReport:
    """A sign-off report whose block states the least width of a line on
    m3, and no end pad at a via1 on m1, both over (0, 0) to (1, 1)."""
    signoff = report_pb2.SignoffReport(cell=cell, pdk="gf180mcuD")
    signoff.stated_least_widths.add(
        cell=cell,
        net="clk",
        layer="m3",
        line=cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1),
        why="the measured clock load needs the least width",
    )
    cut = cell_pb2.Shape(
        layer="via1", net="clk", rect=cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1)
    )
    signoff.stated_no_end_pads.add(
        cell=cell,
        net="clk",
        metal="m1",
        cut=cut,
        why="the measured coupling needs this landing",
    )
    # The block's own line that lands on the cut there, the end that the
    # statement keeps.
    signoff.end_pad_landings.add(cell=cell, cut=cut, metal="m1", along="y")
    return signoff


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
        accepted = {"DFM.2": ({"DMF.5_Via1_Metal1": 1}, "why")}
        self.assertIn(
            "DMF.5_Via1_Metal1 is not an output of DFM.2",
            " ".join(_problems(report, accepted)),
        )

    def test_a_pdk_without_g13s_guidelines_judges_none_as_g13s(self) -> None:
        """Where the PDK names no guideline of relaxed widths or end pads,
        its deck's findings of the same outputs are as any guideline's: a
        `least_widths` or `no_end_pads` statement covers none, and a
        generated landing needs a decline, not a recorded blocker."""
        signoff = _stated()
        for name in ("DFM.2_Metal3", "DMF.5_Via1_Metal1"):
            report = _report(name, [cell_pb2.Shape.GENERATED])
            error = " ".join(_problems(report, {}, signoff, set(), set()))
            self.assertIn("1 undeclined guideline finding(s)", error, name)
            self.assertNotIn("no recorded blocker", error, name)

    def test_g13s_judgement_under_the_pdks_ids(self) -> None:
        """A PDK that names other guidelines as its relaxed widths' and end
        pads' gets G13's judgement under those: its statements cover their
        findings, and a generated landing needs the blocker that G13
        recorded; the IDs that are gf180mcuD's are then any guideline's."""
        signoff = _stated()
        widths, pads = {"XW.1"}, {"XP.5"}
        width = _report("XW.1_Metal3", [cell_pb2.Shape.BLOCK])
        pad = _report("XP.5_Via1_Metal1", [cell_pb2.Shape.BLOCK])
        self.assertEqual(_problems(width, {}, signoff, widths, pads), [])
        self.assertEqual(_problems(pad, {}, signoff, widths, pads), [])
        generated = _report("XP.5_Via1_Metal1", [cell_pb2.Shape.GENERATED])
        self.assertIn(
            "XP.5: 1 generated landing(s) with no recorded blocker",
            " ".join(_problems(generated, {}, None, widths, pads)),
        )
        for name in ("DFM.2_Metal3", "DMF.5_Via1_Metal1"):
            report = _report(name, [cell_pb2.Shape.BLOCK])
            self.assertIn(
                "undeclined",
                " ".join(_problems(report, {}, signoff, widths, pads)),
                name,
            )

    def test_decline_pins_each_output_count(self) -> None:
        report = _report("DFM.2_Metal3", [cell_pb2.Shape.BLOCK])
        accepted = {"DFM.2": ({"DFM.2_Metal3": 1}, "measured route capacitance")}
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

    def test_a_generated_landing_without_a_recorded_blocker_fails(self) -> None:
        """A DMF.5 marker on a cut that Ledare generated, where its end-pad
        pass recorded no blocker, is where Ledare's reading of DMF.5 and
        the deck's differ: it fails. A blocker that it measured explains
        it; a pad that it drew, or found already covered, doesn't."""
        report = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.GENERATED])
        self.assertIn(
            "1 generated landing(s) with no recorded blocker",
            " ".join(_problems(report, {})),
        )
        signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        outcome = signoff.end_pads.add(
            cell="top",
            cut=cell_pb2.Shape(
                layer="via1", rect=cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1)
            ),
            metal="m1",
            blocker="metal or cut spacing, or abutment",
        )
        self.assertEqual(_problems(report, {}, signoff), [])
        self.assertEqual(
            guidelines.measured_pad_blocker(
                guidelines.grouped(report)["DMF.5"][0], signoff
            ),
            "metal or cut spacing, or abutment",
        )
        for drawn, blocker in ((True, ""), (False, "already covered")):
            outcome.drawn, outcome.blocker = drawn, blocker
            self.assertIn(
                "no recorded blocker",
                " ".join(_problems(report, {}, signoff)),
            )
        outcome.blocker, outcome.metal = "same-net notch spacing", "m2"
        self.assertIn("no recorded blocker", " ".join(_problems(report, {}, signoff)))
        # A pad that a `no_notch_fill` statement keeps out is explained by
        # it, with its reason.
        outcome.metal, outcome.blocker = "m1", guidelines.NO_NOTCH_FILL
        outcome.statement_why = "measured clock coupling"
        self.assertEqual(_problems(report, {}, signoff), [])
        self.assertEqual(
            guidelines.stated_fill_why(guidelines.grouped(report)["DMF.5"][0], signoff),
            "measured clock coupling",
        )

    def test_a_statement_explains_its_own_drawings_ends_alone(self) -> None:
        """A DMF.5 marker at a cut that a flattened subcell `first` drew,
        whose statement keeps its own end, along x, without a pad, where
        its placer's metal lands on the cut along y: the statement explains
        the marker where the placer padded its end; where the placer left
        its end without one, that end's own blocker does, and where that
        end says no reason, nothing does, nor a fill statement of the
        subcell's."""
        report = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.GENERATED])
        (finding,) = guidelines.grouped(report)["DMF.5"]
        cut = cell_pb2.Shape(
            layer="via1", net="clk", rect=cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1)
        )
        why = "the subcell's measured coupling"
        signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        signoff.stated_no_end_pads.add(
            cell="top", net="clk", metal="m1", cut=cut, why=why, scope="first"
        )
        own = signoff.end_pads.add(
            cell="top", cut=cut, metal="m1", statement_why=why, along="x", scope="first"
        )
        placers = signoff.end_pads.add(
            cell="top", cut=cut, metal="m1", drawn=True, along="y"
        )
        self.assertEqual(guidelines.stated_pad_why(finding, signoff), why)
        self.assertEqual(_problems(report, {}, signoff), [])
        placers.drawn, placers.blocker = False, "metal or cut spacing, or abutment"
        self.assertEqual(guidelines.stated_pad_why(finding, signoff), "")
        self.assertEqual(
            guidelines.measured_pad_blocker(finding, signoff),
            "metal or cut spacing, or abutment",
        )
        self.assertEqual(_problems(report, {}, signoff), [])
        placers.blocker = ""
        self.assertEqual(guidelines.stated_pad_why(finding, signoff), "")
        self.assertEqual(guidelines.measured_pad_blocker(finding, signoff), "")
        self.assertIn("no recorded blocker", " ".join(_problems(report, {}, signoff)))
        own.blocker = guidelines.NO_NOTCH_FILL
        signoff.ClearField("stated_no_end_pads")
        self.assertEqual(guidelines.stated_fill_why(finding, signoff), "")
        self.assertIn("no recorded blocker", " ".join(_problems(report, {}, signoff)))
        # A statement of the placer's at the cut explains the placer's end,
        # not the subcell's: with the subcell's end saying no reason, the
        # marker stands unexplained; with its own statement, both ends are
        # their statements'.
        signoff.stated_no_end_pads.add(
            cell="top", net="clk", metal="m1", cut=cut, why="the placer's", scope=""
        )
        own.blocker, own.statement_why = "", ""
        self.assertEqual(guidelines.stated_pad_why(finding, signoff), "")
        self.assertIn("no recorded blocker", " ".join(_problems(report, {}, signoff)))
        own.statement_why = why
        self.assertEqual(guidelines.stated_pad_why(finding, signoff), why)
        self.assertEqual(_problems(report, {}, signoff), [])

    def test_a_reason_is_its_cuts_and_its_ends_alone(self) -> None:
        """A via1 and a via2 can share one box, each with ends on m2: a
        via1's blocker or statement explains no Via2_Metal2 marker, the
        via2's own does. A statement explains a marker only with evidence
        of each end there: none where no end is known, its own drawing's
        landing, and another drawing's landing only with its own reason."""
        report = _report("DMF.5_Via2_Metal2", [cell_pb2.Shape.GENERATED])
        (finding,) = guidelines.grouped(report)["DMF.5"]
        # The via1's own end on m2, which its blocker explains.
        _marker(report, "DMF.5_Via1_Metal2")
        box = cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1)
        via1 = cell_pb2.Shape(layer="via1", net="clk", rect=box)
        via2 = cell_pb2.Shape(layer="via2", net="clk", rect=box)
        signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        signoff.end_pads.add(cell="top", cut=via1, metal="m2", blocker="no room")
        signoff.stated_no_end_pads.add(
            cell="top", net="clk", metal="m2", cut=via1, why="the via1's"
        )
        signoff.end_pad_landings.add(cell="top", cut=via1, metal="m2", along="x")
        self.assertEqual(guidelines.measured_pad_blocker(finding, signoff), "")
        self.assertEqual(guidelines.stated_pad_why(finding, signoff), "")
        self.assertIn("no recorded blocker", " ".join(_problems(report, {}, signoff)))
        signoff.end_pads.add(cell="top", cut=via2, metal="m2", blocker="contested")
        self.assertEqual(guidelines.measured_pad_blocker(finding, signoff), "contested")
        self.assertEqual(_problems(report, {}, signoff), [])
        # A statement of the via2's: no end known, no evidence; its own
        # drawing's landing, its own; a subcell's landing beside it, no
        # reason of its own, none.
        block = _report("DMF.5_Via2_Metal2", [cell_pb2.Shape.BLOCK])
        (marker,) = guidelines.grouped(block)["DMF.5"]
        stated = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        stated.stated_no_end_pads.add(
            cell="top", net="clk", metal="m2", cut=via2, why="the via2's"
        )
        self.assertEqual(guidelines.stated_pad_why(marker, stated), "")
        stated.end_pad_landings.add(cell="top", cut=via2, metal="m2", along="y")
        self.assertEqual(guidelines.stated_pad_why(marker, stated), "the via2's")
        self.assertEqual(_problems(block, {}, stated), [])
        stated.end_pad_landings.add(
            cell="top", cut=via2, metal="m2", along="x", scope="first"
        )
        self.assertEqual(guidelines.stated_pad_why(marker, stated), "")
        self.assertIn("undeclined", " ".join(_problems(block, {}, stated)))
        # A via1's statement at the box explains no via2 end there.
        other = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        other.stated_no_end_pads.add(
            cell="top", net="clk", metal="m2", cut=via1, why="the via1's"
        )
        other.end_pad_landings.add(cell="top", cut=via2, metal="m2", along="y")
        self.assertEqual(guidelines.stated_pad_why(marker, other), "")
        # Each end by its direction too: a subcell's statement and its own
        # landing, and the placer's end along x, padded, and its line along
        # y, which no outcome says anything of: the end along y has no
        # reason, whatever the end along x's pad.
        sub = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        sub.stated_no_end_pads.add(
            cell="top",
            net="clk",
            metal="m2",
            cut=via2,
            why="the subcell's",
            scope="first",
        )
        sub.end_pad_landings.add(
            cell="top", cut=via2, metal="m2", along="y", scope="first"
        )
        sub.end_pads.add(cell="top", cut=via2, metal="m2", drawn=True, along="x")
        self.assertEqual(guidelines.stated_pad_why(marker, sub), "the subcell's")
        sub.end_pad_landings.add(cell="top", cut=via2, metal="m2", along="y")
        self.assertEqual(guidelines.stated_pad_why(marker, sub), "")

    def test_an_end_left_without_a_pad_where_the_deck_finds_none_fails(
        self,
    ) -> None:
        """The other way of a generated marker without a recorded blocker:
        an end that G13's end-pad pass left without a pad, in the cell that
        DRC checked, where the deck finds no marker of its cut's layer on
        its metal at its cut, is where Ledare's reading and the deck's
        differ, whatever kept the pad out, a blocker or a statement; a pad
        that the pass drew, or found already covered, is no such end, nor
        is one that it recorded under a placed block's own cell. A PDK
        whose end pads are no guideline's has nothing to compare."""
        report = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.GENERATED])
        _marker(report, "DMF.5_Via1_Metal2", x=5)
        signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")

        def cut(x: int) -> cell_pb2.Shape:
            return cell_pb2.Shape(
                layer="via1", net="clk", rect=cell_pb2.Rect(x0=x, y0=0, x1=x + 1, y1=1)
            )

        blocked = "metal or cut spacing, or abutment"
        signoff.end_pads.add(cell="top", cut=cut(0), metal="m1", blocker=blocked)
        signoff.end_pads.add(cell="top", cut=cut(5), metal="m2", blocker=blocked)
        self.assertEqual(_problems(report, {}, signoff), [])
        # Padded, already covered, or a placed block's own cell's: no end.
        signoff.end_pads.add(cell="top", cut=cut(9), metal="m1", drawn=True)
        signoff.end_pads.add(
            cell="top", cut=cut(9), metal="m2", blocker=guidelines.ALREADY_COVERED
        )
        signoff.end_pads.add(cell="inverter", cut=cut(9), metal="m1", blocker=blocked)
        self.assertEqual(_problems(report, {}, signoff), [])
        for metal, why in (("m1", ""), ("m2", "measured coupling")):
            with self.subTest(metal=metal):
                unflagged = report_pb2.SignoffReport()
                unflagged.CopyFrom(signoff)
                # A via1 on m2 where the marker is of m1 alone, or a stated
                # end where no marker stands.
                unflagged.end_pads.add(
                    cell="top",
                    cut=cut(0 if metal == "m2" else 7),
                    metal=metal,
                    blocker="" if why else blocked,
                    statement_why=why,
                    along="y",
                )
                (error,) = _problems(report, {}, unflagged)
                self.assertIn(
                    "DMF.5: 1 end(s) that G13's end-pad pass left without a pad, "
                    "where the deck finds none",
                    error,
                )
                self.assertIn(f"top via1 of clk on {metal} at", error)
                self.assertIn(why or blocked, error)
                self.assertNotIn(
                    "end-pad pass",
                    " ".join(_problems(report, {}, unflagged, end_pads=set())),
                )
        # A report whose deck finds no end pad at all still reads the ends.
        empty = _report("DMF.5_Via1_Metal1", [])
        self.assertIn("DMF.5: 2 end(s)", " ".join(_problems(empty, {}, signoff)))

    def test_generated_route_reason_cannot_cover_a_hand_drawn_pad(self) -> None:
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

    def test_stated_relaxations_cover_only_their_marked_places(self) -> None:
        signoff = _stated()
        width = _report("DFM.2_Metal3", [cell_pb2.Shape.BLOCK])
        pad = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.BLOCK])
        self.assertEqual(_problems(width, {}, signoff), [])
        self.assertEqual(_problems(pad, {}, signoff), [])
        # A deck polygon may merge adjacent rectangles into one marker;
        # KLayout can extend a cut marker's high edge by one nm.
        width.guidelines[0].violations[0].places[0].bounds_nm.x1 = 2
        pad.guidelines[0].violations[0].places[0].bounds_nm.x1 = 2
        self.assertEqual(_problems(width, {}, signoff), [])
        self.assertEqual(_problems(pad, {}, signoff), [])
        width.guidelines[0].violations[0].places[0].bounds_nm.x0 = 5
        pad.guidelines[0].violations[0].places[0].bounds_nm.x0 = 5
        self.assertIn("undeclined", " ".join(_problems(width, {}, signoff)))
        self.assertIn("undeclined", " ".join(_problems(pad, {}, signoff)))

    def test_g13_finding_needs_a_statement_an_outcome_or_a_decline(self) -> None:
        """A G13 finding with no statement and no recorded outcome fails;
        the block's statement, the pass's outcome, or a decline pinned to
        its count explains it, and a pin that the findings no longer meet
        fails."""
        report = _report("DFM.2_Metal3", [])
        signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        finding = signoff.g13_lines.add(
            cell="top",
            net="clk",
            layer="m3",
            line=cell_pb2.Rect(x0=0, y0=0, x1=280, y1=2000),
            target_width_nm=310,
            drawn_width_nm=280,
        )
        self.assertIn(
            "G13: 1 line(s) with room",
            " ".join(_problems(report, {}, signoff)),
        )
        declined = {"G13": ({"G13_m3": 1}, "measured clock coupling")}
        self.assertEqual(_problems(report, declined, signoff), [])
        self.assertIn(
            "differ",
            " ".join(_problems(report, {"G13": ({"G13_m3": 2}, "measured")}, signoff)),
        )
        for statement in ("least_widths", "outcome"):
            finding.statement = statement
            finding.why = "measured clock coupling"
            self.assertEqual(_problems(report, {}, signoff), [])
            self.assertIn("differ", " ".join(_problems(report, declined, signoff)))
        finding.why = ""
        self.assertIn("G13", " ".join(_problems(report, {}, signoff)))

    def test_g13_end_caps_and_enclosures_count_by_kind(self) -> None:
        """An end cap's or an enclosure's finding that nothing explains
        fails under its kind, and a decline pins it by kind and layer
        (`G13_end_cap_poly`); its statement or outcome explains it."""
        report = _report("DFM.2_Metal3", [])
        signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
        cap = signoff.g13_lines.add(
            cell="top",
            net="clk",
            layer="poly",
            line=cell_pb2.Rect(x0=0, y0=0, x1=280, y1=1440),
            target_width_nm=245,
            drawn_width_nm=220,
            kind="end_cap",
        )
        self.assertIn(
            "G13: 1 gate end cap(s) with room", " ".join(_problems(report, {}, signoff))
        )
        declined = {"G13": ({"G13_end_cap_poly": 1}, "measured gate load")}
        self.assertEqual(_problems(report, declined, signoff), [])
        cap.statement, cap.why = "least_end_caps", "measured gate load"
        self.assertEqual(_problems(report, {}, signoff), [])
        signoff.g13_lines.add(
            cell="top", net="a", layer="m2", kind="enclosure", target_width_nm=70
        )
        self.assertIn(
            "G13: 1 cut enclosure(s) with room",
            " ".join(_problems(report, {}, signoff)),
        )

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

    def test_listed_declines_reads_binary_proto(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            valid = root / "guidelines.binpb"
            valid.write_bytes(
                exceptions_pb2.GuidelineDeclines(
                    declines=[
                        exceptions_pb2.ExtractedGuideline(
                            guideline="DFM.2",
                            why="measured route capacitance",
                            outputs=[
                                exceptions_pb2.GuidelineOutput(
                                    name="DFM.2_Metal3", count=2
                                ),
                                exceptions_pb2.GuidelineOutput(
                                    name="DFM.2_Metal4", count=1
                                ),
                            ],
                        )
                    ]
                ).SerializeToString()
            )
            self.assertEqual(
                guidelines.listed_declines([str(valid)], locate=Path),
                {
                    "DFM.2": (
                        {"DFM.2_Metal3": 2, "DFM.2_Metal4": 1},
                        "measured route capacitance",
                    )
                },
            )
            with self.assertRaisesRegex(ValueError, "duplicate"):
                guidelines.listed_declines([str(valid), str(valid)], locate=Path)
            bad = root / "bad.binpb"
            bad.write_bytes(
                exceptions_pb2.GuidelineDeclines(
                    declines=[
                        exceptions_pb2.ExtractedGuideline(
                            guideline="DFM.2",
                            why="why",
                            outputs=[
                                exceptions_pb2.GuidelineOutput(
                                    name="DFM.2_Metal3", count=0
                                )
                            ],
                        )
                    ]
                ).SerializeToString()
            )
            with self.assertRaises(ValueError):
                guidelines.listed_declines([str(bad)], locate=Path)
            missing = root / "missing.binpb"
            with self.assertRaisesRegex(
                ValueError, r"cannot read GuidelineDeclines.*missing\.binpb"
            ):
                guidelines.listed_declines([str(missing)], locate=Path)
            corrupt = root / "corrupt.binpb"
            corrupt.write_bytes(b"\xff\xff\xff\xff")
            with self.assertRaisesRegex(
                ValueError, r"corrupt GuidelineDeclines.*corrupt\.binpb"
            ):
                guidelines.listed_declines([str(corrupt)], locate=Path)


class LowerTest(unittest.TestCase):
    """The crate's lower case of a str, by which it reads a DMF.5 output's
    cut layer, as `str.lower` gives it, of every code point, by the
    interpreter's Unicode: where Rust's newer Unicode lower-cases a letter
    that Python's leaves, the crate leaves it too."""

    def test_every_code_point(self) -> None:
        differ = [
            hex(point)
            for point in range(0x110000)
            if _guidelines.lower(_code(chr(point) + "X")) != (chr(point) + "X").lower()
        ]
        self.assertEqual(differ, [])

    def test_a_final_sigma_by_its_context(self) -> None:
        for text in ("ΣΑΣ", "Σ", "ΑΣ ΑΣ", "ΑΣ.", "Α\udc80Σ", "\ua7cbΣ", "ΑΣ\u0301"):
            self.assertEqual(_guidelines.lower(_code(text)), text.lower(), text)

    def test_a_final_sigma_beside_every_code_point(self) -> None:
        """A capital sigma lowered as Python lowers it beside every code
        point, before it and after it, alone and past a letter: final where
        a cased character is before it and none after it, past the
        case-ignorable ones, by Python 3.12's Unicode."""
        differ = [
            (hex(point), text)
            for point in range(0x110000)
            for text in (
                f"A{chr(point)}Σ",
                f"{chr(point)}Σ",
                f"AΣ{chr(point)}",
                f"AΣ{chr(point)}A",
            )
            if _guidelines.lower(_code(text)) != text.lower()
        ]
        self.assertEqual(differ[:10], [])

    def test_the_crate_s_casing_is_python_s(self) -> None:
        """The crate's case-ignorable characters, and the cased ones that
        aren't, are those that Python's lower case of a sigma reads so."""

        def expanded(ranges: list[tuple[int, int]]) -> set[int]:
            return {p for first, last in ranges for p in range(first, last + 1)}

        ignorable, cased = (expanded(r) for r in _guidelines.casing())
        found_ignorable, found_cased = set(), {0x3A3}
        for point in range(0x110000):
            if point == 0x3A3:
                continue
            past = f"A{chr(point)}Σ".lower().endswith("ς")
            alone = f"{chr(point)}Σ".lower().endswith("ς")
            if past and not alone:
                found_ignorable.add(point)
            elif alone:
                found_cased.add(point)
        self.assertEqual(ignorable ^ found_ignorable, set())
        self.assertEqual(cased ^ found_cased, set())

    def test_a_final_sigma_s_cut_either_way(self) -> None:
        """A DMF.5 marker's cut layer read as Python lowers it, a final
        sigma by its context: a blocker recorded at the cut of Python's
        spelling explains a generated marker, and one at another's
        doesn't."""
        report = _report("DMF.5_AΣ\u0897A_Metal1", [cell_pb2.Shape.GENERATED])
        for layer, explained in (("aς\u0897a", True), ("aσ\u0897a", False)):
            signoff = report_pb2.SignoffReport(cell="top", pdk="gf180mcuD")
            signoff.end_pads.add(
                cell="top",
                cut=cell_pb2.Shape(
                    layer=layer, rect=cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1)
                ),
                metal="m1",
                blocker="no room",
            )
            problems = " ".join(_problems(report, {}, signoff))
            self.assertEqual("no recorded blocker" not in problems, explained, layer)


def _code(text: str) -> bytes:
    return text.encode("utf-8", "surrogatepass")


class CrossingTest(unittest.TestCase):
    """What crosses to the binding: every str as its code points, a lone
    surrogate's among them, and a message as its known fields."""

    def test_a_lone_surrogate_crosses(self) -> None:
        report = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.BLOCK])
        (finding,) = guidelines.grouped(report)["DMF.5"]
        odd = guidelines.Finding(
            "DMF.5_V\udc80_Metal1", finding.purposes, finding.violation, 2
        )
        self.assertEqual(
            guidelines.places([odd]),
            "DMF.5_V\udc80_Metal1: top  polygon: (0,0;0,1;1,1;1,0)",
        )
        self.assertEqual(guidelines.output_counts([odd, odd]), {odd.output: 2})
        self.assertEqual(
            guidelines.problems(
                report, {"DMF.5": ({"o\udc80": 1}, "why")}, (), (), None, (), ()
            ),
            [
                "o\udc80 is not an output of DMF.5",
                "DMF.5: findings differ from the block's pinned output counts "
                "{'o\\udc80': 1}; found {'DMF.5_Via1_Metal1': 1} at "
                "DMF.5_Via1_Metal1: top  polygon: (0,0;0,1;1,1;1,0)",
            ],
        )

    def test_unknown_fields_are_none(self) -> None:
        """A field that Python's protobuf keeps as unknown, a varint at a
        string's number, is none to the binding, as it was none to the
        Python."""
        report = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.BLOCK])
        report.guidelines[0].violations[0].places[0].MergeFromString(b"\x08\x01")
        report.MergeFromString(b"\xf8\x3f\x01")
        self.assertEqual(list(guidelines.grouped(report)), ["DMF.5"])
        self.assertIn(
            "DMF.5_Via1_Metal1: top",
            guidelines.places(guidelines.grouped(report)["DMF.5"]),
        )


class CollectionsTest(unittest.TestCase):
    """The guideline IDs are taken in the collections that the callers give,
    the sign-off file's repeated fields, sets, frozensets, tuples and lists,
    and refused in any other, as a str or an iterator would be read
    otherwise than `in` read them."""

    def test_the_callers_collections(self) -> None:
        report = _report("DFM.2_Metal1", [cell_pb2.Shape.BLOCK])
        repeated = report_pb2.SignoffReport(checked=["DFM.2"]).checked
        for judged in (
            {"DFM.2"},
            frozenset({"DFM.2"}),
            ("DFM.2",),
            ["DFM.2"],
            repeated,
        ):
            self.assertEqual(
                guidelines.problems(report, {}, judged, judged, None, judged, ()), []
            )
            self.assertEqual(
                guidelines.scope(report, report_pb2.SignoffReport(), judged)[0],
                {"DFM.2": 1},
            )

    def test_other_collections_are_refused(self) -> None:
        report = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.BLOCK])
        report.MergeFrom(_report("DFM.2_Metal1", [cell_pb2.Shape.BLOCK]))
        # MergeFrom takes the second's count, 1; the report holds two, so
        # that without the refusal each collection gives a verdict, not the
        # report's ValueError.
        report.guideline_findings = 2

        class Ids(set):
            pass

        for judged in (
            iter(["DFM.2"]),
            "DMF.5",
            (name for name in ["DFM.2"]),
            {"DFM.2": 1},
            Ids({"DFM.2"}),
            [b"DFM.2"],
        ):
            with self.assertRaises(TypeError):
                guidelines.problems(
                    report,
                    {"DMF.5": ({"DMF.5_Via1_Metal1": 1}, "w")},
                    judged,  # ty: ignore[invalid-argument-type]
                    (),
                )
            with self.assertRaises(TypeError):
                guidelines.scope(
                    report,
                    report_pb2.SignoffReport(),
                    judged,  # ty: ignore[invalid-argument-type]
                )
        for accepted in ([("DMF.5", ({}, "w"))], {"DMF.5": ([("o", 1)], "w")}):
            with self.assertRaises(TypeError):
                guidelines.problems(report, accepted, (), ())  # ty: ignore[invalid-argument-type]

    def test_a_refusal_runs_no_hook_and_reads_no_report(self) -> None:
        """A collection of another type is refused before any of its hooks
        runs, its metaclass's `__eq__` among them, and before either report
        is read."""
        report = _report("DFM.2_Metal1", [cell_pb2.Shape.BLOCK])
        called: list[str] = []

        class Meta(type):
            def __eq__(cls, other: object) -> bool:
                called.append("__eq__")
                return False

            def __hash__(cls) -> int:
                return id(cls)

        class Ids(metaclass=Meta):
            def __iter__(self) -> Iterator[str]:
                called.append("__iter__")
                return iter(["DFM.2"])

        def read(message: object) -> bytes:
            called.append("known_fields")
            raise AssertionError("a report read before the refusal")

        with mock.patch.object(guidelines.listing, "known_fields", read):
            for refused in (Ids(), "DFM.2"):
                with self.assertRaises(TypeError):
                    guidelines.problems(report, {}, refused, ())  # ty: ignore[invalid-argument-type]
                with self.assertRaises(TypeError):
                    guidelines.scope(report, report_pb2.SignoffReport(), refused)  # ty: ignore[invalid-argument-type]
        self.assertEqual(called, [])

    def test_a_malformed_report_before_a_pin(self) -> None:
        """A report whose marker has no origin is refused as the Python
        refused it, before a pin past 64 bits is read."""
        report = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.BLOCK])
        del report.guideline_origins[:]
        with self.assertRaises(ValueError) as raised:
            guidelines.problems(report, {"DMF.5": ({"o": 2**63}, "w")}, (), ())
        self.assertEqual(
            str(raised.exception), "guideline origins are shorter than findings"
        )


class ExactTest(unittest.TestCase):
    """A refusal names the type without its metaclass's hooks; a message
    of another type, which would cross as its bytes, is refused; and so is
    a str's subclass, whose `encode` would run."""

    def test_a_refusal_s_words_run_no_metaclass_hook(self) -> None:
        class Meta(type):
            def __getattribute__(cls, name: str) -> object:
                raise RuntimeError(f"{name} read")

        class Ids(list, metaclass=Meta):
            pass

        class Declines(dict, metaclass=Meta):
            pass

        report = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.BLOCK])
        with self.assertRaisesRegex(TypeError, "not Ids"):
            guidelines.problems(report, {}, Ids(), ())

        class Name(str):
            def __format__(self, spec: str) -> str:
                raise RuntimeError("__format__ ran")

        class Odd:
            pass

        Odd.__name__ = Name("Odd")
        with self.assertRaisesRegex(TypeError, "not Odd"):
            guidelines.problems(report, {}, Odd(), ())  # ty: ignore[invalid-argument-type]
        with self.assertRaisesRegex(TypeError, "not Declines"):
            guidelines.problems(report, Declines(), (), ())
        with self.assertRaisesRegex(TypeError, "not Declines"):
            guidelines.problems(report, {"G": (Declines(), "w")}, (), ())

    def test_other_messages_and_strs_are_refused(self) -> None:
        called: list[str] = []

        class Text(str):
            def encode(self, *args, **kwargs) -> bytes:  # noqa: ANN002, ANN003
                called.append("encode")
                return b"x"

        report = _report("DMF.5_Via1_Metal1", [cell_pb2.Shape.BLOCK])
        (finding,) = guidelines.grouped(report)["DMF.5"]
        signoff = report_pb2.SignoffReport()
        for call in (
            lambda: guidelines.grouped(signoff),  # ty: ignore[invalid-argument-type]
            lambda: guidelines.scope(report, report, ()),  # ty: ignore[invalid-argument-type]
            lambda: guidelines.problems(report, {}, (), (), report),  # ty: ignore[invalid-argument-type]
            lambda: guidelines.stated_pad_why(finding, report),  # ty: ignore[invalid-argument-type]
            lambda: guidelines.places(
                [guidelines.Finding(finding.output, (), report, 2)]  # ty: ignore[invalid-argument-type]
            ),
            lambda: guidelines.places(
                [guidelines.Finding(Text("o"), (), finding.violation, 2)]
            ),
            lambda: guidelines.problems(report, {Text("G"): ({}, "w")}, (), ()),
        ):
            with self.assertRaises(TypeError):
                call()
        self.assertEqual(called, [])


class TypesTest(unittest.TestCase):
    """The binding reads its arguments as exact lists, tuples, bytes and
    ints before anything runs: a subclass's hook runs not, and a list of
    ints is no bytes."""

    def test_arguments_of_other_types_are_refused(self) -> None:
        called: list[str] = []

        class Listed(list):
            def __iter__(self):  # noqa: ANN204 - a list's own.
                called.append("__iter__")
                return super().__iter__()

        class Text(bytes):
            pass

        report = _report("DMF.5_Via1_Metal1", [1]).SerializeToString()
        violation = b""
        refused = [
            lambda: _guidelines.grouped(Text(report)),
            lambda: _guidelines.grouped([1, 2]),
            lambda: _guidelines.places(Listed([(b"o", violation, 1)])),
            lambda: _guidelines.places([[b"o", violation, 1]]),
            lambda: _guidelines.places([(b"o", violation, True)]),
            lambda: _guidelines.places([(b"o", violation)]),
            lambda: _guidelines.stated_pad_why((b"o", violation, 1), bytearray()),
            lambda: _guidelines.unflagged_ends([], b"", "top"),
            lambda: _guidelines.declines(b"p", b"", (b"x",)),
            lambda: _guidelines.scope(report, b"", [[1]]),
            lambda: _guidelines.problems(
                report, [(b"G", {b"o": 1})], [], [], None, [], []
            ),
            lambda: _guidelines.problems(
                report, [(b"G", [(b"o", 1.0)])], [], [], None, [], []
            ),
            lambda: _guidelines.lower("x"),
        ]
        for call in refused:
            with self.assertRaises(TypeError):
                call()
        self.assertEqual(called, [])


if __name__ == "__main__":
    unittest.main()
