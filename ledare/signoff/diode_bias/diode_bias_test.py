"""Tests diode_bias.py, with its test's verdict (diode_bias_reading.py), on
Ledare's own fixtures, an inverter whose input two diodes protect and a
chain of two (signoff/fixtures.py's `protected_inverter`,
`protected_chain`), at
voltages made up for them or simulated in process: reverse-biased at a DC
state and over an activity's period; forward-biased at a DC state, and
only in a transient, each failing; a diode in a child, counted and named
by its instance; a listed diode and a declined estimate, refused as the
rule's, an override held, an opt-out and a block without a diode; an
override of a figure that diodes alone rest on, of an input of diodes
alone and of an NMOS that a P+ diode protects (`protected_input`,
`protected_nmos`), with the voltage test's verdict on it; and the
action's program (diode_bias_report.rs), through programs.py."""

from __future__ import annotations

import math
import struct
import unittest
from collections.abc import Callable, Mapping, Sequence
from typing import Any

import numpy as np
from google.protobuf.message import DecodeError

from ledare import listing, units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.pdk import (
    answers_files,
    check_estimates,
    diode_bias_estimates_listing,
    estimate_part_pb2,
    pdk_pb2,
    signoff_pb2,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.schematic.schematic import Block
from ledare.signoff import fixtures, pool_readings, programs
from ledare.signoff.diode_bias import (
    diode_bias,
    diode_bias_program,
    diode_bias_reading,
    diode_bias_report_pb2,
)
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.simulation import (
    VoltageReadings,
    VoltageWaveforms,
    conditions_of,
    simulated_voltages,
)
from ledare.signoff.electromigration.testing import (
    BiasedSpec,
    LogicSpec,
    inverter_spec,
    lifetime,
    midway_bench,
    toggling,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import voltages, voltages_reading
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition
from ledare.spec.spec import Activity, Spec

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")
TARGET = "//t:protected"
NONE_TAKEN = listing.Taken({}, {}, {})


def _read(
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings],
) -> Readings:
    """The check's readings of `spec`, `target`'s, the pool's part what
    `read` gives, as a test builds them in process
    (signoff/pool_readings.py's `of_spec`)."""
    return pool_readings.of_spec(
        spec,
        target,
        spec.pdk.name if spec is not None else "",
        "diode_bias",
        voltages=read,
    )


class BothSpec(
    Spec[units_pb2.Length, Use],
):
    """The protected inverter's spec, which declares a DC state, its input
    at half the supply, and an activity, its input cycling."""

    @spec_lib.operating_point(typical=True)
    def midway(self, condition: Condition) -> Block:
        return midway_bench(self.dut, condition)

    @spec_lib.activity
    def cycling(self, condition: Condition) -> Activity:
        return toggling(self.dut, condition)


def _spec(
    pdk: pdk_lib.Pdk = GF180,
    generator: Callable[..., Block] = fixtures.protected_inverter,
    cls: type[Spec[units_pb2.Length, Use]] = BothSpec,
    celsius: float = 125,
) -> Spec[units_pb2.Length, Use]:
    """The spec of `generator`'s block, 2 um wide, at a use's lifetime at
    `celsius`, as the electromigration tests' inverter's (`inverter_spec`)."""
    p = units.um(2)
    return cls(generator(p, pdk), pdk, p, requirements=Use(lifetime=lifetime(celsius)))


# Each net's voltage at a time, by its name in the block's terms
# (`voltages.placed`): of a DC state, a value; over a period, a series.
Nets = Callable[[Condition], Mapping[str, Any]]


def _readings(
    dc: Nets | None = None, period: Nets | None = None
) -> Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings]:
    """A reader of the pool that gives each device's terminals, at every
    condition, the voltages of their nets that `dc` gives at the DC state
    midway and that `period` gives over the activity cycling's period, at
    three times 0.5 ns apart."""

    def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
        placed = voltages.placed(spec.dut)

        def terminals(nets: Mapping[str, Any]) -> dict[str, dict[str, Any]]:
            return {
                device.flat: {t: nets[net] for t, net in device.nets.items()}
                for device in placed
            }

        states = {
            At("midway", c.describe()): terminals(dc(c))
            for c in conditions
            if dc is not None
        }
        times = np.array([1e-9, 1.5e-9, 2e-9])
        periods = {
            At("cycling", c.describe()): VoltageWaveforms(times, terminals(period(c)))
            for c in conditions
            if period is not None
        }
        return VoltageReadings(states, periods)

    return read


