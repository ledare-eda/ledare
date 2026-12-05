# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the diode bias check's program (diode_bias_report.rs), with its
test's verdict, the tests' program's (`reading diode_bias`) as a block's
test runs it, on its reports of Ledare's own
fixtures, which the build writes (diode_bias_fixtures.py): an inverter
whose input two diodes protect and a chain of two, at voltages made up for
them or simulated in process: reverse-biased at a DC state and over an
activity's period; forward-biased at a DC state, and only in a transient,
each failing; a diode in a child, counted and named by its instance; a
listed diode and a declined estimate, refused as the rule's, an override
held, an opt-out and a block without a diode; an override of a figure that
diodes alone rest on, of an input of diodes alone and of an NMOS that a P+
diode protects, with the voltage test's verdict on the voltage check's
report of it, the voltage test's program's; what keeps the check from measuring, and a PDK that leaves it
unchecked; the action's program on readings simulated in process; and the
program as a sweep runs it, through diode_bias_program.py and programs.py:
what reading the pool raised in process, an estimate put in words only
where it holds a diode, and of a block without a diode, its pool unread.
The crate's measuring on plain data, a block of one diode, is
diode_bias_tests.rs's."""

from __future__ import annotations

import os
import re
import tempfile
import unittest
import unittest.mock
from collections.abc import Mapping
from pathlib import Path
from typing import Any, NamedTuple

from google.protobuf import text_format
from google.protobuf.message import DecodeError
from python.runfiles import runfiles

from ledare import exceptions_pb2
from ledare.circuit import circuit_pb2
from ledare.pdk import answers_files, check_estimates, pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff import fixture_files, pool, programs
from ledare.signoff.diode_bias import diode_bias_report_pb2
from ledare.signoff.electromigration.inverters import inverter_spec
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.reading_tests import processes
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import voltages_report_pb2
from ledare.spec.conditions import Condition
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.diode_bias import diode_bias_fixtures, diode_bias_program

GF180 = pdk_testing.load("gf180mcuD")
TARGET = "//t:protected"


class Entry(NamedTuple):
    """A diode that the target lists, with why and the most that it
    accepts."""

    why: str
    at_most: float | None = None


class Taken(NamedTuple):
    """What the target takes of Ledare's estimates on the report's PDK: why
    it declines each that it declines, by estimate, and why it gives its own
    figures in place of each that it overrides, and those figures, by
    estimate, then figure."""

    declined: dict[str, str]
    overridden: dict[str, str]
    figures: dict[str, dict[str, float]]


NONE_TAKEN = Taken({}, {}, {})

# The heading of the problems that fail a test, after its summary.
_FAILS = re.compile(r"\n\nThe [a-z ]+ check fails:\n")


class Judged(NamedTuple):
    """A test's verdict on a report: its problems, each a line, its summary,
    and the report as it wrote it, marked."""

    problems: list[str]
    summary: str
    report: Any


def _judged(
    command: str,
    report: diode_bias_report_pb2.DiodeBiasReport | voltages_report_pb2.VoltagesReport,
    known: Mapping[str, Entry] | None = None,
    no_check: str = "",
    taken: Taken = NONE_TAKEN,
) -> Judged:
    """`report` judged by the tests' program's `command`, "diode_bias" or
    "voltages", as a block's test runs it (processes.py), of the target
    `TARGET`, by what it lists under the command's check, `known`, its
    opt-out, `no_check`, and what it takes of the estimates on the report's
    PDK, `taken`."""
    pdk = report.pdk
    directory = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
    given = directory / "report.binpb"
    given.write_bytes(report.SerializeToString())
    arguments = [command, f"--report={given}", f"--block={TARGET}"]
    if known or no_check:
        listing = exceptions_pb2.CheckExceptions(check=command)
        for item, entry in (known or {}).items():
            added = listing.items.add(name=item, why=entry.why)
            if entry.at_most is not None:
                added.at_most = entry.at_most
        if no_check:
            listing.unchecked_why = no_check
        listed = directory / "listed.binpb"
        listed.write_bytes(listing.SerializeToString())
        arguments.append(f"--listed={command}|{listed}")
    if taken.declined or taken.overridden:
        reasons = directory / "estimates.binpb"
        reasons.write_bytes(
            exceptions_pb2.EstimateReasons(
                declined=[
                    exceptions_pb2.ExtractedEstimateDecline(estimate=e, why=why)
                    for e, why in taken.declined.items()
                ],
                overridden=[
                    exceptions_pb2.ExtractedEstimateOverride(
                        estimate=e,
                        why=why,
                        figures=[
                            exceptions_pb2.ExtractedEstimateFigure(name=f, value=v)
                            for f, v in taken.figures.get(e, {}).items()
                        ],
                    )
                    for e, why in taken.overridden.items()
                ],
            ).SerializeToString()
        )
        arguments.append(f"--estimates={pdk}|{reasons}")
    outputs = directory / "outputs"
    outputs.mkdir()
    _, printed = processes.run(processes.READING, arguments, outputs)
    # "Report: <path>", the summary, then the problems after their heading;
    # no case's voltage test suggests what to list after them.
    _, _, said = printed.partition("\n")
    summary, *failing = _FAILS.split(said, maxsplit=1)
    problems = failing[0].splitlines() if failing else []
    written = text_format.Parse(
        (outputs / f"{command}_report.txtpb").read_text(), type(report)()
    )
    return Judged([p.removeprefix("  ") for p in problems], summary, written)


