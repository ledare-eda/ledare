# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end tests for the standalone Rust deck compiler binary
(`//ledare/toolbox/ngspice/compile:compile_rust`,
proposals/done/measurement_api.md Steps 4f-2 and 5a):

- Replaces `compile_test.py`'s full matrix with whole-result golden assertions
  (recorded once from the Python deck compiler `:compile` at main commit
  80b087723fe6608e6b5b79f70e36e302ab79fc0a) across Op, Dc, Ac, Tran
  (trapezoidal and gear, with and without max_step), Noise, drives (DC, AC,
  pulse, PWL), probes, stress read-back, Monte Carlo mismatch, gradients, and
  two-stage search `plan` -> `advance` -> `done`.
- Replaces `compare_test.py`'s Monte Carlo integration cases (sample-30 over
  seeds 25..32 with 32 draws and negated read-back outputs; sample-1 and
  sample-2 keeping distinct sample ids while sharing one request digest) and
  the two-drive `StressedSession` order fixture, all asserted whole against
  checked-in goldens.
- Explicit `--read-back` upfront refusal (exact stderr, even on sky130A or
  empty plans) and explicit `--cell-devices` file control for Noise totals
  (exact `save` lines and whole golden).
- Passthrough of `done` and `error` outcomes and per-call error isolation in
  clean Rust error words with no Python tracebacks (including missing fixture,
  missing PDK, unexpected `result`/`figure`/`none` outcomes, and multi-sim
  later-simulation failure).
- All 9 call-id pairing refusal cases (exact stderr, verifying no partial
  `--responses` file is left on disk) and `--subset` acceptance against a
  checked-in golden.
