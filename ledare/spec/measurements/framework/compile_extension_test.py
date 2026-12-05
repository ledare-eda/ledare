# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parity and lazy-runfiles tests for the Rust `_compile` PyO3 extension
(`//ledare/toolbox/ngspice/compile:compile_extension`) and its thin Python
wrapper (`compile_rust.py`, `:compile_rust_library`,
proposals/done/measurement_api.md Step 4i):

- Byte-for-byte equality of `_compile.compile_bytes` and
  `compile_rust.compile_bytes` against the standalone `:compile_rust` CLI across
  Op, Dc, Ac, Tran (trapezoidal and gear, with and without max_step), Noise (on
  both gf180mcuD and sky130A), drives (DC, AC, pulse, PWL), probes, extracted
  stress read-back, Monte Carlo mismatch, gradients, and two-stage search
  `plan` -> `advance` -> `done`.
- All 9 call-id pairing refusal cases + `subset=True` parity with
  `:compile_rust`.
- Upfront refusals (unknown `read_back`, corrupt protobufs, direct
  `_compile.compile_bytes` with `cell_devices=None` on a `Noise` plan).
- Passthrough of `done`/`error` and per-call error isolation matching
  `:compile_rust` byte-for-byte.
- Explicit `cell_devices` forms (`bytes`, `Path`, `CellDevices`, `Mapping`, and
  empty `{}` / `b""`).
- Lazy Noise-only runfiles resolution: non-Noise calls never call
  `runfiles.Create()` when `cell_devices=None`, while Noise calls lazily load
  the PDK's compiled cell-devices file from runfiles.
"""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import cell_devices_pb2, simulation_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim.compile import compile_pb2
from ledare.sim.gradient import Gradient, Place, Places
from ledare.sim.mismatch import Estimated, Unit, Units
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurement_pb2 import NamedValue
from ledare.spec.measurements import program, protocol_pb2
from ledare.spec.measurements.framework import compile_rust
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.protocol import condition_proto, fixture_proto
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
from ledare.toolbox.ngspice.compile import _compile

_GF = pdk_testing.load("gf180mcuD")
_SKY = pdk_testing.load("sky130A")
_COMPILER_RUST = own_path("ledare/toolbox/ngspice/compile/compile_rust")
_GF_CELL_DEVICES = own_path("pdks/gf180mcuD/gf180mcuD_cell_devices.binpb")
_SKY_CELL_DEVICES = own_path("pdks/sky130A/sky130A_cell_devices.binpb")


def _divider_subblock() -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("R1", parts.resistor(1e3), a="a", b="mid")
    netlist.add("R2", parts.resistor(1e3), a="mid", b="b")
    return netlist.build("sub_divider", [inp("a"), out("b")])


def _mos_stage(pdk: Pdk, *, extracted: bool = False) -> Block:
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


def _simulation(compile_inputs: bytes) -> simulation_pb2.Simulation | None:
    """The simulator's configuration of the PDK that `compile_inputs` name,
    of the two PDKs' own, which the compiler takes beside them; None of
    inputs that name no PDK, or that don't decode."""
    try:
        name = _compile.pdk_name(compile_inputs)
    except ValueError:
        return None
    by_name = {pdk.name: pdk for pdk in (_GF, _SKY)}
    return pdk_lib.simulation_of(by_name[name]) if name in by_name else None


def _simulation_bytes(compile_inputs: bytes) -> bytes | None:
    """`_simulation`, serialized, as the extension takes it."""
    found = _simulation(compile_inputs)
    return found.SerializeToString(deterministic=True) if found is not None else None


