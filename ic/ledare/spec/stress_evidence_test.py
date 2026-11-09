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
the choice's."""

from __future__ import annotations

import dataclasses
import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import extracted
from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import stress_estimates
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ic.ledare.signoff.lvs import lvs_report_pb2
from ic.ledare.sim.simulator import Op
from ic.ledare.spec import measurement_pb2, reading, runner, spec_report_pb2
from ic.ledare.spec.bench import (
    Bench,
    Done,
    MeasurementData,
    Simulation,
    Step,
    measurement,
)
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, expect, spec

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

    @measurement(prepare=_prepare)
    def output(self, data: MeasurementData) -> float:
        return data.sessions[0][0].scalar_v("y")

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

    @measurement(prepare=_first, advance=_advance, max_stages=3)
    def staged(self, data: MeasurementData) -> float:
        return data.state_as(measurement_pb2.NamedValue).value


class _Simulated(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the stress's evidence",
    no_activity="a fixture of the stress's evidence",
):
    def _bench(self, condition: Condition) -> _InverterBench:
        return _InverterBench(self.dut, condition)

    @spec(benches=((_bench, _InverterBench.output.call()),))
    def test_output(self, condition: Condition, bench: _InverterBench) -> None:
        expect(bench.output(), "output", "V").at_least(0)


class _Rebuilt(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the stress's evidence",
    no_activity="a fixture of the stress's evidence",
):
    def _bench(self, condition: Condition) -> _InverterBench:
        return _InverterBench(self.dut, condition, rebuilt=True)

    @spec(benches=((_bench, _InverterBench.output.call()),))
    def test_output(self, condition: Condition, bench: _InverterBench) -> None:
        expect(bench.output(), "output", "V").at_least(0)


class _OtherScale(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the stress's evidence",
    no_activity="a fixture of the stress's evidence",
):
    def _bench(self, condition: Condition) -> _InverterBench:
        return _InverterBench(self.dut, condition, scale=1.0)

    @spec(benches=((_bench, _InverterBench.output.call()),))
    def test_output(self, condition: Condition, bench: _InverterBench) -> None:
        expect(bench.output(), "output", "V").at_least(0)


class _Staged(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the stress's evidence",
    no_activity="a fixture of the stress's evidence",
):
    def _bench(self, condition: Condition) -> _InverterBench:
        return _InverterBench(self.dut, condition)

    @spec(benches=((_bench, _InverterBench.staged.call()),))
    def test_output(self, condition: Condition, bench: _InverterBench) -> None:
        expect(bench.staged(), "output", "V").at_least(0)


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
) -> spec_report_pb2.SpecReport:
    pdk = pdk_lib.load("gf180mcuD")
    dut = _extracted(pdk)
    report = spec_report_pb2.SpecReport(
        block="//test:inverter",
        pdk=pdk.name,
        module=dut.name,
        netlist=spec_report_pb2.SpecReport.EXTRACTED,
    )
    return runner.run_spec(
        spec_class,
        dut,
        pdk,
        NoParameters(),
        report,
        estimated=(),
        stressed=stress_estimates.load(pdk),
        declined=declined,
        overrides=overrides,
    )


class StressEvidenceTest(unittest.TestCase):
    def test_the_sessions_carry_the_scale_that_the_choice_gives(self) -> None:
        for case, declined, overrides, scale in [
            ("taken", frozenset(), {}, 1.0),
            ("declined", frozenset({_ESTIMATE}), {}, 0.0),
            ("scaled", frozenset(), {_ESTIMATE: 0.5}, 0.5),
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
        self.assertEqual(
            reading.estimate_problems(report),
            [
                "the check's sessions on gf180mcuD simulate extracted MOSFETs at "
                "estimated_diffusion_stress's scale 1, where the block's choice "
                "gives 0"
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
            reading.estimate_problems(report),
            [
                "the check's sessions on gf180mcuD simulate extracted MOSFETs at "
                "estimated_diffusion_stress's scale 0, where the block's choice "
                "gives 1"
            ],
        )


if __name__ == "__main__":
    unittest.main()
