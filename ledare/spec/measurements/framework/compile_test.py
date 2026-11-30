# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for the deck compiler (`ledare/spec/measurements/framework/compile.py`):

- Each call's `PlannedSimulation` is byte-identical across the process boundary
  (type program subprocess -> serialized plans -> deck compiler subprocess) to
  what `protocol.planned` produces directly, covering Op, Dc, Ac, Tran
  (trapezoidal and gear, with and without max_step), Noise, drives (DC, AC,
  pulse, PWL), probes, stress read-back, Monte Carlo mismatch, gradients, and
  multi-stage searches.
- Explicit `--read-back` selection is independent of `readback.SOURCE` and
  refuses unknown names upfront (even on sky130A or empty plans).
- Explicit `--cell-devices` loads cell devices from the given file rather than
  runfiles.
- Per-call error isolation passes through `done` and type errors and confines
  compilation errors to the failing call with deterministic tracebacks.
"""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest import mock

from ledare.circuit import circuit_pb2
from ledare.pdk import cell_devices_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim import readback
from ledare.sim.compile import compile_pb2
from ledare.sim.gradient import Gradient, Place, Places
from ledare.sim.mismatch import Estimated, Unit, Units
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurement_pb2 import NamedValue
from ledare.spec.measurements import program, protocol_pb2
from ledare.spec.measurements.framework import compile as deck_compile
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_of,
    fixture_proto,
    planned,
)
from ledare.spec.measurements.harness import program as found_program
from ledare.spec.measurements.harness import run as run_program
from ledare.spec.measurements.library.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
    AmplifierOffsetResult,
)
from ledare.spec.measurements.measurement_type import (
    Ac,
    Dc,
    Done,
    Fixture,
    Noise,
    Op,
    Results,
    Simulation,
    Step,
    Tran,
    drive,
)
from ledare.spec.measurements.protocol import (
    ProtocolError,
    pack,
    simulation_proto,
    state_proto,
)
from ledare.spec.measurements.roles_pb2 import Net

_GF = pdk_lib.load("gf180mcuD")
_SKY = pdk_lib.load("sky130A")
_COMPILER = "_main/ledare/spec/measurements/framework/compile"
_GF_CELL_DEVICES = "_main/ledare/pdk/gf180mcuD_cell_devices.binpb"
_SKY_CELL_DEVICES = "_main/ledare/pdk/sky130A_cell_devices.binpb"


def _divider_subblock() -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("R1", parts.resistor(1e3), a="a", b="mid")
    netlist.add("R2", parts.resistor(1e3), a="mid", b="b")
    return netlist.build("sub_divider", [inp("a"), out("b")])


def _mos_stage(pdk: Pdk, *, extracted: bool = False) -> Block:
    """A single-NMOS stage; when `extracted`, a real `external_spice`
    subcircuit with sa/sb, places, units, stress_scale and schematic so decks
    produce a real `StressedSession`, gradient shifts and Monte Carlo mismatch
    deals."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=core.min_width_nm * 2, l=core.min_length_nm),
        d="d",
        g="g",
        s="s",
        b="s",
    )
    stage = netlist.build("stage", [inp("g"), out("d"), ground("s")])
    if not extracted:
        return stage
    cell = core.descriptor.nmos.cell
    extracted_module = circuit_pb2.Module(
        name="stage_extracted",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=stage.module.ports,
        external_spice=circuit_pb2.ExternalSpice(
            subckt="stage_extracted",
            spice=(
                ".subckt stage_extracted g d s\n"
                f"X0 d g s s {cell} w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
                ".ends stage_extracted\n"
            ),
        ),
    )
    places = (Place("M1", "nmos", 1500.5, -500.25, instance="X0"),)
    units = (Unit("X0", "M1", 0, cell),)
    return Block(
        circuit_pb2.Package(top="stage_extracted", modules=[extracted_module]),
        places=Places(lambda: places),
        units=Units(lambda: units),
        stress_scale=0.75,
        schematic=stage,
    )


def _testbench(pdk: Pdk, *, extracted: bool = False) -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(0.9, ac=1.0), p="inp", n="gnd")
    netlist.add("VDD", parts.vsource(1.8), p="vdd", n="gnd")
    netlist.add("R1", parts.resistor(1e3), a="inp", b="out")
    netlist.add("XDIV", _divider_subblock(), a="inp", b="gnd")
    netlist.add("XM", _mos_stage(pdk, extracted=extracted), g="inp", d="vdd", s="gnd")
    return netlist.build("bench", [ground("gnd")])