def _fixture_file(name: str) -> bytes:
    """The file `name` of the package's fixtures, which the build writes
    (diode_bias_fixtures.py)."""
    rlocation = own_path(f"ledare/toolbox/signoff/diode_bias/fixtures/{name}")
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located).read_bytes()


def _report(fixture: str) -> diode_bias_report_pb2.DiodeBiasReport:
    """The report that the diode bias's program wrote of `fixture`,
    "<case>_<pdk>", as its action runs it, by the PDK's sign-off file and
    its voltage figures filled from Ledare's estimates, read anew."""
    return diode_bias_report_pb2.DiodeBiasReport.FromString(
        _fixture_file(f"{fixture}.diode_bias_report.binpb")
    )


def _voltages(fixture: str) -> voltages_report_pb2.VoltagesReport:
    """The report that the voltage check's program wrote of `fixture`."""
    return voltages_report_pb2.VoltagesReport.FromString(
        _fixture_file(f"{fixture}.voltages_report.binpb")
    )


def _judge(
    report: diode_bias_report_pb2.DiodeBiasReport,
    known: Mapping[str, Entry] | None = None,
    no_check: str = "",
    taken: Taken = NONE_TAKEN,
) -> list[str]:
    """The diode bias test's problems with `report`."""
    return _judged("diode_bias", report, known, no_check, taken).problems


class ReverseBiasedTest(unittest.TestCase):
    """Both diodes within the supplies at the DC state and over the
    activity's period: OK."""

    def test_on_gf180mcuD_by_ledares_estimate(self) -> None:
        report = _report("reverse_gf180mcuD")
        self.assertEqual((report.error, report.unchecked), ("", ""))
        self.assertEqual(report.diodes, 2)
        self.assertEqual(list(report.states), ["midway"])
        self.assertEqual(list(report.activities), ["cycling"])
        self.assertEqual(report.source, "GF180MCU design manual, ANT.16")
        self.assertEqual((report.rule, report.guideline), ("ANT.16", False))
        found = {f.item: f for f in report.findings}
        self.assertEqual(sorted(found), ["D1", "D2"])
        d1, d2 = found["D1"], found["D2"]
        self.assertEqual((d1.device_class, d1.junction), ("ndiode", "core: nmos"))
        self.assertEqual((d2.device_class, d2.junction), ("pdiode", "core: pmos"))
        # Each at its least reverse bias, 0 V, where the input reaches its
        # rail over the period.
        self.assertEqual((d1.volts, d1.state, d1.time_s), (0.0, "cycling", 0.0))
        self.assertAlmostEqual(d2.volts, 0.0)
        self.assertEqual(d2.state, "cycling")
        self.assertAlmostEqual(d2.time_s, 0.5e-9)
        for finding in (d1, d2):
            self.assertFalse(finding.over)
            self.assertEqual((finding.ratio, finding.unchecked), (0.0, ""))
            self.assertEqual(finding.estimate, "estimated_forward_bias")
            self.assertLess(finding.beyond_v, 0)
        # Ledare's estimate, one figure for both junctions.
        self.assertEqual((d1.limit_v, d2.limit_v), (0.3, 0.3))
        self.assertEqual(
            [(e.figure, e.field, e.held) for e in report.estimated],
            [("core: nmos", "forward_bias", 1), ("core: pmos", "forward_bias", 1)],
        )
        self.assertEqual(_judge(report), [])
        self.assertIn(
            "D1, reverse-biased throughout, by at least 0 V, within 0.3 V, the "
            "forward bias of core: nmos by estimated_forward_bias",
            _judged("diode_bias", report).summary,
        )

    def test_at_a_dc_state_alone_on_sky130A_by_skywaters_figures(self) -> None:
        report = _report("dc_state_sky130A")
        self.assertEqual(report.error, "")
        self.assertEqual(report.kind, pdk_pb2.VoltageFigures.MODEL_VALIDITY)
        self.assertIn("SkyWater's device details", report.figures_source)
        self.assertEqual((report.rule, report.guideline), ("AntennaDiode", False))
        self.assertEqual(list(report.estimated), [])
        (d1, d2) = report.findings
        # The input at half the lowest supply is nearest each diode's other
        # terminal.
        self.assertAlmostEqual(d1.volts, -1.8 * 0.9 / 2)
        self.assertEqual((d1.limit_v, d2.limit_v), (0.3, 0.1))
        self.assertEqual((d1.estimate, d1.over, d1.state), ("", False, "midway"))
        self.assertFalse(d1.HasField("time_s"))
        self.assertEqual(_judge(report), [])


