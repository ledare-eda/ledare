"""Tests hot_carriers_reading.py, the hot carrier test's verdict, on reports
made up for it: a finding over its figure that the target lists or
doesn't, a listing that is stale, a decline of Ledare's estimate, honoured
and said with its reason, and the target's own figures in the estimates'
places; and the same of a device that the block states aging-critical."""

from __future__ import annotations

import unittest

from ledare import listing
from ledare.pdk import estimated_figure_pb2
from ledare.signoff.hot_carriers import hot_carriers_reading as reading
from ledare.signoff.hot_carriers import hot_carriers_report_pb2 as report_pb2

_POINT = report_pb2.HotCarrierPoint


def _estimate(name: str, field: str, held: int) -> estimated_figure_pb2.EstimatedFigure:
    return estimated_figure_pb2.EstimatedFigure(
        hazard="hot_carriers",
        field=field,
        estimate=name,
        firmness="Ledare's rough estimate",
        held=held,
    )


def _report() -> report_pb2.HotCarriersReport:
    """An NMOS, M1, 1 um wide at 0.28 um, its floor 0.357 uA, that conducts
    50 uA at 3 V from its drain to its source and 1 uA back at 2.5 V, as
    the action would report it against half of 3.63 V: both findings over
    it."""
    found = report_pb2.HotCarrierDevice(
        device="M1",
        device_class="core",
        kind="nmos",
        length_um=0.28,
        width_um=1.0,
        floor_ua=1e2 * 1e-3 / 0.28,
        forward=[_POINT(current_ua=50, volts=3.0, beyond_v=2.997, state="cycling")],
        reverse=[_POINT(current_ua=1, volts=2.5, beyond_v=2.4975, state="cycling")],
        drain=report_pb2.HotCarrierFinding(
            item="M1: V_DS",
            value=3.0,
            beyond_v=2.997,
            limit=1.815,
            ratio=3.0 / 1.815,
            over=True,
            current_ua=50,
            estimates=["estimated_hot_carriers", "estimated_hot_carriers_current"],
        ),
        bidirectional=report_pb2.HotCarrierFinding(
            item="M1: bidirectional",
            value=2.5,
            beyond_v=2.4975,
            limit=1.815,
            ratio=2.5 / 1.815,
            over=True,
            current_ua=1,
            estimates=["estimated_hot_carriers", "estimated_hot_carriers_current"],
        ),
    )
    return report_pb2.HotCarriersReport(
        cell="toy",
        pdk="gf180mcuD",
        declared=["the activity cycling"],
        source="GF180MCU design manual, 14.1.4.1 a, b and e",
        guideline=True,
        activities=["cycling"],
        fraction=0.5,
        na_per_square=100,
        mosfets=1,
        devices=[found],
        estimated=[
            _estimate("estimated_hot_carriers", "drain", 2),
            _estimate("estimated_hot_carriers_current", "current", 2),
        ],
    )


def _stated() -> report_pb2.HotCarriersReport:
    """`_report`'s, its M1 stated aging-critical: b's finding is a's, under
    its own item, and each estimate holds three."""
    report = _report()
    report.aging_critical.append("M1")
    device = report.devices[0]
    device.aging_critical.CopyFrom(device.drain)
    device.aging_critical.item = "M1: aging-critical"
    for estimate in report.estimated:
        estimate.held = 3
    return report


def _judge(
    known: dict[str, listing.Entry] | None = None,
    taken: listing.Taken | None = None,
    report: report_pb2.HotCarriersReport | None = None,
) -> tuple[report_pb2.HotCarriersReport, list[str]]:
    report = report or _report()
    return report, reading.judge(report, "//t", "", known or {}, taken)