def _params() -> AmplifierOffsetParameters:
    return AmplifierOffsetParameters(inp=Net(name="inp"), held=Net(name="out"))


def _run_compile_subprocess(
    compile_inputs: protocol_pb2.CompileInputs,
    plans: protocol_pb2.Responses,
    *,
    read_back: str = "show",
    cell_devices: Path | None = None,
    subset: bool = False,
) -> subprocess.CompletedProcess[str]:
    """Runs the compiled `//ledare/spec/measurements/framework:compile` binary on disk."""
    binary = found_program(_COMPILER)
    devices_path = cell_devices or found_program(_GF_CELL_DEVICES)
    with tempfile.TemporaryDirectory() as temporary:
        inputs_path = Path(temporary, "compile_inputs.binpb")
        plans_path = Path(temporary, "plans.binpb")
        out_path = Path(temporary, "responses.binpb")
        inputs_path.write_bytes(compile_inputs.SerializeToString(deterministic=True))
        plans_path.write_bytes(plans.SerializeToString(deterministic=True))
        argv = [
            str(binary),
            f"--inputs={inputs_path}",
            f"--plans={plans_path}",
            f"--responses={out_path}",
            f"--read-back={read_back}",
            f"--cell-devices={devices_path}",
        ]
        if subset:
            argv.append("--subset")
        completed = subprocess.run(
            argv,
            capture_output=True,
            text=True,
            check=False,
        )
        if completed.returncode == 0:
            completed.stdout = out_path.read_bytes().hex()
        return completed


def _compile_subprocess(
    compile_inputs: protocol_pb2.CompileInputs,
    plans: protocol_pb2.Responses,
    *,
    read_back: str = "show",
    cell_devices: Path | None = None,
    subset: bool = False,
) -> protocol_pb2.Responses:
    completed = _run_compile_subprocess(
        compile_inputs,
        plans,
        read_back=read_back,
        cell_devices=cell_devices,
        subset=subset,
    )
    assert completed.returncode == 0, completed.stderr
    return protocol_pb2.Responses.FromString(bytes.fromhex(completed.stdout))