class ForwardBiasedTest(unittest.TestCase):
    """A diode whose anode is above its cathode beyond its figure fails,
    named with where and its forward bias against the figure."""

    def test_at_a_dc_state(self) -> None:
        """The input 0.5 V below ground at the DC state: D1's substrate
        0.5 V above its N+ diffusion, over the core NMOS's 0.3 V."""
        report = _report("below_gf180mcuD")
        d1 = next(f for f in report.findings if f.item == "D1")
        self.assertTrue(d1.over)
        self.assertAlmostEqual(d1.volts, 0.5)
        self.assertEqual(d1.state, "midway")
        self.assertAlmostEqual(d1.ratio, 0.5 / 0.3)
        self.assertFalse(next(f for f in report.findings if f.item == "D2").over)
        (problem,) = _judge(report)
        self.assertEqual(
            problem,
            "D1 is forward-biased beyond its junction's figure, at 1.67 of it, "
            "against ANT.16's reverse bias on gf180mcuD, a rule that no block "
            "accepts a shortfall of: D1, "
            "forward-biased by 0.5 V, over 0.3 V, the forward bias of core: nmos "
            f"by estimated_forward_bias; midway at {d1.condition}",
        )

    def test_only_in_a_transient(self) -> None:
        """The input kicked 0.4 V above the supply half-way into the period,
        within the supplies at the DC state: D2's P+ diffusion 0.4 V above
        its n-well, over the core PMOS's 0.3 V, at that time."""
        report = _report("kicked_gf180mcuD")
        d2 = next(f for f in report.findings if f.item == "D2")
        self.assertTrue(d2.over)
        self.assertAlmostEqual(d2.volts, 0.4)
        self.assertEqual(d2.state, "cycling")
        self.assertAlmostEqual(d2.time_s, 0.5e-9)
        (problem,) = _judge(report)
        self.assertIn("D2 is forward-biased beyond its junction's figure", problem)
        self.assertIn(
            "forward-biased by 0.4 V, over 0.3 V, the forward bias of core: pmos "
            f"by estimated_forward_bias; cycling at {d2.condition}, 0.5 ns into "
            "its period",
            problem,
        )
        # Within its figure at the DC state alone.
        dc_only = _report("dc_only_gf180mcuD")
        self.assertFalse(any(f.over for f in dc_only.findings))


class ChildTest(unittest.TestCase):
    """A placed block's diodes, counted and named by its instance's path,
    each read at its own nets: X2's input is mid, X1's output."""

    def test_the_chains_diodes(self) -> None:
        report = _report("chain_gf180mcuD")
        self.assertEqual(report.error, "")
        self.assertEqual(report.diodes, 4)
        self.assertEqual(
            [(f.item, f.over) for f in report.findings],
            [("X1:D1", False), ("X1:D2", False), ("X2:D1", False), ("X2:D2", True)],
        )
        (problem,) = _judge(report)
        self.assertTrue(problem.startswith("X2:D2 is forward-biased"), problem)