def _midway(c: Condition) -> dict[str, float]:
    """The input at half the supply, the output low."""
    return {"a": c.vdd / 2, "mid": c.vdd / 2, "y": 0.0, "vdd": c.vdd, "vss": 0.0}


def _swinging(kick: float = 0.0) -> Nets:
    """The input from the rail at 0 V to the supply, `kick` above it in
    the middle of the period."""

    def nets(c: Condition) -> dict[str, Any]:
        rail = np.full(3, c.vdd)
        swing = np.array([0.0, c.vdd + kick, c.vdd])
        return {
            "a": swing,
            "mid": swing,
            "y": rail - swing,
            "vdd": rail,
            "vss": 0 * rail,
        }

    return nets


def _filled(pdk: pdk_lib.Pdk) -> check_estimates.Filled[pdk_pb2.DescriptorSignoff]:
    """`pdk`'s voltage figures, filled from Ledare's estimates as the
    check's program fills them (diode_bias_program.py)."""
    estimated = check_estimates.load(
        pdk, diode_bias_estimates_listing.ESTIMATES, estimate_part_pb2.EstimatePart
    )
    return check_estimates.filled(pdk.descriptor.signoff, estimated)


def _measure(
    read: Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings],
    pdk: pdk_lib.Pdk = GF180,
    spec: Spec[Any, Any] | None = None,
) -> diode_bias_report_pb2.DiodeBiasReport:
    """The report of `spec`'s block (the protected inverter's by default)
    on `pdk`, by its sign-off answer and its filled figures."""
    return diode_bias.measure_target(
        (spec or _spec(pdk)).dut.package,
        pdk,
        signoff_lib.load(pdk).diode_bias,
        _read(spec or _spec(pdk), TARGET, read),
        TARGET,
        _filled(pdk),
    )


def _judge(
    report: diode_bias_report_pb2.DiodeBiasReport,
    known: Mapping[str, listing.Entry] | None = None,
    no_check: str = "",
    taken: listing.Taken = NONE_TAKEN,
) -> list[str]:
    return diode_bias_reading.judge(report, TARGET, no_check, known or {}, taken)


class ReverseBiasedTest(unittest.TestCase):
    """Both diodes within the supplies at the DC state and over the
    activity's period: OK."""

    def test_on_gf180mcuD_by_ledares_estimate(self) -> None:
        report = _measure(_readings(_midway, _swinging()))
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
        self.assertEqual((d1.limit_v, d2.limit_v), (0.3, 0.1))
        self.assertEqual(
            [(e.figure, e.field, e.held) for e in report.estimated],
            [("core: nmos", "forward_bias", 1), ("core: pmos", "forward_bias", 1)],
        )
        self.assertEqual(_judge(report), [])
        self.assertIn(
            "D1, reverse-biased throughout, by at least 0 V, within 0.3 V, the "
            "forward bias of core: nmos by estimated_forward_bias",
            diode_bias_reading.summary(report),
        )

    def test_at_a_dc_state_alone_on_sky130A_by_skywaters_figures(self) -> None:
        spec = _spec(SKY130, cls=BiasedSpec, celsius=90)
        report = _measure(_readings(_midway), SKY130, spec)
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

        def below(c: Condition) -> dict[str, float]:
            return {**_midway(c), "a": -0.5}

        report = _measure(_readings(below, _swinging()))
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
        its n-well, over the core PMOS's 0.1 V, at that time."""
        report = _measure(_readings(_midway, _swinging(kick=0.4)))
        d2 = next(f for f in report.findings if f.item == "D2")
        self.assertTrue(d2.over)
        self.assertAlmostEqual(d2.volts, 0.4)
        self.assertEqual(d2.state, "cycling")
        self.assertAlmostEqual(d2.time_s, 0.5e-9)
        (problem,) = _judge(report)
        self.assertIn("D2 is forward-biased beyond its junction's figure", problem)
        self.assertIn(
            "forward-biased by 0.4 V, over 0.1 V, the forward bias of core: pmos "
            f"by estimated_forward_bias; cycling at {d2.condition}, 0.5 ns into "
            "its period",
            problem,
        )
        # Within its figure at the DC state alone.
        dc_only = _measure(_readings(_midway), spec=_spec(cls=BiasedSpec))
        self.assertFalse(any(f.over for f in dc_only.findings))


