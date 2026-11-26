"""Tests of what the tests of the checks that read the electromigration
check's pool share of their verdicts (pool_reading.py), on reports made up
for them: what a target lists for a check, and the verdict on its opt-out,
the electromigration check's, which each other check of the pool follows,
of that check and of one that follows it, and, of each check whose subject
a block may lack, by the check's own verdict, the opt-out of a block
without it; and that the checks that follow it are those that `CHECKS`
(ledare/listing.bzl) says follow it, which BUILD.bazel passes, each
`--follows=<check>|<followed>`. Each check's own test holds its key and
what it reads.

Usage: pool_reading_test.py [--follows=<check>|<followed> ...]
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

from google.protobuf.message import Message

from ledare import exceptions_pb2, listing
from ledare.signoff import _pool_reading, pool_reading
from ledare.signoff.diode_bias import diode_bias_reading, diode_bias_report_pb2
from ledare.signoff.high_voltage_wells import (
    high_voltage_wells_reading,
    high_voltage_wells_report_pb2,
)
from ledare.signoff.hot_carriers import hot_carriers_reading, hot_carriers_report_pb2
from ledare.signoff.poly_currents import (
    poly_currents_reading,
    poly_currents_report_pb2,
)
from ledare.signoff.resistor_currents import (
    resistor_currents_reading,
    resistor_currents_report_pb2,
)
from ledare.signoff.voltages import voltages_reading, voltages_report_pb2

TARGET = "//t:block"

ARGS = argparse.Namespace(follows=[])


class ListingTest(unittest.TestCase):
    def test_what_a_target_lists_for_a_check(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            voltages_path = Path(directory) / "voltages.binpb"
            voltages_path.write_bytes(
                exceptions_pb2.CheckExceptions(
                    check="voltages",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="M1: V_GS", at_most=1.2, why="a switch"
                        )
                    ],
                    unchecked_why="no spec",
                ).SerializeToString()
            )
            self.assertEqual(
                pool_reading.read([f"voltages|{voltages_path}"], "voltages"),
                ({"M1: V_GS": listing.Entry("a switch", 1.2)}, "no spec"),
            )
            self.assertEqual(pool_reading.read([], "voltages"), ({}, ""))
            em_path = Path(directory) / "electromigration.binpb"
            em_path.write_bytes(
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="vdd: m1", at_most=1.2, why="why"
                        )
                    ],
                ).SerializeToString()
            )
            with self.assertRaisesRegex(ValueError, "which this test doesn't read"):
                pool_reading.read([f"electromigration|{em_path}"], "voltages")


class FollowsTest(unittest.TestCase):
    def test_the_checks_of_the_pool_follow_the_electromigration_opt_out(
        self,
    ) -> None:
        """Every check that follows another's opt-out in `CHECKS` follows
        `OPT_OUT`, as this module's verdict says, and those that do are the
        checks that read its pool beside it, whose verdicts this module
        holds the opt-out of."""
        followed = dict(argument.split("|", 1) for argument in ARGS.follows)
        self.assertEqual(set(followed.values()), {pool_reading.OPT_OUT})
        self.assertEqual(
            sorted(followed),
            sorted(
                {
                    diode_bias_reading.CHECK,
                    high_voltage_wells_reading.CHECK,
                    hot_carriers_reading.CHECK,
                    poly_currents_reading.CHECK,
                    poly_currents_reading.NARROW,
                    resistor_currents_reading.CHECK,
                    resistor_currents_reading.PREFERRED,
                    voltages_reading.CHECK,
                }
            ),
        )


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


def _problem(
    report: voltages_report_pb2.VoltagesReport,
    no_check: str,
    check: str = "voltages",
) -> str | None:
    return pool_reading.opt_out_problem(
        report, check, "its nets", target=TARGET, no_check=no_check
    )


class OptOutTest(unittest.TestCase):
    """The opt-out, the electromigration check's, required where the spec
    declares nothing and refused where it declares something, of that
    check and of one that follows it, named by the electromigration
    check's key."""

    def test_refused_where_the_spec_declares_a_hook(self) -> None:
        declaring = _report(["the DC state typical"])
        self.assertEqual(
            _problem(declaring, "logic", pool_reading.OPT_OUT),
            "//t:block's unchecked names electromigration ('logic'), but its "
            "spec declares the DC state typical, at which the check reads its "
            "nets: remove it from its exceptions file, or, where the file's "
            "other targets keep it, narrow its entry's `target` to them",
        )
        self.assertIsNone(_problem(declaring, "", pool_reading.OPT_OUT))
        self.assertEqual(
            _problem(declaring, "logic"),
            "//t:block's unchecked names electromigration ('logic'), which the "
            "voltages check follows, but its spec declares the DC state "
            "typical, at which the voltages check reads its nets: remove it "
            "from its exceptions file, or, where the file's other targets keep "
            "it, narrow its entry's `target` to them",
        )
        self.assertIsNone(_problem(declaring, ""))

    def test_required_where_it_declares_none(self) -> None:
        self.assertEqual(
            _problem(_report(no_activity="idle"), ""),
            "//t:block has a spec that declares no DC state and no activity "
            "(no_operating_point='clocked', no_activity='idle'), so the "
            "voltages check has nothing to read: its target says so, with why, "
            "in its exceptions file, by the electromigration check's opt-out, "
            "which the voltages check follows: "
            'unchecked { check: "electromigration" target: "block" why: "<why>" }',
        )
        self.assertEqual(
            _problem(_report(no_activity="idle"), "", pool_reading.OPT_OUT),
            "//t:block has a spec that declares no DC state and no activity "
            "(no_operating_point='clocked', no_activity='idle'), so the "
            "electromigration check has nothing to read: its target says so, "
            "with why, in its exceptions file: "
            'unchecked { check: "electromigration" target: "block" why: "<why>" }',
        )
        problem = _problem(_report(), "")
        assert problem is not None
        self.assertTrue(problem.startswith("//t:block has no spec, so the voltages"))
        self.assertIsNone(_problem(_report(), "why"))

    def test_waived_where_the_pdk_answers_the_hazard_unchecked(self) -> None:
        """Not required, as the line is the PDK's, whatever the target lists,
        though allowed, as the electromigration check needs it; still
        refused where the spec declares a hook, and no concern of the
        check's where the block has none of what it holds."""

        def problem(
            report: voltages_report_pb2.VoltagesReport, no_check: str, absent: str = ""
        ) -> str | None:
            return pool_reading.opt_out_problem(
                report,
                "voltages",
                "its nets",
                target=TARGET,
                no_check=no_check,
                absent=absent,
                unanswered=True,
            )

        self.assertIsNone(problem(_report(no_activity="idle"), ""))
        self.assertIsNone(problem(_report(), ""))
        self.assertIsNone(problem(_report(), "why"))
        self.assertIsNotNone(problem(_report(["the DC state typical"]), "why"))
        self.assertIsNone(problem(_report(), "why", absent="device"))

    def test_the_verdict_where_the_opt_out_decides_it(self) -> None:
        """A wrong opt-out fails whatever was measured; a right one marks the
        report unchecked for its reason, and every entry is stale; with
        neither, the check's findings decide."""

        def verdict(
            report: voltages_report_pb2.VoltagesReport,
            no_check: str,
            listed: list[str],
            check: str = "voltages",
        ) -> list[str] | None:
            return pool_reading.opt_out_verdict(
                report,
                check,
                "its nets",
                target=TARGET,
                no_check=no_check,
                listed=listed,
            )

        declaring = _report(["the DC state typical"])
        refused = verdict(declaring, "logic", ["vdd: m1"], pool_reading.OPT_OUT)
        self.assertEqual(refused, [_problem(declaring, "logic", pool_reading.OPT_OUT)])
        refused = verdict(declaring, "logic", ["M1: V_GS"])
        self.assertEqual(refused, [_problem(declaring, "logic")])
        self.assertEqual(declaring.unchecked, "")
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

    def test_no_concern_where_the_block_has_none_of_what_the_check_holds(
        self,
    ) -> None:
        """Whatever the spec declares, or without one: no opt-out is needed,
        the electromigration check's changes nothing, and every entry is
        refused, as nothing is at risk."""
        for declared in ([], ["the DC state typical"]):
            for no_check in ("", "a test block"):
                report = _report(declared)
                self.assertIsNone(
                    pool_reading.opt_out_problem(
                        report,
                        "voltages",
                        "its nets",
                        target=TARGET,
                        no_check=no_check,
                        absent="device",
                    )
                )
                self.assertEqual(
                    pool_reading.opt_out_verdict(
                        report,
                        "voltages",
                        "its nets",
                        target=TARGET,
                        no_check=no_check,
                        listed=["M1: V_GS"],
                        absent="device",
                    ),
                    [
                        "the target lists M1: V_GS for voltages, but block has no "
                        "device on sky130A: remove it",
                    ],
                )
                self.assertEqual(report.unchecked, "")
        # A PDK that answers the hazard unchecked leaves its reason.
        unanswered = _report()
        unanswered.unchecked = "sky130A answers it unchecked: none"
        self.assertEqual(
            pool_reading.opt_out_verdict(
                unanswered,
                "voltages",
                "its nets",
                target=TARGET,
                no_check="a test block",
                listed=[],
                absent="device",
            ),
            [],
        )
        self.assertEqual(unanswered.unchecked, "sky130A answers it unchecked: none")