class DeclineTest(unittest.TestCase):
    """What a block may say of the check, a rule, with why: no shortfall,
    nor a decline of its figure's estimate; its own figure in the
    estimate's place."""

    def _over(self) -> diode_bias_report_pb2.DiodeBiasReport:
        return _report("kicked_gf180mcuD")

    def test_a_listed_diode_still_fails(self) -> None:
        """A diode listed for the check, which the BUILD file refuses too,
        is refused, and the forward-biased one fails all the same."""
        report = self._over()
        why = "the input's kick is the bench's, not the block's"
        listed, over = _judge(report, {"D2": Entry(why, 5.0)})
        self.assertEqual(
            listed,
            "the target lists D2 for diode_bias, a rule whose shortfall no block "
            "accepts: remove it",
        )
        self.assertTrue(over.startswith("D2 is forward-biased"), over)

    def test_a_declined_estimate_fails_and_an_override_holds(self) -> None:
        """A block that declines the estimate of the junctions' forward bias
        fails, as its diodes rest on it and no block declines the rule; one
        that overrides the PMOS's figure holds D2 to its own, and one that
        gives the estimate's own figure is refused."""
        declined = Taken({"estimated_forward_bias": "measured"}, {}, {})
        report = self._over()
        problems = _judge(report, taken=declined)
        self.assertEqual(
            problems[0],
            "the target declines estimated_forward_bias on gf180mcuD, which holds "
            "2 diodes to ANT.16's reverse bias, a rule that no block declines: "
            "give its own figure in an estimate_override entry of its exceptions "
            "file in its place, with why",
        )
        self.assertTrue(problems[1].startswith("D2 is forward-biased"))
        own = Taken(
            {},
            {"estimated_forward_bias": "its own"},
            {"estimated_forward_bias": {"core: pmos": 0.5}},
        )
        judged = _judged("diode_bias", self._over(), taken=own)
        self.assertEqual(judged.problems, [])
        d2 = next(f for f in judged.report.findings if f.item == "D2")
        self.assertEqual((d2.limit_v, d2.over), (0.5, False))
        same = Taken(
            {},
            {"estimated_forward_bias": "its own"},
            {"estimated_forward_bias": {"core: pmos": 0.3}},
        )
        (taken_as_is, _) = _judge(self._over(), taken=same)
        self.assertIn(
            "gives estimated_forward_bias's own figure of 'core: pmos'", taken_as_is
        )

    def test_an_opt_out(self) -> None:
        """A block whose spec declares a DC state can't opt out; one whose
        spec declares nothing must, by the electromigration check's opt-out,
        which the check follows, and the check measures nothing."""
        (refused,) = _judge(self._over(), no_check="no figure")
        self.assertIn("but its spec declares the DC state midway", refused)
        # Its readings without their pool's part, which its program would
        # have asked for to read its diodes.
        idle = _report("idle_gf180mcuD")
        self.assertIn("its spec declares no DC state and no activity", idle.unchecked)
        (needed,) = _judge(idle)
        self.assertIn(
            'unchecked { check: "electromigration" target: "protected" why: "<why>" }',
            needed,
        )
        self.assertEqual(_judge(idle, no_check="idle by design"), [])

    def test_a_block_without_a_diode(self) -> None:
        """The electromigration tests' inverter has no diode: nothing is at
        risk, so the check reads nothing, its test passes, the
        electromigration check's opt-out or none, and an entry is refused.
        Its readings hold no pool's part, which its program would have asked
        for to read a diode."""
        report = _report("no_diode_gf180mcuD")
        self.assertEqual((report.diodes, report.unchecked, report.error), (0, "", ""))
        self.assertEqual(list(report.findings), [])
        self.assertEqual(_judge(report), [])
        self.assertIn("  No diode", _judged("diode_bias", report).summary)
        self.assertEqual(_judge(report, no_check="no diode"), [])
        (listed,) = _judge(report, {"D1": Entry("why", 1.0)})
        self.assertIn("has no diode on gf180mcuD: remove it", listed)