class _FixedPlan:
    """A one-stage type returning a caller-supplied list of simulations."""

    parameters = AmplifierOffsetParameters
    result = AmplifierOffsetResult

    def __init__(self, sims: tuple[Simulation, ...]) -> None:
        self._sims = sims

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
    ) -> tuple[Simulation, ...]:
        return self._sims

    def extract(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> AmplifierOffsetResult:
        return AmplifierOffsetResult(offset=Quantity(value=0.0, unit="V"))


class _TwoStageSearch:
    """A two-stage search that emits a plan on stage 1 and Done on advance."""

    parameters = AmplifierOffsetParameters
    result = AmplifierOffsetResult
    max_stages = 2

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
    ) -> Step:
        return Step(
            (Simulation((Op(),), drives=(drive("VIN", 0.4),)),),
            NamedValue(name="stage", value=1.0),
        )

    def advance(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> Step | Done:
        return Done(NamedValue(name="done", value=2.0))

    def extract(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> AmplifierOffsetResult:
        return AmplifierOffsetResult(offset=Quantity(value=0.0, unit="V"))


class CrossProcessByteEqualityTest(unittest.TestCase):
    def test_program_to_compile_subprocess_matches_direct_planned_bytes(self) -> None:
        """Running amplifier_offset_program in a subprocess and then the
        compile binary in a second subprocess writes the exact same
        PlannedSimulation bytes as calling protocol.planned directly."""
        bench = _testbench(_GF, extracted=True)
        (base,) = nominal.resolve(_GF)
        fixture_msg = fixture_proto(bench)
        requests = protocol_pb2.Requests(
            views={"bench": fixture_view(fixture_msg, _GF.descriptor)},
            requests=[
                protocol_pb2.Request(
                    id="amp",
                    parameters=pack(_params()),
                    fixture="bench",
                    plan=protocol_pb2.Plan(),
                )
            ],
        )
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="amp", fixture="bench", condition=condition_proto(base)
                )
            ],
        )
        plans = run_program(
            found_program(
                "_main/ledare/spec/measurements/library/amplifier_offset_program"
            ),
            requests,
        )
        self.assertEqual(len(plans.responses), 1)
        self.assertEqual(len(plans.responses[0].planned.simulations), 0)
        self.assertEqual(len(plans.responses[0].planned.plans), 1)

        compiled = _compile_subprocess(compile_inputs, plans)
        self.assertEqual(len(compiled.responses), 1)
        self.assertEqual(len(compiled.responses[0].planned.plans), 0)
        (got,) = compiled.responses[0].planned.simulations
        self.assertTrue(got.HasField("stressed"))
        self.assertEqual(len(got.stressed.modules), 1)
        self.assertEqual(got.stressed.modules[0].module, "stage_extracted")
        self.assertEqual(got.stressed.modules[0].instances, 1)
        self.assertEqual(got.stressed.modules[0].scaled, 1)
        self.assertEqual(list(got.stressed.modules[0].scales), [0.75])
        expected = planned(
            fixture_of(fixture_msg, _GF.descriptor), base, Simulation((Op(),))
        )
        self.assertEqual(
            got.SerializeToString(deterministic=True),
            expected.SerializeToString(deterministic=True),
        )

    def test_all_analyses_drives_probes_and_conditions_match_direct_bytes(self) -> None:
        """Every analysis kind, integration method, drive waveform, probe,
        stress read-back, Monte Carlo sample and gradient produces byte-for-byte
        identical PlannedSimulation messages across the process boundary."""
        bench = _testbench(_GF, extracted=True)
        fixture_msg = fixture_proto(bench)
        (base,) = nominal.resolve(_GF)
        estimated = (
            Estimated(
                "estimated_resistor_mismatch", "ppolyf_u_1k", "rsh", "par", 3.47e-08
            ),
        )
        mc_condition = replace(base, sample=3, mismatch=True, estimated=estimated)
        grad_condition = replace(
            base, gradient=Gradient("threshold", "nmos", 0.6, 0.8, 10.0)
        )
        pulsed = parts.pulse(0.0, 1.8, rise_s=1e-9, width_s=1e-6, period_s=2e-6)
        pwl = [(0.0, 0.1), (1e-9, 0.9), (2e-9, 0.5)]

        cases: list[tuple[str, Condition, tuple[Simulation, ...]]] = [
            ("op", base, (Simulation((Op(),), probes=("XDIV.mid",)),)),
            (
                "dc_and_drives",
                base,
                (
                    Simulation(
                        (Dc("VIN", 0.0, 1.8, 1.0 / 30.0),),
                        drives=(drive("VIN", 0.3),),
                    ),
                    Simulation(
                        (Op(),),
                        drives=(
                            drive("VIN", 0.7, ac=1.0, transient=pulsed),
                            drive("VDD", 1.75, transient=pwl),
                        ),
                    ),
                ),
            ),
            ("ac", base, (Simulation((Ac(1.0 / 3.0, 1e9, 25),)),)),
            (
                "tran_variants",
                base,
                (
                    Simulation((Tran(1e-9, 1e-6),)),
                    Simulation((Tran(1e-9, 1e-6, max_step_s=2e-10),)),
                    Simulation((Tran(1e-9, 1e-6, max_step_s=5e-10, method="gear"),)),
                ),
            ),
            (
                "noise",
                base,
                (
                    Simulation(
                        (Noise("out", "VIN", 10.0, 1e8, 15),), probes=("XDIV.mid",)
                    ),
                ),
            ),
            ("monte_carlo", mc_condition, (Simulation((Op(),)),)),
            ("gradient", grad_condition, (Simulation((Op(),)),)),
        ]

        view_msg = fixture_view(fixture_msg, _GF.descriptor)
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
        )
        plans = protocol_pb2.Responses()
        expected_by_id: dict[str, list[bytes]] = {}
        own_fixture = fixture_of(fixture_msg, _GF.descriptor)

        for case_id, condition, sims in cases:
            compile_inputs.calls.add(
                id=case_id,
                fixture="bench",
                condition=condition_proto(condition),
            )
            single_req = protocol_pb2.Requests(
                views={"bench": view_msg},
                requests=[
                    protocol_pb2.Request(
                        id=case_id,
                        parameters=pack(_params()),
                        fixture="bench",
                        plan=protocol_pb2.Plan(),
                    )
                ],
            )
            (plan_resp,) = program.respond(_FixedPlan(sims), single_req).responses
            self.assertEqual(plan_resp.WhichOneof("outcome"), "planned", plan_resp)
            plans.responses.add().CopyFrom(plan_resp)
            expected_by_id[case_id] = [
                planned(own_fixture, condition, sim).SerializeToString(
                    deterministic=True
                )
                for sim in sims
            ]

        compiled = _compile_subprocess(compile_inputs, plans)
        self.assertEqual([r.id for r in compiled.responses], [c[0] for c in cases])
        for resp in compiled.responses:
            with self.subTest(case=resp.id):
                self.assertEqual(resp.WhichOneof("outcome"), "planned", resp)
                self.assertEqual(len(resp.planned.plans), 0)
                for sim in resp.planned.simulations:
                    self.assertTrue(sim.HasField("stressed"))
                got_bytes = [
                    sim.SerializeToString(deterministic=True)
                    for sim in resp.planned.simulations
                ]
                self.assertEqual(got_bytes, expected_by_id[resp.id])