# A check's verdict on a report of a block on sky130A with `held` of what
# the check holds, whose spec declares `declared`, where the target's
# `unchecked` names the electromigration check, which the check follows,
# for `no_check`.
_Verdict = Callable[[int, list[str], str], list[str]]

_TAKEN = listing.Taken({}, {}, {})


class SubjectTest(unittest.TestCase):
    """Of each check whose subject a block may lack, by the check's own
    verdict: a block without it, whatever its spec declares or without
    one, passes, the electromigration check's opt-out or none; a block with
    it needs that opt-out where its spec declares nothing, and refuses it
    where it declares a hook, as before."""

    def _holds(self, check: str, verdict: _Verdict) -> None:
        for declared in ([], ["the DC state typical"]):
            self.assertEqual(verdict(0, declared, ""), [])
            self.assertEqual(verdict(0, declared, "a test block"), [])
        (needed,) = verdict(1, [], "")
        self.assertIn(f"which the {check} check follows", needed)
        self.assertIn(
            'unchecked { check: "electromigration" target: "block" why: "<why>" }',
            needed,
        )
        self.assertEqual(verdict(1, [], "a test block"), [])
        (refused,) = verdict(1, ["the DC state typical"], "a test block")
        self.assertIn(
            f"unchecked names electromigration ('a test block'), which the "
            f"{check} check follows",
            refused,
        )

    def test_mosfets(self) -> None:
        def verdict(held: int, declared: list[str], no_check: str) -> list[str]:
            report = hot_carriers_report_pb2.HotCarriersReport(
                cell="block", pdk="sky130A", mosfets=held, declared=declared
            )
            return hot_carriers_reading.judge(report, TARGET, no_check, {}, _TAKEN)

        self._holds("hot_carriers", verdict)

    def test_resistors(self) -> None:
        for check in (
            resistor_currents_reading.CHECK,
            resistor_currents_reading.PREFERRED,
        ):

            def verdict(
                held: int, declared: list[str], no_check: str, check: str = check
            ) -> list[str]:
                report = resistor_currents_report_pb2.ResistorCurrentsReport(
                    cell="block", pdk="sky130A", resistor_count=held, declared=declared
                )
                return resistor_currents_reading.judge(
                    report, TARGET, no_check, {}, check
                )

            self._holds(check, verdict)

    def test_n_wells(self) -> None:
        def verdict(held: int, declared: list[str], no_check: str) -> list[str]:
            report = high_voltage_wells_report_pb2.HighVoltageWellsReport(
                cell="block", pdk="sky130A", well_count=held, declared=declared
            )
            return high_voltage_wells_reading.judge(report, TARGET, no_check, {})

        self._holds("high_voltage_wells", verdict)

    def test_poly(self) -> None:
        for check in (poly_currents_reading.CHECK, poly_currents_reading.NARROW):

            def verdict(
                held: int, declared: list[str], no_check: str, check: str = check
            ) -> list[str]:
                report = poly_currents_report_pb2.PolyCurrentsReport(
                    cell="block", pdk="sky130A", poly_shapes=held, declared=declared
                )
                return poly_currents_reading.judge(
                    report, TARGET, no_check, {}, check, _TAKEN
                )

            self._holds(check, verdict)

    def test_devices(self) -> None:
        def verdict(held: int, declared: list[str], no_check: str) -> list[str]:
            report = voltages_report_pb2.VoltagesReport(
                cell="block", pdk="sky130A", device_count=held, declared=declared
            )
            return voltages_reading.judge(report, TARGET, no_check, {})

        self._holds("voltages", verdict)

    def test_diodes(self) -> None:
        def verdict(held: int, declared: list[str], no_check: str) -> list[str]:
            report = diode_bias_report_pb2.DiodeBiasReport(
                cell="block", pdk="sky130A", diodes=held, declared=declared
            )
            return diode_bias_reading.judge(report, TARGET, no_check, {}, _TAKEN)

        self._holds("diode_bias", verdict)