class OverrideTest(unittest.TestCase):
    """A block whose diodes alone rest on a figure of the estimate may give
    its own in its place: the voltage test, which refuses an override or a
    decline that holds nothing in the block, counts its diodes by their
    junctions (`VoltagesReport.junction_diodes`), as the diode bias test
    holds them to the same figure."""

    def _taken(
        self,
        fixture: str,
        taken: Taken,
        diodes_counted: bool = True,
    ) -> tuple[list[str], diode_bias_report_pb2.DiodeBiasReport, list[str]]:
        """What the voltage test and the diode bias test say of `fixture`'s
        block at the DC state midway, taking `taken`, of the reports that
        each check's program wrote of the same readings; the voltage test's
        without the diodes counted, as it was, unless `diodes_counted`."""
        found = _voltages(fixture)
        self.assertEqual(found.error, "")
        if not diodes_counted:
            del found.junction_diodes[:]
        voltage = _judged("voltages", found, taken=taken).problems
        judged = _judged("diode_bias", _report(fixture), taken=taken)
        return voltage, judged.report, judged.problems

    def test_a_p_plus_diode_beside_an_nmos_alone(self) -> None:
        """No PMOS has the P+ diode's junction: its override of the PMOS's
        figure holds D1, and the voltage test takes it."""
        own = Taken(
            {},
            {"estimated_forward_bias": "its diode's leakage measured"},
            {"estimated_forward_bias": {"core: pmos": 0.4}},
        )
        voltage, report, diode = self._taken("nmos_gf180mcuD", own)
        self.assertEqual((voltage, diode), ([], []))
        (d1,) = report.findings
        self.assertEqual((d1.junction, d1.limit_v), ("core: pmos", 0.4))
        # Counting the MOSFETs alone, the voltage test refused it.
        (stale,), _, _ = self._taken("nmos_gf180mcuD", own, diodes_counted=False)
        self.assertIn("'core: pmos' on gf180mcuD, which held no item", stale)

    def test_diodes_alone(self) -> None:
        """A circuit of diodes alone: its override of both figures holds
        them, which the voltage test takes; its decline the voltage test
        doesn't refuse as stale, and the diode bias test refuses as the
        rule's."""
        own = Taken(
            {},
            {"estimated_forward_bias": "its diodes' leakage measured"},
            {"estimated_forward_bias": {"core: nmos": 0.4, "core: pmos": 0.2}},
        )
        voltage, report, diode = self._taken("input_gf180mcuD", own)
        self.assertEqual((voltage, diode), ([], []))
        self.assertEqual(
            [(f.item, f.limit_v) for f in report.findings], [("D1", 0.4), ("D2", 0.2)]
        )
        declined = Taken({"estimated_forward_bias": "measured"}, {}, {})
        voltage, _, diode = self._taken("input_gf180mcuD", declined)
        self.assertEqual(voltage, [])
        (refused,) = diode
        self.assertIn("a rule that no block declines", refused)


class ErrorTest(unittest.TestCase):
    """What keeps the check from measuring, and a PDK that leaves it
    unchecked."""

    def test_a_class_without_a_junction_and_an_unchecked_answer(self) -> None:
        """A descriptor whose P+ diode's class names no junction, and a
        sign-off file that answers the hazard unchecked (`unjoined`,
        `unanswered`)."""
        report = _report("unjoined_gf180mcuD")
        self.assertEqual(
            report.error,
            "gf180mcuD's diode class pdiode names no device class whose junction "
            "its own is (DiodeClass.junction_class: '')",
        )
        self.assertEqual(_judge(report), [report.error])
        unchecked = _report("unanswered_gf180mcuD")
        self.assertEqual(unchecked.unchecked, "gf180mcuD answers it unchecked: no rule")