class ChildTest(unittest.TestCase):
    """A placed block's diodes, counted and named by its instance's path,
    each read at its own nets: X2's input is mid, X1's output."""

    def test_the_chains_diodes(self) -> None:
        def kicked(c: Condition) -> dict[str, float]:
            return {**_midway(c), "mid": c.vdd + 0.4}

        spec = _spec(generator=fixtures.protected_chain, cls=BiasedSpec)
        report = _measure(_readings(kicked), spec=spec)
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
        return _measure(_readings(_midway, _swinging(kick=0.4)))

    def test_a_listed_diode_still_fails(self) -> None:
        """A diode listed for the check, which the BUILD file refuses too,
        is refused, and the forward-biased one fails all the same."""
        report = self._over()
        why = "the input's kick is the bench's, not the block's"
        listed, over = _judge(report, {"D2": listing.Entry(why, 5.0)})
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
        declined = listing.Taken({"estimated_forward_bias": "measured"}, {}, {})
        report = self._over()
        problems = _judge(report, taken=declined)
        self.assertEqual(
            problems[0],
            "the target declines estimated_forward_bias on gf180mcuD, which holds "
            "2 diodes to ANT.16's reverse bias, a rule that no block declines: "
            "give its own figure in estimate_overrides in its place, with why",
        )
        self.assertTrue(problems[1].startswith("D2 is forward-biased"))
        own = listing.Taken(
            {},
            {"estimated_forward_bias": "its own"},
            {"estimated_forward_bias": {"core: pmos": 0.5}},
        )
        report = self._over()
        self.assertEqual(_judge(report, taken=own), [])
        d2 = next(f for f in report.findings if f.item == "D2")
        self.assertEqual((d2.limit_v, d2.over), (0.5, False))
        same = listing.Taken(
            {},
            {"estimated_forward_bias": "its own"},
            {"estimated_forward_bias": {"core: pmos": 0.1}},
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

        class Idle(
            Spec[units_pb2.Length, Use], no_operating_point="idle", no_activity="idle"
        ):
            pass

        def unread(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            raise AssertionError("an idle block's diodes are read")

        idle = _measure(unread, spec=_spec(cls=Idle))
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
        electromigration check's opt-out or none, and an entry is refused."""

        def unread(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            raise AssertionError("a block without a diode is read")

        report = _measure(unread, spec=inverter_spec())
        self.assertEqual((report.diodes, report.unchecked, report.error), (0, "", ""))
        self.assertEqual(list(report.findings), [])
        self.assertEqual(_judge(report), [])
        self.assertIn("  No diode", diode_bias_reading.summary(report))
        self.assertEqual(_judge(report, no_check="no diode"), [])
        (listed,) = _judge(report, {"D1": listing.Entry("why", 1.0)})
        self.assertIn("has no diode on gf180mcuD: remove it", listed)


class OverrideTest(unittest.TestCase):
    """A block whose diodes alone rest on a figure of the estimate may give
    its own in its place: the voltage test, which refuses an override or a
    decline that holds nothing in the block, counts its diodes by their
    junctions (`VoltagesReport.junction_diodes`), as the diode bias test
    holds them to the same figure."""

    def _taken(
        self,
        spec: Spec[Any, Any],
        taken: listing.Taken,
        diodes_counted: bool = True,
    ) -> tuple[list[str], diode_bias_report_pb2.DiodeBiasReport, list[str]]:
        """What the voltage test and the diode bias test say of `spec`'s
        block at the DC state midway, taking `taken`; the voltage test's
        without the diodes counted, as it was, unless `diodes_counted`."""
        read = _readings(_midway)
        found = voltages.measure_target(
            spec.dut.package, GF180, _read(spec, TARGET, read), TARGET, _filled(GF180)
        )
        self.assertEqual(found.error, "")
        if not diodes_counted:
            del found.junction_diodes[:]
        report = _measure(read, spec=spec)
        voltage = voltages_reading.hold(found, taken, {}).problems
        return voltage, report, _judge(report, taken=taken)

    def test_a_p_plus_diode_beside_an_nmos_alone(self) -> None:
        """No PMOS has the P+ diode's junction: its override of the PMOS's
        figure holds D1, and the voltage test takes it."""
        spec = _spec(generator=fixtures.protected_nmos, cls=BiasedSpec)
        own = listing.Taken(
            {},
            {"estimated_forward_bias": "its diode's leakage measured"},
            {"estimated_forward_bias": {"core: pmos": 0.4}},
        )
        voltage, report, diode = self._taken(spec, own)
        self.assertEqual((voltage, diode), ([], []))
        (d1,) = report.findings
        self.assertEqual((d1.junction, d1.limit_v), ("core: pmos", 0.4))
        # Counting the MOSFETs alone, the voltage test refused it.
        (stale,), _, _ = self._taken(spec, own, diodes_counted=False)
        self.assertIn("'core: pmos' on gf180mcuD, which held no item", stale)

    def test_diodes_alone(self) -> None:
        """A circuit of diodes alone: its override of both figures holds
        them, which the voltage test takes; its decline the voltage test
        doesn't refuse as stale, and the diode bias test refuses as the
        rule's."""
        spec = _spec(generator=fixtures.protected_input, cls=BiasedSpec)
        own = listing.Taken(
            {},
            {"estimated_forward_bias": "its diodes' leakage measured"},
            {"estimated_forward_bias": {"core: nmos": 0.4, "core: pmos": 0.2}},
        )
        voltage, report, diode = self._taken(spec, own)
        self.assertEqual((voltage, diode), ([], []))
        self.assertEqual(
            [(f.item, f.limit_v) for f in report.findings], [("D1", 0.4), ("D2", 0.2)]
        )
        declined = listing.Taken({"estimated_forward_bias": "measured"}, {}, {})
        voltage, _, diode = self._taken(spec, declined)
        self.assertEqual(voltage, [])
        (refused,) = diode
        self.assertIn("a rule that no block declines", refused)


class ErrorTest(unittest.TestCase):
    """What keeps the check from measuring, and a PDK that leaves it
    unchecked."""

    def test_a_class_without_a_junction_and_an_unchecked_answer(self) -> None:
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(GF180.descriptor)
        next(c for c in bare.diode_classes if c.name == "pdiode").ClearField(
            "junction_class"
        )
        unjoined = pdk_lib.Pdk(bare)
        answer = signoff_lib.load(GF180).diode_bias
        spec = _spec()
        report = diode_bias.measure_target(
            spec.dut.package,
            unjoined,
            answer,
            _read(spec, TARGET, _readings(_midway)),
            TARGET,
            _filled(GF180),
        )
        self.assertEqual(
            report.error,
            "gf180mcuD's diode class pdiode names no device class whose junction "
            "its own is (DiodeClass.junction_class: '')",
        )
        self.assertEqual(_judge(report), [report.error])
        answer = signoff_pb2.DiodeBias()
        answer.unchecked.reason = "no rule"
        unchecked = diode_bias.measure_target(
            spec.dut.package,
            GF180,
            answer,
            _read(spec, TARGET, _readings(_midway)),
            TARGET,
        )
        self.assertEqual(unchecked.unchecked, "gf180mcuD answers it unchecked: no rule")


class SimulatedTest(unittest.TestCase):
    """The pool's benches give a diode's terminals as they give a MOSFET's,
    at a DC state and over an activity's period: the check needs no new
    simulation."""

    def test_the_protected_inverter_simulated_in_process(self) -> None:
        for cls, state in ((BiasedSpec, "midway"), (LogicSpec, "cycling")):
            with self.subTest(state):
                spec = _spec(cls=cls)
                conditions = conditions_of(spec, Tech(GF180), TARGET)[:1]

                def one(
                    spec: Spec[Any, Any], _: Sequence[Condition]
                ) -> VoltageReadings:
                    return simulated_voltages(spec, conditions)

                report = _measure(one, spec=spec)
                self.assertEqual(report.error, "")
                self.assertEqual([f.item for f in report.findings], ["D1", "D2"])
                self.assertEqual({f.state for f in report.findings}, {state})
                self.assertFalse(any(f.over for f in report.findings))
                if state == "midway":
                    vdd = conditions[0].vdd
                    for finding in report.findings:
                        self.assertAlmostEqual(finding.volts, -vdd / 2, delta=1e-3)


class MainTest(unittest.TestCase):
    """The action's program, given no pool, simulating the DC state itself."""

    def test_the_report_of_the_protected_inverter(self) -> None:
        spec = _spec(cls=BiasedSpec)
        spec = BiasedSpec(
            spec.dut,
            GF180,
            spec.parameters,
            requirements=Use(lifetime=lifetime(125, scales=(1.0,))),
        )
        # Its readings, simulated in process, as a sweep reads them.
        readings = pool_readings.in_process(
            spec, TARGET, "gf180mcuD", "diode_bias", None
        ).complete()
        found = programs.run(
            diode_bias_program.PROGRAM,
            [
                "report",
                "--circuit={circuit}",
                "--pdk=gf180mcuD",
                "--descriptor={descriptor}",
                "--signoff={signoff}",
                f"--block={TARGET}",
                "--readings={readings}",
                f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                f"--answers={answers_files.path('gf180mcuD', 'voltages')}",
                "--report={report}",
            ],
            {
                "circuit": spec.dut.package.SerializeToString(),
                "descriptor": GF180.descriptor.SerializeToString(),
                "signoff": signoff_lib.file_of(GF180).SerializeToString(),
                "readings": readings.SerializeToString(deterministic=True),
            },
            ["report"],
        )
        report = diode_bias_report_pb2.DiodeBiasReport.FromString(found["report"])
        self.assertEqual((report.cell, report.error), (spec.dut.package.top, ""))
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


def _forward_limit(
    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff],
) -> pdk_pb2.VoltageFigure:
    """The forward bias that `filled` allows an N+ diode's junction, of core
    NMOSes."""
    return next(
        m for m in filled.answers.voltages.limits.mosfets if m.device_class == "core"
    ).nmos.forward_bias


class InProcessRefusalTest(unittest.TestCase):
    def test_a_refusal_in_process_reported(self) -> None:
        """What reading the pool raises in process that the check reports,
        an ElectromigrationError or a VoltagesError, is its report's error,
        with the DC states read recorded first, as diode_bias.py's Python
        reported it; anything else is raised again."""
        package, message = _one_diode()
        answer = signoff_lib.load(GF180).diode_bias
        # A part read in process that records the pool's error, though it
        # says that it read nothing, as readings.py's `_pool_part` holds a
        # file's readings alone to that.
        returned = Readings(message, lambda: PoolReadings(error="returned refusal"))
        report = diode_bias.measure_target(package, GF180, answer, returned, "//t:b")
        self.assertEqual(report.error, "returned refusal")
        self.assertEqual(list(report.states), ["held"])
        for error in (ElectromigrationError, voltages.VoltagesError, ValueError):

            def raising(error: type[Exception] = error) -> PoolReadings:
                raise error("in-process refusal")

            read = Readings(message, raising)
            with self.subTest(error=error.__name__):
                if error is ValueError:
                    with self.assertRaisesRegex(ValueError, "^in-process refusal$"):
                        diode_bias.measure_target(package, GF180, answer, read, "//t:b")
                    continue
                report = diode_bias.measure_target(
                    package, GF180, answer, read, "//t:b"
                )
                self.assertEqual(report.error, "in-process refusal")
                self.assertEqual(list(report.states), ["held"])


class TakenAsBaseTest(unittest.TestCase):
    """What diode_bias.py's Python did that the crate does too."""

    def _report(
        self,
        part: PoolReadings,
        filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff] | None = None,
    ) -> diode_bias_report_pb2.DiodeBiasReport:
        package, message = _one_diode()
        return diode_bias.measure_target(
            package,
            GF180,
            signoff_lib.load(GF180).diode_bias,
            Readings(message, lambda: part),
            TARGET,
            filled or _filled(GF180),
        )

    def test_a_forward_bias_at_its_limit_holds(self) -> None:
        """A forward bias beyond its tolerance exactly at its figure holds,
        and one ulp above the figure's; one ulp below fails."""
        _, message = _one_diode()
        part = _held(message, 0.5, 0.0)
        beyond = self._report(part).findings[0].beyond_v
        for limit, over in (
            (beyond, False),
            (math.nextafter(beyond, math.inf), False),
            (math.nextafter(beyond, -math.inf), True),
        ):
            filled = _filled(GF180)
            at_most = _forward_limit(filled).at_most
            at_most.value, at_most.unit = limit, "V"
            with self.subTest(limit=limit):
                (d1,) = self._report(part, filled).findings
                self.assertEqual((d1.beyond_v, d1.limit_v), (beyond, limit))
                self.assertEqual(d1.over, over)

    def test_a_junction_without_a_forward_bias_nor_why(self) -> None:
        filled = _filled(GF180)
        _forward_limit(filled).ClearField("figure")
        _, message = _one_diode()
        report = self._report(_held(message, 0.5, 0.0), filled)
        self.assertEqual(
            report.error,
            "the voltage check's figures give no forward bias of core: nmos, nor why",
        )
        self.assertEqual(list(report.findings), [])

    def test_figures_of_unknown_fields_alone_are_empty(self) -> None:
        """Figures that hold only fields that the schema lacks, a newer
        one's, are empty, as `ListFields()` found them."""
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(SKY130.descriptor)
        limits = bare.signoff.voltages.limits
        limits.Clear()
        limits.MergeFromString(b"\xa0\x06\x01")  # Field 100, varint 1.
        self.assertEqual(limits.ListFields(), [])
        package, message = _one_diode()
        report = diode_bias.measure_target(
            package,
            pdk_lib.Pdk(bare),
            signoff_lib.load(SKY130).diode_bias,
            Readings(message, lambda: _held(message, 0.5, 0.0)),
            TARGET,
        )
        self.assertEqual(
            report.error,
            "sky130A's voltages (signoff.voltages) has empty figures; "
            "this reader requires figures",
        )

    def test_an_estimate_put_in_words_only_where_it_holds_a_diode(self) -> None:
        """An estimate whose words check_estimates.py's `Fill.record`
        refuses, of a firmness that Ledare doesn't know, is refused only
        where it holds a diode."""
        filled = _filled(GF180)
        for fill in filled.fills:
            if fill.estimate is not None:
                setattr(fill.estimate, "firmness", 32000)
        report = diode_bias.measure_target(
            inverter_spec().dut.package,
            GF180,
            signoff_lib.load(GF180).diode_bias,
            Readings(PoolReadings(spec=True)),
            TARGET,
            filled,
        )
        self.assertEqual((report.diodes, report.error), (0, ""))
        _, message = _one_diode()
        with self.assertRaises(KeyError) as raised:
            self._report(_held(message, 0.5, 0.0), filled)
        self.assertEqual(raised.exception.args, (32000,))

    def test_the_block_under_test_read_once_the_pool_is(self) -> None:
        package, message = _one_diode()
        message.ClearField("dut")

        def pool() -> PoolReadings:
            message.dut.CopyFrom(package)
            return _held(message, 0.8, 0.0)

        report = diode_bias.measure_target(
            package,
            GF180,
            signoff_lib.load(GF180).diode_bias,
            Readings(message, pool),
            TARGET,
        )
        self.assertEqual([(f.item, f.volts) for f in report.findings], [("D1", 0.8)])
        message.ClearField("dut")
        with self.assertRaisesRegex(
            ValueError, "^the readings have no block under test$"
        ):
            diode_bias.measure_target(
                package,
                GF180,
                signoff_lib.load(GF180).diode_bias,
                Readings(message, lambda: _held(message, 0.8, 0.0)),
                TARGET,
            )

    def test_a_count_past_int32(self) -> None:
        """A hierarchy that places 2**31 diodes, by 31 levels of two
        instances each, is refused as protobuf refused the count, counted
        without walking each instance."""
        package = circuit_pb2.Package(top="level0")
        for rank in range(31):
            module = package.modules.add(name=f"level{rank}")
            for name in ("X1", "X2"):
                module.netlist.instances.add(name=name, module=f"level{rank + 1}")
        package.modules.add(name="level31").netlist.devices.add(
            name="D1",
            pdk_diode=circuit_pb2.PdkDiode(a="a", c="c", device_class="ndiode"),
        )
        with self.assertRaisesRegex(ValueError, "^Value out of range: 2147483648$"):
            diode_bias.measure_target(
                package,
                GF180,
                signoff_lib.load(GF180).diode_bias,
                Readings(PoolReadings()),
                TARGET,
            )

    def test_the_actions_program_reads_no_pool_without_a_diode(self) -> None:
        """Of the action's file, a block without a diode: a pool's part that
        the action didn't read gives the report that the Python gave, which
        refused it only where it read the pool; and a part that doesn't
        decode fails, as protobuf's FromString refused the whole file before
        the Python measured anything."""
        package = inverter_spec().dut.package
        unread = PoolReadings(spec=True, read=False)
        unread.declared.states.add(name="held")

        def report(readings: bytes) -> bytes:
            return programs.run(
                diode_bias_program.PROGRAM,
                [
                    "report",
                    "--circuit={circuit}",
                    "--pdk=gf180mcuD",
                    "--descriptor={descriptor}",
                    "--signoff={signoff}",
                    "--block=//t:b",
                    "--readings={readings}",
                    f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                    f"--answers={answers_files.path('gf180mcuD', 'voltages')}",
                    "--report={report}",
                ],
                {
                    "circuit": package.SerializeToString(),
                    "descriptor": GF180.descriptor.SerializeToString(),
                    "signoff": signoff_lib.file_of(GF180).SerializeToString(),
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
        self.assertEqual(str(raised.exception), str(upb.exception))

    def test_infinities_less_each_other_under_numpys_default_policy(self) -> None:
        """An anode and a cathode both at infinity give NaN, as NumPy's
        subtraction gave it under its default policy, which warned; the
        crate neither warns nor raises where a caller's policy would
        (`np.errstate`, warnings as errors), a departure."""
        _, message = _one_diode()
        (d1,) = self._report(_held(message, math.inf, math.inf)).findings
        self.assertEqual(struct.pack(">d", d1.volts).hex(), "fff8000000000000")
        self.assertEqual((d1.beyond_v, d1.over), (-math.inf, False))


if __name__ == "__main__":
    unittest.main()