class KnownTest(unittest.TestCase):
    def test_a_finding_over_its_figure_that_nothing_lists_fails(self) -> None:
        _, problems = _judge()
        self.assertEqual(len(problems), 2)
        self.assertIn("M1: V_DS is over its figure", problems[0])
        self.assertIn("M1: bidirectional is over its figure", problems[1])

    def test_a_listed_finding_is_accepted_and_marked(self) -> None:
        report, problems = _judge(
            {
                "M1: V_DS": listing.Entry("needed", 1.66),
                "M1: bidirectional": listing.Entry("needed", 1.38),
            }
        )
        self.assertEqual(problems, [])
        self.assertEqual(report.devices[0].drain.known, "needed")
        self.assertEqual(report.devices[0].drain.at_most, 1.66)

    def test_more_over_than_the_entry_accepts_fails(self) -> None:
        _, problems = _judge(
            {
                "M1: V_DS": listing.Entry("needed", 1.5),
                "M1: bidirectional": listing.Entry("needed", 1.38),
            }
        )
        (problem,) = problems
        self.assertIn("more than the 1.5 that the exceptions file accepts", problem)

    def test_a_listing_that_names_nothing_measured_is_stale(self) -> None:
        report = _report()
        report.devices[0].bidirectional.over = False
        report.devices[0].bidirectional.ratio = 0.5
        _, problems = _judge(
            {
                "M1: V_DS": listing.Entry("needed", 1.66),
                "M1: bidirectional": listing.Entry("needed", 1.38),
                "M2: V_DS": listing.Entry("needed", 2.0),
            },
            report=report,
        )
        self.assertEqual(len(problems), 2)
        self.assertIn("M1: bidirectional, which is 0.5 of its figure", problems[0])
        self.assertIn(
            "M2: V_DS, which the hot carrier check doesn't measure", problems[1]
        )

    def test_what_to_list_stands_two_tolerances_above_each_ratio(self) -> None:
        """1.653 and two tolerances of 0.003 V of 1.815 V, 1.656, up to a
        hundredth; and 1.377 and two of 0.0025 V, 1.380, up to 1.39."""
        report, _ = _judge()
        self.assertEqual(
            reading.to_list(report, {}).splitlines(),
            [
                "To accept them on gf180mcuD, in the target's exceptions file:",
                "guideline_decline {",
                '  check: "hot_carriers"',
                '  pdk: "gf180mcuD"',
                '  why: "<why>"',
                '  item { name: "M1: V_DS" at_most: 1.66 }',
                '  item { name: "M1: bidirectional" at_most: 1.39 }',
                "}",
            ],
        )
        # An already-listed item whose bound is too low is emitted as an
        # update rather than inside the new `guideline_decline` block, and
        # passing `target` scopes the new block so pasting into a shared file
        # doesn't collide with sibling targets.
        self.assertEqual(
            reading.to_list(
                report,
                {"M1: V_DS": listing.Entry("already listed", 1.5)},
                target="stage_fast",
            ).splitlines(),
            [
                "To accept them on gf180mcuD, in the target's exceptions file:",
                "guideline_decline {",
                '  check: "hot_carriers"',
                '  pdk: "gf180mcuD"',
                '  target: "stage_fast"',
                '  why: "<why>"',
                '  item { name: "M1: bidirectional" at_most: 1.39 }',
                "}",
                "To update existing items for hot_carriers on gf180mcuD:",
                '  item { name: "M1: V_DS" at_most: 1.66 }  # listed: "already listed"',
            ],
        )