class SimulatedTest(unittest.TestCase):
    """The pool's benches give a diode's terminals as they give a MOSFET's,
    at a DC state and over an activity's period: the check needs no new
    simulation."""

    def test_the_protected_inverter_simulated_in_process(self) -> None:
        """Simulated in the generator's process at the pool's first
        condition, of the DC state alone and of the activity alone
        (`simulated_dc`, `simulated_cycling`)."""
        for fixture, state in (
            ("simulated_dc_gf180mcuD", "midway"),
            ("simulated_cycling_gf180mcuD", "cycling"),
        ):
            with self.subTest(state):
                report = _report(fixture)
                self.assertEqual(report.error, "")
                self.assertEqual([f.item for f in report.findings], ["D1", "D2"])
                self.assertEqual({f.state for f in report.findings}, {state})
                self.assertFalse(any(f.over for f in report.findings))
                if state == "midway":
                    for finding in report.findings:
                        # The supply of the condition that it names, as
                        # its words give it.
                        found = re.search(r"vdd ([0-9.]+) V", finding.condition)
                        assert found is not None, finding.condition
                        vdd = float(found.group(1))
                        self.assertAlmostEqual(finding.volts, -vdd / 2, delta=1e-3)


class MainTest(unittest.TestCase):
    """The action's program, of readings simulated in process at the
    nominal supply, as a sweep reads them (`action`)."""

    def test_the_report_of_the_protected_inverter(self) -> None:
        report = _report("action_gf180mcuD")
        circuit = circuit_pb2.Package.FromString(
            _fixture_file("action_gf180mcuD.circuit.binpb")
        )
        self.assertEqual((report.cell, report.error), (circuit.top, ""))
        self.assertEqual([f.item for f in report.findings], ["D1", "D2"])
        self.assertEqual(report.findings[0].condition, "tt, 125 °C, vdd 3.3 V")
        self.assertEqual(
            [e.estimate for e in report.estimated], ["estimated_forward_bias"] * 2
        )


def _one_diode() -> tuple[circuit_pb2.Package, PoolReadings]:
    """A block of one N+ diode, D1, and its readings in process, of a DC
    state at one condition, the pool not yet read."""
    package = circuit_pb2.Package(top="top")
    module = package.modules.add(name="top")
    module.netlist.devices.add(
        name="D1",
        pdk_diode=circuit_pb2.PdkDiode(a="a", c="c", device_class="ndiode"),
    )
    condition = Condition(pdk=GF180, temperature_c=125)
    message = PoolReadings(spec=True, dut=package)
    message.declared.states.add(name="held")
    message.use.temperature_c = 125
    message.use.conditions.add(
        corner=condition.corner,
        passive_corner=condition.passive_corner,
        temperature_c=condition.temperature_c,
        supply_scale=condition.supply_scale,
        supply_class=condition.supply_class,
        vdd=condition.vdd,
        described=condition.describe(),
    )
    return package, message


def _held(message: PoolReadings, a: float, c: float) -> PoolReadings:
    """The pool's part of `message`, D1's anode at `a` and its cathode at
    `c` at the DC state held."""
    part = PoolReadings(read=True)
    part.voltages.add(
        state="held", condition=message.use.conditions[0].described
    ).held.devices.add(name="D1", terminals=("a", "c"), values=(a, c))
    return part


def _given(package: circuit_pb2.Package, readings: Readings) -> pool.Given:
    return pool.Given(
        target=TARGET,
        pdk=GF180,
        package=package,
        cell=None,
        readings=readings,
        answers=None,
    )


class InProcessRefusalTest(unittest.TestCase):
    def test_a_refusal_in_process_reported(self) -> None:
        """What reading the pool raises in process that the check reports,
        an ElectromigrationError, is the program's report's error, as a
        sweep runs it, with the DC states read recorded first, as
        the check's Python reported it; anything else is raised again."""
        package, message = _one_diode()
        # A part read in process that records the pool's error, though it
        # says that it read nothing, as readings.py's `_pool_part` holds a
        # file's readings alone to that.
        returned = Readings(message, lambda: PoolReadings(error="returned refusal"))
        report = diode_bias_program.measure(_given(package, returned))
        self.assertEqual(report.error, "returned refusal")
        self.assertEqual(list(report.states), ["held"])
        for error in (ElectromigrationError, ValueError):

            def raising(error: type[Exception] = error) -> PoolReadings:
                raise error("in-process refusal")

            given = _given(package, Readings(message, raising))
            with self.subTest(error=error.__name__):
                if error is ValueError:
                    with self.assertRaisesRegex(ValueError, "^in-process refusal$"):
                        diode_bias_program.measure(given)
                    continue
                report = diode_bias_program.measure(given)
                self.assertEqual(report.error, "in-process refusal")
                self.assertEqual(list(report.states), ["held"])