class UnknownFieldsTest(unittest.TestCase):
    """A field that Python's protobuf keeps as unknown, of a report or of
    a finding, a varint at a string's number, is none to a judge's binding,
    as it was none to the Python's verdict: each judge's words of a report
    with them are those of the report without."""

    def _alike[M: Message](
        self, clean: M, finding: Callable[[M], Message], words: Callable[[M], object]
    ) -> None:
        unknown = type(clean)()
        unknown.CopyFrom(clean)
        unknown.MergeFromString(b"\x10\x01")
        finding(unknown).MergeFromString(b"\x08\x01")
        self.assertEqual(words(unknown), words(clean))

    def test_the_pool_s_judges(self) -> None:
        wells = high_voltage_wells_report_pb2.HighVoltageWellsReport(
            cell="block",
            pdk="sky130A",
            declared=["typical"],
            well_count=1,
            wells=[
                high_voltage_wells_report_pb2.WellFinding(item="vdd", falls_short=True)
            ],
        )
        self._alike(
            wells,
            lambda r: r.wells[0],
            lambda r: high_voltage_wells_reading.judge(r, TARGET, "", {}),
        )
        resistors = resistor_currents_report_pb2.ResistorCurrentsReport(
            cell="block",
            pdk="sky130A",
            declared=["typical"],
            resistor_count=1,
            resistors=[
                resistor_currents_report_pb2.ResistorCurrentFinding(
                    item="R1", over=True, ratio=1.5
                )
            ],
        )
        for words in (
            lambda r: resistor_currents_reading.judge(r, TARGET, "", {}),
            resistor_currents_reading.summary,
        ):
            self._alike(resistors, lambda r: r.resistors[0], words)
        diodes = diode_bias_report_pb2.DiodeBiasReport(
            cell="block",
            pdk="sky130A",
            declared=["typical"],
            diodes=1,
            findings=[
                diode_bias_report_pb2.DiodeFinding(item="D1", over=True, ratio=2.0)
            ],
        )
        for words in (
            lambda r: diode_bias_reading.judge(
                r, TARGET, "", {}, listing.Taken({}, {}, {})
            ),
            diode_bias_reading.summary,
        ):
            self._alike(diodes, lambda r: r.findings[0], words)
        carriers = hot_carriers_report_pb2.HotCarriersReport(
            cell="block",
            pdk="sky130A",
            declared=["typical"],
            mosfets=1,
            fraction=0.5,
            devices=[
                hot_carriers_report_pb2.HotCarrierDevice(
                    device="M1",
                    drain=hot_carriers_report_pb2.HotCarrierFinding(
                        item="M1: V_DS", over=True, ratio=1.2, limit=1.0
                    ),
                )
            ],
        )
        for words in (
            lambda r: hot_carriers_reading.judge(r, TARGET, "", {}),
            hot_carriers_reading.summary,
            lambda r: hot_carriers_reading.to_list(r, {}),
        ):
            self._alike(carriers, lambda r: r.devices[0].drain, words)


