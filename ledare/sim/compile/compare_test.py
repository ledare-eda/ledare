# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests for `ledare/sim/compile/compare.py` covering manifest completeness
and non-empty-artifact refusals, fixture/gradient resolution, complete `Output`
parity, Monte Carlo session seed coverage, and signed-zero stress deduplication."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import cell_devices_pb2, pdk_pb2
from ledare.quantity.quantity import Quantity
from ledare.sim import mismatch as mismatch_lib
from ledare.sim import simulator
from ledare.sim.compile import compare, compare_pb2, compile_pb2
from ledare.spec import preparation_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.protocol import ProtocolError

_COMPARE_MAIN_RLOC = "_main/ledare/sim/compile/compare_main"
_TEST_IDENTITY = "a" * 64


def _compare_main_path() -> Path:
    files = runfiles.Create()
    located = files.Rlocation(_COMPARE_MAIN_RLOC) if files is not None else None
    assert located is not None
    return Path(located)


def _minimal_pdk(*, mc_session: int = 8) -> pdk_pb2.Pdk:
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
        simulation=pdk_pb2.Simulation(
            mosfet_form=pdk_pb2.Simulation.SUBCIRCUIT,
            length_unit_m=1e-6,
            monte_carlo_session=mc_session,
            mosfet_parameters=["w", "l", "sa", "sb"],
            mismatch_cells=[
                pdk_pb2.MismatchCell(cell="nfet", parameters=["vth0", "u0"]),
                pdk_pb2.MismatchCell(
                    cell="cap_mim",
                    added=pdk_pb2.AddedMismatch(
                        parameter="c0",
                        area="c_area",
                        parallel="par",
                        coefficient=Quantity(value=1.0, unit="%*um"),
                    ),
                ),
            ],
            stress_subcircuits=pdk_pb2.StressSubcircuits(),
        ),
    )


def _minimal_condition(
    *,
    sample: int = 0,
    mismatch: bool = False,
    gradient: compile_pb2.Gradient | None = None,
) -> compile_pb2.Condition:
    cond = compile_pb2.Condition(
        corner="tt",
        passive_corner="tt",
        temperature=Quantity(value=27.0, unit="degC"),
        supply_scale=Quantity(value=1.0, unit="1"),
        supply_class="core",
        sample=sample,
        mismatch=mismatch,
    )
    if gradient is not None:
        cond.gradient.CopyFrom(gradient)
    return cond


def _minimal_testbench_fixture(
    *,
    with_places: bool = False,
    places: tuple[compile_pb2.Place, ...] = (),
    external_spice: str | None = None,
    stress_scale: float | None = None,
    with_schematic: bool = True,
) -> compile_pb2.Fixture:
    dut_ports = (
        [
            circuit_pb2.Port(name="a"),
            circuit_pb2.Port(name="y"),
        ]
        if external_spice is not None
        else []
    )
    dut_conns = (
        [
            circuit_pb2.Connection(port="a", net="gnd"),
            circuit_pb2.Connection(port="y", net="gnd"),
        ]
        if external_spice is not None
        else []
    )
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
    ]
    if external_spice is not None:
        modules.append(
            circuit_pb2.Module(
                name="dut",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=dut_ports,
                external_spice=circuit_pb2.ExternalSpice(
                    subckt="dut", spice=external_spice
                ),
            )
        )
    else:
        modules.append(
            circuit_pb2.Module(
                name="dut",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                netlist=circuit_pb2.Netlist(),
            )
        )
    fixture = compile_pb2.Fixture(
        testbench=circuit_pb2.Package(top="tb", modules=modules)
    )
    if (
        with_places
        or stress_scale is not None
        or (external_spice is not None and with_schematic)
    ):
        ann = fixture.annotated.add(module="dut")
        if with_places:
            ann.places.SetInParent()
            ann.places.places.extend(places)
        if stress_scale is not None:
            ann.stress_scale = stress_scale
        if external_spice is not None and with_schematic:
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


def _dummy_simulation() -> compile_pb2.Simulation:
    return compile_pb2.Simulation(analyses=[compile_pb2.Analysis(op=compile_pb2.Op())])


class _RecordingWorker(compare._Worker):
    """Forwards calls to the real Rust `compare_main` worker while recording
    every request sent."""

    def __init__(self, binary: Path) -> None:
        super().__init__(binary)
        self.requests: list[compare_pb2.Request] = []

    def __enter__(self) -> _RecordingWorker:
        return self

    def call(self, request: compare_pb2.Request) -> compare_pb2.Response:
        copied = compare_pb2.Request()
        copied.CopyFrom(request)
        self.requests.append(copied)
        return super().call(request)


class _StubWorker(compare._Worker):
    """In-memory worker stub for asserting failure paths on mismatched Rust
    responses."""

    def __init__(self, response: compare_pb2.Response) -> None:
        self._response = response

    def call(self, request: compare_pb2.Request) -> compare_pb2.Response:
        return self._response

    def close(self) -> None:
        pass