- Exact exit code 1 on CLI, protobuf framing, and I/O errors.
"""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

from google.protobuf import text_format

from ledare.circuit import circuit_pb2
from ledare.pdk import cell_devices_pb2, pdk_pb2, simulation_pb2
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
from ledare.spec.measurements import figure_pb2, program, protocol_pb2
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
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
    pack,
    simulation_proto,
    state_proto,
)
from ledare.spec.measurements.roles_pb2 import Net

_GF = pdk_testing.load("gf180mcuD")
_SKY = pdk_testing.load("sky130A")
_COMPILER_RUST = own_path("ledare/toolbox/ngspice/compile/compile_rust")
_GF_CELL_DEVICES = own_path("pdks/gf180mcuD/gf180mcuD_cell_devices.binpb")
_SKY_CELL_DEVICES = own_path("pdks/sky130A/sky130A_cell_devices.binpb")
_TESTDATA_PREFIX = own_path("ledare/spec/measurements/framework/testdata")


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


def _run_compile_rust(
    compile_inputs: protocol_pb2.CompileInputs,
    plans: protocol_pb2.Responses,
    *,
    read_back: str = "show",
    cell_devices: Path | None = None,
    simulation: simulation_pb2.Simulation | None = None,
    subset: bool = False,
) -> subprocess.CompletedProcess[str]:
    binary = found_program(_COMPILER_RUST)
    devices_path = cell_devices or found_program(_GF_CELL_DEVICES)
    with tempfile.TemporaryDirectory() as temporary:
        inputs_path = Path(temporary, "compile_inputs.binpb")
        plans_path = Path(temporary, "plans.binpb")
        out_path = Path(temporary, "responses.binpb")
        simulation_path = Path(temporary, "simulation.binpb")
        inputs_path.write_bytes(compile_inputs.SerializeToString(deterministic=True))
        plans_path.write_bytes(plans.SerializeToString(deterministic=True))
        simulation_path.write_bytes(
            _simulation_of(compile_inputs, simulation).SerializeToString(
                deterministic=True
            )
        )
        argv = [
            str(binary),
            f"--inputs={inputs_path}",
            f"--plans={plans_path}",
            f"--responses={out_path}",
            f"--read-back={read_back}",
            f"--cell-devices={devices_path}",
            f"--simulation={simulation_path}",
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
        else:
            assert not out_path.exists(), (
                f"compile_rust exited {completed.returncode} but left partial {out_path}"
            )
        return completed


def _compile_rust_with_bytes(
    compile_inputs: protocol_pb2.CompileInputs,
    plans: protocol_pb2.Responses,
    *,
    read_back: str = "show",
    cell_devices: Path | None = None,
    simulation: simulation_pb2.Simulation | None = None,
    subset: bool = False,
) -> tuple[bytes, protocol_pb2.Responses]:
    completed = _run_compile_rust(
        compile_inputs,
        plans,
        read_back=read_back,
        cell_devices=cell_devices,
        simulation=simulation,
        subset=subset,
    )
    assert completed.returncode == 0, completed.stderr
    raw = bytes.fromhex(completed.stdout)
    return raw, protocol_pb2.Responses.FromString(raw)


def _compile_rust(
    compile_inputs: protocol_pb2.CompileInputs,
    plans: protocol_pb2.Responses,
    *,
    read_back: str = "show",
    cell_devices: Path | None = None,
    subset: bool = False,
) -> protocol_pb2.Responses:
    _, parsed = _compile_rust_with_bytes(
        compile_inputs,
        plans,
        read_back=read_back,
        cell_devices=cell_devices,
        subset=subset,
    )
    return parsed


def _load_golden(filename: str) -> protocol_pb2.Responses:
    path = found_program(f"{_TESTDATA_PREFIX}/{filename}")
    return text_format.Parse(path.read_text(encoding="utf-8"), protocol_pb2.Responses())


def _minimal_pdk() -> pdk_pb2.Pdk:
    """Synthetic PDK mirroring `compare_test.py::_minimal_pdk` for the ported
    Monte Carlo and two-drive `StressedSession` integration tests."""
    return pdk_pb2.Pdk(
        name="test_pdk",
        device_classes=[
            pdk_pb2.DeviceClass(
                name="core",
                nominal_supply=Quantity(value=1.8, unit="V"),
                nmos=pdk_pb2.MosfetCell(cell="nfet"),
                pmos=pdk_pb2.MosfetCell(cell="pfet"),
            )
        ],
        resistor_classes=[
            pdk_pb2.ResistorClass(
                name="poly",
                cell="res_cell",
                spice=pdk_pb2.SpiceGeometry(width="w", length="l"),
            ),
        ],
        capacitor_classes=[
            pdk_pb2.CapacitorClass(
                name="mim",
                cell="cap_mim",
                spice=pdk_pb2.SpiceGeometry(width="w", length="l"),
            ),
        ],
        source_drain=pdk_pb2.SourceDrain(shared_nm=280, end_nm=265),
    )


def _minimal_simulation(*, mc_session: int = 8) -> simulation_pb2.Simulation:
    """`_minimal_pdk`'s simulator's configuration."""
    return simulation_pb2.Simulation(
        mosfet_form=simulation_pb2.Simulation.SUBCIRCUIT,
        length_unit_m=1e-6,
        corners=[
            simulation_pb2.Corner(
                name="tt",
                passive_corners=[simulation_pb2.PassiveCorner(name="tt")],
            )
        ],
        monte_carlo_session=mc_session,
        mosfet_parameters=["w", "l", "sa", "sb"],
        mismatch_cells=[
            simulation_pb2.MismatchCell(cell="nfet", parameters=["vth0", "u0"]),
            simulation_pb2.MismatchCell(
                cell="cap_mim",
                added=simulation_pb2.AddedMismatch(
                    parameter="c0",
                    area="c_area",
                    parallel="par",
                    coefficient=Quantity(value=1.0, unit="%*um"),
                ),
            ),
        ],
        stress_subcircuits=simulation_pb2.StressSubcircuits(),
    )


def _simulation_of(
    compile_inputs: protocol_pb2.CompileInputs,
    simulation: simulation_pb2.Simulation | None,
) -> simulation_pb2.Simulation:
    """The simulator's configuration that the compiler takes beside
    `compile_inputs`: `simulation` where given, else that of the PDK that
    they name, of the two PDKs' own, else none."""
    if simulation is not None:
        return simulation
    by_name = {pdk.name: pdk for pdk in (_GF, _SKY)}
    named = by_name.get(compile_inputs.pdk.name)
    return (
        pdk_lib.simulation_of(named)
        if named is not None
        else simulation_pb2.Simulation()
    )


def _minimal_condition(
    *, sample: int = 0, mismatch: bool = False
) -> compile_pb2.Condition:
    return compile_pb2.Condition(
        corner="tt",
        passive_corner="tt",
        temperature=Quantity(value=27.0, unit="degC"),
        supply_scale=Quantity(value=1.0, unit="1"),
        supply_class="core",
        sample=sample,
        mismatch=mismatch,
    )