def _cli_compile_rust(
    inputs_bytes: bytes,
    plans_bytes: bytes,
    *,
    read_back: str = "show",
    cell_devices_path: Path | None = None,
    subset: bool = False,
) -> tuple[int, bytes, str]:
    binary = found_program(_COMPILER_RUST)
    cd_path = cell_devices_path or found_program(_GF_CELL_DEVICES)
    with tempfile.TemporaryDirectory() as temporary:
        inputs_file = Path(temporary, "inputs.binpb")
        plans_file = Path(temporary, "plans.binpb")
        out_file = Path(temporary, "responses.binpb")
        simulation_file = Path(temporary, "simulation.binpb")
        inputs_file.write_bytes(inputs_bytes)
        plans_file.write_bytes(plans_bytes)
        simulation_file.write_bytes(_simulation_bytes(inputs_bytes) or b"")
        argv = [
            str(binary),
            f"--inputs={inputs_file}",
            f"--plans={plans_file}",
            f"--responses={out_file}",
            f"--read-back={read_back}",
            f"--cell-devices={cd_path}",
            f"--simulation={simulation_file}",
        ]
        if subset:
            argv.append("--subset")
        completed = subprocess.run(argv, capture_output=True, text=True, check=False)
        out_bytes = out_file.read_bytes() if completed.returncode == 0 else b""
        return completed.returncode, out_bytes, completed.stderr


class _FixedPlan:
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


