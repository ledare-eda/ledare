"""Tests what a spec's report records of the scale of Ledare's estimate of
each finger's stress that its sessions simulated, from what the netlister
wrote of each session's netlist, at every stage (`PreparedInvocation.stressed`,
`runner.record_netlisted_stress`), which the spec test judges
(`reading.estimate_problems`): with a bench that simulates an extracted
inverter on gf180mcuD, at the scale that the block's choice gives, 1, 0 or
0.5; a bench that rebuilds the block from its package, which loses its
scale, is refused when it is netlisted, naming the block; a bench that
places the block at another scale than its choice gives runs, and its
report shows it, which the spec test refuses; and so does an adaptive
measurement whose first stage simulates another scale and whose last
simulates the choice's, where its last stage's sessions alone would show
the choice's. Each session reads back what ngspice simulated, every BSIM4
instance that ngspice lists (ledare/sim/readback.py), which the report
records and the spec test holds to the choice: of each case, and of Monte
Carlo samples, by their circuits' mean with every dealt value negated; a
deck without a source of ngspice's instances, and a session whose fingers
ngspice simulated otherwise than the estimate gives, are refused."""

from __future__ import annotations

import dataclasses
import unittest
from unittest.mock import patch

from ledare.circuit import circuit_pb2
from ledare.layout import extracted
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import estimate_part_pb2, stress_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ledare.signoff.lvs import lvs_report_pb2
from ledare.sim import readback
from ledare.sim.mismatch import Unit, Units
from ledare.sim.simulator import Op
from ledare.spec import measurement_pb2, reading, runner, spec_report_pb2
from ledare.spec.bench import (
    Bench,
    Done,
    MeasurementData,
    Simulation,
    Step,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition
from ledare.spec.spec import MonteCarlo, Samples, Spec, every, expect, spec

_ESTIMATE = "estimated_diffusion_stress"


@generator(
    parameters=NoParameters, ports=[inp("a"), out("y"), supply("vdd"), ground("vss")]
)
def inverter(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    length = core.min_length_nm
    netlist.add("MP", core.pmos(w=2000, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=1000, l=length), d="y", g="a", s="vss", b="vss")


class _InverterBench(Bench):
    """The output of the block under test, its input at half the supply, at
    an operating point: of the block as it is given, or, as a faulty bench
    would place it, rebuilt from its package (`rebuilt`), or at another
    scale of the estimate (`scale`)."""

    def __init__(
        self,
        dut: Block,
        condition: Condition,
        rebuilt: bool = False,
        scale: float | None = None,
    ) -> None:
        self.dut = dut
        self.condition = condition
        self.rebuilt = rebuilt
        self.scale = scale

    def _simulation(self, scale: float | None) -> Simulation:
        placed = self.dut
        if self.rebuilt:
            placed = Block(self.dut.package)
        elif scale is not None:
            placed = dataclasses.replace(self.dut, stress_scale=scale)
        vdd = self.condition.vdd
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", placed, a="a", y="y", vdd="vdd", vss=GROUND)
        netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
        netlist.add("VA", parts.vsource(vdd / 2), p="a", n=GROUND)
        return Simulation(
            netlist.build("bench", [ground(GROUND)]), self.condition, (Op(),)
        )

    def _prepare(self) -> Simulation:
        return self._simulation(self.scale)

    @measurement(prepare=_prepare, result=dimension("V"))
    def output(self, data: MeasurementData) -> Quantity:
        return Quantity(value=data.sessions[0][0].scalar_v("y"), unit="V")

    def _first(self) -> Step:
        """The first stage: the block at scale 0, which isn't its choice."""
        return Step((self._simulation(0.0),), measurement_pb2.NamedValue(value=0))

    def _advance(self, data: MeasurementData) -> Step | Done:
        """The second stage, the block as it is given, at its choice's
        scale; then done, with its output."""
        if data.state_as(measurement_pb2.NamedValue).value:
            return Done(
                measurement_pb2.NamedValue(value=data.sessions[0][0].scalar_v("y"))
            )
        return Step((self._simulation(None),), measurement_pb2.NamedValue(value=1))

    @measurement(prepare=_first, advance=_advance, max_stages=3, result=dimension("V"))
    def staged(self, data: MeasurementData) -> Quantity:
        return Quantity(value=data.state_as(measurement_pb2.NamedValue).value, unit="V")


def _volts(value: float) -> Quantity:
    return Quantity(value=value, unit="V")


class _Simulated(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the stress's evidence",
    no_activity="a fixture of the stress's evidence",
):
    def _bench(self, condition: Condition) -> _InverterBench:
        return _InverterBench(self.dut, condition)

    @spec(output=(_bench, _InverterBench.output.call()))
    def test_output(self, condition: Condition, output: Quantity) -> None:
        expect(output, "output").at_least(_volts(0))


class _Rebuilt(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the stress's evidence",
    no_activity="a fixture of the stress's evidence",
):
    def _bench(self, condition: Condition) -> _InverterBench:
        return _InverterBench(self.dut, condition, rebuilt=True)

    @spec(output=(_bench, _InverterBench.output.call()))
    def test_output(self, condition: Condition, output: Quantity) -> None:
        expect(output, "output").at_least(_volts(0))


class _OtherScale(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the stress's evidence",
    no_activity="a fixture of the stress's evidence",
):
    def _bench(self, condition: Condition) -> _InverterBench:
        return _InverterBench(self.dut, condition, scale=1.0)

    @spec(output=(_bench, _InverterBench.output.call()))
    def test_output(self, condition: Condition, output: Quantity) -> None:
        expect(output, "output").at_least(_volts(0))


class _Staged(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the stress's evidence",
    no_activity="a fixture of the stress's evidence",
):
    def _bench(self, condition: Condition) -> _InverterBench:
        return _InverterBench(self.dut, condition)

    @spec(output=(_bench, _InverterBench.staged.call()))
    def test_output(self, condition: Condition, output: Quantity) -> None:
        expect(output, "output").at_least(_volts(0))


class _Sampled(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the stress's evidence",
    no_activity="a fixture of the stress's evidence",
):
    def _bench(self, condition: Condition) -> _InverterBench:
        return _InverterBench(self.dut, condition)

    @spec(outputs=MonteCarlo((_bench, _InverterBench.output.call()), 3))
    def test_output(self, condition: Condition, outputs: Samples[Quantity]) -> None:
        expect(every(outputs), "output").at_least(_volts(0))


def _extracted(pdk: pdk_lib.Pdk) -> Block:
    """The inverter's extracted netlist, as LVS passed it: a finger of each
    polarity, each with its sa and sb."""
    schematic = inverter(NoParameters(), pdk)
    core = pdk.device_class("core").descriptor
    spice = (
        "* ledare: extracted from the GDS with sha256 5c1e\n"
        f".subckt {schematic.name} a y vdd vss\n"
        f"X0 y a vdd vdd {core.pmos.cell} w=2e-06 l=2.8e-07 sa=4.4e-07 sb=3e-06\n"
        f"X1 y a vss vss {core.nmos.cell} w=1e-06 l=2.8e-07 sa=4.4e-07 sb=3e-06\n"
        ".ends\n"
    )
    lvs = lvs_report_pb2.LvsReport(
        cell=schematic.name,
        netlists_match=True,
        properties_match=True,
        result="Circuits match uniquely.",
        gds_sha256="5c1e",
    )
    return extracted.block(schematic, spice, lvs, pdk)


def _run(
    spec_class: type[Spec[NoParameters, NoRequirements]],
    declined: frozenset[str] = frozenset(),
    overrides: dict[str, float] = {},
    source: readback.Source | None = readback.Shown(),
    stressed: list[estimate_part_pb2.EstimatePart] | None = None,
) -> spec_report_pb2.SpecReport:
    """Runs `spec_class`'s check of the extracted inverter, whose sessions
    read back what ngspice simulated by `source`, and are held to
    `stressed`, the estimates as the run loaded them, gf180mcuD's own by
    default. Its fingers are a unit each of its devices, as its layout
    would place them, which a Monte Carlo sample deals."""
    pdk = pdk_lib.load("gf180mcuD")
    core = pdk.device_class("core").descriptor
    units = [Unit("X0", "MP", 0, core.pmos.cell), Unit("X1", "MN", 0, core.nmos.cell)]
    dut = dataclasses.replace(_extracted(pdk), units=Units(lambda: units))
    report = spec_report_pb2.SpecReport(
        block="//test:inverter",
        pdk=pdk.name,
        module=dut.name,
        netlist=spec_report_pb2.SpecReport.EXTRACTED,
    )
    with patch.object(readback, "SOURCE", source):
        return runner.run_spec(
            spec_class,
            dut,
            pdk,
            NoParameters(),
            report,
            estimated=(),
            stressed=stress_estimates.load(pdk) if stressed is None else stressed,
            declined=declined,
            overrides=overrides,
        )


class StressEvidenceTest(unittest.TestCase):
    def test_the_sessions_carry_the_scale_that_the_choice_gives(self) -> None:
        for case, declined, overrides, scale in [
            ("taken", frozenset(), {}, 1.0),
            ("declined", frozenset({_ESTIMATE}), {}, 0.0),
            ("scaled", frozenset(), {_ESTIMATE: 0.5}, 0.5),
            # Of no 12 digits, which the read-back shows as it is.
            ("scaled to a third", frozenset(), {_ESTIMATE: 1 / 3}, 1 / 3),
        ]:
            with self.subTest(case=case):
                report = _run(_Simulated, declined, overrides)
                self.assertEqual(list(report.errors), [])
                # It simulated: the inverter's output, its input at half
                # the 3.3 V supply, is between the rails.
                (output,) = [m.value for m in report.measurements]
                print(f"{case}: output {output:.6f} V")
                self.assertGreater(output, 0.1)
                self.assertLess(output, 3.2)
                (stressed,) = report.stressed
                self.assertEqual(
                    (
                        stressed.sessions,
                        stressed.instances,
                        stressed.scaled,
                        list(stressed.scales),
                    ),
                    (1, 2, 2, [scale]),
                )
                # What ngspice simulated: both fingers, at the choice's scale.
                self.assertEqual(
                    (
                        stressed.read_back_sessions,
                        stressed.read_back_instances,
                        stressed.read_back_fingers,
                        list(stressed.read_back_scales),
                        list(stressed.read_back_problems),
                    ),
                    (1, 2, 2, [scale], []),
                )
                self.assertEqual(reading.estimate_problems(report), [])

    def test_a_bench_that_rebuilds_the_block_is_refused(self) -> None:
        """A bench that places `Block(self.dut.package)` loses the block's
        scale while its `dut` keeps it: its netlist is refused, naming the
        extracted module, rather than simulated without the estimate."""
        report = _run(_Rebuilt)
        (error,) = report.errors
        self.assertIn(
            f"{_extracted(pdk_lib.load('gf180mcuD')).name}: line 3: X0 is an "
            "instance of a MOSFET of the PDK's classes without a scale",
            error.message,
        )

    def test_a_session_at_another_scale_than_the_choice_is_refused(self) -> None:
        """A bench that places the block at another scale than the block's
        choice gives runs, and its report records the scale that its session
        simulated, which the spec test refuses."""
        report = _run(_OtherScale, frozenset({_ESTIMATE}))
        self.assertEqual(list(report.errors), [])
        (stressed,) = report.stressed
        self.assertTrue(stressed.declined)
        self.assertEqual(list(stressed.scales), [1.0])
        self.assertEqual(list(stressed.read_back_scales), [1.0])
        self.assertEqual(
            reading.estimate_problems(report),
            [
                "the check's sessions on gf180mcuD simulate extracted MOSFETs at "
                "estimated_diffusion_stress's scale 1, where the block's choice "
                "gives 0",
                "ngspice simulated the check's extracted fingers on gf180mcuD at "
                "estimated_diffusion_stress's scale 1, where the block's choice "
                "gives 0",
            ],
        )

    def test_an_earlier_stage_at_another_scale_is_refused(self) -> None:
        """An adaptive measurement whose first stage simulates the block at
        scale 0, where its choice gives 1, and whose second, its last,
        simulates it at 1: its report records both stages' sessions, whose
        last alone, which its reader reads, would show the choice's scale,
        and the spec test refuses it."""
        report = _run(_Staged)
        self.assertEqual(list(report.errors), [])
        (stressed,) = report.stressed
        self.assertFalse(stressed.declined)
        self.assertEqual(
            (stressed.sessions, stressed.instances, stressed.scaled),
            (2, 4, 4),
        )
        self.assertEqual(list(stressed.scales), [0.0, 1.0])
        self.assertEqual(
            (stressed.read_back_sessions, list(stressed.read_back_scales)),
            (2, [0.0, 1.0]),
        )
        self.assertEqual(
            reading.estimate_problems(report),
            [
                "the check's sessions on gf180mcuD simulate extracted MOSFETs at "
                "estimated_diffusion_stress's scale 0, where the block's choice "
                "gives 1",
                "ngspice simulated the check's extracted fingers on gf180mcuD at "
                "estimated_diffusion_stress's scale 0, where the block's choice "
                "gives 1",
            ],
        )

    def test_monte_carlo_samples_are_read_back_by_their_negated_circuits(
        self,
    ) -> None:
        """Three samples, in a session, each of whose fingers' mismatch is
        in the delvto and mulu0 that carry the stress: each is read back,
        and again with every dealt value negated, whose mean is the stress
        alone, so that the spec test finds nothing."""
        report = _run(_Sampled)
        self.assertEqual(list(report.errors), [])
        (stressed,) = report.stressed
        self.assertEqual(
            (
                stressed.sessions,
                stressed.read_back_sessions,
                stressed.read_back_instances,
                stressed.read_back_fingers,
                list(stressed.read_back_scales),
                list(stressed.read_back_problems),
            ),
            # The session's eight seeds (`monte_carlo_session`), of which
            # the population takes three, two fingers each.
            (1, 1, 16, 16, [1.0], []),
        )
        self.assertEqual(reading.estimate_problems(report), [])

    def test_a_deck_without_a_source_of_ngspices_instances_is_refused(
        self,
    ) -> None:
        """Without a source of ngspice's instances, a deck on gf180mcuD would
        read nothing back of what ngspice simulated, which holds the
        estimate: its check fails to prepare, saying why. (A report whose
        sessions read nothing back is refused too: chosen_test.py.)"""
        report = _run(_Simulated, source=None)
        (error,) = report.errors
        self.assertIn(
            "gf180mcuD's subcircuits take the scale of Ledare's estimate of each "
            "finger's stress, but no source reads back what ngspice simulated of "
            "it (readback.SOURCE)",
            error.message,
        )

    def test_fingers_that_ngspice_simulated_otherwise_are_refused(self) -> None:
        """Held to coefficients twice those that Ledare's copies of the
        models wrote into the subcircuits, as a run that loaded another
        estimate than the copies took would hold them, ngspice's fingers
        are found otherwise than they should be: the measurement that reads
        the session fails, naming the finger, and the report keeps the
        problems, which the spec test refuses."""
        pdk = pdk_lib.load("gf180mcuD")
        doubled = []
        for part in stress_estimates.load(pdk):
            twice = estimate_part_pb2.EstimatePart()
            twice.CopyFrom(part)
            for entry in twice.stress.classes:
                entry.kvth0.value *= 2
            doubled.append(twice)
        report = _run(_Simulated, stressed=doubled)
        (error,) = report.errors
        self.assertIn("ReadbackError", error.message)
        self.assertRegex(
            error.message, r"seed 0: m.xdut.x[01].m0 \([np]fet_03v3\.\d+\): delvto "
        )
        (stressed,) = report.stressed
        self.assertEqual(len(stressed.read_back_problems), 2)
        self.assertEqual(list(stressed.read_back_scales), [0.5])
        problems = reading.estimate_problems(report)
        self.assertEqual(len(problems), 3)
        for problem in problems[:2]:
            self.assertTrue(
                problem.startswith(
                    "ngspice didn't simulate estimated_diffusion_stress as the "
                    "check's netlist on gf180mcuD states it: session "
                ),
                problem,
            )
        self.assertEqual(
            problems[2],
            "ngspice simulated the check's extracted fingers on gf180mcuD at "
            "estimated_diffusion_stress's scale 0.5, where the block's choice "
            "gives 1",
        )


if __name__ == "__main__":
    unittest.main()