def _minimal_extracted_fixture(
    *, external_spice: str, stress_scale: float
) -> compile_pb2.Fixture:
    dut_ports = [circuit_pb2.Port(name="a"), circuit_pb2.Port(name="y")]
    dut_conns = [
        circuit_pb2.Connection(port="a", net="gnd"),
        circuit_pb2.Connection(port="y", net="gnd"),
    ]
    modules = [
        circuit_pb2.Module(
            name="tb",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=[circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)],
            netlist=circuit_pb2.Netlist(
                instances=[
                    circuit_pb2.Instance(
                        name="DUT", module="dut", connections=dut_conns
                    ),
                ]
            ),
        ),
        circuit_pb2.Module(
            name="dut",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=dut_ports,
            external_spice=circuit_pb2.ExternalSpice(
                subckt="dut", spice=external_spice
            ),
        ),
    ]
    fixture = compile_pb2.Fixture(
        testbench=circuit_pb2.Package(top="tb", modules=modules)
    )
    ann = fixture.annotated.add(module="dut")
    ann.stress_scale = stress_scale
    ann.schematic.CopyFrom(
        circuit_pb2.Package(
            top="dut",
            modules=[
                circuit_pb2.Module(
                    name="dut",
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    ports=dut_ports,
                    netlist=circuit_pb2.Netlist(nets=["a", "y"]),
                )
            ],
        )
    )
    return fixture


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