class CompileExtensionParityTest(unittest.TestCase):
    def test_program_output_matches_compile_rust_cli_byte_for_byte(self) -> None:
        bench = _testbench(_GF, extracted=True)
        (base,) = nominal.resolve(_GF)
        fixture_msg = fixture_proto(bench)
        requests = protocol_pb2.Requests(
            views={"bench": fixture_view(fixture_msg, _GF)},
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
                own_path("ledare/spec/measurements/library/amplifier_offset_program")
            ),
            requests,
        )
        inputs_bytes = compile_inputs.SerializeToString(deterministic=True)
        plans_bytes = plans.SerializeToString(deterministic=True)

        rc, cli_bytes, stderr = _cli_compile_rust(inputs_bytes, plans_bytes)
        self.assertEqual(rc, 0, stderr)
        self.assertFalse(_compile.needs_cell_devices(plans_bytes))
        self.assertEqual(_compile.pdk_name(inputs_bytes), "gf180mcuD")

        ext_bytes = _compile.compile_bytes(
            inputs_bytes, plans_bytes, simulation=_simulation_bytes(inputs_bytes)
        )
        self.assertEqual(ext_bytes, cli_bytes)

        with mock.patch.object(
            runfiles, "Create", side_effect=AssertionError("must not touch runfiles")
        ):
            wrapper_bytes = compile_rust.compile_bytes(
                inputs_bytes, plans_bytes, simulation=_simulation(inputs_bytes)
            )
        self.assertEqual(wrapper_bytes, cli_bytes)

    def test_full_analysis_and_condition_matrix_matches_cli_byte_for_byte(self) -> None:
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
                (Simulation((Noise("out", "VIN", 10.0, 1e6, 10),)),),
            ),
            ("mc", mc_condition, (Simulation((Op(),)),)),
            ("gradient", grad_condition, (Simulation((Op(),)),)),
        ]
        view = fixture_view(fixture_msg, _GF, ("XDIV.mid",))
        gf_cd_path = found_program(_GF_CELL_DEVICES)
        gf_cd_bytes = gf_cd_path.read_bytes()

        for call_id, condition, sims in cases:
            with self.subTest(case=call_id):
                requests = protocol_pb2.Requests(
                    views={"bench": view},
                    requests=[
                        protocol_pb2.Request(
                            id=call_id,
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
                            id=call_id,
                            fixture="bench",
                            condition=condition_proto(condition),
                        )
                    ],
                )
                plans = program.respond(_FixedPlan(sims), requests)
                inputs_bytes = compile_inputs.SerializeToString(deterministic=True)
                plans_bytes = plans.SerializeToString(deterministic=True)

                rc, cli_bytes, stderr = _cli_compile_rust(
                    inputs_bytes, plans_bytes, cell_devices_path=gf_cd_path
                )
                self.assertEqual(rc, 0, stderr)

                is_noise = call_id == "noise"
                self.assertEqual(_compile.needs_cell_devices(plans_bytes), is_noise)

                # Raw extension matches CLI byte-for-byte.
                ext_bytes = _compile.compile_bytes(
                    inputs_bytes,
                    plans_bytes,
                    cell_devices=gf_cd_bytes if is_noise else None,
                    simulation=_simulation_bytes(inputs_bytes),
                )
                self.assertEqual(ext_bytes, cli_bytes)

                # Wrapper with cell_devices=None skips runfiles for non-Noise
                # and lazily loads gf180mcuD_cell_devices.binpb for Noise.
                if not is_noise:
                    with mock.patch.object(
                        runfiles,
                        "Create",
                        side_effect=AssertionError("must not touch runfiles"),
                    ):
                        got_bytes = compile_rust.compile_bytes(
                            inputs_bytes,
                            plans_bytes,
                            simulation=_simulation(inputs_bytes),
                        )
                else:
                    got_bytes = compile_rust.compile_bytes(
                        inputs_bytes, plans_bytes, pdk=_GF
                    )
                self.assertEqual(got_bytes, cli_bytes)

        # Also check explicit read_back="show" parity with CLI (and unknown read_back refusal).
        req_op = protocol_pb2.Requests(
            views={"bench": view},
            requests=[
                protocol_pb2.Request(
                    id="op",
                    parameters=pack(_params()),
                    fixture="bench",
                    plan=protocol_pb2.Plan(),
                )
            ],
        )
        ci_op = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="op", fixture="bench", condition=condition_proto(base)
                )
            ],
        )
        plans_op = program.respond(_FixedPlan((Simulation((Op(),)),)), req_op)
        in_b = ci_op.SerializeToString(deterministic=True)
        pl_b = plans_op.SerializeToString(deterministic=True)
        rc, cli_show, stderr = _cli_compile_rust(in_b, pl_b, read_back="show")
        self.assertEqual(rc, 0, stderr)
        self.assertEqual(
            _compile.compile_bytes(
                in_b, pl_b, read_back="show", simulation=_simulation_bytes(in_b)
            ),
            cli_show,
        )
        self.assertEqual(
            compile_rust.compile_bytes(
                in_b, pl_b, read_back="show", simulation=_simulation(in_b)
            ),
            cli_show,
        )
        rc_bad, _, stderr_bad = _cli_compile_rust(in_b, pl_b, read_back="unknown_rb")
        self.assertEqual(rc_bad, 1)
        self.assertIn("unknown read-back source 'unknown_rb'", stderr_bad)
        with self.assertRaisesRegex(
            ValueError, "unknown read-back source 'unknown_rb'"
        ):
            _compile.compile_bytes(
                in_b, pl_b, read_back="unknown_rb", simulation=_simulation_bytes(in_b)
            )
        with self.assertRaisesRegex(
            ProtocolError, "unknown read-back source 'unknown_rb'"
        ):
            compile_rust.compile_bytes(
                in_b, pl_b, read_back="unknown_rb", simulation=_simulation(in_b)
            )

    def test_sky130_noise_lazy_runfiles_matches_cli_byte_for_byte(self) -> None:
        bench = _testbench(_SKY)
        fixture_msg = fixture_proto(bench)
        (base,) = nominal.resolve(_SKY)
        requests = protocol_pb2.Requests(
            views={"bench": fixture_view(fixture_msg, _SKY)},
            requests=[
                protocol_pb2.Request(
                    id="sky_noise",
                    parameters=pack(_params()),
                    fixture="bench",
                    plan=protocol_pb2.Plan(),
                )
            ],
        )
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_SKY.descriptor,
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="sky_noise", fixture="bench", condition=condition_proto(base)
                )
            ],
        )
        plans = program.respond(
            _FixedPlan((Simulation((Noise("out", "VIN", 10.0, 1e6, 10),)),)), requests
        )
        inputs_bytes = compile_inputs.SerializeToString(deterministic=True)
        plans_bytes = plans.SerializeToString(deterministic=True)
        sky_cd_path = found_program(_SKY_CELL_DEVICES)

        rc, cli_bytes, stderr = _cli_compile_rust(
            inputs_bytes, plans_bytes, cell_devices_path=sky_cd_path
        )
        self.assertEqual(rc, 0, stderr)
        self.assertTrue(_compile.needs_cell_devices(plans_bytes))
        self.assertEqual(_compile.pdk_name(inputs_bytes), "sky130A")

        # Lazy runfiles load for sky130A when cell_devices is omitted.
        got_bytes = compile_rust.compile_bytes(inputs_bytes, plans_bytes, pdk=_SKY)
        self.assertEqual(got_bytes, cli_bytes)

        # Direct extension call with cell_devices=None refuses loudly instead of
        # silently omitting noise totals.
        with self.assertRaisesRegex(ValueError, "cell_devices"):
            _compile.compile_bytes(
                inputs_bytes,
                plans_bytes,
                cell_devices=None,
                simulation=_simulation_bytes(inputs_bytes),
            )

    def test_two_stage_search_plan_and_advance_done_match_cli_bytes(self) -> None:
        bench = _testbench(_GF)
        fixture_msg = fixture_proto(bench)
        (base,) = nominal.resolve(_GF)
        view = fixture_view(fixture_msg, _GF)
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="s", fixture="bench", condition=condition_proto(base)
                )
            ],
        )
        inputs_bytes = compile_inputs.SerializeToString(deterministic=True)

        req0 = protocol_pb2.Requests(
            views={"bench": view},
            requests=[
                protocol_pb2.Request(
                    id="s",
                    parameters=pack(_params()),
                    fixture="bench",
                    plan=protocol_pb2.Plan(),
                )
            ],
        )
        plans0 = program.respond(_TwoStageSearch(), req0)
        plans0_bytes = plans0.SerializeToString(deterministic=True)
        rc, cli0, stderr = _cli_compile_rust(inputs_bytes, plans0_bytes)
        self.assertEqual(rc, 0, stderr)
        self.assertEqual(
            _compile.compile_bytes(
                inputs_bytes, plans0_bytes, simulation=_simulation_bytes(inputs_bytes)
            ),
            cli0,
        )

        req1 = protocol_pb2.Requests(
            views={"bench": view},
            requests=[
                protocol_pb2.Request(
                    id="s",
                    parameters=pack(_params()),
                    fixture="bench",
                    advance=protocol_pb2.Advance(
                        state=plans0.responses[0].planned.state,
                        stage=1,
                    ),
                )
            ],
        )
        plans1 = program.respond(_TwoStageSearch(), req1)
        plans1_bytes = plans1.SerializeToString(deterministic=True)
        rc, cli1, stderr = _cli_compile_rust(inputs_bytes, plans1_bytes, subset=True)
        self.assertEqual(rc, 0, stderr)
        self.assertEqual(
            _compile.compile_bytes(
                inputs_bytes,
                plans1_bytes,
                subset=True,
                simulation=_simulation_bytes(inputs_bytes),
            ),
            cli1,
        )

    def test_explicit_cell_devices_forms_match_cli_bytes(self) -> None:
        bench = _testbench(_GF)
        fixture_msg = fixture_proto(bench)
        (base,) = nominal.resolve(_GF)
        requests = protocol_pb2.Requests(
            views={"bench": fixture_view(fixture_msg, _GF)},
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
        inputs_bytes = compile_inputs.SerializeToString(deterministic=True)
        plans_bytes = plans.SerializeToString(deterministic=True)

        core = _GF.device_class("core")
        cell_name = core.descriptor.nmos.cell
        custom_msg = cell_devices_pb2.CellDevices(
            cells=[
                cell_devices_pb2.SubcircuitDevices(
                    cell=cell_name, devices=["m_custom_marker"]
                )
            ]
        )
        custom_bytes = custom_msg.SerializeToString(deterministic=True)
        with tempfile.TemporaryDirectory() as temporary:
            custom_path = Path(temporary, "custom.binpb")
            custom_path.write_bytes(custom_bytes)
            rc, cli_bytes, stderr = _cli_compile_rust(
                inputs_bytes, plans_bytes, cell_devices_path=custom_path
            )
            self.assertEqual(rc, 0, stderr)

            empty_path = Path(temporary, "empty.binpb")
            empty_path.write_bytes(b"")
            rc_e, cli_empty, stderr_e = _cli_compile_rust(
                inputs_bytes, plans_bytes, cell_devices_path=empty_path
            )
            self.assertEqual(rc_e, 0, stderr_e)

            with mock.patch.object(
                runfiles,
                "Create",
                side_effect=AssertionError("explicit cell_devices must skip runfiles"),
            ):
                for label, arg in (
                    ("bytes", custom_bytes),
                    ("Path", custom_path),
                    ("CellDevices", custom_msg),
                    ("Mapping", {cell_name: ("m_custom_marker",)}),
                ):
                    with self.subTest(form=label):
                        got = compile_rust.compile_bytes(
                            inputs_bytes,
                            plans_bytes,
                            cell_devices=arg,
                            simulation=_simulation(inputs_bytes),
                        )
                        self.assertEqual(got, cli_bytes)
                        parsed = protocol_pb2.Responses.FromString(got)
                        self.assertIn(
                            "onoise_total.m.xxm.xm1.m_custom_marker",
                            parsed.responses[0].planned.simulations[0].request.deck,
                        )

                # Explicit empty cell_devices ({} or b"") succeeds without runfiles.
                self.assertEqual(
                    compile_rust.compile_bytes(
                        inputs_bytes,
                        plans_bytes,
                        cell_devices=b"",
                        simulation=_simulation(inputs_bytes),
                    ),
                    cli_empty,
                )
                self.assertEqual(
                    compile_rust.compile_bytes(
                        inputs_bytes,
                        plans_bytes,
                        cell_devices={},
                        simulation=_simulation(inputs_bytes),
                    ),
                    cli_empty,
                )


class CompileExtensionPairingIsolationAndRefusalsTest(unittest.TestCase):
    def test_all_nine_call_id_pairing_refusals_and_subset_parity(self) -> None:
        bench = _testbench(_GF)
        fixture_msg = fixture_proto(bench)
        (base,) = nominal.resolve(_GF)
        call_a = protocol_pb2.CompileCall(
            id="a", fixture="bench", condition=condition_proto(base)
        )
        call_b = protocol_pb2.CompileCall(
            id="b", fixture="bench", condition=condition_proto(base)
        )
        plan_sim = simulation_proto(Simulation((Op(),)))
        done_state = state_proto(NamedValue(name="s", value=1.0))

        def make_inputs(
            calls: list[protocol_pb2.CompileCall],
        ) -> protocol_pb2.CompileInputs:
            return protocol_pb2.CompileInputs(
                pdk=_GF.descriptor, fixtures={"bench": fixture_msg}, calls=calls
            )

        def planned_resp(call_id: str) -> protocol_pb2.Response:
            return protocol_pb2.Response(
                id=call_id, planned=protocol_pb2.Planned(plans=[plan_sim])
            )

        # All 9 pairing refusal cases from compile_test.py / compile_rust_test.py.
        refusal_cases: list[
            tuple[str, protocol_pb2.CompileInputs, protocol_pb2.Responses, bool, str]
        ] = [
            (
                "1_dup_input_id",
                make_inputs([call_a, call_a]),
                protocol_pb2.Responses(responses=[planned_resp("a")]),
                False,
                "duplicate compile input call id 'a'",
            ),
            (
                "2_dup_input_id_subset",
                make_inputs([call_a, call_a]),
                protocol_pb2.Responses(responses=[planned_resp("a")]),
                True,
                "duplicate compile input call id 'a'",
            ),
            (
                "3_dup_response_id",
                make_inputs([call_a]),
                protocol_pb2.Responses(
                    responses=[planned_resp("a"), planned_resp("a")]
                ),
                False,
                "duplicate response id 'a'",
            ),
            (
                "4_dup_response_id_subset",
                make_inputs([call_a, call_b]),
                protocol_pb2.Responses(
                    responses=[planned_resp("a"), planned_resp("a")]
                ),
                True,
                "duplicate response id 'a'",
            ),
            (
                "5_unknown_planned_id",
                make_inputs([call_a]),
                protocol_pb2.Responses(responses=[planned_resp("ghost")]),
                False,
                "no compile input for response id 'ghost'",
            ),
            (
                "6_unknown_done_id_subset",
                make_inputs([call_a]),
                protocol_pb2.Responses(
                    responses=[protocol_pb2.Response(id="ghost", done=done_state)]
                ),
                True,
                "no compile input for response id 'ghost'",
            ),
            (
                "7_unknown_error_id_subset",
                make_inputs([call_a]),
                protocol_pb2.Responses(
                    responses=[protocol_pb2.Response(id="ghost", error="boom")]
                ),
                True,
                "no compile input for response id 'ghost'",
            ),
            (
                "8_unmatched_input_round0",
                make_inputs([call_a, call_b]),
                protocol_pb2.Responses(responses=[planned_resp("a")]),
                False,
                "compile inputs have unmatched call id(s): 'b'",
            ),
            (
                "9_empty_plans_with_inputs_round0",
                make_inputs([call_a]),
                protocol_pb2.Responses(),
                False,
                "compile inputs have unmatched call id(s): 'a'",
            ),
        ]

        for label, ci, pl, subset, expected_msg in refusal_cases:
            with self.subTest(case=label):
                in_b = ci.SerializeToString(deterministic=True)
                pl_b = pl.SerializeToString(deterministic=True)
                rc, _, stderr = _cli_compile_rust(in_b, pl_b, subset=subset)
                self.assertEqual(rc, 1)
                self.assertIn(expected_msg, stderr)

                with self.assertRaises(ValueError) as ext_ctx:
                    _compile.compile_bytes(
                        in_b, pl_b, subset=subset, simulation=_simulation_bytes(in_b)
                    )
                self.assertIn(expected_msg, str(ext_ctx.exception))

                with self.assertRaises(ProtocolError) as wrap_ctx:
                    compile_rust.compile_bytes(
                        in_b, pl_b, subset=subset, simulation=_simulation(in_b)
                    )
                self.assertIn(expected_msg, str(wrap_ctx.exception))

        # subset=True accepts both strict subsets and empty plans, matching CLI.
        ci_ab = make_inputs([call_a, call_b]).SerializeToString(deterministic=True)
        for label, pl in (
            ("subset_one", protocol_pb2.Responses(responses=[planned_resp("b")])),
            ("subset_empty", protocol_pb2.Responses()),
        ):
            with self.subTest(case=label):
                pl_b = pl.SerializeToString(deterministic=True)
                rc, cli_bytes, stderr = _cli_compile_rust(ci_ab, pl_b, subset=True)
                self.assertEqual(rc, 0, stderr)
                self.assertEqual(
                    _compile.compile_bytes(
                        ci_ab, pl_b, subset=True, simulation=_simulation_bytes(ci_ab)
                    ),
                    cli_bytes,
                )
                self.assertEqual(
                    compile_rust.compile_bytes(
                        ci_ab, pl_b, subset=True, simulation=_simulation(ci_ab)
                    ),
                    cli_bytes,
                )

    def test_passthrough_and_per_call_error_isolation_match_cli_bytes(self) -> None:
        bench = _testbench(_GF)
        fixture_msg = fixture_proto(bench)
        (base,) = nominal.resolve(_GF)
        plan_sim = simulation_proto(Simulation((Op(),)))
        done_state = state_proto(NamedValue(name="s", value=1.0))

        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="ok", fixture="bench", condition=condition_proto(base)
                ),
                protocol_pb2.CompileCall(
                    id="done_pass", fixture="bench", condition=condition_proto(base)
                ),
                protocol_pb2.CompileCall(
                    id="err_pass", fixture="bench", condition=condition_proto(base)
                ),
                protocol_pb2.CompileCall(id="no_cond", fixture="bench"),
                protocol_pb2.CompileCall(
                    id="no_fix", fixture="missing", condition=condition_proto(base)
                ),
                protocol_pb2.CompileCall(
                    id="empty_plans", fixture="bench", condition=condition_proto(base)
                ),
                protocol_pb2.CompileCall(
                    id="already_compiled",
                    fixture="bench",
                    condition=condition_proto(base),
                ),
                protocol_pb2.CompileCall(
                    id="bad_outcome", fixture="bench", condition=condition_proto(base)
                ),
            ],
        )
        plans = protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="ok", planned=protocol_pb2.Planned(plans=[plan_sim])
                ),
                protocol_pb2.Response(id="done_pass", done=done_state),
                protocol_pb2.Response(id="err_pass", error="type failed"),
                protocol_pb2.Response(
                    id="no_cond", planned=protocol_pb2.Planned(plans=[plan_sim])
                ),
                protocol_pb2.Response(
                    id="no_fix", planned=protocol_pb2.Planned(plans=[plan_sim])
                ),
                protocol_pb2.Response(id="empty_plans", planned=protocol_pb2.Planned()),
                protocol_pb2.Response(
                    id="already_compiled",
                    planned=protocol_pb2.Planned(
                        plans=[plan_sim],
                        simulations=[protocol_pb2.PlannedSimulation()],
                    ),
                ),
                protocol_pb2.Response(id="bad_outcome"),
            ]
        )
        in_b = compile_inputs.SerializeToString(deterministic=True)
        pl_b = plans.SerializeToString(deterministic=True)
        rc, cli_bytes, stderr = _cli_compile_rust(in_b, pl_b)
        self.assertEqual(rc, 0, stderr)
        self.assertEqual(
            _compile.compile_bytes(in_b, pl_b, simulation=_simulation_bytes(in_b)),
            cli_bytes,
        )
        self.assertEqual(
            compile_rust.compile_bytes(in_b, pl_b, simulation=_simulation(in_b)),
            cli_bytes,
        )

        # Noise plan with no PDK in CompileInputs skips runfiles and isolates
        # "compile inputs name no PDK" in Response.error, matching CLI.
        ci_no_pdk = protocol_pb2.CompileInputs(
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="n", fixture="bench", condition=condition_proto(base)
                )
            ],
        )
        pl_noise = protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="n",
                    planned=protocol_pb2.Planned(
                        plans=[
                            compile_pb2.Simulation(
                                analyses=[
                                    compile_pb2.Analysis(
                                        noise=compile_pb2.Noise(
                                            output="out",
                                            source="VIN",
                                            points_per_decade=10,
                                        )
                                    )
                                ]
                            )
                        ]
                    ),
                )
            ]
        )
        in_no_pdk = ci_no_pdk.SerializeToString(deterministic=True)
        pl_noise_b = pl_noise.SerializeToString(deterministic=True)
        self.assertIsNone(_compile.pdk_name(in_no_pdk))
        rc2, cli_no_pdk, stderr2 = _cli_compile_rust(in_no_pdk, pl_noise_b)
        self.assertEqual(rc2, 0, stderr2)
        with mock.patch.object(
            runfiles,
            "Create",
            side_effect=AssertionError("no PDK must not touch runfiles"),
        ):
            got_no_pdk = compile_rust.compile_bytes(
                in_no_pdk, pl_noise_b, simulation=_simulation(in_no_pdk)
            )
        self.assertEqual(got_no_pdk, cli_no_pdk)
        self.assertIn(
            "compile inputs name no PDK",
            protocol_pb2.Responses.FromString(got_no_pdk).responses[0].error,
        )

    def test_upfront_refusals_for_read_back_and_corrupt_bytes(self) -> None:
        empty = b""
        with self.assertRaises(ValueError):
            _compile.compile_bytes(
                empty, empty, read_back="bogus", simulation=_simulation_bytes(empty)
            )
        with self.assertRaises(ProtocolError):
            compile_rust.compile_bytes(
                empty, empty, read_back="bogus", simulation=_simulation(empty)
            )

        corrupt = b"\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\x01"
        with self.assertRaises(ValueError):
            _compile.compile_bytes(
                corrupt, empty, simulation=_simulation_bytes(corrupt)
            )
        with self.assertRaises(ValueError):
            _compile.compile_bytes(empty, corrupt, simulation=_simulation_bytes(empty))
        with self.assertRaises(ValueError):
            _compile.compile_bytes(
                empty, empty, cell_devices=corrupt, simulation=_simulation_bytes(empty)
            )
        with self.assertRaises(ValueError):
            _compile.needs_cell_devices(corrupt)
        with self.assertRaises(ValueError):
            _compile.pdk_name(corrupt)
        with self.assertRaises(ProtocolError):
            compile_rust.compile_bytes(corrupt, empty, simulation=_simulation(corrupt))
        with self.assertRaises(ProtocolError):
            compile_rust.compile_bytes(empty, corrupt, simulation=_simulation(empty))


if __name__ == "__main__":
    unittest.main()