def _unworded(*args: Any, **kwargs: Any) -> Any:
    """check_estimates.py's `load`, each estimate of a firmness that Ledare
    doesn't know, whose words `Fill.record` refuses, a KeyError."""
    found = []
    for estimate in _LOAD(*args, **kwargs):
        copy = type(estimate)()
        copy.CopyFrom(estimate)
        setattr(copy, "firmness", 32000)
        found.append(copy)
    return found


_LOAD = check_estimates.load


class TakenAsBaseTest(unittest.TestCase):
    """What the check's deleted Python did that the program does too, as a
    sweep runs it."""

    def test_an_estimate_put_in_words_only_where_it_holds_a_diode(self) -> None:
        """An estimate whose words check_estimates.py's `Fill.record`
        refuses, of a firmness that Ledare doesn't know, is refused only
        where it holds a diode."""
        with unittest.mock.patch.object(check_estimates, "load", _unworded):
            report = diode_bias_program.measure(
                _given(inverter_spec().dut.package, Readings(PoolReadings(spec=True)))
            )
            self.assertEqual((report.diodes, report.error), (0, ""))
            package, message = _one_diode()
            part = _held(message, 0.5, 0.0)
            with self.assertRaises(KeyError) as raised:
                diode_bias_program.measure(
                    _given(package, Readings(message, lambda: part))
                )
        self.assertEqual(raised.exception.args, (32000,))

    def test_the_actions_program_reads_no_pool_without_a_diode(self) -> None:
        """Of the action's file, a block without a diode: a pool's part that
        the action didn't read gives the report that the Python gave, which
        refused it only where it read the pool; and a part that doesn't
        decode fails, as protobuf's FromString refused the whole file before
        the Python measured anything."""
        package = inverter_spec().dut.package
        unread = PoolReadings(spec=True, read=False, kind="diode_bias")
        unread.declared.states.add(name="held")

        def report(readings: bytes) -> bytes:
            return programs.run(
                diode_bias_program.PROGRAM,
                [
                    "report",
                    "--circuit={circuit}",
                    "--pdk=gf180mcuD",
                    "--descriptor={descriptor}",
                    "--block=//t:b",
                    "--readings={readings}",
                    f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                    f"--config={config_files.diode_bias('gf180mcuD')}",
                    f"--config={config_files.voltages('gf180mcuD')}",
                    "--report={report}",
                ],
                {
                    "circuit": package.SerializeToString(),
                    "descriptor": GF180.descriptor.SerializeToString(),
                    "readings": readings,
                },
                ["report"],
            )["report"]

        found = diode_bias_report_pb2.DiodeBiasReport.FromString(
            report(unread.SerializeToString())
        )
        self.assertEqual((found.diodes, found.error), (0, ""))
        # Field 7, `voltages`, of three bytes that don't decode.
        malformed = unread.SerializeToString() + b"\x3a\x03\xff\xff\xff"
        with self.assertRaises(DecodeError) as upb:
            PoolReadings.FromString(malformed)
        with self.assertRaises(DecodeError) as raised:
            report(malformed)
        # Protobuf 35 adds backend-specific details; the native program
        # keeps its existing generic DecodeError diagnostic.
        self.assertEqual(str(raised.exception), str(upb.exception).partition(": ")[0])


class FixturesTest(unittest.TestCase):
    """The command lines of the fixtures that the build writes
    (diode_bias_fixtures.py), which only a check that reads a deferred part would show:
    of a fixture whose readings defer the pool's part, the part told
    deferred to each program whose report the generator writes."""

    def test_the_deferred_fixtures_tell_the_pool_part(self) -> None:
        """The diode bias's fixtures whose readings defer the pool's
        part tell each program so, so that a check that read it would be
        refused where the fixture is written (commit a8089ebe8)."""
        for case in ("idle", "no_diode"):
            fixture = diode_bias_fixtures.CASES[case]("gf180mcuD")
            assert isinstance(fixture, fixture_files.PoolFixture)
            for hazard, program in diode_bias_fixtures.PROGRAMS.items():
                with self.subTest(case=case, hazard=hazard):
                    self.assertTrue(fixture.deferred)
                    arguments, _ = fixture_files.invocation(hazard, fixture, program)
                    self.assertIn("--pool-part=deferred", arguments)


if __name__ == "__main__":
    unittest.main()