class ExplicitInputsTest(unittest.TestCase):
    def test_read_back_ignores_process_global_source(self) -> None:
        """Explicit read_back='show' compiles with Shown even when
        readback.SOURCE is None."""
        bench = _testbench(_GF, extracted=True)
        (base,) = nominal.resolve(_GF)
        fixture_msg = fixture_proto(bench)
        requests = protocol_pb2.Requests(
            views={"bench": fixture_view(fixture_msg, _GF.descriptor)},
            requests=[
                protocol_pb2.Request(
                    id="r0",
                    parameters=pack(_params()),
                    fixture="bench",
                    plan=protocol_pb2.Plan(),
                )
            ],
        )
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="r0", fixture="bench", condition=condition_proto(base)
                )
            ],
        )
        plans = program.respond(_FixedPlan((Simulation((Op(),)),)), requests)
        with mock.patch.object(readback, "SOURCE", None):
            compiled = deck_compile.compile_responses(
                compile_inputs, plans, read_back="show"
            )
        (sim,) = compiled.responses[0].planned.simulations
        self.assertEqual(sim.session.read_back, "show")
        self.assertTrue(sim.HasField("stressed"))

    def test_unknown_read_back_fails_upfront_even_on_sky130A_or_empty(self) -> None:
        """An unknown --read-back name fails immediately rather than per-call
        or being silently ignored on a PDK without stress_subcircuits."""
        empty_inputs = protocol_pb2.CompileInputs()
        empty_plans = protocol_pb2.Responses()
        with self.assertRaisesRegex(readback.ReadbackError, "unknown read-back"):
            deck_compile.compile_responses(empty_inputs, empty_plans, read_back="bogus")

        bench = _testbench(_SKY)
        (sky_cond,) = nominal.resolve(_SKY)
        sky_fixture = fixture_proto(bench)
        sky_req = protocol_pb2.Requests(
            views={"bench": fixture_view(sky_fixture, _SKY.descriptor)},
            requests=[
                protocol_pb2.Request(
                    id="sky",
                    parameters=pack(_params()),
                    fixture="bench",
                    plan=protocol_pb2.Plan(),
                )
            ],
        )
        sky_inputs = protocol_pb2.CompileInputs(
            pdk=_SKY.descriptor,
            fixtures={"bench": sky_fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id="sky", fixture="bench", condition=condition_proto(sky_cond)
                )
            ],
        )
        sky_plans = program.respond(_FixedPlan((Simulation((Op(),)),)), sky_req)
        sky_devices = found_program(_SKY_CELL_DEVICES)

        ok = _compile_subprocess(
            sky_inputs, sky_plans, read_back="show", cell_devices=sky_devices
        )
        self.assertEqual(ok.responses[0].planned.simulations[0].session.read_back, "")

        failed = _run_compile_subprocess(
            sky_inputs, sky_plans, read_back="bogus", cell_devices=sky_devices
        )
        self.assertNotEqual(failed.returncode, 0)
        self.assertIn("unknown read-back", failed.stderr)

    def test_explicit_cell_devices_file_controls_noise_totals(self) -> None:
        """Passing --cell-devices reads cell devices from that file rather than
        runfiles."""
        bench = _testbench(_GF)
        (base,) = nominal.resolve(_GF)
        fixture_msg = fixture_proto(bench)
        requests = protocol_pb2.Requests(
            views={"bench": fixture_view(fixture_msg, _GF.descriptor)},
            requests=[
                protocol_pb2.Request(
                    id="n",
                    parameters=pack(_params()),
                    fixture="bench",
                    plan=protocol_pb2.Plan(),
                )
            ],
        )
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="n", fixture="bench", condition=condition_proto(base)
                )
            ],
        )
        plans = program.respond(
            _FixedPlan((Simulation((Noise("out", "VIN", 10.0, 1e6, 10),)),)), requests
        )
        core = _GF.device_class("core")
        custom = cell_devices_pb2.CellDevices(
            cells=[
                cell_devices_pb2.SubcircuitDevices(
                    cell=core.descriptor.nmos.cell,
                    devices=["m_custom_marker"],
                )
            ]
        )
        with tempfile.TemporaryDirectory() as temporary:
            custom_path = Path(temporary, "custom_cell_devices.binpb")
            custom_path.write_bytes(custom.SerializeToString(deterministic=True))
            compiled = _compile_subprocess(
                compile_inputs, plans, cell_devices=custom_path
            )
        (sim,) = compiled.responses[0].planned.simulations
        self.assertIn("onoise_total.m.xxm.xm1.m_custom_marker", sim.request.deck)