class CompileRustEndToEndTest(unittest.TestCase):
    def _assert_matches_golden(
        self,
        raw_bytes: bytes,
        compiled: protocol_pb2.Responses,
        golden_filename: str,
    ) -> None:
        expected = _load_golden(golden_filename)
        self.assertEqual(compiled, expected)
        self.assertEqual(raw_bytes, expected.SerializeToString(deterministic=True))

    def test_program_to_compile_rust_produces_expected_planned_simulation(self) -> None:
        """Replaces `compile_test.py::test_program_to_compile_subprocess_matches_direct_planned_bytes`:
        running `amplifier_offset_program` in a subprocess and then
        `:compile_rust` in a second subprocess matches the checked-in whole
        `Responses` golden recorded from Python `:compile` at main commit
        80b087723fe6608e6b5b79f70e36e302ab79fc0a."""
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
        raw_bytes, compiled = _compile_rust_with_bytes(compile_inputs, plans)
        self._assert_matches_golden(
            raw_bytes, compiled, "program_to_compile_golden.txtpb"
        )

    def test_all_analyses_drives_probes_and_conditions_produce_expected_planned_simulations(
        self,
    ) -> None:
        """Replaces `compile_test.py::test_all_analyses_drives_probes_and_conditions_match_direct_bytes`:
        every analysis kind, integration method, drive waveform, probe, stress
        read-back, Monte Carlo sample (all 8 seeds and 15 seams) and gradient
        across all 7 cases / 10 simulations matches the whole checked-in
        `Responses` golden recorded from Python `:compile` at main commit
        80b087723fe6608e6b5b79f70e36e302ab79fc0a."""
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

        view_msg = fixture_view(fixture_msg, _GF)
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
        )
        plans = protocol_pb2.Responses()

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

        raw_bytes, compiled = _compile_rust_with_bytes(compile_inputs, plans)
        self.assertEqual(len(compiled.responses), 7)
        self.assertEqual(
            sum(len(r.planned.simulations) for r in compiled.responses), 10
        )
        self._assert_matches_golden(raw_bytes, compiled, "matrix_golden.txtpb")

    def test_monte_carlo_sample30_window_25_to_32_and_negated_readback(self) -> None:
        """Replaces `ledare/sim/compile/compare_test.py::test_mismatch_dealing_and_session_eval_through_real_worker`
        (line 923): a 2-finger extracted `nfet` fixture at `sample=30` with
        `mc_session=8`, an active estimate, a declined estimate, and
        `stress_scale=1.0` compiles the entire 25..32 seed window (32 draw
        values and all 16 positive/negated stress read-back outputs), matching
        the golden recorded from Python `:compile` at main commit
        80b087723fe6608e6b5b79f70e36e302ab79fc0a."""
        spice = (
            ".subckt dut a y\n"
            "X0 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            "X1 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            ".ends\n"
        )
        fixture = _minimal_extracted_fixture(external_spice=spice, stress_scale=1.0)
        ann = fixture.annotated[0]
        ann.units.units.add(instance="X0", device="M1", index=0, cell="nfet")
        ann.units.units.add(instance="X1", device="M1", index=1, cell="nfet")
        cond = _minimal_condition(sample=30, mismatch=True)
        cond.estimated.add(
            name="est_r", cell="res_cell", parameter="r", parallel="m", scale=3.47e-8
        )
        cond.estimated.add(
            name="est_declined", cell="cap_cell", parameter="c", parallel="m"
        )
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_minimal_pdk(),
            fixtures={"f_mc": fixture},
            calls=[protocol_pb2.CompileCall(id="mc30", fixture="f_mc", condition=cond)],
        )
        plans = protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="mc30",
                    planned=protocol_pb2.Planned(
                        plans=[
                            compile_pb2.Simulation(
                                analyses=[compile_pb2.Analysis(op=compile_pb2.Op())]
                            )
                        ]
                    ),
                )
            ]
        )
        raw_bytes, compiled = _compile_rust_with_bytes(
            compile_inputs, plans, simulation=_minimal_simulation(mc_session=8)
        )
        self._assert_matches_golden(raw_bytes, compiled, "mc_sample30_golden.txtpb")
        (sim,) = compiled.responses[0].planned.simulations
        self.assertEqual(sim.session.seed, 30)
        deck_lines = sim.request.deck.splitlines()
        self.assertEqual(
            [line for line in deck_lines if line.startswith("setseed ")],
            [f"setseed {s}" for s in range(25, 33)],
        )
        self.assertEqual(
            len(
                [
                    line
                    for line in deck_lines
                    if line.startswith("alterparam ledare_mm_")
                ]
            ),
            32,
        )
        self.assertEqual(
            [o.name for o in sim.request.outputs if o.name.startswith("stress_")],
            [
                name
                for s in range(25, 33)
                for name in (f"stress_{s}.show", f"stress_{s}n.show")
            ],
        )

    def test_monte_carlo_sample1_and_sample2_share_request_digest(self) -> None:
        """Replaces `ledare/sim/compile/compare_test.py::test_deck_compile_simulation_parity_and_injected_diffs`
        (line 4995): two Monte Carlo calls (`sample=1` and `sample=2`) in the
        same session window keep their distinct sample ids while producing one
        shared request and digest, matching the golden recorded from Python
        `:compile` at main commit 80b087723fe6608e6b5b79f70e36e302ab79fc0a."""
        pdk = _minimal_pdk()
        pdk.resistor_classes[0].noise.thermal = True
        simulation = _minimal_simulation(mc_session=2)
        simulation.spiceinit.append("set ngbehavior=hs")
        dut_ext_spice = (
            ".subckt dut a y\n"
            "XM1 mid a y y nfet w=1 l=0.28 sa=0.265 sb=0.265\n"
            "XC1 y mid cap_mim w=2 l=2\n"
            "XR1 mid a res_cell w=1 l=2\n"
            ".ends\n"
        )
        dut_schem = circuit_pb2.Package(
            top="dut",
            modules=[
                circuit_pb2.Module(
                    name="dut",
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="y")],
                    netlist=circuit_pb2.Netlist(nets=["a", "y", "mid"]),
                )
            ],
        )
        fixture = compile_pb2.Fixture(
            testbench=circuit_pb2.Package(
                top="tb_000000000000",
                modules=[
                    circuit_pb2.Module(
                        name="tb_000000000000",
                        kind=circuit_pb2.Module.TESTBENCH,
                        ports=[
                            circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)
                        ],
                        netlist=circuit_pb2.Netlist(
                            nets=["gnd", "in", "out"],
                            devices=[
                                circuit_pb2.Device(
                                    name="VIN",
                                    voltage_source=circuit_pb2.VoltageSource(
                                        p="in",
                                        n="gnd",
                                        value=circuit_pb2.SourceValue(
                                            dc=0.6, ac_magnitude=1.0
                                        ),
                                    ),
                                )
                            ],
                            instances=[
                                circuit_pb2.Instance(
                                    name="DUT",
                                    module="dut",
                                    connections=[
                                        circuit_pb2.Connection(port="a", net="in"),
                                        circuit_pb2.Connection(port="y", net="out"),
                                    ],
                                )
                            ],
                        ),
                    ),
                    circuit_pb2.Module(
                        name="dut",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="y")],
                        external_spice=circuit_pb2.ExternalSpice(
                            subckt="dut", spice=dut_ext_spice
                        ),
                    ),
                ],
            ),
            annotated=[
                compile_pb2.Annotated(
                    module="dut",
                    places=compile_pb2.Places(
                        places=[
                            compile_pb2.Place(
                                device="M1",
                                polarity="nmos",
                                instance="XM1",
                                x=Quantity(value=1000.0, unit="nm"),
                                y=Quantity(value=2000.0, unit="nm"),
                            )
                        ]
                    ),
                    units=compile_pb2.Units(
                        units=[
                            compile_pb2.Unit(
                                instance="XM1", device="M1", index=0, cell="nfet"
                            )
                        ]
                    ),
                    stress_scale=0.0,
                    schematic=dut_schem,
                )
            ],
        )
        mc_cond1 = _minimal_condition(sample=1, mismatch=True)
        mc_cond1.estimated.add(
            name="est_r", cell="res_cell", parameter="r0", parallel="par", scale=0.01
        )
        mc_cond2 = compile_pb2.Condition()
        mc_cond2.CopyFrom(mc_cond1)
        mc_cond2.sample = 2
        op_driven = compile_pb2.Simulation(
            analyses=[compile_pb2.Analysis(op=compile_pb2.Op())],
            probes=["DUT.mid"],
            drives=[
                compile_pb2.Drive(
                    source="VIN",
                    value=circuit_pb2.SourceValue(dc=0.9, ac_magnitude=1.0),
                )
            ],
        )
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=pdk,
            fixtures={"f": fixture},
            calls=[
                protocol_pb2.CompileCall(id="mc_s1", fixture="f", condition=mc_cond1),
                protocol_pb2.CompileCall(id="mc_s2", fixture="f", condition=mc_cond2),
            ],
        )
        plans = protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="mc_s1", planned=protocol_pb2.Planned(plans=[op_driven])
                ),
                protocol_pb2.Response(
                    id="mc_s2", planned=protocol_pb2.Planned(plans=[op_driven])
                ),
            ]
        )
        raw_bytes, compiled = _compile_rust_with_bytes(
            compile_inputs, plans, simulation=simulation
        )
        self._assert_matches_golden(
            raw_bytes, compiled, "mc_shared_digest_golden.txtpb"
        )
        (s1,) = compiled.responses[0].planned.simulations
        (s2,) = compiled.responses[1].planned.simulations
        self.assertEqual((s1.session.seed, s2.session.seed), (1, 2))
        self.assertEqual(
            s1.session.digest,
            "06ad761cd1eab0f70b611ac509caa86b890a4200029a48e1896d2a71d1a9129c",
        )
        self.assertEqual(s1.session.digest, s2.session.digest)
        self.assertEqual(s1.request, s2.request)

    def test_two_drive_stage_preserves_both_stressed_session_identities_in_order(
        self,
    ) -> None:
        """Replaces `ledare/sim/compile/compare_test.py::test_circuit_coverage_catches_missing_or_reordered_stressed_session_record`
        (line 3785) at the compiler boundary: two differently driven transient
        simulations on an extracted `dut` produce both `StressedSession`
        records with distinct golden digests in exact order."""
        spice = (
            ".subckt dut a y\n"
            "X0 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            ".ends\n"
        )
        fixture = _minimal_extracted_fixture(external_spice=spice, stress_scale=1.0)
        tb = next(
            m for m in fixture.testbench.modules if m.name == fixture.testbench.top
        )
        tb.netlist.nets.extend(["gnd", "in"])
        tb.netlist.devices.add(
            name="VIN",
            voltage_source=circuit_pb2.VoltageSource(
                p="in", n="gnd", value=circuit_pb2.SourceValue(dc=0.5)
            ),
        )
        tran0 = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1e-9, unit="s"),
                        stop=Quantity(value=1e-8, unit="s"),
                        method=compile_pb2.Tran.TRAPEZOIDAL,
                    )
                )
            ],
            drives=[
                compile_pb2.Drive(source="VIN", value=circuit_pb2.SourceValue(dc=0.2))
            ],
        )
        tran1 = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1e-9, unit="s"),
                        stop=Quantity(value=1e-8, unit="s"),
                        method=compile_pb2.Tran.TRAPEZOIDAL,
                    )
                )
            ],
            drives=[
                compile_pb2.Drive(source="VIN", value=circuit_pb2.SourceValue(dc=0.8))
            ],
        )
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_minimal_pdk(),
            fixtures={"ext": fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id="gradient/0/cases/0",
                    fixture="ext",
                    condition=_minimal_condition(),
                )
            ],
        )
        plans = protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="gradient/0/cases/0",
                    planned=protocol_pb2.Planned(plans=[tran0, tran1]),
                )
            ]
        )
        raw_bytes, compiled = _compile_rust_with_bytes(
            compile_inputs, plans, simulation=_minimal_simulation(mc_session=2)
        )
        self._assert_matches_golden(
            raw_bytes, compiled, "two_drive_stressed_golden.txtpb"
        )
        self.assertEqual(
            [s.stressed.digest for s in compiled.responses[0].planned.simulations],
            [
                "5b82fdcc2ed3098d9315aec49c945871dcc3350f0dd048201c2342c58d3ba8e7",
                "c9ccfe43b3f9af7e874f191e341619f91a68be4e9f37b0bcfb7b25b7739d8935",
            ],
        )