class TakenTest(unittest.TestCase):
    def test_a_decline_is_honoured_and_said_with_its_reason(self) -> None:
        """Each finding rests on both estimates, so a decline of either
        leaves every one unjudged, its reason in the report."""
        for name in ("estimated_hot_carriers", "estimated_hot_carriers_current"):
            with self.subTest(name=name):
                report, problems = _judge(
                    taken=listing.Taken({name: "the least is needed for speed"}, {}, {})
                )
                self.assertEqual(problems, [])
                for finding in reading.findings(report):
                    self.assertFalse(finding.over)
                    self.assertEqual(
                        finding.unchecked,
                        f"the target declines {name}: the least is needed for speed",
                    )
                self.assertIn(
                    "M1: V_DS: unchecked: the target declines", reading.summary(report)
                )

    def test_a_decline_of_what_nothing_rests_on_fails(self) -> None:
        report = _report()
        for estimate in report.estimated:
            estimate.held = 0
        _, problems = _judge(
            taken=listing.Taken({"estimated_hot_carriers": "why"}, {}, {}),
            report=report,
        )
        self.assertIn("held nothing in the block to it: remove it", problems[0])

    def test_the_targets_own_fraction_holds_each_finding(self) -> None:
        """0.9 of 3.63 V, 3.267 V, above both of M1's V_DS."""
        report, problems = _judge(
            taken=listing.Taken(
                {},
                {"estimated_hot_carriers": "why"},
                {"estimated_hot_carriers": {"": 0.9}},
            )
        )
        self.assertEqual(problems, [])
        self.assertAlmostEqual(report.devices[0].drain.limit, 3.267)
        self.assertFalse(report.devices[0].drain.over)
        self.assertFalse(report.devices[0].bidirectional.over)
        # The estimate's figure stays; the override is recorded beside it,
        # with its reason, and the summary says whose figure holds.
        self.assertEqual(report.fraction, 0.5)
        (own,) = report.own_figures
        self.assertEqual(
            (own.estimate, own.estimated, own.figure, own.why),
            ("estimated_hot_carriers", 0.5, 0.9, "why"),
        )
        self.assertEqual(reading.applied(report), (0.9, 100))
        text = reading.summary(report)
        self.assertIn("above 0.9 of its class's most", text)
        self.assertIn(
            "against the block's own figure, 0.9 of the most V_DS, in place of "
            "Ledare's rough estimate, 0.5 of the most V_DS",
            text,
        )
        self.assertNotIn("above 0.5 of its class's most", text)

    def test_the_targets_own_floor_holds_each_finding(self) -> None:
        """10 uA a square, a floor of 35.7 uA: M1 conducts 50 uA from its
        drain to its source, at 3 V, over its figure, but its 1 uA back no
        longer counts, so that it is no longer bidirectional."""
        report, problems = _judge(
            {"M1: V_DS": listing.Entry("needed", 1.66)},
            listing.Taken(
                {},
                {"estimated_hot_carriers_current": "why"},
                {"estimated_hot_carriers_current": {"": 1e4}},
            ),
        )
        self.assertEqual(problems, [])
        self.assertEqual(report.na_per_square, 100)
        self.assertIn(
            "against the block's own figure, 10000 nA a square, in place of "
            "Ledare's rough estimate, 100 nA a square",
            reading.summary(report),
        )
        self.assertIn("It conducts at 10000 nA a square", reading.summary(report))
        device = report.devices[0]
        self.assertAlmostEqual(device.floor_ua, 1e4 * 1e-3 / 0.28)
        self.assertTrue(device.drain.over)
        self.assertFalse(device.bidirectional.over)
        self.assertEqual(device.bidirectional.value, 0)

    def test_an_override_with_the_estimates_own_figure_fails(self) -> None:
        _, problems = _judge(
            {
                "M1: V_DS": listing.Entry("needed", 1.66),
                "M1: bidirectional": listing.Entry("needed", 1.38),
            },
            listing.Taken(
                {},
                {"estimated_hot_carriers": "why"},
                {"estimated_hot_carriers": {"": 0.5}},
            ),
        )
        (problem,) = problems
        self.assertIn("gives estimated_hot_carriers's own figure, 0.5", problem)