class IsolationAndErrorsTest(unittest.TestCase):
    def test_passthrough_and_per_call_error_isolation(self) -> None:
        """Type errors and search `done` responses pass through unchanged;
        compilation errors stay confined to their own response."""
        bench = _testbench(_GF)
        (base,) = nominal.resolve(_GF)
        state = state_proto(NamedValue(name="s", value=1.0))
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_proto(bench)},
            calls=[
                protocol_pb2.CompileCall(
                    id="ok_plan", fixture="bench", condition=condition_proto(base)
                ),
                protocol_pb2.CompileCall(
                    id="type_error", fixture="bench", condition=condition_proto(base)
                ),
                protocol_pb2.CompileCall(
                    id="bad_drive", fixture="bench", condition=condition_proto(base)
                ),
                protocol_pb2.CompileCall(
                    id="search_done", fixture="bench", condition=condition_proto(base)
                ),
            ],
        )
        plans = protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="ok_plan",
                    planned=protocol_pb2.Planned(
                        plans=[simulation_proto(Simulation((Op(),)))],
                        state=state,
                    ),
                ),
                protocol_pb2.Response(id="type_error", error="type failed"),
                protocol_pb2.Response(
                    id="bad_drive",
                    planned=protocol_pb2.Planned(
                        plans=[
                            simulation_proto(
                                Simulation((Op(),), drives=(drive("NO_SUCH", 1.0),))
                            )
                        ]
                    ),
                ),
                protocol_pb2.Response(id="search_done", done=state),
            ]
        )

        compiled = deck_compile.compile_responses(compile_inputs, plans)
        by_id = {r.id: r for r in compiled.responses}
        self.assertEqual(
            [r.id for r in compiled.responses],
            ["ok_plan", "type_error", "bad_drive", "search_done"],
        )
        self.assertEqual(by_id["ok_plan"].WhichOneof("outcome"), "planned")
        self.assertEqual(len(by_id["ok_plan"].planned.simulations), 1)
        self.assertEqual(by_id["ok_plan"].planned.state, state)
        self.assertEqual(by_id["type_error"].error, "type failed")
        self.assertEqual(by_id["bad_drive"].WhichOneof("outcome"), "error")
        self.assertIn(
            "drives NO_SUCH, which the fixture lacks", by_id["bad_drive"].error
        )
        self.assertNotIn(".runfiles/", by_id["bad_drive"].error)
        self.assertEqual(by_id["search_done"].WhichOneof("outcome"), "done")
        self.assertEqual(by_id["search_done"].done, state)

    def test_search_plan_and_advance_done_round_trip(self) -> None:
        bench = _testbench(_GF)
        (base,) = nominal.resolve(_GF)
        search = _TwoStageSearch()
        fixture_msg = fixture_proto(bench)
        view_msg = fixture_view(fixture_msg, _GF.descriptor)
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="s", fixture="bench", condition=condition_proto(base)
                )
            ],
        )
        plan_req = protocol_pb2.Requests(
            views={"bench": view_msg},
            requests=[
                protocol_pb2.Request(
                    id="s",
                    parameters=pack(_params()),
                    fixture="bench",
                    plan=protocol_pb2.Plan(),
                )
            ],
        )
        compiled_plan = deck_compile.compile_responses(
            compile_inputs, program.respond(search, plan_req)
        )
        (first,) = compiled_plan.responses
        self.assertEqual(first.WhichOneof("outcome"), "planned")
        self.assertTrue(first.planned.HasField("state"))

        adv_req = protocol_pb2.Requests(
            views={"bench": view_msg},
            requests=[
                protocol_pb2.Request(
                    id="s",
                    parameters=pack(_params()),
                    fixture="bench",
                    advance=protocol_pb2.Advance(
                        state=first.planned.state,
                        stage=1,
                    ),
                )
            ],
        )
        compiled_adv = deck_compile.compile_responses(
            compile_inputs, program.respond(search, adv_req)
        )
        (second,) = compiled_adv.responses
        self.assertEqual(second.WhichOneof("outcome"), "done")
        self.assertEqual(second.done, state_proto(NamedValue(name="done", value=2.0)))

    def test_malformed_plans_are_refused_per_call(self) -> None:
        bench = _testbench(_GF)
        (base,) = nominal.resolve(_GF)
        fixture_msg = fixture_proto(bench)
        call_ok = protocol_pb2.CompileCall(
            id="id", fixture="bench", condition=condition_proto(base)
        )
        base_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor, fixtures={"bench": fixture_msg}, calls=[call_ok]
        )
        valid_plan = simulation_proto(Simulation((Op(),)))
        cases = [
            (
                "missing condition",
                protocol_pb2.CompileInputs(
                    pdk=_GF.descriptor,
                    fixtures={"bench": fixture_msg},
                    calls=[protocol_pb2.CompileCall(id="id", fixture="bench")],
                ),
                protocol_pb2.Response(
                    id="id", planned=protocol_pb2.Planned(plans=[valid_plan])
                ),
                "has no condition",
            ),
            (
                "empty plans",
                base_inputs,
                protocol_pb2.Response(id="id", planned=protocol_pb2.Planned()),
                "a stage must plan simulations",
            ),
            (
                "already compiled",
                base_inputs,
                protocol_pb2.Response(
                    id="id",
                    planned=protocol_pb2.Planned(
                        simulations=[protocol_pb2.PlannedSimulation()]
                    ),
                ),
                "already holds compiled simulations",
            ),
            (
                "unexpected result outcome",
                base_inputs,
                protocol_pb2.Response(id="id", result=pack(_params())),
                "expected planned, done or error",
            ),
            (
                "unset analysis kind",
                base_inputs,
                protocol_pb2.Response(
                    id="id",
                    planned=protocol_pb2.Planned(
                        plans=[
                            compile_pb2.Simulation(analyses=[compile_pb2.Analysis()])
                        ]
                    ),
                ),
                "an analysis with no kind",
            ),
            (
                "unspecified tran method",
                base_inputs,
                protocol_pb2.Response(
                    id="id",
                    planned=protocol_pb2.Planned(
                        plans=[
                            compile_pb2.Simulation(
                                analyses=[
                                    compile_pb2.Analysis(
                                        tran=compile_pb2.Tran(
                                            step=Quantity(value=1e-9, unit="s"),
                                            stop=Quantity(value=1e-6, unit="s"),
                                        )
                                    )
                                ]
                            )
                        ]
                    ),
                ),
                "unspecified or unknown",
            ),
        ]
        for label, inputs, resp, expected_words in cases:
            with self.subTest(case=label):
                out = deck_compile.compile_responses(
                    inputs, protocol_pb2.Responses(responses=[resp])
                )
                (got,) = out.responses
                self.assertEqual(got.WhichOneof("outcome"), "error", got)
                self.assertIn(expected_words, got.error)

    def test_call_id_pairing_refusals(self) -> None:
        """Call-id pairing rejects missing inputs (even for `done` and `error`),
        surplus inputs in round 0, duplicate input ids (even when aligned 1:1),
        and duplicate response ids, while allowing a strict subset in later
        rounds (`subset=True` / `--subset`)."""
        bench = _testbench(_GF)
        (base,) = nominal.resolve(_GF)
        fixture_msg = fixture_proto(bench)
        state = state_proto(NamedValue(name="s", value=1.0))
        valid_plan = simulation_proto(Simulation((Op(),)))

        def _inputs(*ids: str) -> protocol_pb2.CompileInputs:
            return protocol_pb2.CompileInputs(
                pdk=_GF.descriptor,
                fixtures={"bench": fixture_msg},
                calls=[
                    protocol_pb2.CompileCall(
                        id=call_id, fixture="bench", condition=condition_proto(base)
                    )
                    for call_id in ids
                ],
            )

        refused_cases: list[
            tuple[str, protocol_pb2.CompileInputs, protocol_pb2.Responses, bool, str]
        ] = [
            (
                "missing input for planned response",
                _inputs(),
                protocol_pb2.Responses(
                    responses=[
                        protocol_pb2.Response(
                            id="ghost", planned=protocol_pb2.Planned(plans=[valid_plan])
                        )
                    ]
                ),
                False,
                "no compile input for response id 'ghost'",
            ),
            (
                "missing input for done response with unrelated extra input",
                _inputs("other"),
                protocol_pb2.Responses(
                    responses=[protocol_pb2.Response(id="ghost", done=state)]
                ),
                False,
                "no compile input for response id 'ghost'",
            ),
            (
                "missing input for error response",
                _inputs("other"),
                protocol_pb2.Responses(
                    responses=[protocol_pb2.Response(id="ghost", error="boom")]
                ),
                False,
                "no compile input for response id 'ghost'",
            ),
            (
                "missing input in subset mode",
                _inputs("a"),
                protocol_pb2.Responses(
                    responses=[protocol_pb2.Response(id="ghost", done=state)]
                ),
                True,
                "no compile input for response id 'ghost'",
            ),
            (
                "surplus input in round 0",
                _inputs("a", "b"),
                protocol_pb2.Responses(
                    responses=[protocol_pb2.Response(id="a", done=state)]
                ),
                False,
                "unmatched call id(s): 'b'",
            ),
            (
                "duplicate compile input id even when aligned 1:1",
                _inputs("dup", "dup"),
                protocol_pb2.Responses(
                    responses=[
                        protocol_pb2.Response(id="dup", done=state),
                        protocol_pb2.Response(id="dup", done=state),
                    ]
                ),
                False,
                "duplicate compile input call id 'dup'",
            ),
            (
                "duplicate compile input id in subset mode",
                _inputs("dup", "dup"),
                protocol_pb2.Responses(
                    responses=[protocol_pb2.Response(id="dup", done=state)]
                ),
                True,
                "duplicate compile input call id 'dup'",
            ),
            (
                "duplicate response id",
                _inputs("a"),
                protocol_pb2.Responses(
                    responses=[
                        protocol_pb2.Response(id="a", done=state),
                        protocol_pb2.Response(id="a", done=state),
                    ]
                ),
                False,
                "duplicate response id 'a'",
            ),
            (
                "duplicate response id in subset mode",
                _inputs("a", "b"),
                protocol_pb2.Responses(
                    responses=[
                        protocol_pb2.Response(id="a", done=state),
                        protocol_pb2.Response(id="a", done=state),
                    ]
                ),
                True,
                "duplicate response id 'a'",
            ),
        ]
        for label, inputs, plans, subset, expected in refused_cases:
            with self.subTest(case=label):
                with self.assertRaises(ProtocolError) as raised:
                    deck_compile.compile_responses(inputs, plans, subset=subset)
                self.assertIn(expected, str(raised.exception))
                completed = _run_compile_subprocess(inputs, plans, subset=subset)
                self.assertNotEqual(completed.returncode, 0)
                self.assertIn(expected, completed.stderr)

        # Later rounds (`subset=True` / `--subset`) accept a strict subset of
        # round 0's inputs when every response matches a unique input.
        subset_inputs = _inputs("a", "b")
        subset_plans = protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="b", planned=protocol_pb2.Planned(plans=[valid_plan])
                )
            ]
        )
        compiled_in_proc = deck_compile.compile_responses(
            subset_inputs, subset_plans, subset=True
        )
        compiled_cli = _compile_subprocess(subset_inputs, subset_plans, subset=True)
        self.assertEqual(compiled_in_proc, compiled_cli)
        self.assertEqual([r.id for r in compiled_cli.responses], ["b"])
        self.assertEqual(compiled_cli.responses[0].WhichOneof("outcome"), "planned")


if __name__ == "__main__":
    unittest.main()