class CompareTest(unittest.TestCase):
    def _write_pool_files(
        self,
        tmp: Path,
        *,
        compile_inputs: protocol_pb2.CompileInputs,
        stages: int = 2,
        type_name: str = "gain",
        search_stages: int | None = None,
        session_estimates: Mapping[str, Sequence[str]] | None = None,
        session_added: Mapping[str, Sequence[str]] | None = None,
        session_mosfets: Mapping[str, int] | None = None,
    ) -> tuple[
        Path,
        Path,
        dict[str, Path],
        dict[tuple[int, str], Path],
        dict[str, Path],
    ]:
        cell_devices_path = tmp / "cell_devices.binpb"
        cell_devices_path.write_bytes(
            cell_devices_pb2.CellDevices().SerializeToString()
        )
        inputs_path = tmp / f"{type_name}_inputs.binpb"
        inputs_path.write_bytes(compile_inputs.SerializeToString())

        search_state = preparation_pb2.WorkflowState(
            type_name="test.SearchState", payload=b"\x08\x01"
        )
        inv_stages = search_stages if search_stages is not None else 1
        has_nominal = any(
            not (c.condition.mismatch and c.condition.sample > 0)
            for c in compile_inputs.calls
        )
        has_mc = any(
            c.condition.mismatch and c.condition.sample > 0
            for c in compile_inputs.calls
        )
        manifest = preparation_pb2.Preparation(
            identity=_TEST_IDENTITY,
            seen_requests=["d" * 64] if has_nominal else [],
            seen_mismatch_requests=["e" * 64] if has_mc else [],
            invocations=[
                preparation_pb2.PreparedInvocation(
                    id=call.id,
                    complete=True,
                    stages=inv_stages,
                    sessions=[
                        preparation_pb2.PreparedSession(
                            digest=(
                                "e" * 64
                                if (
                                    call.condition.mismatch
                                    and call.condition.sample > 0
                                )
                                else "d" * 64
                            ),
                            seed=call.condition.sample,
                            mismatch_models=bool(
                                call.condition.mismatch and call.condition.sample > 0
                            ),
                            estimates=list((session_estimates or {}).get(call.id, ())),
                            added=list((session_added or {}).get(call.id, ())),
                            mosfets=(session_mosfets or {}).get(call.id, 0),
                        )
                    ],
                    **({"state": search_state} if search_stages is not None else {}),
                )
                for call in compile_inputs.calls
            ],
        )
        manifest_path = tmp / "manifest.binpb"
        manifest_path.write_bytes(manifest.SerializeToString())

        plans_by_stage: dict[tuple[int, str], Path] = {}
        for stage in range(stages):
            resps: list[protocol_pb2.Response] = []
            if stage < inv_stages:
                resps = [
                    protocol_pb2.Response(
                        id=call.id,
                        planned=protocol_pb2.Planned(
                            plans=[_dummy_simulation()],
                            **(
                                {"state": search_state}
                                if search_stages is not None
                                else {}
                            ),
                        ),
                    )
                    for call in compile_inputs.calls
                ]
            elif search_stages is not None and stage == inv_stages:
                resps = [
                    protocol_pb2.Response(id=call.id, done=search_state)
                    for call in compile_inputs.calls
                ]
            p = tmp / f"stage_{stage}_{type_name}_plans.binpb"
            p.write_bytes(protocol_pb2.Responses(responses=resps).SerializeToString())
            plans_by_stage[(stage, type_name)] = p

        final_resps: list[protocol_pb2.Response] = []
        if search_stages is not None and inv_stages == stages:
            final_resps = [
                protocol_pb2.Response(id=call.id, done=search_state)
                for call in compile_inputs.calls
            ]
        final_path = tmp / f"final_{type_name}_plans.binpb"
        final_path.write_bytes(
            protocol_pb2.Responses(responses=final_resps).SerializeToString()
        )
        return (
            cell_devices_path,
            manifest_path,
            {type_name: inputs_path},
            plans_by_stage,
            {type_name: final_path},
        )

    def test_refuses_missing_expected_declaration_and_bare_cli(self) -> None:
        # Passing only worker and cell-devices (no --manifest / --stages) fails CLI parsing.
        with self.assertRaises(SystemExit):
            compare.main(
                [
                    "--compare-rust=_main/ledare/sim/compile/compare_main",
                    "--cell-devices=fake",
                ]
            )

        # Passing --stages with neither --expected-type nor --empty-pool is refused.
        with self.assertRaisesRegex(ValueError, "--expected-type.*--empty-pool"):
            compare._validate_expected(
                stages=1,
                expected_types=(),
                empty_pool=False,
                inputs_by_type={},
                plans_by_stage={},
                final_plans_by_type={},
            )

        # --empty-pool combined with --expected-type or files is refused.
        with self.assertRaisesRegex(ValueError, "--empty-pool cannot be combined"):
            compare._validate_expected(
                stages=1,
                expected_types=("gain",),
                empty_pool=True,
                inputs_by_type={},
                plans_by_stage={},
                final_plans_by_type={},
            )
        with self.assertRaisesRegex(ValueError, "--empty-pool cannot be combined"):
            compare._validate_expected(
                stages=1,
                expected_types=(),
                empty_pool=True,
                inputs_by_type={"gain": Path("x")},
                plans_by_stage={},
                final_plans_by_type={},
            )

    def test_refuses_missing_first_input_stage_plan_and_final_plan(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(),
                fixtures={"f0": _minimal_testbench_fixture()},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c0", fixture="f0", condition=_minimal_condition()
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci, stages=2, type_name="gain"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                # Complete manifest passes.
                compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=2,
                    expected_types=("gain",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )

                # Missing first input is refused.
                with self.assertRaisesRegex(ValueError, "missing --inputs.*gain"):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=2,
                        expected_types=("gain",),
                        empty_pool=False,
                        inputs_by_type={},
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

                # Missing stage plan (round 1) is refused.
                incomplete_plans = {k: v for k, v in plans.items() if k != (1, "gain")}
                with self.assertRaisesRegex(ValueError, "missing --plans.*1.*gain"):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=2,
                        expected_types=("gain",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=incomplete_plans,
                        final_plans_by_type=finals,
                    )

                # Missing final plan is refused.
                with self.assertRaisesRegex(ValueError, "missing --final-plans.*gain"):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=2,
                        expected_types=("gain",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type={},
                    )

    def test_refuses_zero_byte_artifacts_for_nonempty_pool(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(),
                fixtures={"f0": _minimal_testbench_fixture()},
                calls=[
                    protocol_pb2.CompileCall(
                        id="s0", fixture="f0", condition=_minimal_condition()
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp,
                compile_inputs=ci,
                stages=2,
                type_name="offset",
                search_stages=2,
            )
            zero_file = tmp / "empty.binpb"
            zero_file.write_bytes(b"")

            with _RecordingWorker(_compare_main_path()) as worker:
                # Real 2-stage search passes.
                compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=2,
                    expected_types=("offset",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )

                # 1. Zero-byte compile inputs AND zero-byte plans fail against
                #    the real pool's manifest.
                with self.assertRaisesRegex(
                    AssertionError, "missing 1 invocation.*from pool manifest"
                ):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type={"offset": zero_file},
                        plans_by_stage={
                            (0, "offset"): zero_file,
                            (1, "offset"): zero_file,
                        },
                        final_plans_by_type={"offset": zero_file},
                    )

                # 2. Zero-byte stage 1 plan fails on a 2-stage search.
                with self.assertRaisesRegex(
                    AssertionError, "missing plan response in round 1"
                ):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage={
                            (0, "offset"): plans[(0, "offset")],
                            (1, "offset"): zero_file,
                        },
                        final_plans_by_type=finals,
                    )

                # 3. Zero-byte final_plans fails on a search that finishes at
                #    round == stages.
                with self.assertRaisesRegex(
                    AssertionError, "missing `done` response in round 2"
                ):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type={"offset": zero_file},
                    )

                # 4. Zero-byte manifest itself fails.
                with self.assertRaisesRegex(ValueError, "empty identity"):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=zero_file,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

                # 5. `--empty-pool` with a non-empty manifest fails.
                with self.assertRaisesRegex(
                    ValueError, "--empty-pool given for non-empty pool manifest"
                ):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=2,
                        expected_types=(),
                        empty_pool=True,
                        inputs_by_type={},
                        plans_by_stage={},
                        final_plans_by_type={},
                    )

    def test_explicit_empty_pool_passes(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            cell_devices = tmp / "cell_devices.binpb"
            cell_devices.write_bytes(cell_devices_pb2.CellDevices().SerializeToString())
            empty_manifest = tmp / "manifest.binpb"
            empty_manifest.write_bytes(
                preparation_pb2.Preparation(identity=_TEST_IDENTITY).SerializeToString()
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=empty_manifest,
                    stages=1,
                    expected_types=(),
                    empty_pool=True,
                    inputs_by_type={},
                    plans_by_stage={},
                    final_plans_by_type={},
                )
                self.assertTrue(
                    any(r.WhichOneof("kind") == "readback" for r in worker.requests)
                )

    def test_gradient_call_missing_fixture_and_missing_places_raise(self) -> None:
        grad = compile_pb2.Gradient(
            polarity="nmos",
            dx=1.0,
            dy=0.0,
            threshold=Quantity(value=10.0, unit="V/m"),
        )
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            # 1. Missing fixture raises ProtocolError (does not resolve to []).
            missing_fixture_ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(),
                calls=[
                    protocol_pb2.CompileCall(
                        id="g0",
                        fixture="nonexistent",
                        condition=_minimal_condition(gradient=grad),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=missing_fixture_ci, stages=1, type_name="offset"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                with self.assertRaisesRegex(ProtocolError, "nonexistent"):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

            # 2. Fixture whose places annotation was removed raises SimulationError.
            no_places_ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(),
                fixtures={"f_no_places": _minimal_testbench_fixture(with_places=False)},
                calls=[
                    protocol_pb2.CompileCall(
                        id="g1",
                        fixture="f_no_places",
                        condition=_minimal_condition(gradient=grad),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=no_places_ci, stages=1, type_name="offset"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                with self.assertRaisesRegex(
                    simulator.SimulationError, "no block in it has the places"
                ):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

            # 3. Fixture with an explicit empty `places` list STILL calls Rust.
            empty_places_ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(),
                fixtures={
                    "f_empty_places": _minimal_testbench_fixture(
                        with_places=True, places=()
                    )
                },
                calls=[
                    protocol_pb2.CompileCall(
                        id="g2",
                        fixture="f_empty_places",
                        condition=_minimal_condition(gradient=grad),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=empty_places_ci, stages=1, type_name="offset"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("offset",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                grad_reqs = [
                    r.gradient_shift
                    for r in worker.requests
                    if r.WhichOneof("kind") == "gradient_shift"
                ]
                self.assertEqual(len(grad_reqs), 1)
                self.assertEqual(len(grad_reqs[0].fingers), 0)

        # 4. Direct `_compare_gradient` with empty places catches Rust mismatch.
        stub = _StubWorker(
            compare_pb2.Response(
                gradient_shift=compare_pb2.GradientShiftResponse(
                    describe="WRONG DESCRIBE"
                )
            )
        )
        with self.assertRaisesRegex(AssertionError, "gradient.describe mismatch"):
            compare._compare_gradient(stub, "empty-places", grad, ())

    def test_readback_catches_plot_prefix_mismatch(self) -> None:
        stub = _StubWorker(
            compare_pb2.Response(
                readback=compare_pb2.ReadbackResponse(
                    tags=["0"],
                    written=[
                        compare_pb2.ReadbackWritten(
                            tag="0",
                            commands=[
                                "set show_exact",
                                "show m : w l sa sb nf delvto mulu0 > @LEDARE_OUTPUT@/stress_0.show",
                            ],
                            outputs=[
                                compare_pb2.ReadbackWritten().outputs.add(
                                    name="stress_0.show",
                                    plot_prefix="operating point",
                                    text=True,
                                )
                            ],
                        )
                    ],
                )
            )
        )
        with self.assertRaisesRegex(AssertionError, "outputs differ"):
            compare._compare_readback(stub, "show", 0, False, "@LEDARE_OUTPUT@")

    def test_monte_carlo_readback_covers_all_session_seeds(self) -> None:
        # With monte_carlo_session=8 and sample=30, the session emits seeds
        # 25..32 (including 31 and 32, beyond sample 30).
        spice = (
            ".subckt dut a y\n"
            "X0 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            ".ends\n"
        )
        fixture = _minimal_testbench_fixture(external_spice=spice, stress_scale=1.0)
        fixture.annotated[0].units.units.add(
            instance="X0", device="M1", index=0, cell="nfet"
        )
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(mc_session=8),
                fixtures={"nominal": fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="mc30",
                        fixture="nominal",
                        condition=_minimal_condition(sample=30, mismatch=True),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci, stages=1, type_name="offset"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("offset",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                readback_pairs = {
                    (r.readback.seed, r.readback.negated)
                    for r in worker.requests
                    if r.WhichOneof("kind") == "readback"
                    and r.readback.source == "show"
                }
                for seed in range(25, 33):
                    self.assertIn((seed, True), readback_pairs)

    def test_stress_dedup_distinguishes_positive_and_negative_zero_scale(self) -> None:
        spice = ".subckt dut a y\nX0 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n.ends\n"
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(),
                fixtures={
                    "pos_zero": _minimal_testbench_fixture(
                        external_spice=spice, stress_scale=0.0
                    ),
                    "neg_zero": _minimal_testbench_fixture(
                        external_spice=spice, stress_scale=-0.0
                    ),
                },
                calls=[
                    protocol_pb2.CompileCall(
                        id="c0", fixture="pos_zero", condition=_minimal_condition()
                    ),
                    protocol_pb2.CompileCall(
                        id="c1", fixture="neg_zero", condition=_minimal_condition()
                    ),
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci, stages=1, type_name="gain"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("gain",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                stress_reqs = [
                    r.stress_module
                    for r in worker.requests
                    if r.WhichOneof("kind") == "stress_module"
                ]
                self.assertEqual(len(stress_reqs), 2)
                bits = {compare._float_bits(r.scale) for r in stress_reqs}
                self.assertEqual(
                    bits, {compare._float_bits(0.0), compare._float_bits(-0.0)}
                )

    def test_mismatch_dealing_and_session_eval_through_real_worker(self) -> None:
        # Extracted block with two fingers of `nfet` plus a declined and an
        # active estimate, exercised across all session seeds 25..32.
        spice = (
            ".subckt dut a y\n"
            "X0 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            "X1 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            ".ends\n"
        )
        fixture = _minimal_testbench_fixture(external_spice=spice, stress_scale=1.0)
        ann = fixture.annotated[0]
        ann.units.units.add(instance="X0", device="M1", index=0, cell="nfet")
        ann.units.units.add(instance="X1", device="M1", index=1, cell="nfet")

        cond = _minimal_condition(sample=30, mismatch=True)
        cond.estimated.add(
            name="est_r",
            cell="res_cell",
            parameter="r",
            parallel="m",
            scale=3.47e-8,
        )
        cond.estimated.add(
            name="est_declined",
            cell="cap_cell",
            parameter="c",
            parallel="m",
        )

        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(mc_session=8),
                fixtures={"f_mc": fixture},
                calls=[
                    protocol_pb2.CompileCall(id="mc30", fixture="f_mc", condition=cond)
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci, stages=1, type_name="offset"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("offset",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                # 2 fingers x 2 parameters = 4 draws per seed x 8 session seeds = 32 draws.
                self.assertEqual(stats.total_draws, 32)
                dealer_reqs = [
                    r.mismatch_dealer
                    for r in worker.requests
                    if r.WhichOneof("kind") == "mismatch_dealer"
                ]
                self.assertEqual(len(dealer_reqs), 1)
                self.assertEqual(len(dealer_reqs[0].calls), 4)
                self.assertEqual(len(dealer_reqs[0].estimates), 2)
                self.assertEqual(len(dealer_reqs[0].units), 2)
                eval_seeds = sorted(
                    r.mismatch_eval.seed
                    for r in worker.requests
                    if r.WhichOneof("kind") == "mismatch_eval"
                )
                self.assertEqual(eval_seeds, list(range(25, 33)))

    def test_mismatch_refuses_uniform_expression_and_value_divergence(self) -> None:
        dealer = compare._RecordingDealer()
        dealer.deal(["DUT/M1#0:vth0"], 3.47e-8)

        # 1. Wrong Dealer::deal expression fails.
        bad_dealer_stub = _StubWorker(
            compare_pb2.Response(
                mismatch_dealer=compare_pb2.MismatchDealerResponse(
                    empty_units_error="a draw needs at least one unit",
                    dealt=[
                        compare_pb2.MismatchDealt(
                            parameter="ledare_mm_0",
                            expression="{ledare_sign*9.99*ledare_mm_0}",
                            units=["DUT/M1#0:vth0"],
                        )
                    ],
                )
            )
        )
        with self.assertRaisesRegex(AssertionError, "expression mismatch"):
            compare._compare_mismatch_dealer(bad_dealer_stub, "ctx", dealer, (), ())

        # 2. 1-ULP wrong BLAKE2b uniform fails bit-exact check.
        py_u = compare._py_uniform(7, "DUT/M1#0:vth0")
        py_v = dealer.draws[0].value(7)
        bad_uniform_stub = _StubWorker(
            compare_pb2.Response(
                mismatch_eval=compare_pb2.MismatchEvalResponse(
                    uniforms=[py_u + 1e-15],
                    values=[py_v],
                )
            )
        )
        with self.assertRaisesRegex(AssertionError, "BLAKE2b uniform bits differ"):
            compare._compare_mismatch_eval(
                bad_uniform_stub,
                "ctx",
                7,
                ["DUT/M1#0:vth0"],
                dealer.draws,
                compare._MismatchStats(),
            )

        # 3. Draw::value diverging beyond 1e-11 rel / 1e-12 abs fails.
        bad_val_stub = _StubWorker(
            compare_pb2.Response(
                mismatch_eval=compare_pb2.MismatchEvalResponse(
                    uniforms=[py_u],
                    values=[py_v + 1e-8],
                )
            )
        )
        with self.assertRaisesRegex(AssertionError, "Draw::value delta"):
            compare._compare_mismatch_eval(
                bad_val_stub,
                "ctx",
                7,
                ["DUT/M1#0:vth0"],
                dealer.draws,
                compare._MismatchStats(),
            )

        # 4. Non-finite Rust values (NaN, +inf, -inf) must fail and never pass
        #    with 0.0 deltas; identical non-finite bits pass only if both match.
        for bad_val in (float("nan"), float("inf"), float("-inf")):
            non_finite_stub = _StubWorker(
                compare_pb2.Response(
                    mismatch_eval=compare_pb2.MismatchEvalResponse(
                        uniforms=[py_u],
                        values=[bad_val],
                    )
                )
            )
            with self.subTest(bad_val=bad_val):
                with self.assertRaisesRegex(
                    AssertionError, "non-finite Draw::value mismatch"
                ):
                    compare._compare_mismatch_eval(
                        non_finite_stub,
                        "ctx",
                        7,
                        ["DUT/M1#0:vth0"],
                        dealer.draws,
                        compare._MismatchStats(),
                    )

        # Direct non-finite pair checks on `_check_mismatch_value`:
        nf_stats = compare._MismatchStats()
        compare._check_mismatch_value(
            "ctx", 7, "ledare_mm_0", ("u",), float("inf"), float("inf"), nf_stats
        )
        self.assertEqual(nf_stats.total_draws, 1)
        self.assertEqual(nf_stats.differing_draws, 0)
        with self.assertRaisesRegex(AssertionError, "non-finite Draw::value mismatch"):
            compare._check_mismatch_value(
                "ctx", 7, "ledare_mm_0", ("u",), float("inf"), float("-inf"), nf_stats
            )
        with self.assertRaisesRegex(AssertionError, "non-finite Draw::value mismatch"):
            compare._check_mismatch_value(
                "ctx", 7, "ledare_mm_0", ("u",), float("nan"), 0.0, nf_stats
            )
        with self.assertRaisesRegex(AssertionError, "Draw::value delta"):
            compare._check_mismatch_value(
                "ctx", 7, "ledare_mm_0", ("u",), 1e308, -1e308, nf_stats
            )

        # 5. Sanity-check mismatch_lib.Draw is exercised cleanly when matching.
        self.assertIsInstance(dealer.draws[0], mismatch_lib.Draw)

    def test_mismatch_compares_dealer_estimates_and_added_sets(self) -> None:
        # Schematic DUT with an `added` mismatch capacitor (`cap_mim`) plus an
        # active resistor estimate (`res_cell`) and a declined estimate: exercises
        # both `Dealer.estimates` and `Dealer.added` through the real Rust worker
        # and verifies exact match against the manifest's `PreparedSession`.
        dut_module = circuit_pb2.Module(
            name="dut",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="y")],
            netlist=circuit_pb2.Netlist(
                nets=["a", "y"],
                devices=[
                    circuit_pb2.Device(
                        name="C1",
                        pdk_capacitor=circuit_pb2.PdkCapacitor(
                            a="a",
                            b="y",
                            cell="cap_mim",
                            width_nm=5000,
                            length_nm=5000,
                            multiplier=2,
                        ),
                    ),
                    circuit_pb2.Device(
                        name="R1",
                        pdk_resistor=circuit_pb2.PdkResistor(
                            a="a",
                            b="y",
                            body="y",
                            cell="res_cell",
                            width_nm=1000,
                            length_nm=5000,
                            multiplier=2,
                        ),
                    ),
                ],
            ),
        )
        tb_module = circuit_pb2.Module(
            name="tb",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=[circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)],
            netlist=circuit_pb2.Netlist(
                nets=["gnd"],
                instances=[
                    circuit_pb2.Instance(
                        name="DUT",
                        module="dut",
                        connections=[
                            circuit_pb2.Connection(port="a", net="gnd"),
                            circuit_pb2.Connection(port="y", net="gnd"),
                        ],
                    )
                ],
            ),
        )
        fixture = compile_pb2.Fixture(
            testbench=circuit_pb2.Package(top="tb", modules=[dut_module, tb_module])
        )
        cond = _minimal_condition(sample=1, mismatch=True)
        cond.estimated.add(
            name="est_r",
            cell="res_cell",
            parameter="r",
            parallel="par",
            scale=3.47e-8,
        )

        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(mc_session=2),
                fixtures={"divider": fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="mc1", fixture="divider", condition=cond
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp,
                compile_inputs=ci,
                stages=1,
                type_name="gain",
                session_estimates={"mc1": ["est_r"]},
                session_added={"mc1": ["cap_mim"]},
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("gain",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                self.assertEqual(stats.total_draws, 4)  # 2 draws x 2 session seeds
                dealer_reqs = [
                    r.mismatch_dealer
                    for r in worker.requests
                    if r.WhichOneof("kind") == "mismatch_dealer"
                ]
                self.assertEqual(len(dealer_reqs), 1)
                self.assertEqual(list(dealer_reqs[0].dealer_estimates), ["est_r"])
                self.assertEqual(list(dealer_reqs[0].dealer_added), ["cap_mim"])

        # Injected bogus / reordered `Dealer.estimates` or `Dealer.added` fails.
        dealer = compare._RecordingDealer()
        dealer.deal(["DUT/R1#0:r"], 3.47e-8)
        dealer.estimates.add("est_b")
        dealer.estimates.add("est_a")
        dealer.added.add("cap_mim")
        base_dealt = [
            compare_pb2.MismatchDealt(
                parameter="ledare_mm_0",
                expression="{ledare_sign*3.47e-08*ledare_mm_0}",
                units=["DUT/R1#0:r"],
            )
        ]

        # Bogus estimate entry fails.
        bogus_est_stub = _StubWorker(
            compare_pb2.Response(
                mismatch_dealer=compare_pb2.MismatchDealerResponse(
                    empty_units_error="a draw needs at least one unit",
                    dealt=base_dealt,
                    dealer_estimates=["est_a", "est_b", "bogus"],
                    dealer_added=["cap_mim"],
                )
            )
        )
        with self.assertRaisesRegex(AssertionError, "Dealer.estimates mismatch"):
            compare._compare_mismatch_dealer(bogus_est_stub, "ctx", dealer, (), ())

        # Unsorted estimate entries fail.
        unsorted_est_stub = _StubWorker(
            compare_pb2.Response(
                mismatch_dealer=compare_pb2.MismatchDealerResponse(
                    empty_units_error="a draw needs at least one unit",
                    dealt=base_dealt,
                    dealer_estimates=["est_b", "est_a"],
                    dealer_added=["cap_mim"],
                )
            )
        )
        with self.assertRaisesRegex(AssertionError, "Dealer.estimates mismatch"):
            compare._compare_mismatch_dealer(unsorted_est_stub, "ctx", dealer, (), ())

        # Bogus added entry fails.
        bogus_added_stub = _StubWorker(
            compare_pb2.Response(
                mismatch_dealer=compare_pb2.MismatchDealerResponse(
                    empty_units_error="a draw needs at least one unit",
                    dealt=base_dealt,
                    dealer_estimates=["est_a", "est_b"],
                    dealer_added=["cap_mim", "bogus_cell"],
                )
            )
        )
        with self.assertRaisesRegex(AssertionError, "Dealer.added mismatch"):
            compare._compare_mismatch_dealer(bogus_added_stub, "ctx", dealer, (), ())

    def test_mismatch_evaluates_all_fixtures_and_restored_resistor_with_declined_estimate(
        self,
    ) -> None:
        spice = (
            ".subckt dut a y\n"
            "X0 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            ".ends\n"
        )
        fixture_a = _minimal_testbench_fixture(external_spice=spice, stress_scale=1.0)
        fixture_a.annotated[0].units.units.add(
            instance="X0", device="M1", index=0, cell="nfet"
        )
        fixture_b = _minimal_testbench_fixture(external_spice=spice, stress_scale=0.5)
        fixture_b.annotated[0].units.units.add(
            instance="X0", device="M1", index=0, cell="nfet"
        )

        # 1. Both non-`f_` (`mirror`) and `f_second` fixtures are evaluated
        #    unconditionally through the real worker (no selector filtering).
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci_two = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(mc_session=2),
                fixtures={"mirror": fixture_a, "f_second": fixture_b},
                calls=[
                    protocol_pb2.CompileCall(
                        id="mc_mirror",
                        fixture="mirror",
                        condition=_minimal_condition(sample=1, mismatch=True),
                    ),
                    protocol_pb2.CompileCall(
                        id="mc_second",
                        fixture="f_second",
                        condition=_minimal_condition(sample=3, mismatch=True),
                    ),
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp,
                compile_inputs=ci_two,
                stages=1,
                type_name="mirror_gain",
                session_mosfets={"mc_mirror": 1, "mc_second": 1},
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("mirror_gain",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                # 2 fixtures x 2 draws/seed x 2 seeds/session = 8 draws.
                self.assertEqual(stats.total_draws, 8)
                dealer_reqs = [
                    r.mismatch_dealer
                    for r in worker.requests
                    if r.WhichOneof("kind") == "mismatch_dealer"
                ]
                self.assertEqual(len(dealer_reqs), 2)
                eval_seeds = sorted(
                    r.mismatch_eval.seed
                    for r in worker.requests
                    if r.WhichOneof("kind") == "mismatch_eval"
                )
                self.assertEqual(eval_seeds, [1, 2, 3, 4])

        # 2. Reviewer's restored-resistor shape (`ppolyf_u` with `restored`
        #    mismatch, which is NOT recorded in `added`) alongside a separately
        #    declined estimate (`res_cell` declined, `mosfets=0`, `added=[]`).
        pdk_restored = _minimal_pdk(mc_session=2)
        pdk_restored.resistor_classes.add(
            name="ppoly_u",
            cell="ppolyf_u",
            spice=pdk_pb2.SpiceGeometry(width="r_w", length="r_l"),
        )
        pdk_restored.simulation.mismatch_cells.add(
            cell="ppolyf_u",
            restored=pdk_pb2.RestoredMismatch(
                parameter="mis_r",
                area=["r_l", "r_w"],
                parallel="par",
                pair_coefficient=Quantity(value=0.021, unit="um"),
            ),
        )

        def _resistor_fixture(*, with_restored: bool) -> compile_pb2.Fixture:
            devices = [
                circuit_pb2.Device(
                    name="R_DECL",
                    pdk_resistor=circuit_pb2.PdkResistor(
                        a="a",
                        b="y",
                        body="y",
                        cell="res_cell",
                        width_nm=1000,
                        length_nm=5000,
                        multiplier=1,
                    ),
                )
            ]
            if with_restored:
                devices.append(
                    circuit_pb2.Device(
                        name="R_REST",
                        pdk_resistor=circuit_pb2.PdkResistor(
                            a="a",
                            b="y",
                            body="y",
                            cell="ppolyf_u",
                            width_nm=1000,
                            length_nm=5000,
                            multiplier=2,
                        ),
                    )
                )
            dut_mod = circuit_pb2.Module(
                name="dut",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="y")],
                netlist=circuit_pb2.Netlist(nets=["a", "y"], devices=devices),
            )
            tb_mod = circuit_pb2.Module(
                name="tb",
                kind=circuit_pb2.Module.TESTBENCH,
                ports=[circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)],
                netlist=circuit_pb2.Netlist(
                    nets=["gnd"],
                    instances=[
                        circuit_pb2.Instance(
                            name="DUT",
                            module="dut",
                            connections=[
                                circuit_pb2.Connection(port="a", net="gnd"),
                                circuit_pb2.Connection(port="y", net="gnd"),
                            ],
                        )
                    ],
                ),
            )
            return compile_pb2.Fixture(
                testbench=circuit_pb2.Package(top="tb", modules=[dut_mod, tb_mod])
            )

        declined_cond = _minimal_condition(sample=1, mismatch=True)
        declined_cond.estimated.add(
            name="est_declined",
            cell="res_cell",
            parameter="r",
            parallel="par",
        )

        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            # 2a. With restored resistor present: Python deals 1 draw/seed;
            #     compare_pool compares every draw (count and values) against Rust.
            ci_restored = protocol_pb2.CompileInputs(
                pdk=pdk_restored,
                fixtures={"restored_dut": _resistor_fixture(with_restored=True)},
                calls=[
                    protocol_pb2.CompileCall(
                        id="mc_restored",
                        fixture="restored_dut",
                        condition=declined_cond,
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp,
                compile_inputs=ci_restored,
                stages=1,
                type_name="res_gain",
                session_estimates={"mc_restored": ["est_declined"]},
                session_added={"mc_restored": []},
                session_mosfets={"mc_restored": 0},
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("res_gain",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                # 1 restored-resistor draw x 2 session seeds = 2 compared draws.
                self.assertEqual(stats.total_draws, 2)
                dealer_reqs = [
                    r.mismatch_dealer
                    for r in worker.requests
                    if r.WhichOneof("kind") == "mismatch_dealer"
                ]
                self.assertEqual(len(dealer_reqs), 1)
                self.assertEqual(len(dealer_reqs[0].calls), 1)
                self.assertEqual(
                    list(dealer_reqs[0].calls[0].units),
                    ["DUT/R_REST#0:mis_r", "DUT/R_REST#1:mis_r"],
                )

            # Returning 0 draws from Rust when Python dealt the restored
            # resistor's draw must fail both dealer and eval count checks.
            restored_dealer = compare._RecordingDealer()
            restored_dealer.deal(["DUT/R_REST#0:mis_r", "DUT/R_REST#1:mis_r"])
            restored_dealer.estimates.add("est_declined")
            zero_dealer_stub = _StubWorker(
                compare_pb2.Response(
                    mismatch_dealer=compare_pb2.MismatchDealerResponse(
                        empty_units_error="a draw needs at least one unit",
                        dealt=[],
                        dealer_estimates=["est_declined"],
                    )
                )
            )
            with self.assertRaisesRegex(AssertionError, "Dealer::deal count mismatch"):
                compare._compare_mismatch_dealer(
                    zero_dealer_stub, "restored", restored_dealer, (), ()
                )
            zero_eval_stub = _StubWorker(
                compare_pb2.Response(
                    mismatch_eval=compare_pb2.MismatchEvalResponse(
                        uniforms=[
                            compare._py_uniform(1, "DUT/R_REST#0:mis_r"),
                            compare._py_uniform(1, "DUT/R_REST#1:mis_r"),
                        ],
                        values=[],
                    )
                )
            )
            with self.assertRaisesRegex(AssertionError, "draw value count mismatch"):
                compare._compare_mismatch_eval(
                    zero_eval_stub,
                    "restored",
                    1,
                    ["DUT/R_REST#0:mis_r", "DUT/R_REST#1:mis_r"],
                    restored_dealer.draws,
                    compare._MismatchStats(),
                )

            # 2b. Without restored resistor (only declined estimate): Python
            #     also deals 0 draws -> passes after evaluating every seed.
            ci_declined_only = protocol_pb2.CompileInputs(
                pdk=pdk_restored,
                fixtures={"declined_only": _resistor_fixture(with_restored=False)},
                calls=[
                    protocol_pb2.CompileCall(
                        id="mc_declined",
                        fixture="declined_only",
                        condition=declined_cond,
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp,
                compile_inputs=ci_declined_only,
                stages=1,
                type_name="res_declined",
                session_estimates={"mc_declined": ["est_declined"]},
                session_added={"mc_declined": []},
                session_mosfets={"mc_declined": 0},
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("res_declined",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                self.assertEqual(stats.total_draws, 0)
                eval_seeds = sorted(
                    r.mismatch_eval.seed
                    for r in worker.requests
                    if r.WhichOneof("kind") == "mismatch_eval"
                )
                self.assertEqual(eval_seeds, [1, 2])

            # 3. End-to-end one-way check: manifest claims a definite draw
            #    source (`mosfets=1`), but the circuit deals 0 draws -> FAILS.
            ci_empty_with_mosfets = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(mc_session=2),
                fixtures={"empty_dut": _minimal_testbench_fixture()},
                calls=[
                    protocol_pb2.CompileCall(
                        id="mc_zero_mosfet",
                        fixture="empty_dut",
                        condition=_minimal_condition(sample=1, mismatch=True),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp,
                compile_inputs=ci_empty_with_mosfets,
                stages=1,
                type_name="empty_mc",
                session_mosfets={"mc_zero_mosfet": 1},
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                with self.assertRaisesRegex(
                    AssertionError, "compared zero draws despite definite draw source"
                ):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("empty_mc",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

    def test_verify_mismatch_coverage_requires_every_pair_and_one_way_active_sources(
        self,
    ) -> None:
        # 1. A required invocation that is never evaluated fails (even when
        #    another invocation in the same pool has draws).
        inv_a = preparation_pb2.PreparedInvocation(
            id="mc_a",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="e" * 64, seed=1, mismatch_models=True, mosfets=1
                )
            ],
        )
        inv_b = preparation_pb2.PreparedInvocation(
            id="mc_b",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="f" * 64, seed=1, mismatch_models=True, mosfets=1
                )
            ],
        )
        with self.assertRaisesRegex(AssertionError, "mc_a.*never dealt or compared"):
            compare._verify_mismatch_coverage(
                {"mc_a": inv_a, "mc_b": inv_b},
                True,
                {"mc_a": {1}, "mc_b": {1}},
                {"mc_a": set(), "mc_b": set()},
                {("mc_b", 1): 4},
                {"mc_b": []},
                {"mc_b": []},
                compare._MismatchStats(total_draws=4),
            )

        # 2. A required (invocation, seed) pair that is never evaluated fails.
        with self.assertRaisesRegex(AssertionError, "mc_b.*missed required seed 2"):
            compare._verify_mismatch_coverage(
                {"mc_b": inv_b},
                True,
                {"mc_b": {1, 2}},
                {"mc_b": set()},
                {("mc_b", 1): 4},
                {"mc_b": []},
                {"mc_b": []},
                compare._MismatchStats(total_draws=4),
            )

        # 3. Active estimate + added varying cell + 0 draws fails.
        active_inv = preparation_pb2.PreparedInvocation(
            id="mc_active",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="e" * 64,
                    seed=1,
                    mismatch_models=True,
                    estimates=["est_active"],
                    added=["cap_mim"],
                )
            ],
        )
        with self.assertRaisesRegex(
            AssertionError, "mc_active.*seed=1 compared zero draws"
        ):
            compare._verify_mismatch_coverage(
                {"mc_active": active_inv},
                True,
                {"mc_active": {1, 2}},
                {"mc_active": set()},
                {("mc_active", 1): 0, ("mc_active", 2): 0},
                {"mc_active": ["est_active"]},
                {"mc_active": ["cap_mim"]},
                compare._MismatchStats(total_draws=0),
            )

        # 4. Active estimate alone (empty `added`) with 0 draws fails.
        active_only_inv = preparation_pb2.PreparedInvocation(
            id="mc_est_only",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="e" * 64,
                    seed=1,
                    mismatch_models=True,
                    estimates=["est_active"],
                )
            ],
        )
        with self.assertRaisesRegex(
            AssertionError, "mc_est_only.*seed=1 compared zero draws"
        ):
            compare._verify_mismatch_coverage(
                {"mc_est_only": active_only_inv},
                True,
                {"mc_est_only": {1}},
                {"mc_est_only": set()},
                {("mc_est_only", 1): 0},
                {"mc_est_only": ["est_active"]},
                {"mc_est_only": []},
                compare._MismatchStats(total_draws=0),
            )

        # 5. Declined estimate + added cell with 0 draws fails.
        declined_plus_added = preparation_pb2.PreparedInvocation(
            id="mc_declined_added",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="e" * 64,
                    seed=1,
                    mismatch_models=True,
                    estimates=["est_declined"],
                    added=["cap_mim"],
                )
            ],
        )
        with self.assertRaisesRegex(
            AssertionError, "mc_declined_added.*compared zero draws"
        ):
            compare._verify_mismatch_coverage(
                {"mc_declined_added": declined_plus_added},
                True,
                {"mc_declined_added": {1}},
                {"mc_declined_added": {"est_declined"}},
                {("mc_declined_added", 1): 0},
                {"mc_declined_added": ["est_declined"]},
                {"mc_declined_added": ["cap_mim"]},
                compare._MismatchStats(total_draws=0),
            )

        # 6. `mosfets > 0` with 0 draws on one required seed fails even when
        #    another invocation and another seed deal draws.
        inv_good = preparation_pb2.PreparedInvocation(
            id="mc_good",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="e" * 64, seed=1, mismatch_models=True, mosfets=2
                )
            ],
        )
        inv_bad = preparation_pb2.PreparedInvocation(
            id="mc_zero_seed",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="f" * 64, seed=1, mismatch_models=True, mosfets=2
                )
            ],
        )
        with self.assertRaisesRegex(
            AssertionError, "mc_zero_seed.*seed=2 compared zero draws"
        ):
            compare._verify_mismatch_coverage(
                {"mc_good": inv_good, "mc_zero_seed": inv_bad},
                True,
                {"mc_good": {1, 2}, "mc_zero_seed": {1, 2}},
                {"mc_good": set(), "mc_zero_seed": set()},
                {
                    ("mc_good", 1): 4,
                    ("mc_good", 2): 4,
                    ("mc_zero_seed", 1): 4,
                    ("mc_zero_seed", 2): 0,
                },
                {"mc_good": [], "mc_zero_seed": []},
                {"mc_good": [], "mc_zero_seed": []},
                compare._MismatchStats(total_draws=12),
            )

        # 7. Invocation with no definite manifest draw source (all estimates
        #    declined, no `added`, `mosfets=0`) passes with 0 draws once every
        #    required (invocation, seed) pair was evaluated.
        declined_only_inv = preparation_pb2.PreparedInvocation(
            id="mc_declined",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="e" * 64,
                    seed=1,
                    mismatch_models=True,
                    estimates=["est_declined"],
                    mosfets=0,
                )
            ],
        )
        compare._verify_mismatch_coverage(
            {"mc_declined": declined_only_inv},
            True,
            {"mc_declined": {1, 2}},
            {"mc_declined": {"est_declined"}},
            {("mc_declined", 1): 0, ("mc_declined", 2): 0},
            {"mc_declined": ["est_declined"]},
            {"mc_declined": []},
            compare._MismatchStats(total_draws=0),
        )

    def test_subcircuits_compares_pre_and_post_layout_fixtures_and_catches_diffs(
        self,
    ) -> None:
        pdk = _minimal_pdk()
        pdk.simulation.mosfet_form = pdk_pb2.Simulation.SUBCIRCUIT
        pdk.simulation.length_unit_m = 1e-6
        pdk.source_drain.CopyFrom(pdk_pb2.SourceDrain(end_nm=440, shared_nm=480))
        schem_dut = circuit_pb2.Module(
            name="inv",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name=n) for n in ("a", "y", "vss")],
            netlist=circuit_pb2.Netlist(
                nets=["a", "y", "vss"],
                devices=[
                    circuit_pb2.Device(
                        name="MN",
                        mosfet=circuit_pb2.Mosfet(
                            d="y",
                            g="a",
                            s="vss",
                            b="vss",
                            cell="nfet",
                            finger_width_nm=420,
                            length_nm=150,
                            fingers=2,
                            multiplier=1,
                        ),
                    )
                ],
            ),
        )
        # Pre-layout fixture: manufacturable schematic DUT inside testbench.
        inv_conns = [
            circuit_pb2.Connection(port=p, net="gnd") for p in ("a", "y", "vss")
        ]
        pre_fixture = compile_pb2.Fixture(
            testbench=circuit_pb2.Package(
                top="tb",
                modules=[
                    circuit_pb2.Module(
                        name="tb",
                        kind=circuit_pb2.Module.TESTBENCH,
                        ports=[
                            circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)
                        ],
                        netlist=circuit_pb2.Netlist(
                            nets=["gnd"],
                            instances=[
                                circuit_pb2.Instance(
                                    name="DUT", module="inv", connections=inv_conns
                                )
                            ],
                        ),
                    ),
                    schem_dut,
                ],
            )
        )
        # Post-layout fixture: external_spice DUT plus annotated.schematic.
        spice = (
            ".subckt dut a y vss\n"
            "X0 y a vss vss nfet w=0.42 l=0.15 sa=0.3 sb=0.44\n"
            ".ends\n"
        )
        post_fixture = _minimal_testbench_fixture(
            external_spice=spice, stress_scale=1.0
        )
        post_fixture.annotated[0].schematic.CopyFrom(
            circuit_pb2.Package(top="inv", modules=[schem_dut])
        )

        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"pre": pre_fixture, "post": post_fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c_pre", fixture="pre", condition=_minimal_condition()
                    ),
                    protocol_pb2.CompileCall(
                        id="c_post", fixture="post", condition=_minimal_condition()
                    ),
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci, stages=1, type_name="gain"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("gain",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                # Byte-compared: schematic:inv + annotated:dut (deduped to 1).
                # Refusal-compared (reported separately): external:dut (1).
                self.assertEqual(stats.subcircuits.fixture_packages, 2)
                self.assertEqual(stats.subcircuits.unique_packages, 1)
                self.assertEqual(stats.subcircuits.refusal_packages, 1)
                self.assertEqual(stats.subcircuits.unique_refusals, 1)
                self.assertGreater(stats.subcircuits.total_bytes, 0)
                subckt_reqs = [
                    r.subcircuits
                    for r in worker.requests
                    if r.WhichOneof("kind") == "subcircuits"
                ]
                self.assertEqual(len(subckt_reqs), 2)
                self.assertEqual(
                    sorted(r.package.modules[0].name for r in subckt_reqs),
                    ["dut", "inv"],
                )

        # Missing byte-compared or refusal-compared fixture must fail coverage
        # verification, and a refusal can never satisfy a byte requirement.
        with self.assertRaisesRegex(
            AssertionError,
            "subcircuits byte coverage mismatch.*gain/post.*annotated:dut",
        ):
            compare._verify_subcircuits_coverage(
                {
                    ("gain", "pre"): {"schematic:inv"},
                    ("gain", "post"): {"annotated:dut"},
                },
                {("gain", "pre"): {"schematic:inv"}},
            )
        with self.assertRaisesRegex(
            AssertionError,
            "subcircuits byte coverage mismatch.*gain/mixed.*schematic:sib",
        ):
            compare._verify_subcircuits_coverage(
                {("gain", "mixed"): {"annotated:dut", "schematic:sib"}},
                {("gain", "mixed"): {"annotated:dut"}},
            )
        with self.assertRaisesRegex(
            AssertionError,
            "subcircuits byte coverage mismatch.*gain/mixed.*schematic:parent_dut",
        ):
            compare._verify_subcircuits_coverage(
                {("gain", "mixed"): {"schematic:parent_dut", "annotated:inv_ext"}},
                {("gain", "mixed"): {"annotated:inv_ext"}},
                {("gain", "mixed"): {"external:inv_ext"}},
                {("gain", "mixed"): {"external:inv_ext", "schematic:parent_dut"}},
            )
        with self.assertRaisesRegex(
            AssertionError,
            "subcircuits refusal coverage mismatch.*gain/post.*external:dut",
        ):
            compare._verify_subcircuits_coverage(
                {("gain", "post"): {"annotated:dut"}},
                {("gain", "post"): {"annotated:dut"}},
                {("gain", "post"): {"external:dut"}},
                {("gain", "post"): set()},
            )

        # Reviewer experiment 1: removing `annotated.schematic` from a
        # post-layout extracted fixture must FAIL naming fixture and instance.
        stripped_post = _minimal_testbench_fixture(
            external_spice=spice, stress_scale=1.0, with_schematic=False
        )
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci_stripped = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"post_stripped": stripped_post},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c_post",
                        fixture="post_stripped",
                        condition=_minimal_condition(),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci_stripped, stages=1, type_name="gain"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                with self.assertRaisesRegex(
                    AssertionError,
                    r"gain/post_stripped.*extracted DUT module 'dut'.*tb\.DUT.*missing annotated\.schematic",
                ):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("gain",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

        # Reviewer experiment 2: a mixed fixture with an extracted DUT AND a
        # schematic sibling compares BOTH per module; a diff on the schematic
        # sibling fails even when the extracted DUT's schematic matches.
        sib_dut = circuit_pb2.Module()
        sib_dut.CopyFrom(schem_dut)
        sib_dut.name = "sib"
        mixed_fixture = _minimal_testbench_fixture(
            external_spice=spice, stress_scale=1.0
        )
        mixed_fixture.testbench.modules.append(sib_dut)
        mixed_fixture.testbench.modules[0].netlist.instances.add(
            name="SIB", module="sib", connections=inv_conns
        )
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci_mixed = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"mixed": mixed_fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c_mixed",
                        fixture="mixed",
                        condition=_minimal_condition(),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci_mixed, stages=1, type_name="gain"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("gain",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                # Byte-compared: annotated:dut + schematic:sib; refusal: external:dut.
                self.assertEqual(stats.subcircuits.fixture_packages, 2)
                self.assertEqual(stats.subcircuits.unique_packages, 2)
                self.assertEqual(stats.subcircuits.refusal_packages, 1)
                self.assertEqual(stats.subcircuits.unique_refusals, 1)
                sent_tops = sorted(
                    r.subcircuits.package.top
                    for r in worker.requests
                    if r.WhichOneof("kind") == "subcircuits"
                )
                self.assertEqual(sent_tops, ["dut", "dut", "sib"])

            class _MutatingSiblingWorker(_RecordingWorker):
                def call(self, request: compare_pb2.Request) -> compare_pb2.Response:
                    resp = super().call(request)
                    if (
                        request.WhichOneof("kind") == "subcircuits"
                        and request.subcircuits.package.top == "sib"
                    ):
                        resp.subcircuits.text = resp.subcircuits.text[:-1] + " "
                    return resp

            with _MutatingSiblingWorker(_compare_main_path()) as mut_worker:
                with self.assertRaisesRegex(
                    AssertionError,
                    r"gain/mixed/schematic:sib: subcircuits SPICE bytes differ",
                ):
                    compare.compare_pool(
                        mut_worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("gain",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

        # Reviewer experiment 3: a schematic parent instantiating an extracted
        # child whose `annotated.schematic` keeps its original source name
        # (`inv` vs `inv_extracted`). Step 4d-2 compares the parent's closure
        # holding the extracted child as the fixture holds it byte for byte
        # (plus `annotated:inv_extracted` and `external:inv_extracted`), and a
        # 1-byte difference on the parent's closure fails.
        pdk_no_stress = pdk_pb2.Pdk()
        pdk_no_stress.CopyFrom(pdk)
        pdk_no_stress.simulation.ClearField("stress_subcircuits")
        ext_child = circuit_pb2.Module(
            name="inv_extracted",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name=n) for n in ("a", "y", "vss")],
            external_spice=circuit_pb2.ExternalSpice(
                subckt="inv_extracted",
                spice=(
                    ".subckt inv_extracted a y vss\n"
                    "X0 y a vss vss nfet w=0.42 l=0.15 sa=0.3 sb=0.44\n"
                    ".ends\n"
                ),
            ),
        )
        parent_dut = circuit_pb2.Module(
            name="parent_dut",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name=n) for n in ("a", "y", "vss")],
            netlist=circuit_pb2.Netlist(
                nets=["a", "y", "vss"],
                instances=[
                    circuit_pb2.Instance(
                        name="XINV",
                        module="inv_extracted",
                        connections=[
                            circuit_pb2.Connection(port="a", net="a"),
                            circuit_pb2.Connection(port="y", net="y"),
                            circuit_pb2.Connection(port="vss", net="vss"),
                        ],
                    )
                ],
            ),
        )
        parent_with_ext_child = compile_pb2.Fixture(
            testbench=circuit_pb2.Package(
                top="tb",
                modules=[
                    circuit_pb2.Module(
                        name="tb",
                        kind=circuit_pb2.Module.TESTBENCH,
                        ports=[
                            circuit_pb2.Port(name="vss", role=circuit_pb2.Port.GROUND)
                        ],
                        netlist=circuit_pb2.Netlist(
                            nets=["a", "y", "vss"],
                            instances=[
                                circuit_pb2.Instance(
                                    name="DUT",
                                    module="parent_dut",
                                    connections=[
                                        circuit_pb2.Connection(port="a", net="a"),
                                        circuit_pb2.Connection(port="y", net="y"),
                                        circuit_pb2.Connection(port="vss", net="vss"),
                                    ],
                                )
                            ],
                        ),
                    ),
                    parent_dut,
                    ext_child,
                ],
            ),
            annotated=[
                compile_pb2.Annotated(
                    module="inv_extracted",
                    schematic=circuit_pb2.Package(top="inv", modules=[schem_dut]),
                )
            ],
        )
        self.assertEqual(
            compare._required_subcircuits(parent_with_ext_child, pdk_no_stress),
            (
                {
                    "schematic:parent_dut",
                    "annotated:inv_extracted",
                    "external:inv_extracted",
                },
                set(),
            ),
        )
        self.assertEqual(
            compare._required_subcircuits(parent_with_ext_child, pdk),
            (
                {"schematic:parent_dut", "annotated:inv_extracted"},
                {"external:inv_extracted"},
            ),
        )
        # On a PDK with `stress_subcircuits`, a mixed closure where an early
        # refusal from the extracted child would hide an uncompared or broken
        # schematic parent MUST fail instead of marking the closure covered.
        broken_parent = circuit_pb2.Module()
        broken_parent.CopyFrom(parent_dut)
        broken_parent.netlist.nets.append("temper")
        broken_closure = circuit_pb2.Package(
            top="parent_dut", modules=[ext_child, broken_parent]
        )
        self.assertIsNone(compare._expected_subcircuit_refusal(broken_closure, pdk))
        with _RecordingWorker(_compare_main_path()) as worker:
            with self.assertRaisesRegex(
                AssertionError,
                r"gain/broken_closure/schematic:parent_dut: unexpected Python "
                r"subcircuits error:.*without a scale",
            ):
                compare._compare_subcircuits(
                    worker,
                    "gain/broken_closure/schematic:parent_dut",
                    broken_closure,
                    pdk,
                    expected_refusal=compare._expected_subcircuit_refusal(
                        broken_closure, pdk
                    ),
                )
        mixed_stress_fixture = compile_pb2.Fixture()
        mixed_stress_fixture.CopyFrom(parent_with_ext_child)
        mixed_stress_fixture.annotated[0].stress_scale = 1.0
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci_mixed_stress = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"mixed_stress": mixed_stress_fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c_ms",
                        fixture="mixed_stress",
                        condition=_minimal_condition(),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci_mixed_stress, stages=1, type_name="gain"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                with self.assertRaisesRegex(
                    AssertionError,
                    r"gain/mixed_stress/schematic:parent_dut: unexpected Python "
                    r"subcircuits error:.*without a scale",
                ):
                    compare.compare_pool(
                        worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("gain",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci_parent_ext = protocol_pb2.CompileInputs(
                pdk=pdk_no_stress,
                fixtures={"parent_with_ext_child": parent_with_ext_child},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c_pe",
                        fixture="parent_with_ext_child",
                        condition=_minimal_condition(),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci_parent_ext, stages=1, type_name="gain"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("gain",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                self.assertEqual(stats.subcircuits.fixture_packages, 3)
                self.assertEqual(stats.subcircuits.unique_packages, 3)
                self.assertGreater(stats.subcircuits.total_bytes, 0)
                sub_reqs = {
                    r.subcircuits.package.top: [
                        m.name for m in r.subcircuits.package.modules
                    ]
                    for r in worker.requests
                    if r.WhichOneof("kind") == "subcircuits"
                }
                self.assertEqual(
                    sub_reqs,
                    {
                        "parent_dut": ["inv_extracted", "parent_dut"],
                        "inv": ["inv"],
                        "inv_extracted": ["inv_extracted"],
                    },
                )

            class _MutatingParentWorker(_RecordingWorker):
                def call(self, request: compare_pb2.Request) -> compare_pb2.Response:
                    resp = super().call(request)
                    if (
                        request.WhichOneof("kind") == "subcircuits"
                        and request.subcircuits.package.top == "parent_dut"
                    ):
                        resp.subcircuits.text = resp.subcircuits.text[:-1] + " "
                    return resp

            with _MutatingParentWorker(_compare_main_path()) as mut_worker:
                with self.assertRaisesRegex(
                    AssertionError,
                    r"gain/parent_with_ext_child/schematic:parent_dut: "
                    r"subcircuits SPICE bytes differ",
                ):
                    compare.compare_pool(
                        mut_worker,
                        cell_devices,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("gain",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

        # Transitive closure (`grandparent_dut -> parent_dut -> inv_extracted`)
        # preserves exact referenced names and compares byte for byte.
        grandparent_dut = circuit_pb2.Module(
            name="grandparent_dut",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name=n) for n in ("a", "y", "vss")],
            netlist=circuit_pb2.Netlist(
                nets=["a", "y", "vss"],
                instances=[
                    circuit_pb2.Instance(
                        name="XP",
                        module="parent_dut",
                        connections=[
                            circuit_pb2.Connection(port="a", net="a"),
                            circuit_pb2.Connection(port="y", net="y"),
                            circuit_pb2.Connection(port="vss", net="vss"),
                        ],
                    )
                ],
            ),
        )
        nested_pkg, nested_has_ext = compare._module_closure(
            grandparent_dut,
            {
                "grandparent_dut": grandparent_dut,
                "parent_dut": parent_dut,
                "inv_extracted": ext_child,
            },
        )
        self.assertTrue(nested_has_ext)
        self.assertEqual(
            [m.name for m in nested_pkg.modules],
            ["inv_extracted", "parent_dut", "grandparent_dut"],
        )
        with _RecordingWorker(_compare_main_path()) as worker:
            outcome, nbytes = compare._compare_subcircuits(
                worker, "gain/nested", nested_pkg, pdk_no_stress
            )
            self.assertEqual(outcome, "bytes")
            self.assertGreater(nbytes, 0)

        # Expected-refusal enforcement: a different refusal (e.g. parse error)
        # or mismatched Rust error or unexpected Python success must all fail.
        ext_only_pkg = circuit_pb2.Package(top="inv_extracted", modules=[ext_child])
        expected_err = compare._expected_subcircuit_refusal(ext_only_pkg, pdk)
        self.assertIsNotNone(expected_err)
        assert expected_err is not None
        with self.assertRaisesRegex(
            AssertionError, "Rust subcircuits refusal mismatch"
        ):
            compare._compare_subcircuits(
                _StubWorker(
                    compare_pb2.Response(
                        subcircuits=compare_pb2.SubcircuitsResponse(
                            error="some other refusal"
                        )
                    )
                ),
                "inv_extracted",
                ext_only_pkg,
                pdk,
                expected_refusal=expected_err,
            )
        with self.assertRaisesRegex(
            AssertionError, "expected subcircuits refusal.*but Python succeeded"
        ):
            compare._compare_subcircuits(
                _StubWorker(
                    compare_pb2.Response(
                        subcircuits=compare_pb2.SubcircuitsResponse(text="x")
                    )
                ),
                "inv",
                circuit_pb2.Package(top="inv", modules=[schem_dut]),
                pdk,
                expected_refusal=expected_err,
            )
        bad_syntax_ext = circuit_pb2.Module()
        bad_syntax_ext.CopyFrom(ext_child)
        bad_syntax_ext.external_spice.spice = (
            ".subckt inv_extracted a y vss\n"
            "X0 y a vss vss nfet w=0.42 l=0.15 $ bad\n"
            ".ends\n"
        )
        bad_syntax_pkg = circuit_pb2.Package(
            top="inv_extracted", modules=[bad_syntax_ext]
        )
        self.assertIsNone(compare._expected_subcircuit_refusal(bad_syntax_pkg, pdk))
        with self.assertRaisesRegex(
            AssertionError, "Python subcircuits refusal mismatch"
        ):
            compare._compare_subcircuits(
                _StubWorker(
                    compare_pb2.Response(
                        subcircuits=compare_pb2.SubcircuitsResponse(error=expected_err)
                    )
                ),
                "inv_extracted",
                bad_syntax_pkg,
                pdk,
                expected_refusal=expected_err,
            )

        # Injected 1-byte difference in Rust subcircuits output must fail.
        pkg = circuit_pb2.Package(top="inv", modules=[schem_dut])
        py_text = compare.spice_writer.subcircuits(pkg, pdk)
        mutated = py_text[:-1] + " "
        stub = _StubWorker(
            compare_pb2.Response(
                subcircuits=compare_pb2.SubcircuitsResponse(text=mutated)
            )
        )
        with self.assertRaisesRegex(AssertionError, "subcircuits SPICE bytes differ"):
            compare._compare_subcircuits(stub, "inv", pkg, pdk)

        # Unexpected Rust error on a valid package must fail.
        err_stub = _StubWorker(
            compare_pb2.Response(
                subcircuits=compare_pb2.SubcircuitsResponse(error="injected failure")
            )
        )
        with self.assertRaisesRegex(
            AssertionError, "unexpected Rust subcircuits error"
        ):
            compare._compare_subcircuits(err_stub, "inv", pkg, pdk)

    def test_module_lines_compares_nominal_gradient_stress_and_catches_diffs(
        self,
    ) -> None:
        pdk = _minimal_pdk()
        spice = (
            ".subckt dut a y\n"
            "X0 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            ".ends\n"
        )
        grad = compile_pb2.Gradient(
            polarity="nmos",
            dx=1.0,
            dy=0.0,
            threshold=Quantity(value=10.0, unit="V/m"),
        )
        ext_place = compile_pb2.Place(
            device="M1",
            polarity="nmos",
            x=Quantity(value=1000.0, unit="nm"),
            y=Quantity(value=0.0, unit="nm"),
            instance="X0",
        )
        ext_fixture = _minimal_testbench_fixture(
            with_places=True,
            places=(ext_place,),
            external_spice=spice,
            stress_scale=0.5,
        )
        # Also a schematic fixture with a real MOSFET + gradient places.
        schem_dut = circuit_pb2.Module(
            name="inv",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name=n) for n in ("a", "y", "vss")],
            netlist=circuit_pb2.Netlist(
                nets=["a", "y", "vss"],
                devices=[
                    circuit_pb2.Device(
                        name="MN",
                        mosfet=circuit_pb2.Mosfet(
                            d="y",
                            g="a",
                            s="vss",
                            b="vss",
                            cell="nfet",
                            finger_width_nm=420,
                            length_nm=150,
                            fingers=1,
                            multiplier=1,
                        ),
                    )
                ],
            ),
        )
        schem_fixture = compile_pb2.Fixture(
            testbench=circuit_pb2.Package(
                top="tb",
                modules=[
                    circuit_pb2.Module(
                        name="tb",
                        kind=circuit_pb2.Module.TESTBENCH,
                        ports=[
                            circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)
                        ],
                        netlist=circuit_pb2.Netlist(
                            nets=["gnd"],
                            instances=[
                                circuit_pb2.Instance(
                                    name="DUT",
                                    module="inv",
                                    connections=[
                                        circuit_pb2.Connection(port=p, net="gnd")
                                        for p in ("a", "y", "vss")
                                    ],
                                )
                            ],
                        ),
                    ),
                    schem_dut,
                ],
            ),
            annotated=[
                compile_pb2.Annotated(
                    module="inv",
                    places=compile_pb2.Places(
                        places=[
                            compile_pb2.Place(
                                device="MN",
                                polarity="nmos",
                                x=Quantity(value=-2000.0, unit="nm"),
                                y=Quantity(value=0.0, unit="nm"),
                            )
                        ]
                    ),
                )
            ],
        )

        # 1. Real worker compares nominal + gradient `module_lines` on both
        #    extracted (with stress_scale=0.5) and schematic fixtures.
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"ext": ext_fixture, "schem": schem_fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c_ext",
                        fixture="ext",
                        condition=_minimal_condition(gradient=grad),
                    ),
                    protocol_pb2.CompileCall(
                        id="c_schem",
                        fixture="schem",
                        condition=_minimal_condition(gradient=grad),
                    ),
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci, stages=1, type_name="offset"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("offset",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                self.assertEqual(stats.module_lines.nominal_modules, 4)
                self.assertEqual(stats.module_lines.gradient_modules, 4)
                self.assertGreater(stats.module_lines.unique_calls, 0)
                self.assertGreater(stats.module_lines.total_bytes, 0)
                ml_reqs = [
                    r.module_lines
                    for r in worker.requests
                    if r.WhichOneof("kind") == "module_lines"
                ]
                self.assertTrue(
                    any(
                        r.module.name == "dut"
                        and r.HasField("gradient")
                        and r.HasField("stress_scale")
                        for r in ml_reqs
                    )
                )
                self.assertTrue(
                    any(
                        r.module.name == "inv" and r.HasField("gradient")
                        for r in ml_reqs
                    )
                )

        # 2. Direct `_compare_module_lines` catches injected line, Stressed
        #    (count, signed-zero, and NaN scale bits), Mosfets, and error diffs.
        ext_mod = ext_fixture.testbench.modules[1]
        ports = {"dut": ["a", "y"]}
        subckts = {"dut": "dut"}
        py_stressed: list[compare.spice_writer.Stressed] = []
        py_counted: dict[str, compare.spice_writer.Mosfets] = {}
        py_lines = compare.spice_writer.module_lines(
            ext_mod,
            pdk,
            ports,
            subckts,
            False,
            stress_scale=0.0,
            stressed=py_stressed,
            counted=py_counted,
        )
        base_resp = compare_pb2.ModuleLinesResponse(
            lines=py_lines,
            stressed=[
                compare_pb2.StressedRecord(
                    module="dut", instances=1, scaled=1, scales=[0.0]
                )
            ],
            has_counted=True,
            mosfet_instances=1,
            mosfet_fingers=1,
        )

        # 2a. 1-byte line diff fails.
        bad_line = compare_pb2.ModuleLinesResponse()
        bad_line.CopyFrom(base_resp)
        bad_line.lines[1] = bad_line.lines[1] + " "
        with self.assertRaisesRegex(AssertionError, "module_lines SPICE bytes differ"):
            compare._compare_module_lines(
                _StubWorker(compare_pb2.Response(module_lines=bad_line)),
                "dut",
                ext_mod,
                pdk,
                ports,
                subckts,
                False,
                stress_scale=0.0,
            )

        # 2b. Stressed count diff fails.
        bad_count = compare_pb2.ModuleLinesResponse()
        bad_count.CopyFrom(base_resp)
        bad_count.stressed[0].scaled = 0
        with self.assertRaisesRegex(AssertionError, "Stressed record mismatch"):
            compare._compare_module_lines(
                _StubWorker(compare_pb2.Response(module_lines=bad_count)),
                "dut",
                ext_mod,
                pdk,
                ports,
                subckts,
                False,
                stress_scale=0.0,
            )

        # 2c. Signed-zero (-0.0 vs 0.0) and non-finite (NaN vs 0.0) scale bits fail.
        for bad_scale in (-0.0, float("nan"), float("inf")):
            bad_bits = compare_pb2.ModuleLinesResponse()
            bad_bits.CopyFrom(base_resp)
            bad_bits.stressed[0].scales[:] = [bad_scale]
            with self.subTest(bad_scale=bad_scale):
                with self.assertRaisesRegex(
                    AssertionError, "Stressed scale bits mismatch"
                ):
                    compare._compare_module_lines(
                        _StubWorker(compare_pb2.Response(module_lines=bad_bits)),
                        "dut",
                        ext_mod,
                        pdk,
                        ports,
                        subckts,
                        False,
                        stress_scale=0.0,
                    )

        # 2d. Mosfets count diff and missing count fail.
        bad_mos = compare_pb2.ModuleLinesResponse()
        bad_mos.CopyFrom(base_resp)
        bad_mos.mosfet_fingers = 0
        with self.assertRaisesRegex(AssertionError, "Mosfets count mismatch"):
            compare._compare_module_lines(
                _StubWorker(compare_pb2.Response(module_lines=bad_mos)),
                "dut",
                ext_mod,
                pdk,
                ports,
                subckts,
                False,
                stress_scale=0.0,
            )
        no_mos = compare_pb2.ModuleLinesResponse()
        no_mos.CopyFrom(base_resp)
        no_mos.has_counted = False
        with self.assertRaisesRegex(AssertionError, "missing Rust Mosfets count"):
            compare._compare_module_lines(
                _StubWorker(compare_pb2.Response(module_lines=no_mos)),
                "dut",
                ext_mod,
                pdk,
                ports,
                subckts,
                False,
                stress_scale=0.0,
            )

        # 2e. Unexpected Rust error fails.
        with self.assertRaisesRegex(
            AssertionError, "unexpected Rust module_lines error"
        ):
            compare._compare_module_lines(
                _StubWorker(
                    compare_pb2.Response(
                        module_lines=compare_pb2.ModuleLinesResponse(
                            error="injected error"
                        )
                    )
                ),
                "dut",
                ext_mod,
                pdk,
                ports,
                subckts,
                False,
                stress_scale=0.0,
            )

        # 3. Reviewer experiment (4d-2 Finding 1): removing the extracted DUT
        #    from `placed_pkg.modules` after placement (on BOTH a real gradient
        #    call and a synthetic probe gradient fixture), or stripping its
        #    finger places, MUST FAIL against the independently derived
        #    gradient inventory.
        real_placed = compare.netlister._placed

        class _PostMapDroppingPackage:
            """Reproduces the reviewer's mutation: returns all modules while
            `grad_ports` and `grad_subckts` are built, then drops the extracted
            DUT module from `.modules` for the comparison loop."""

            def __init__(self, inner: circuit_pb2.Package) -> None:
                self._inner = inner
                self.top = inner.top
                self._reads = 0

            @property
            def modules(self) -> list[circuit_pb2.Module]:
                self._reads += 1
                if self._reads <= 2:
                    return list(self._inner.modules)
                return [m for m in self._inner.modules if m.name != "dut"]

        def _placed_dropping_dut(
            package: circuit_pb2.Package,
            places: Mapping[str, Sequence[compare.gradient_lib.Place]],
        ) -> tuple[object, dict[str, list[compare.gradient_lib.Place]]]:
            placed_pkg, mod_fingers = real_placed(package, places)
            return _PostMapDroppingPackage(placed_pkg), mod_fingers

        def _placed_dropping_fingers(
            package: circuit_pb2.Package,
            places: Mapping[str, Sequence[compare.gradient_lib.Place]],
        ) -> tuple[circuit_pb2.Package, dict[str, list[compare.gradient_lib.Place]]]:
            placed_pkg, mod_fingers = real_placed(package, places)
            mod_fingers.pop("dut", None)
            return placed_pkg, mod_fingers

        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci_grad = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"ext": ext_fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c_ext",
                        fixture="ext",
                        condition=_minimal_condition(gradient=grad),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci_grad, stages=1, type_name="offset"
            )
            with mock.patch.object(
                compare.netlister, "_placed", side_effect=_placed_dropping_dut
            ):
                with _RecordingWorker(_compare_main_path()) as worker:
                    with self.assertRaisesRegex(
                        AssertionError,
                        r"module_lines gradient coverage mismatch.*offset/ext.*missing module.*'dut'",
                    ):
                        compare.compare_pool(
                            worker,
                            cell_devices,
                            manifest_path=manifest,
                            stages=1,
                            expected_types=("offset",),
                            empty_pool=False,
                            inputs_by_type=inputs,
                            plans_by_stage=plans,
                            final_plans_by_type=finals,
                        )
            with mock.patch.object(
                compare.netlister, "_placed", side_effect=_placed_dropping_fingers
            ):
                with _RecordingWorker(_compare_main_path()) as worker:
                    with self.assertRaisesRegex(
                        AssertionError,
                        r"module_lines gradient finger-placement coverage mismatch.*offset/ext.*'dut'.*expected 1.*compared None",
                    ):
                        compare.compare_pool(
                            worker,
                            cell_devices,
                            manifest_path=manifest,
                            stages=1,
                            expected_types=("offset",),
                            empty_pool=False,
                            inputs_by_type=inputs,
                            plans_by_stage=plans,
                            final_plans_by_type=finals,
                        )

        # Synthetic probe gradient coverage: fixture has `places` but no real
        # gradient call, so probes run and removing `dut` must fail too.
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci_probe = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"ext": ext_fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c_nom",
                        fixture="ext",
                        condition=_minimal_condition(),
                    )
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp, compile_inputs=ci_probe, stages=1, type_name="offset"
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cell_devices,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("offset",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                self.assertEqual(stats.module_lines.gradient_modules, 0)
                self.assertEqual(stats.module_lines.probe_modules, 4)
            with mock.patch.object(
                compare.netlister, "_placed", side_effect=_placed_dropping_dut
            ):
                with _RecordingWorker(_compare_main_path()) as worker:
                    with self.assertRaisesRegex(
                        AssertionError,
                        r"module_lines probe coverage mismatch.*offset/ext.*missing module.*'dut'",
                    ):
                        compare.compare_pool(
                            worker,
                            cell_devices,
                            manifest_path=manifest,
                            stages=1,
                            expected_types=("offset",),
                            empty_pool=False,
                            inputs_by_type=inputs,
                            plans_by_stage=plans,
                            final_plans_by_type=finals,
                        )

        # 4. Direct `_verify_module_lines_coverage` checks for nominal,
        #    gradient, and probe inventories.
        grad_req = compare._GradientRequirement(
            modules=frozenset({"tb", "dut"}), finger_counts={"dut": 1}
        )
        with self.assertRaisesRegex(
            AssertionError, "module_lines nominal coverage mismatch.*offset/ext.*dut"
        ):
            compare._verify_module_lines_coverage(
                {("offset", "ext"): {"tb", "dut"}},
                {("offset", "ext"): {"tb"}},
                {},
                {},
            )
        with self.assertRaisesRegex(
            AssertionError, "module_lines gradient coverage mismatch.*offset/ext.*dut"
        ):
            compare._verify_module_lines_coverage(
                {},
                {},
                {("offset", "ext", b"g"): grad_req},
                {("offset", "ext", b"g"): {"tb": None}},
            )
        with self.assertRaisesRegex(
            AssertionError, "module_lines nominal coverage mismatch.*zero modules"
        ):
            compare._verify_module_lines_coverage(
                {("offset", "empty"): set()},
                {("offset", "empty"): set()},
                {},
                {},
            )
        with self.assertRaisesRegex(
            AssertionError,
            "module_lines gradient coverage mismatch.*required module inventory is empty",
        ):
            compare._verify_module_lines_coverage(
                {},
                {},
                {
                    ("offset", "ext", b"g"): compare._GradientRequirement(
                        modules=frozenset(), finger_counts={"dut": 1}
                    )
                },
                {("offset", "ext", b"g"): {}},
            )
        with self.assertRaisesRegex(
            AssertionError,
            "module_lines probe coverage mismatch.*offset/ext.*never compared",
        ):
            compare._verify_module_lines_coverage(
                {},
                {},
                {},
                {},
                {("offset", "ext", 0): grad_req},
                {},
            )


if __name__ == "__main__":
    unittest.main()