class FirstUpperTest(unittest.TestCase):
    """The crate's first letter upper-cased, as `text[:1].upper() +
    text[1:]` gives it, of every code point, by the interpreter's Unicode:
    where Rust's newer Unicode upper-cases a letter that Python's leaves,
    the crate leaves it too."""

    def test_every_code_point(self) -> None:
        differ = [
            hex(point)
            for point in range(0x110000)
            if not 0xD800 <= point <= 0xDFFF
            and _pool_reading.first_upper(chr(point) + "x") != chr(point).upper() + "x"
        ]
        self.assertEqual(differ, [])
        self.assertEqual(_pool_reading.first_upper(""), "")
        self.assertEqual(_pool_reading.first_upper("ƛ estimate"), "ƛ estimate")
        self.assertEqual(_pool_reading.first_upper("ßharp"), "SSharp")


class ReadsTest(unittest.TestCase):
    """A verdict reads the report as pool_reading.py read it, branch by
    branch, and its words name what the report holds after the verdict
    marks it."""

    def test_the_words_name_what_the_report_holds(self) -> None:
        class Upper:
            """A report whose `unchecked` its setter upper-cases."""

            cell, pdk, no_operating_point, no_activity = "block", "gf", "", ""
            declared: list[str] = []

            def __init__(self) -> None:
                self._unchecked = ""

            @property
            def unchecked(self) -> str:
                return self._unchecked

            @unchecked.setter
            def unchecked(self, value: str) -> None:
                self._unchecked = value.upper()

        report = Upper()
        verdict = pool_reading.opt_out_verdict(
            report, "voltages", "x", target="//t:b", no_check="lower", listed=["M1"]
        )
        self.assertEqual(report.unchecked, "LOWER")
        self.assertEqual(
            verdict,
            ["known_violations lists M1, which the check doesn't measure on gf: LOWER"],
        )

    def test_a_block_without_the_subject_reads_its_cell_and_process_alone(
        self,
    ) -> None:
        class Bare:
            cell, pdk = "block", "gf"

            @property
            def declared(self) -> list[str]:
                raise AssertionError("read the declarations")

        self.assertEqual(
            pool_reading.opt_out_verdict(
                Bare(),  # ty: ignore[invalid-argument-type]
                "voltages",
                "x",
                target="//t:b",
                no_check="",
                listed=["M1"],
                absent="MOSFET",
            ),
            [
                "the target lists M1 for voltages, but block has no MOSFET on gf: remove it"
            ],
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--follows", action="append", default=[])
    ARGS, rest = parser.parse_known_args()
    unittest.main(argv=sys.argv[:1] + rest)