class AgingCriticalTest(unittest.TestCase):
    """A stated device's finding, which a target lists, declines or holds to
    its own figures as it does a's."""

    _BOTH = {
        "M1: V_DS": listing.Entry("needed", 1.66),
        "M1: bidirectional": listing.Entry("needed", 1.39),
    }

    def test_an_unlisted_finding_fails_and_a_listed_one_is_accepted(self) -> None:
        _, problems = _judge(self._BOTH, report=_stated())
        (problem,) = problems
        self.assertIn("M1: aging-critical is over its figure", problem)
        report, problems = _judge(
            {**self._BOTH, "M1: aging-critical": listing.Entry("stated", 1.66)},
            report=_stated(),
        )
        self.assertEqual(problems, [])
        self.assertEqual(report.devices[0].aging_critical.known, "stated")
        self.assertIn(
            '  item { name: "M1: aging-critical" at_most: 1.66 }',
            reading.to_list(_stated(), {}),
        )

    def test_a_decline_of_the_fraction_leaves_it_unjudged(self) -> None:
        report, problems = _judge(
            taken=listing.Taken({"estimated_hot_carriers": "why"}, {}, {}),
            report=_stated(),
        )
        self.assertEqual(problems, [])
        found = report.devices[0].aging_critical
        self.assertFalse(found.over)
        self.assertEqual(
            found.unchecked, "the target declines estimated_hot_carriers: why"
        )

    def test_a_decline_of_the_current_leaves_it_unjudged(self) -> None:
        """b's rests on the current as a's does."""
        report, problems = _judge(
            taken=listing.Taken({"estimated_hot_carriers_current": "why"}, {}, {}),
            report=_stated(),
        )
        self.assertEqual(problems, [])
        self.assertIn(
            "declines estimated_hot_carriers_current",
            report.devices[0].aging_critical.unchecked,
        )

    def test_the_targets_own_floor_holds_it_as_a_s(self) -> None:
        """10 uA a square, a floor of 35.7 uA, above the 1 uA of the
        reverse: e's no longer conducts both ways, and b's, as a's, is 50 uA
        at 3 V."""
        report, _ = _judge(
            taken=listing.Taken(
                {},
                {"estimated_hot_carriers_current": "why"},
                {"estimated_hot_carriers_current": {"": 1e4}},
            ),
            report=_stated(),
        )
        device = report.devices[0]
        self.assertFalse(device.bidirectional.over)
        self.assertTrue(device.aging_critical.over)
        self.assertAlmostEqual(device.aging_critical.value, 3.0)

    def test_the_targets_own_fraction_holds_it_as_a_s(self) -> None:
        """0.9 of 3.63 V, above M1's 3 V; and 0.8, 2.904 V, below it."""
        for figure, over in ((0.9, False), (0.8, True)):
            with self.subTest(figure=figure):
                report, _ = _judge(
                    {**self._BOTH, "M1: aging-critical": listing.Entry("s", 1.66)}
                    if over
                    else {},
                    listing.Taken(
                        {},
                        {"estimated_hot_carriers": "why"},
                        {"estimated_hot_carriers": {"": figure}},
                    ),
                    _stated(),
                )
                device = report.devices[0]
                self.assertAlmostEqual(device.aging_critical.limit, figure * 3.63)
                self.assertEqual(device.aging_critical.over, over)
                self.assertEqual(device.aging_critical.ratio, device.drain.ratio)

    def test_the_summary_names_the_stated_devices(self) -> None:
        self.assertIn("  Stated aging-critical: M1", reading.summary(_stated()))
        self.assertIn("  No device stated aging-critical", reading.summary(_report()))


class OptOutTest(unittest.TestCase):
    def test_a_block_whose_spec_declares_nothing_opts_out(self) -> None:
        report = report_pb2.HotCarriersReport(
            cell="toy",
            pdk="gf180mcuD",
            no_operating_point="r",
            no_activity="r",
            mosfets=1,
        )
        problems = reading.judge(report, "//t", "", {})
        self.assertIn(
            'unchecked { check: "electromigration" target: "t" why: "<why>" }',
            problems[0],
        )
        self.assertEqual(reading.judge(report, "//t", "nothing to read", {}), [])

    def test_a_block_without_a_mosfet(self) -> None:
        """Nothing is at risk, with a spec or without one: no opt-out, and
        the electromigration check's changes nothing, and the summary says
        so."""
        report = report_pb2.HotCarriersReport(
            cell="toy", pdk="gf180mcuD", source="s", guideline=True
        )
        self.assertEqual(reading.judge(report, "//t", "", {}), [])
        self.assertEqual(reading.judge(report, "//t", "nothing to read", {}), [])
        self.assertEqual(report.unchecked, "")
        self.assertEqual(
            reading.summary(report),
            "Hot carriers of toy on gf180mcuD, held to s, a guideline\n  No MOSFET",
        )


class ReplayTest(unittest.TestCase):
    """The crate's marks are made on the caller's message one at a time, in
    the Python's order, each as the Python made it, so that a str that the
    message refuses leaves it as the Python's did."""

    def test_a_refused_entry_leaves_what_follows_unmarked(self) -> None:
        """In the entries' order, "M1: V_DS", then "M1: aging-critical",
        whose why the message refuses, then "M1: bidirectional": the first
        is marked, the refused one keeps its fields, its why's and its
        pin's alike, as the Python set its why first, and the last is
        untouched."""
        report = _stated()
        with self.assertRaises(UnicodeEncodeError):
            reading.judge(
                report,
                "//t",
                "",
                {
                    "M1: V_DS": listing.Entry("needed", 1.66),
                    "M1: aging-critical": listing.Entry("\ud800", 1.5),
                    "M1: bidirectional": listing.Entry("needed", 1.38),
                },
            )
        device = report.devices[0]
        self.assertEqual((device.drain.known, device.drain.at_most), ("needed", 1.66))
        self.assertEqual(
            (device.aging_critical.known, device.aging_critical.at_most), ("", 0.0)
        )
        self.assertEqual(
            (device.bidirectional.known, device.bidirectional.at_most), ("", 0.0)
        )


if __name__ == "__main__":
    unittest.main()