class CompileRustExplicitInputsTest(unittest.TestCase):
    def test_read_back_selection_and_upfront_unknown_refusal(self) -> None:
        expected_unknown = (
            "compile_rust: unknown read-back source 'bogus' (known: 'show')\n"
        )
        empty_inputs = protocol_pb2.CompileInputs()
        empty_plans = protocol_pb2.Responses()
        failed_empty = _run_compile_rust(empty_inputs, empty_plans, read_back="bogus")
        self.assertEqual(failed_empty.returncode, 1)
        self.assertEqual(failed_empty.stderr, expected_unknown)

        bench = _testbench(_SKY)
        (sky_cond,) = nominal.resolve(_SKY)
        sky_fixture = fixture_proto(bench)
        sky_req = protocol_pb2.Requests(
            views={"bench": fixture_view(sky_fixture, _SKY)},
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

        ok = _compile_rust(
            sky_inputs, sky_plans, read_back="show", cell_devices=sky_devices
        )
        self.assertEqual(ok.responses[0].planned.simulations[0].session.read_back, "")

        failed_sky = _run_compile_rust(
            sky_inputs, sky_plans, read_back="bogus", cell_devices=sky_devices
        )
        self.assertEqual(failed_sky.returncode, 1)
        self.assertEqual(failed_sky.stderr, expected_unknown)

    def test_explicit_cell_devices_file_controls_noise_totals(self) -> None:
        bench = _testbench(_GF)
        (base,) = nominal.resolve(_GF)
        fixture_msg = fixture_proto(bench)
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
            raw_bytes, compiled = _compile_rust_with_bytes(
                compile_inputs, plans, cell_devices=custom_path
            )
        expected = _load_golden("explicit_cell_devices_golden.txtpb")
        self.assertEqual(compiled, expected)
        self.assertEqual(raw_bytes, expected.SerializeToString(deterministic=True))
        (sim,) = compiled.responses[0].planned.simulations
        expected_noise_total_line = (
            "save onoise_total_r.xxdiv.rr1 onoise_total_r.xxdiv.rr2 "
            "onoise_total.m.xxm.xm1.m_custom_marker "
            "onoise_total.m.xxm.xm1.m_custom_marker.id "
            "onoise_total.m.xxm.xm1.m_custom_marker.1overf "
            "onoise_total_rr1"
        )
        self.assertEqual(
            [
                line
                for line in sim.request.deck.splitlines()
                if line.startswith("save onoise_total")
            ],
            [expected_noise_total_line, expected_noise_total_line],
        )


class CompileRustIsolationPairingAndExitCodesTest(unittest.TestCase):
    def test_passthrough_and_per_call_error_isolation(self) -> None:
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

        compiled = _compile_rust(compile_inputs, plans)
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
        self.assertEqual(
            by_id["bad_drive"].error,
            "a simulation drives NO_SUCH, which the fixture lacks",
        )
        self.assertNotIn("Traceback", by_id["bad_drive"].error)
        self.assertNotIn(".runfiles/", by_id["bad_drive"].error)
        self.assertEqual(by_id["search_done"].WhichOneof("outcome"), "done")
        self.assertEqual(by_id["search_done"].done, state)

    def test_search_plan_and_advance_done_round_trip(self) -> None:
        bench = _testbench(_GF)
        (base,) = nominal.resolve(_GF)
        search = _TwoStageSearch()
        fixture_msg = fixture_proto(bench)
        view_msg = fixture_view(fixture_msg, _GF)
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
        compiled_plan = _compile_rust(compile_inputs, program.respond(search, plan_req))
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
        compiled_adv = _compile_rust(
            compile_inputs, program.respond(search, adv_req), subset=True
        )
        (second,) = compiled_adv.responses
        self.assertEqual(second.WhichOneof("outcome"), "done")
        self.assertEqual(second.done, state_proto(NamedValue(name="done", value=2.0)))

    def test_malformed_plans_are_refused_per_call_in_clean_rust_words(self) -> None:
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
                "call 'id' has no condition",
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
                "planned response already holds compiled simulations",
            ),
            (
                "unexpected result outcome",
                base_inputs,
                protocol_pb2.Response(id="id", result=pack(_params())),
                "response 'id' has outcome 'result', expected planned, done or error",
            ),
            (
                "unexpected figure outcome",
                base_inputs,
                protocol_pb2.Response(id="id", figure=figure_pb2.Figure()),
                "response 'id' has outcome 'figure', expected planned, done or error",
            ),
            (
                "unset outcome",
                base_inputs,
                protocol_pb2.Response(id="id"),
                "response 'id' has outcome 'none', expected planned, done or error",
            ),
            (
                "missing fixture",
                protocol_pb2.CompileInputs(
                    pdk=_GF.descriptor,
                    fixtures={"bench": fixture_msg},
                    calls=[
                        protocol_pb2.CompileCall(
                            id="id", fixture="missing", condition=condition_proto(base)
                        )
                    ],
                ),
                protocol_pb2.Response(
                    id="id", planned=protocol_pb2.Planned(plans=[valid_plan])
                ),
                "the compile inputs have no fixture 'missing'",
            ),
            (
                "missing pdk on non-noise call",
                protocol_pb2.CompileInputs(
                    fixtures={"bench": fixture_msg},
                    calls=[call_ok],
                ),
                protocol_pb2.Response(
                    id="id", planned=protocol_pb2.Planned(plans=[valid_plan])
                ),
                "compile inputs name no PDK",
            ),
            (
                "later simulation failure isolates whole call",
                base_inputs,
                protocol_pb2.Response(
                    id="id",
                    planned=protocol_pb2.Planned(
                        plans=[
                            valid_plan,
                            simulation_proto(
                                Simulation((Op(),), drives=(drive("NO_SUCH", 1.0),))
                            ),
                        ]
                    ),
                ),
                "a simulation drives NO_SUCH, which the fixture lacks",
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
                "a transient's method 0 is unspecified or unknown",
            ),
        ]
        for label, inputs, resp, expected_exact in cases:
            with self.subTest(case=label):
                out = _compile_rust(inputs, protocol_pb2.Responses(responses=[resp]))
                (got,) = out.responses
                self.assertEqual(got.WhichOneof("outcome"), "error", got)
                self.assertEqual(got.error, expected_exact)
                self.assertNotIn("Traceback", got.error)

    def test_all_nine_call_id_pairing_refusals_and_subset(self) -> None:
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
                "compile inputs have unmatched call id(s): 'b'",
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
        self.assertEqual(len(refused_cases), 9)
        for label, inputs, plans, subset, expected in refused_cases:
            with self.subTest(case=label):
                completed = _run_compile_rust(inputs, plans, subset=subset)
                self.assertEqual(completed.returncode, 1)
                self.assertEqual(completed.stderr, f"compile_rust: {expected}\n")

        subset_inputs = _inputs("a", "b")
        subset_plans = protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="b", planned=protocol_pb2.Planned(plans=[valid_plan])
                )
            ]
        )
        raw_subset, compiled_subset = _compile_rust_with_bytes(
            subset_inputs, subset_plans, subset=True
        )
        expected_subset = _load_golden("subset_golden.txtpb")
        self.assertEqual(len(compiled_subset.responses), 1)
        self.assertEqual(len(compiled_subset.responses[0].planned.simulations), 1)
        self.assertEqual(compiled_subset, expected_subset)
        self.assertEqual(
            raw_subset, expected_subset.SerializeToString(deterministic=True)
        )

    def test_cli_framing_and_io_errors_exit_with_code_one(self) -> None:
        binary = found_program(_COMPILER_RUST)
        gf_cd = found_program(_GF_CELL_DEVICES)
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            empty_in = root / "in.binpb"
            empty_pl = root / "pl.binpb"
            out = root / "out.binpb"
            corrupt = root / "corrupt.binpb"
            out_dir = root / "existing_dir"
            # A simulator's configuration of nothing, as compile inputs
            # without a PDK compile on none of it.
            empty_sim = root / "simulation.binpb"
            empty_in.write_bytes(b"")
            empty_pl.write_bytes(b"")
            empty_sim.write_bytes(b"")
            corrupt.write_bytes(b"\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff")
            out_dir.mkdir()

            base_argv = [
                str(binary),
                f"--inputs={empty_in}",
                f"--plans={empty_pl}",
                f"--responses={out}",
                "--read-back=show",
                f"--simulation={empty_sim}",
                f"--cell-devices={gf_cd}",
            ]

            # Sanity: empty inputs & empty plans succeed with exit 0.
            ok = subprocess.run(base_argv, capture_output=True, text=True, check=False)
            self.assertEqual(ok.returncode, 0, ok.stderr)
            self.assertEqual(out.read_bytes(), b"")

            error_invocations: list[tuple[str, list[str]]] = [
                ("no args", [str(binary)]),
                ("missing --cell-devices", base_argv[:-1]),
                (
                    "missing --simulation",
                    [a for a in base_argv if not a.startswith("--simulation=")],
                ),
                (
                    "missing simulation file",
                    [
                        *base_argv[:-2],
                        f"--simulation={root / 'missing.binpb'}",
                        base_argv[-1],
                    ],
                ),
                (
                    "corrupt simulation framing",
                    [*base_argv[:-2], f"--simulation={corrupt}", base_argv[-1]],
                ),
                ("unknown long option", [*base_argv, "--unknown=1"]),
                ("unknown short option", [*base_argv, "-z"]),
                ("unexpected positional", [*base_argv, "extra"]),
                ("subset with value", [*base_argv, "--subset=1"]),
                ("double dash", [*base_argv, "--"]),
                (
                    "missing inputs file",
                    [
                        str(binary),
                        f"--inputs={root / 'missing.binpb'}",
                        f"--plans={empty_pl}",
                        f"--responses={out}",
                        "--read-back=show",
                        f"--simulation={empty_sim}",
                        f"--simulation={empty_sim}",
                        f"--cell-devices={gf_cd}",
                    ],
                ),
                (
                    "missing plans file",
                    [
                        str(binary),
                        f"--inputs={empty_in}",
                        f"--plans={root / 'missing.binpb'}",
                        f"--responses={out}",
                        "--read-back=show",
                        f"--simulation={empty_sim}",
                        f"--simulation={empty_sim}",
                        f"--cell-devices={gf_cd}",
                    ],
                ),
                (
                    "missing cell-devices file",
                    [
                        str(binary),
                        f"--inputs={empty_in}",
                        f"--plans={empty_pl}",
                        f"--responses={out}",
                        "--read-back=show",
                        f"--simulation={empty_sim}",
                        f"--simulation={empty_sim}",
                        f"--cell-devices={root / 'missing.binpb'}",
                    ],
                ),
                (
                    "corrupt inputs framing",
                    [
                        str(binary),
                        f"--inputs={corrupt}",
                        f"--plans={empty_pl}",
                        f"--responses={out}",
                        "--read-back=show",
                        f"--simulation={empty_sim}",
                        f"--simulation={empty_sim}",
                        f"--cell-devices={gf_cd}",
                    ],
                ),
                (
                    "corrupt plans framing",
                    [
                        str(binary),
                        f"--inputs={empty_in}",
                        f"--plans={corrupt}",
                        f"--responses={out}",
                        "--read-back=show",
                        f"--simulation={empty_sim}",
                        f"--simulation={empty_sim}",
                        f"--cell-devices={gf_cd}",
                    ],
                ),
                (
                    "corrupt cell-devices framing",
                    [
                        str(binary),
                        f"--inputs={empty_in}",
                        f"--plans={empty_pl}",
                        f"--responses={out}",
                        "--read-back=show",
                        f"--simulation={empty_sim}",
                        f"--simulation={empty_sim}",
                        f"--cell-devices={corrupt}",
                    ],
                ),
                (
                    "unwritable responses path (directory)",
                    [
                        str(binary),
                        f"--inputs={empty_in}",
                        f"--plans={empty_pl}",
                        f"--responses={out_dir}",
                        "--read-back=show",
                        f"--simulation={empty_sim}",
                        f"--simulation={empty_sim}",
                        f"--cell-devices={gf_cd}",
                    ],
                ),
            ]
            for label, argv in error_invocations:
                with self.subTest(case=label):
                    res = subprocess.run(
                        argv, capture_output=True, text=True, check=False
                    )
                    self.assertEqual(res.returncode, 1, f"{label}: {res.stderr!r}")
                    self.assertTrue(res.stderr.strip(), f"{label}: empty stderr")


if __name__ == "__main__":
    unittest.main()
