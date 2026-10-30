"""Tests of what the tests of the checks that read the electromigration
check's pool share of their verdicts (pool_reading.py), on reports made up
for them, of one check: what a target lists for a check, and the verdict on
its opt-out. Each check's own test holds its key and what it reads."""

from __future__ import annotations

import unittest

from ic.ledare import listing
from ic.ledare.layout.signoff import pool_reading, voltages_report_pb2

TARGET = "//t:block"


class ListingTest(unittest.TestCase):
    def test_what_a_target_lists_for_a_check(self) -> None:
        self.assertEqual(
            pool_reading.known(["voltages|M1: V_GS|1.2|a switch"], "voltages"),
            {"M1: V_GS": listing.Entry("a switch", 1.2)},
        )
        self.assertEqual(
            pool_reading.opted_out(["voltages|no spec"], "voltages"), "no spec"
        )
        self.assertEqual(pool_reading.opted_out([], "voltages"), "")
        with self.assertRaisesRegex(ValueError, "which this test doesn't read"):
            pool_reading.known(["electromigration|vdd: m1|1.2|why"], "voltages")


def _report(
    declared: list[str] | None = None, no_activity: str = ""
) -> voltages_report_pb2.VoltagesReport:
    return voltages_report_pb2.VoltagesReport(
        cell="block",
        pdk="sky130A",
        declared=declared or [],
        no_operating_point="clocked" if no_activity else "",
        no_activity=no_activity,
    )


def _problem(report: voltages_report_pb2.VoltagesReport, no_check: str) -> str | None:
    return pool_reading.opt_out_problem(
        report, "voltages", "its nets", target=TARGET, no_check=no_check
    )


class OptOutTest(unittest.TestCase):
    """The opt-out, required where the spec declares nothing and refused
    where it declares something, named by the check's key."""

    def test_refused_where_the_spec_declares_a_hook(self) -> None:
        declaring = _report(["the DC state typical"])
        self.assertEqual(
            _problem(declaring, "logic"),
            "//t:block's unchecked names voltages ('logic'), but its spec "
            "declares the DC state typical, at which the check reads its nets: "
            "remove it from its BUILD.bazel",
        )
        self.assertIsNone(_problem(declaring, ""))

    def test_required_where_it_declares_none(self) -> None:
        self.assertEqual(
            _problem(_report(no_activity="idle"), ""),
            "//t:block has a spec that declares no DC state and no activity "
            "(no_operating_point='clocked', no_activity='idle'), so the "
            "voltages check has nothing to read: its target says so, with why, "
            'in its BUILD.bazel: unchecked = {"voltages": "why"}',
        )
        problem = _problem(_report(), "")
        assert problem is not None
        self.assertTrue(problem.startswith("//t:block has no spec, so the voltages"))
        self.assertIsNone(_problem(_report(), "why"))

    def test_the_verdict_where_the_opt_out_decides_it(self) -> None:
        """A wrong opt-out fails whatever was measured; a right one marks the
        report unchecked for its reason, and every entry is stale; with
        neither, the check's findings decide."""

        def verdict(
            report: voltages_report_pb2.VoltagesReport, no_check: str, listed: list[str]
        ) -> list[str] | None:
            return pool_reading.opt_out_verdict(
                report,
                "voltages",
                "its nets",
                target=TARGET,
                no_check=no_check,
                listed=listed,
            )

        declaring = _report(["the DC state typical"])
        refused = verdict(declaring, "logic", ["M1: V_GS"])
        self.assertEqual(refused, [_problem(declaring, "logic")])
        self.assertIsNone(verdict(declaring, "", ["M1: V_GS"]))
        bare = _report()
        self.assertEqual(
            verdict(bare, "a test block", ["M1: V_GS"]),
            [
                "known_violations lists M1: V_GS, which the check doesn't measure "
                "on sky130A: a test block"
            ],
        )
        self.assertEqual(bare.unchecked, "a test block")
        self.assertEqual(verdict(bare, "a test block", []), [])


if __name__ == "__main__":
    unittest.main()
