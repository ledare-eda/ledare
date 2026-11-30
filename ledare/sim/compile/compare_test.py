# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests for `ledare/sim/compile/compare.py` covering manifest completeness
and non-empty-artifact refusals, fixture/gradient resolution, complete `Output`
parity, Monte Carlo session seed coverage, and signed-zero stress deduplication."""

from __future__ import annotations

import hashlib
import re
import tempfile
import unittest
from collections.abc import Callable, Mapping, Sequence
from dataclasses import replace
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import cell_devices_pb2, pdk_pb2
from ledare.quantity.quantity import Quantity
from ledare.sim import mismatch as mismatch_lib
from ledare.sim import readback as readback_lib
from ledare.sim import session_pb2, simulator
from ledare.sim.compile import compare, compare_pb2, compile_pb2
from ledare.spec import preparation_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import protocol as protocol_lib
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
            corners=[
                pdk_pb2.Corner(
                    name="tt",
                    passive_corners=[pdk_pb2.PassiveCorner(name="tt")],
                )
            ],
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
        cell_devices: cell_devices_pb2.CellDevices | None = None,
        plans_by_call_stage: Mapping[tuple[str, int], Sequence[compile_pb2.Simulation]]
        | None = None,
    ) -> tuple[
        Path,
        Path,
        dict[str, Path],
        dict[tuple[int, str], Path],
        dict[str, Path],
    ]:
        tmp.mkdir(parents=True, exist_ok=True)
        cell_devices_path = tmp / "cell_devices.binpb"
        cell_devices_path.write_bytes(
            (cell_devices or cell_devices_pb2.CellDevices()).SerializeToString()
        )
        loaded_cd = simulator.load_cell_devices(cell_devices_path)
        read_back_source = readback_lib.named("show")
        inputs_path = tmp / f"{type_name}_inputs.binpb"
        inputs_path.write_bytes(compile_inputs.SerializeToString())

        search_state = preparation_pb2.WorkflowState(
            type_name="test.SearchState", payload=b"\x08\x01"
        )
        inv_stages = search_stages if search_stages is not None else 1
        built_inputs = compare.compile_lib._CompileInputs(compile_inputs)
        invocations: list[preparation_pb2.PreparedInvocation] = []
        seen_nominal: list[str] = []
        seen_mc: list[str] = []
        call_stage_plans: dict[tuple[str, int], list[compile_pb2.Simulation]] = {}
        for call in compile_inputs.calls:
            is_mc = bool(call.condition.mismatch and call.condition.sample > 0)
            fallback_digest = "e" * 64 if is_mc else "d" * 64
            last_sessions: list[preparation_pb2.PreparedSession] = []
            stressed_sessions: list[preparation_pb2.StressedSession] = []
            for stage in range(inv_stages):
                stage_plans = (
                    list(plans_by_call_stage[(call.id, stage)])
                    if plans_by_call_stage is not None
                    and (call.id, stage) in plans_by_call_stage
                    else [_dummy_simulation()]
                )
                call_stage_plans[(call.id, stage)] = stage_plans
                try:
                    cond = built_inputs.condition(call.condition)
                    built = built_inputs.fixture(call.fixture)
                    for plan in stage_plans:
                        planned_sim = protocol_lib.planned(
                            built,
                            cond,
                            protocol_lib.simulation_of(plan),
                            read_back=read_back_source,
                            cell_devices=loaded_cd,
                        )
                        sess = preparation_pb2.PreparedSession()
                        sess.CopyFrom(planned_sim.session)
                        if (
                            session_estimates is not None
                            and call.id in session_estimates
                        ):
                            sess.estimates[:] = list(session_estimates[call.id])
                        if session_added is not None and call.id in session_added:
                            sess.added[:] = list(session_added[call.id])
                        if session_mosfets is not None and call.id in session_mosfets:
                            sess.mosfets = session_mosfets[call.id]
                        if sess.mismatch_models:
                            if sess.digest not in seen_mc:
                                seen_mc.append(sess.digest)
                        else:
                            if sess.digest not in seen_nominal:
                                seen_nominal.append(sess.digest)
                        if stage == inv_stages - 1:
                            last_sessions.append(sess)
                        if planned_sim.HasField("stressed"):
                            st = preparation_pb2.StressedSession()
                            st.CopyFrom(planned_sim.stressed)
                            stressed_sessions.append(st)
                except Exception:
                    if stage == inv_stages - 1:
                        mos = (
                            session_mosfets[call.id]
                            if session_mosfets is not None
                            and call.id in session_mosfets
                            else 0
                        )
                        if is_mc:
                            if fallback_digest not in seen_mc:
                                seen_mc.append(fallback_digest)
                        else:
                            if fallback_digest not in seen_nominal:
                                seen_nominal.append(fallback_digest)
                        last_sessions.append(
                            preparation_pb2.PreparedSession(
                                digest=fallback_digest,
                                seed=call.condition.sample,
                                mismatch_models=is_mc,
                                estimates=list(
                                    (session_estimates or {}).get(call.id, ())
                                ),
                                added=list((session_added or {}).get(call.id, ())),
                                mosfets=mos,
                            )
                        )
            invocations.append(
                preparation_pb2.PreparedInvocation(
                    id=call.id,
                    complete=True,
                    stages=inv_stages,
                    sessions=last_sessions,
                    stressed=stressed_sessions,
                    **({"state": search_state} if search_stages is not None else {}),
                )
            )
        manifest = preparation_pb2.Preparation(
            identity=_TEST_IDENTITY,
            seen_requests=seen_nominal,
            seen_mismatch_requests=seen_mc,
            invocations=invocations,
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
                            plans=call_stage_plans[(call.id, stage)],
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

        def _make_placed_dropping_dut() -> object:
            calls = 0

            def _wrapped(
                package: circuit_pb2.Package,
                places: Mapping[str, Sequence[compare.gradient_lib.Place]],
            ) -> tuple[object, dict[str, list[compare.gradient_lib.Place]]]:
                nonlocal calls
                calls += 1
                placed_pkg, mod_fingers = real_placed(package, places)
                if calls == 1:
                    return _PostMapDroppingPackage(placed_pkg), mod_fingers
                return placed_pkg, mod_fingers

            return _wrapped

        def _make_placed_dropping_fingers() -> object:
            calls = 0

            def _wrapped(
                package: circuit_pb2.Package,
                places: Mapping[str, Sequence[compare.gradient_lib.Place]],
            ) -> tuple[
                circuit_pb2.Package, dict[str, list[compare.gradient_lib.Place]]
            ]:
                nonlocal calls
                calls += 1
                placed_pkg, mod_fingers = real_placed(package, places)
                if calls == 1:
                    mod_fingers.pop("dut", None)
                return placed_pkg, mod_fingers

            return _wrapped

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
                compare.netlister, "_placed", side_effect=_make_placed_dropping_dut()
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
                compare.netlister,
                "_placed",
                side_effect=_make_placed_dropping_fingers(),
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
                compare.netlister, "_placed", side_effect=_make_placed_dropping_dut()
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

    def test_circuit_compares_all_outputs_and_catches_every_diff(self) -> None:
        pdk = _minimal_pdk(mc_session=2)
        cell_devs_proto = cell_devices_pb2.CellDevices(
            cells=[
                cell_devices_pb2.SubcircuitDevices(cell="nfet", devices=["m0"]),
                cell_devices_pb2.SubcircuitDevices(cell="cap_mim", devices=["c0"]),
                cell_devices_pb2.SubcircuitDevices(cell="res_cell", devices=["r0"]),
            ]
        )
        spice = (
            ".subckt dut a y\n"
            "X0 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            "R0 a y 1000\n"
            ".ends\n"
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
        ext_fixture.annotated[0].units.SetInParent()
        ext_fixture.annotated[0].units.units.add(
            instance="X0", device="M1", index=0, cell="nfet"
        )
        # Schematic fixture with added cap_mim + estimated res_cell (placed, no
        # real gradient call -> exercises probe circuit comparison too).
        schem_dut = circuit_pb2.Module(
            name="dut_s",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="y")],
            netlist=circuit_pb2.Netlist(
                nets=["a", "y"],
                devices=[
                    circuit_pb2.Device(
                        name="MN",
                        mosfet=circuit_pb2.Mosfet(
                            d="y",
                            g="a",
                            s="y",
                            b="y",
                            cell="nfet",
                            finger_width_nm=420,
                            length_nm=150,
                            fingers=1,
                            multiplier=1,
                        ),
                    ),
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
                                    module="dut_s",
                                    connections=[
                                        circuit_pb2.Connection(port="a", net="gnd"),
                                        circuit_pb2.Connection(port="y", net="gnd"),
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
                    module="dut_s",
                    places=compile_pb2.Places(
                        places=[
                            compile_pb2.Place(
                                device="MN",
                                polarity="nmos",
                                x=Quantity(value=500.0, unit="nm"),
                                y=Quantity(value=0.0, unit="nm"),
                            )
                        ]
                    ),
                )
            ],
        )
        grad = compile_pb2.Gradient(
            polarity="nmos",
            dx=1.0,
            dy=0.0,
            threshold=Quantity(value=10.0, unit="V/m"),
        )
        mc_cond = _minimal_condition(sample=1, mismatch=True)
        mc_cond.estimated.add(
            name="est_r",
            cell="res_cell",
            parameter="r",
            parallel="par",
            scale=3.47e-8,
        )

        # 1. End-to-end `compare_pool` exercises nominal, gradient, MC +
        #    estimates/added, stress_scales, flattened devices, and probes.
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"ext": ext_fixture, "schem": schem_fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="c_nom", fixture="ext", condition=_minimal_condition()
                    ),
                    protocol_pb2.CompileCall(
                        id="c_grad",
                        fixture="ext",
                        condition=_minimal_condition(gradient=grad),
                    ),
                    protocol_pb2.CompileCall(
                        id="c_mc_ext",
                        fixture="ext",
                        condition=_minimal_condition(sample=1, mismatch=True),
                    ),
                    protocol_pb2.CompileCall(
                        id="c_mc_schem", fixture="schem", condition=mc_cond
                    ),
                ],
            )
            cell_devices, manifest, inputs, plans, finals = self._write_pool_files(
                tmp,
                compile_inputs=ci,
                stages=1,
                type_name="gain",
                session_estimates={"c_mc_schem": ["est_r"]},
                session_added={"c_mc_schem": ["cap_mim"]},
                cell_devices=cell_devs_proto,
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
                self.assertEqual(stats.circuit.planned_simulations, 4)
                self.assertEqual(stats.circuit.mc_calls, 2)
                self.assertEqual(stats.circuit.gradient_calls, 1)
                self.assertEqual(stats.circuit.probe_calls, 2)
                self.assertGreater(stats.circuit.total_bytes, 0)
                self.assertGreater(stats.circuit.total_devices, 0)
                circ_reqs = [
                    r.circuit
                    for r in worker.requests
                    if r.WhichOneof("kind") == "circuit"
                ]
                self.assertEqual(len(circ_reqs), 6)

        # 2. Direct `_compare_circuit` catches an injected difference on EVERY
        #    compared output: SPICE text, Dealer (draws, estimates, added),
        #    Stressed (count, scaled, signed-zero/NaN/inf scale bits), Mosfets
        #    (instances, fingers, missing), flattened devices, and Rust error.
        cd_map = {"nfet": ("m0",), "cap_mim": ("c0",), "res_cell": ("r0",)}
        est_protos = tuple(mc_cond.estimated)
        with _RecordingWorker(_compare_main_path()) as worker:
            compare._compare_circuit(
                worker,
                "schem_mc",
                schem_fixture.testbench,
                pdk,
                with_dealer=True,
                estimated_protos=est_protos,
                with_devices=True,
                cell_devices=cd_map,
            )
            schem_req = worker.requests[-1]
            schem_base = worker.call(schem_req).circuit

            compare._compare_circuit(
                worker,
                "ext_stress",
                ext_fixture.testbench,
                pdk,
                stress_scales={"dut": 0.0},
                with_devices=True,
                cell_devices=cd_map,
            )
            ext_req = worker.requests[-1]
            ext_base = worker.call(ext_req).circuit

        # 2a. 1-byte SPICE text diff & empty text.
        bad_text = compare_pb2.CircuitResponse()
        bad_text.CopyFrom(schem_base)
        bad_text.text = bad_text.text[:-1] + " "
        with self.assertRaisesRegex(AssertionError, "circuit SPICE bytes differ"):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=bad_text)),
                "schem_mc",
                schem_fixture.testbench,
                pdk,
                with_dealer=True,
                estimated_protos=est_protos,
                with_devices=True,
                cell_devices=cd_map,
            )

        # 2b. Dealer.draws count, parameter, and units diffs.
        bad_draw_cnt = compare_pb2.CircuitResponse()
        bad_draw_cnt.CopyFrom(schem_base)
        bad_draw_cnt.draws.pop()
        with self.assertRaisesRegex(AssertionError, "Dealer.draws count mismatch"):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=bad_draw_cnt)),
                "schem_mc",
                schem_fixture.testbench,
                pdk,
                with_dealer=True,
                estimated_protos=est_protos,
                with_devices=True,
                cell_devices=cd_map,
            )
        bad_draw_param = compare_pb2.CircuitResponse()
        bad_draw_param.CopyFrom(schem_base)
        bad_draw_param.draws[0].parameter = "ledare_mm_999"
        with self.assertRaisesRegex(AssertionError, r"Dealer\.draws\[0\] mismatch"):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=bad_draw_param)),
                "schem_mc",
                schem_fixture.testbench,
                pdk,
                with_dealer=True,
                estimated_protos=est_protos,
                with_devices=True,
                cell_devices=cd_map,
            )
        bad_draw_units = compare_pb2.CircuitResponse()
        bad_draw_units.CopyFrom(schem_base)
        bad_draw_units.draws[0].units[0] = "wrong/unit#0:vth0"
        with self.assertRaisesRegex(AssertionError, r"Dealer\.draws\[0\] mismatch"):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=bad_draw_units)),
                "schem_mc",
                schem_fixture.testbench,
                pdk,
                with_dealer=True,
                estimated_protos=est_protos,
                with_devices=True,
                cell_devices=cd_map,
            )

        # 2c. Dealer.estimates and Dealer.added diffs.
        bad_est = compare_pb2.CircuitResponse()
        bad_est.CopyFrom(schem_base)
        bad_est.dealer_estimates.append("bogus_est")
        with self.assertRaisesRegex(AssertionError, "Dealer.estimates mismatch"):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=bad_est)),
                "schem_mc",
                schem_fixture.testbench,
                pdk,
                with_dealer=True,
                estimated_protos=est_protos,
                with_devices=True,
                cell_devices=cd_map,
            )
        bad_add = compare_pb2.CircuitResponse()
        bad_add.CopyFrom(schem_base)
        del bad_add.dealer_added[:]
        with self.assertRaisesRegex(AssertionError, "Dealer.added mismatch"):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=bad_add)),
                "schem_mc",
                schem_fixture.testbench,
                pdk,
                with_dealer=True,
                estimated_protos=est_protos,
                with_devices=True,
                cell_devices=cd_map,
            )

        # 2d. Stressed count, scaled, and signed-zero / NaN / inf scale bits.
        bad_st = compare_pb2.CircuitResponse()
        bad_st.CopyFrom(ext_base)
        bad_st.stressed[0].scaled = 0
        with self.assertRaisesRegex(AssertionError, "Stressed record mismatch"):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=bad_st)),
                "ext_stress",
                ext_fixture.testbench,
                pdk,
                stress_scales={"dut": 0.0},
                with_devices=True,
                cell_devices=cd_map,
            )
        for bad_scale in (-0.0, float("nan"), float("inf")):
            bad_bits = compare_pb2.CircuitResponse()
            bad_bits.CopyFrom(ext_base)
            bad_bits.stressed[0].scales[:] = [bad_scale]
            with self.subTest(bad_scale=bad_scale):
                with self.assertRaisesRegex(
                    AssertionError, "Stressed scale bits mismatch"
                ):
                    compare._compare_circuit(
                        _StubWorker(compare_pb2.Response(circuit=bad_bits)),
                        "ext_stress",
                        ext_fixture.testbench,
                        pdk,
                        stress_scales={"dut": 0.0},
                        with_devices=True,
                        cell_devices=cd_map,
                    )

        # 2e. Mosfets mismatch and missing `has_counted`.
        bad_mos = compare_pb2.CircuitResponse()
        bad_mos.CopyFrom(ext_base)
        bad_mos.mosfet_fingers = 0
        with self.assertRaisesRegex(AssertionError, "circuit Mosfets mismatch"):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=bad_mos)),
                "ext_stress",
                ext_fixture.testbench,
                pdk,
                stress_scales={"dut": 0.0},
                with_devices=True,
                cell_devices=cd_map,
            )
        no_mos = compare_pb2.CircuitResponse()
        no_mos.CopyFrom(ext_base)
        no_mos.has_counted = False
        with self.assertRaisesRegex(
            AssertionError, "circuit Mosfets presence mismatch"
        ):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=no_mos)),
                "ext_stress",
                ext_fixture.testbench,
                pdk,
                stress_scales={"dut": 0.0},
                with_devices=True,
                cell_devices=cd_map,
            )

        # 2f. Flattened noise `devices` diff.
        bad_devs = compare_pb2.CircuitResponse()
        bad_devs.CopyFrom(schem_base)
        bad_devs.devices.pop()
        with self.assertRaisesRegex(
            AssertionError, "circuit flattened devices mismatch"
        ):
            compare._compare_circuit(
                _StubWorker(compare_pb2.Response(circuit=bad_devs)),
                "schem_mc",
                schem_fixture.testbench,
                pdk,
                with_dealer=True,
                estimated_protos=est_protos,
                with_devices=True,
                cell_devices=cd_map,
            )

        # 2g. Unexpected Rust error fails.
        with self.assertRaisesRegex(AssertionError, "unexpected Rust circuit error"):
            compare._compare_circuit(
                _StubWorker(
                    compare_pb2.Response(
                        circuit=compare_pb2.CircuitResponse(error="injected boom")
                    )
                ),
                "ext_stress",
                ext_fixture.testbench,
                pdk,
                stress_scales={"dut": 0.0},
                with_devices=True,
                cell_devices=cd_map,
            )

        # 3. Independent `_verify_circuit_coverage` catches missing/extra
        #    planned simulations, manifest PreparedSession / Mosfets /
        #    StressedSession count, identity, and scale-bit mismatches, and
        #    dropped probe gradient circuits.
        ok_stressed = preparation_pb2.StressedSession(
            digest="d" * 64,
            mosfets=1,
            fingers=1,
            modules=[
                preparation_pb2.StressedModule(
                    module="dut", instances=1, scaled=1, scales=[0.0]
                )
            ],
        )
        ok_record = compare._PlannedCircuitRecord(
            digest="d" * 64,
            mismatch_models=False,
            read_back="",
            mosfets=compare.spice_writer.Mosfets(1, 1),
            dealer_estimates=(),
            dealer_added=(),
            stressed=ok_stressed,
        )
        ok_inv = preparation_pb2.PreparedInvocation(
            id="c1",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="d" * 64, seed=0, mosfets=1, fingers=1
                )
            ],
            stressed=[ok_stressed],
        )
        req_keys = {("c1", 0, 0)}
        compare._verify_circuit_coverage(
            {"c1": ok_inv}, req_keys, {("c1", 0, 0): ok_record}, set(), set()
        )
        with self.assertRaisesRegex(
            AssertionError, "circuit coverage mismatch: missing 1 planned"
        ):
            compare._verify_circuit_coverage({"c1": ok_inv}, req_keys, {}, set(), set())
        with self.assertRaisesRegex(
            AssertionError, "circuit Mosfets mismatch against manifest"
        ):
            bad_mos_inv = preparation_pb2.PreparedInvocation()
            bad_mos_inv.CopyFrom(ok_inv)
            bad_mos_inv.sessions[0].mosfets = 2
            compare._verify_circuit_coverage(
                {"c1": bad_mos_inv}, req_keys, {("c1", 0, 0): ok_record}, set(), set()
            )
        with self.assertRaisesRegex(
            AssertionError, "circuit StressedSession\\[0\\] module mismatch"
        ):
            bad_st_inv = preparation_pb2.PreparedInvocation()
            bad_st_inv.CopyFrom(ok_inv)
            bad_st_inv.stressed[0].modules[0].scales[:] = [-0.0]
            compare._verify_circuit_coverage(
                {"c1": bad_st_inv}, req_keys, {("c1", 0, 0): ok_record}, set(), set()
            )
        with self.assertRaisesRegex(AssertionError, "circuit probe coverage mismatch"):
            compare._verify_circuit_coverage(
                {"c1": ok_inv},
                req_keys,
                {("c1", 0, 0): ok_record},
                {("gain", "ext", 0)},
                set(),
            )
        # A nominal session (no mismatch models) whose manifest records
        # estimates or added cells that its compared circuit doesn't deal.
        for field, pattern in (
            ("estimates", "circuit Dealer.estimates mismatch against manifest"),
            ("added", "circuit Dealer.added mismatch against manifest"),
        ):
            with self.subTest(field=field):
                bogus_inv = preparation_pb2.PreparedInvocation()
                bogus_inv.CopyFrom(ok_inv)
                getattr(bogus_inv.sessions[0], field).append("bogus")
                with self.assertRaisesRegex(AssertionError, pattern):
                    compare._verify_circuit_coverage(
                        {"c1": bogus_inv},
                        req_keys,
                        {("c1", 0, 0): ok_record},
                        set(),
                        set(),
                    )

    def test_circuit_compares_driven_and_source_zeroed_plans_and_noise_devices(
        self,
    ) -> None:
        """Verifies P1: `compare_pool` compares per planned simulation on the
        exact `netlister.circuit` inputs prepared by Python's `protocol.planned`:
        source-zeroed `_structure` packages for shareable Op/Ac plans, driven
        packages for plans with `drives` across all stages, and `with_devices`
        enabled only for Noise analyses."""
        pdk = _minimal_pdk(mc_session=2)
        pdk.simulation.ClearField("stress_subcircuits")
        pdk.resistor_classes[0].noise.thermal = True

        dut_mod = circuit_pb2.Module(
            name="dut",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="y")],
            netlist=circuit_pb2.Netlist(
                nets=["a", "y"],
                devices=[
                    circuit_pb2.Device(
                        name="M1",
                        mosfet=circuit_pb2.Mosfet(
                            polarity=circuit_pb2.NMOS,
                            device_class="core",
                            cell="nfet",
                            d="y",
                            g="a",
                            s="y",
                            b="y",
                            finger_width_nm=1000,
                            length_nm=280,
                            fingers=1,
                            multiplier=1,
                        ),
                    )
                ],
            ),
        )
        tb_mod = circuit_pb2.Module(
            name="tb_orig00000000",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=[circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)],
            netlist=circuit_pb2.Netlist(
                nets=["gnd", "in", "out"],
                devices=[
                    circuit_pb2.Device(
                        name="VIN",
                        voltage_source=circuit_pb2.VoltageSource(
                            p="in",
                            n="gnd",
                            value=circuit_pb2.SourceValue(dc=0.75, ac_magnitude=1.0),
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
        )
        fixture = compile_pb2.Fixture(
            testbench=circuit_pb2.Package(
                top="tb_orig00000000", modules=[dut_mod, tb_mod]
            )
        )
        cd = cell_devices_pb2.CellDevices(
            cells=[
                cell_devices_pb2.SubcircuitDevices(cell="nfet", devices=["m.xnfet.m0"])
            ]
        )

        # Compute exact expected top names produced by Python's deck compiler:
        # 1) source-zeroed `_structure` package for an Op plan;
        # 2) driven package for stage 1's Tran plan (DC=0.60 V).
        built_ref = protocol_lib.fixture_of(fixture, pdk)
        zeroed_top = simulator._structure(built_ref.testbench).top
        self.assertNotEqual(zeroed_top, fixture.testbench.top)

        op_plan = compile_pb2.Simulation(
            analyses=[compile_pb2.Analysis(op=compile_pb2.Op())]
        )
        noise_plan = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    noise=compile_pb2.Noise(
                        output="out",
                        source="VIN",
                        start=Quantity(value=10.0, unit="Hz"),
                        stop=Quantity(value=1e6, unit="Hz"),
                        points_per_decade=10,
                    )
                )
            ]
        )
        tran_drive0 = compile_pb2.Drive(
            source="VIN", value=circuit_pb2.SourceValue(dc=0.25)
        )
        tran_drive1 = compile_pb2.Drive(
            source="VIN", value=circuit_pb2.SourceValue(dc=0.60)
        )
        tran_plan0 = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1e-9, unit="s"),
                        stop=Quantity(value=1e-8, unit="s"),
                        method=compile_pb2.Tran.TRAPEZOIDAL,
                    )
                )
            ],
            drives=[tran_drive0],
        )
        tran_plan1 = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1e-9, unit="s"),
                        stop=Quantity(value=1e-8, unit="s"),
                        method=compile_pb2.Tran.TRAPEZOIDAL,
                    )
                )
            ],
            drives=[tran_drive1],
        )
        driven1_top = protocol_lib.driven(
            built_ref, protocol_lib.simulation_of(tran_plan1).drives
        ).testbench.package.top
        self.assertNotEqual(driven1_top, fixture.testbench.top)
        self.assertNotEqual(driven1_top, zeroed_top)

        class _MutatingWorker(_RecordingWorker):
            def __init__(
                self,
                binary: Path,
                *,
                mutate_top: str | None = None,
                drop_noise_device: bool = False,
                inject_non_noise_device: bool = False,
            ) -> None:
                super().__init__(binary)
                self._mutate_top = mutate_top
                self._drop_noise_device = drop_noise_device
                self._inject_non_noise_device = inject_non_noise_device

            def call(self, request: compare_pb2.Request) -> compare_pb2.Response:
                resp = super().call(request)
                if request.WhichOneof("kind") == "circuit":
                    top = request.circuit.package.top
                    if self._mutate_top is not None and top == self._mutate_top:
                        resp.circuit.text = resp.circuit.text[:-1] + " "
                    if self._drop_noise_device and request.circuit.with_devices:
                        resp.circuit.devices.pop()
                    if (
                        self._inject_non_noise_device
                        and not request.circuit.with_devices
                    ):
                        resp.circuit.devices.append("spurious_dev")
                return resp

        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            # A. Op + Noise pool: verifies source-zeroed Op package & Noise devices.
            ci_op_noise = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"main": fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="op_call", fixture="main", condition=_minimal_condition()
                    ),
                    protocol_pb2.CompileCall(
                        id="noise_call",
                        fixture="main",
                        condition=_minimal_condition(),
                    ),
                ],
            )
            cd_path, manifest, inputs, plans, finals = self._write_pool_files(
                tmp / "op_noise",
                compile_inputs=ci_op_noise,
                stages=1,
                type_name="dc_noise",
                cell_devices=cd,
                plans_by_call_stage={
                    ("op_call", 0): [op_plan],
                    ("noise_call", 0): [noise_plan],
                },
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cd_path,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("dc_noise",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                self.assertEqual(stats.circuit.planned_simulations, 2)
                self.assertEqual(stats.circuit.shared_calls, 1)
                self.assertEqual(stats.circuit.noise_calls, 1)
                circuit_reqs = [
                    r.circuit
                    for r in worker.requests
                    if r.WhichOneof("kind") == "circuit"
                ]
                op_reqs = [r for r in circuit_reqs if r.package.top == zeroed_top]
                noise_reqs = [r for r in circuit_reqs if r.with_devices]
                self.assertEqual(len(op_reqs), 1)
                self.assertFalse(op_reqs[0].with_devices)
                self.assertEqual(len(op_reqs[0].cell_devices), 0)
                self.assertEqual(len(noise_reqs), 1)
                self.assertEqual(noise_reqs[0].package.top, fixture.testbench.top)
                self.assertEqual(len(noise_reqs[0].cell_devices), 1)

            # Reviewer's P1 proof #1: 1-byte injection firing ONLY on the
            # source-zeroed Op package MUST fail.
            with _MutatingWorker(_compare_main_path(), mutate_top=zeroed_top) as w:
                with self.assertRaisesRegex(
                    AssertionError, "circuit SPICE bytes differ"
                ):
                    compare.compare_pool(
                        w,
                        cd_path,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("dc_noise",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

            # Dropping a device on the Noise plan fails.
            with _MutatingWorker(_compare_main_path(), drop_noise_device=True) as w:
                with self.assertRaisesRegex(
                    AssertionError, "circuit flattened devices mismatch"
                ):
                    compare.compare_pool(
                        w,
                        cd_path,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("dc_noise",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

            # Injecting a device on a non-Noise (Op) plan fails.
            with _MutatingWorker(
                _compare_main_path(), inject_non_noise_device=True
            ) as w:
                with self.assertRaisesRegex(
                    AssertionError,
                    "unexpected Rust flattened devices without with_devices",
                ):
                    compare.compare_pool(
                        w,
                        cd_path,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("dc_noise",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

            # B. 2-stage driven transient search pool (StrongARM shape):
            #    verifies every stage's driven package is compared.
            ci_driven = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"main": fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="search_0",
                        fixture="main",
                        condition=_minimal_condition(),
                    )
                ],
            )
            cd_path2, manifest2, inputs2, plans2, finals2 = self._write_pool_files(
                tmp / "driven",
                compile_inputs=ci_driven,
                stages=2,
                search_stages=2,
                type_name="offset",
                cell_devices=cd,
                plans_by_call_stage={
                    ("search_0", 0): [tran_plan0],
                    ("search_0", 1): [tran_plan1],
                },
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats2 = compare.compare_pool(
                    worker,
                    cd_path2,
                    manifest_path=manifest2,
                    stages=2,
                    expected_types=("offset",),
                    empty_pool=False,
                    inputs_by_type=inputs2,
                    plans_by_stage=plans2,
                    final_plans_by_type=finals2,
                )
                self.assertEqual(stats2.circuit.planned_simulations, 2)
                self.assertEqual(stats2.circuit.driven_calls, 2)
                self.assertEqual(stats2.circuit.noise_calls, 0)

            # Reviewer's P1 proof #2: 1-byte injection firing ONLY on stage 1's
            # driven transient package MUST fail.
            with _MutatingWorker(_compare_main_path(), mutate_top=driven1_top) as w:
                with self.assertRaisesRegex(
                    AssertionError, "circuit SPICE bytes differ"
                ):
                    compare.compare_pool(
                        w,
                        cd_path2,
                        manifest_path=manifest2,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs2,
                        plans_by_stage=plans2,
                        final_plans_by_type=finals2,
                    )

    def test_circuit_coverage_catches_missing_or_reordered_stressed_session_record(
        self,
    ) -> None:
        """Verifies P2: removing one of two `StressedSession` records (as in the
        reviewer's GF180MCU StrongARM post-layout counterexample) or duplicating
        / swapping records in the pool manifest MUST fail."""
        pdk = _minimal_pdk(mc_session=2)
        spice = (
            ".subckt dut a y\n"
            "X0 y a a a nfet w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n"
            ".ends\n"
        )
        ext_fixture = _minimal_testbench_fixture(external_spice=spice, stress_scale=1.0)
        # Add VIN so stage 0 and stage 1 drive distinct DC values -> distinct digests.
        tb_mod = next(
            m
            for m in ext_fixture.testbench.modules
            if m.name == ext_fixture.testbench.top
        )
        tb_mod.netlist.nets.extend(["gnd", "in"])
        tb_mod.netlist.devices.add(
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

        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=pdk,
                fixtures={"ext": ext_fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="gradient/0/cases/0",
                        fixture="ext",
                        condition=_minimal_condition(),
                    )
                ],
            )
            cd_path, manifest_path, inputs, plans, finals = self._write_pool_files(
                tmp,
                compile_inputs=ci,
                stages=2,
                search_stages=2,
                type_name="offset",
                plans_by_call_stage={
                    ("gradient/0/cases/0", 0): [tran0],
                    ("gradient/0/cases/0", 1): [tran1],
                },
            )
            orig_manifest = preparation_pb2.Preparation.FromString(
                manifest_path.read_bytes()
            )
            self.assertEqual(len(orig_manifest.invocations[0].stressed), 2)
            self.assertNotEqual(
                orig_manifest.invocations[0].stressed[0].digest,
                orig_manifest.invocations[0].stressed[1].digest,
            )

            # Baseline passes with both StressedSession records present.
            with _RecordingWorker(_compare_main_path()) as worker:
                compare.compare_pool(
                    worker,
                    cd_path,
                    manifest_path=manifest_path,
                    stages=2,
                    expected_types=("offset",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )

            # Reviewer's P2 proof: remove the first of two StressedSession records.
            dropped_manifest = preparation_pb2.Preparation()
            dropped_manifest.CopyFrom(orig_manifest)
            del dropped_manifest.invocations[0].stressed[0]
            dropped_path = tmp / "manifest_dropped.binpb"
            dropped_path.write_bytes(dropped_manifest.SerializeToString())
            with _RecordingWorker(_compare_main_path()) as worker:
                with self.assertRaisesRegex(
                    AssertionError, "circuit StressedSession count mismatch"
                ):
                    compare.compare_pool(
                        worker,
                        cd_path,
                        manifest_path=dropped_path,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

            # Duplicate second record in place of first -> same count, wrong identity.
            dup_manifest = preparation_pb2.Preparation()
            dup_manifest.CopyFrom(orig_manifest)
            dup_manifest.invocations[0].stressed[0].CopyFrom(
                orig_manifest.invocations[0].stressed[1]
            )
            dup_path = tmp / "manifest_dup.binpb"
            dup_path.write_bytes(dup_manifest.SerializeToString())
            with _RecordingWorker(_compare_main_path()) as worker:
                with self.assertRaisesRegex(
                    AssertionError, "circuit StressedSession\\[0\\] identity mismatch"
                ):
                    compare.compare_pool(
                        worker,
                        cd_path,
                        manifest_path=dup_path,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

            # Swapping the two StressedSession records fails identity check.
            swapped_manifest = preparation_pb2.Preparation()
            swapped_manifest.CopyFrom(orig_manifest)
            swapped_manifest.invocations[0].stressed[0].CopyFrom(
                orig_manifest.invocations[0].stressed[1]
            )
            swapped_manifest.invocations[0].stressed[1].CopyFrom(
                orig_manifest.invocations[0].stressed[0]
            )
            swapped_path = tmp / "manifest_swapped.binpb"
            swapped_path.write_bytes(swapped_manifest.SerializeToString())
            with _RecordingWorker(_compare_main_path()) as worker:
                with self.assertRaisesRegex(
                    AssertionError, "circuit StressedSession\\[0\\] identity mismatch"
                ):
                    compare.compare_pool(
                        worker,
                        cd_path,
                        manifest_path=swapped_path,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

    def test_adapt_condition_fixture_simulation_driven_and_injected_diffs(
        self,
    ) -> None:
        """Verifies Step 4f-1a input-adaptation comparison (`condition_of` +
        `_simulator`, eager validation + 4 independent per-field walks,
        `simulation_of`, and `driven`) and injected-diff failure paths for
        every compared output."""
        pdk = _minimal_pdk(mc_session=4)
        pdk.simulation.mismatch_params.add(name="mc_mm", value="1")
        pdk.simulation.process_params.add(name="mc_pr", value="1")

        # 1. Condition + _simulator with swept, gradient, active/zero/declined estimates.
        cond_msg = _minimal_condition(
            sample=6,
            mismatch=True,
            gradient=compile_pb2.Gradient(
                polarity="nmos",
                dx=0.6,
                dy=0.8,
                threshold=Quantity(value=10.0, unit="V/m"),
            ),
        )
        cond_msg.process = True
        cond_msg.swept.add(name="iin", quantity=Quantity(value=2e-5, unit="A"))
        cond_msg.estimated.add(
            name="est_nz",
            cell="res_cell",
            parameter="r",
            parallel="par",
            scale=3.47e-8,
        )
        cond_msg.estimated.add(
            name="est_zero",
            cell="res_zero",
            parameter="r",
            parallel="par",
            scale=0.0,
        )
        cond_msg.estimated.add(
            name="est_decl",
            cell="res_decl",
            parameter="r",
            parallel="par",
        )
        pdk_obj = compare.compile_lib.Pdk(pdk)
        py_cond = protocol_lib.condition_of(cond_msg, pdk_obj)

        with _RecordingWorker(_compare_main_path()) as worker:
            compare._compare_adapt_condition(worker, "cond_ok", cond_msg, pdk, py_cond)
            cond_base = worker.call(
                compare_pb2.Request(
                    adapt=compare_pb2.AdaptRequest(
                        condition=compare_pb2.AdaptConditionRequest(
                            condition=cond_msg, pdk=pdk
                        )
                    )
                )
            ).adapt.condition

        # Injected diffs on AdaptConditionResponse.
        cond_mutations: list[
            tuple[str, Callable[[compare_pb2.AdaptConditionResponse], object], str]
        ] = [
            ("corner", lambda r: setattr(r, "corner", "ff"), "scalar mismatch"),
            (
                "temp_nan",
                lambda r: setattr(r, "temperature_c", float("nan")),
                "scalar mismatch",
            ),
            (
                "swept_val",
                lambda r: setattr(r.values[0], "value", 3e-5),
                "swept\\[0\\] mismatch",
            ),
            (
                "grad_pol",
                lambda r: setattr(r.gradient, "polarity", "pmos"),
                "gradient mismatch",
            ),
            (
                "est_zero_vs_decl",
                lambda r: r.estimated[1].ClearField("scale"),
                "scale presence mismatch",
            ),
            (
                "est_scale_bits",
                lambda r: setattr(r.estimated[1], "scale", -0.0),
                "scale bits mismatch",
            ),
            (
                "sim_corner",
                lambda r: setattr(r, "sim_corner", "ss"),
                "simulator corner/temp mismatch",
            ),
            (
                "sim_passive_corner",
                lambda r: setattr(r, "sim_passive_corner", "hh"),
                "simulator corner/temp mismatch",
            ),
            (
                "sim_temp",
                lambda r: setattr(r, "sim_temperature_c", 125.0),
                "simulator corner/temp mismatch",
            ),
            (
                "sim_grad_size",
                lambda r: setattr(r.sim_gradient, "size", 99.0),
                "simulator gradient mismatch",
            ),
            (
                "sim_params",
                lambda r: r.sim_params.pop(),
                "simulator params mismatch",
            ),
            (
                "sim_seeds",
                lambda r: r.sim_seeds.pop(),
                "simulator config mismatch",
            ),
            (
                "sim_mismatch_models",
                lambda r: setattr(r, "sim_mismatch_models", False),
                "simulator config mismatch",
            ),
            (
                "mc_session_idx",
                lambda r: setattr(r, "mc_session_index", 9),
                "simulator config mismatch",
            ),
            (
                "rust_error",
                lambda r: setattr(r, "error", "boom"),
                "unexpected Rust adapt condition error",
            ),
        ]
        for label, mutate, pattern in cond_mutations:
            mut = compare_pb2.AdaptConditionResponse()
            mut.CopyFrom(cond_base)
            mutate(mut)
            with self.subTest(cond_mutation=label):
                with self.assertRaisesRegex(AssertionError, pattern):
                    compare._compare_adapt_condition(
                        _StubWorker(
                            compare_pb2.Response(
                                adapt=compare_pb2.AdaptResponse(condition=mut)
                            )
                        ),
                        label,
                        cond_msg,
                        pdk,
                        py_cond,
                    )

        # 2. Fixture with parent `places` above child `units`/`stress_scale`/`schematic`.
        child_schem = circuit_pb2.Package(
            top="child_src",
            modules=[
                circuit_pb2.Module(
                    name="child_src",
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    netlist=circuit_pb2.Netlist(nets=["a", "mid"]),
                )
            ],
        )
        hier_fixture = compile_pb2.Fixture(
            testbench=circuit_pb2.Package(
                top="tb_orig",
                modules=[
                    circuit_pb2.Module(
                        name="tb_orig",
                        kind=circuit_pb2.Module.TESTBENCH,
                        ports=[
                            circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)
                        ],
                        netlist=circuit_pb2.Netlist(
                            nets=["gnd", "in"],
                            devices=[
                                circuit_pb2.Device(
                                    name="VIN",
                                    voltage_source=circuit_pb2.VoltageSource(
                                        p="in",
                                        n="gnd",
                                        value=circuit_pb2.SourceValue(dc=0.5),
                                    ),
                                )
                            ],
                            instances=[
                                circuit_pb2.Instance(name="X1", module="parent")
                            ],
                        ),
                    ),
                    circuit_pb2.Module(
                        name="parent",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        netlist=circuit_pb2.Netlist(
                            instances=[circuit_pb2.Instance(name="Y1", module="child")]
                        ),
                    ),
                    circuit_pb2.Module(
                        name="child",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        netlist=circuit_pb2.Netlist(),
                    ),
                ],
            ),
            annotated=[
                compile_pb2.Annotated(
                    module="parent",
                    places=compile_pb2.Places(
                        places=[
                            compile_pb2.Place(
                                device="M1",
                                polarity="nmos",
                                x=Quantity(value=1.5, unit="um"),
                                y=Quantity(value=-250.0, unit="nm"),
                            )
                        ]
                    ),
                ),
                compile_pb2.Annotated(
                    module="child",
                    units=compile_pb2.Units(
                        units=[
                            compile_pb2.Unit(
                                instance="X0", device="M2", index=0, cell="nfet"
                            )
                        ]
                    ),
                    stress_scale=0.0,
                    schematic=child_schem,
                ),
            ],
        )
        py_built = protocol_lib.fixture_of(hier_fixture, pdk)

        with _RecordingWorker(_compare_main_path()) as worker:
            compare._compare_adapt_fixture(worker, "fix_ok", hier_fixture, py_built)
            fix_base = worker.call(
                compare_pb2.Request(
                    adapt=compare_pb2.AdaptRequest(
                        fixture=compare_pb2.AdaptFixtureRequest(fixture=hier_fixture)
                    )
                )
            ).adapt.fixture

        self.assertEqual([p.module for p in fix_base.places], ["parent"])
        self.assertEqual([u.module for u in fix_base.units], ["child"])
        self.assertEqual([s.module for s in fix_base.stress_scales], ["child"])
        self.assertEqual([s.module for s in fix_base.schematics], ["child"])

        fix_mutations: list[
            tuple[str, Callable[[compare_pb2.AdaptFixtureResponse], object], str]
        ] = [
            (
                "tb_top",
                lambda r: setattr(r.testbench, "top", "other"),
                "testbench Package bytes differ",
            ),
            (
                "places_mod",
                lambda r: setattr(r.places[0], "module", "child"),
                "places module order mismatch",
            ),
            (
                "place_x_bits",
                lambda r: setattr(r.places[0].places[0].x, "value", 1500.5),
                "places\\['parent'\\]\\[0\\] mismatch",
            ),
            (
                "place_unit",
                lambda r: setattr(r.places[0].places[0].x, "unit", "um"),
                "places\\['parent'\\]\\[0\\] mismatch",
            ),
            (
                "units_diff",
                lambda r: r.units.pop(),
                "units mismatch",
            ),
            (
                "stress_signed_zero",
                lambda r: setattr(r.stress_scales[0], "scale", -0.0),
                "stress_scales\\['child'\\] bits mismatch",
            ),
            (
                "schem_bytes",
                lambda r: setattr(r.schematics[0].package, "top", "other"),
                "schematics\\['child'\\] Package bytes differ",
            ),
            (
                "rust_error",
                lambda r: setattr(r, "error", "fix boom"),
                "unexpected Rust adapt fixture error",
            ),
        ]
        for label, mutate, pattern in fix_mutations:
            mut = compare_pb2.AdaptFixtureResponse()
            mut.CopyFrom(fix_base)
            mutate(mut)
            with self.subTest(fix_mutation=label):
                with self.assertRaisesRegex(AssertionError, pattern):
                    compare._compare_adapt_fixture(
                        _StubWorker(
                            compare_pb2.Response(
                                adapt=compare_pb2.AdaptResponse(fixture=mut)
                            )
                        ),
                        label,
                        hier_fixture,
                        py_built,
                    )

        # 3. Simulation covering all 5 analysis kinds + probes + drives.
        plan_msg = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(op=compile_pb2.Op()),
                compile_pb2.Analysis(
                    dc=compile_pb2.Dc(
                        source="VIN",
                        start=Quantity(value=-100.0, unit="mV"),
                        stop=Quantity(value=1.0, unit="V"),
                        step=Quantity(value=10.0, unit="mV"),
                    )
                ),
                compile_pb2.Analysis(
                    ac=compile_pb2.Ac(
                        start=Quantity(value=1.0, unit="kHz"),
                        stop=Quantity(value=1.0, unit="GHz"),
                        points_per_decade=25,
                    )
                ),
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1.0, unit="ns"),
                        stop=Quantity(value=1.0, unit="us"),
                        max_step=Quantity(value=500.0, unit="ps"),
                        method=compile_pb2.Tran.GEAR,
                    )
                ),
                compile_pb2.Analysis(
                    noise=compile_pb2.Noise(
                        output="in",
                        source="VIN",
                        start=Quantity(value=10.0, unit="Hz"),
                        stop=Quantity(value=1.0, unit="MHz"),
                        points_per_decade=10,
                    )
                ),
            ],
            probes=["X1.Y1.a"],
            drives=[
                compile_pb2.Drive(
                    source="VIN",
                    value=circuit_pb2.SourceValue(dc=1.2, ac_magnitude=1.0),
                )
            ],
        )
        py_sim = protocol_lib.simulation_of(plan_msg)

        with _RecordingWorker(_compare_main_path()) as worker:
            compare._compare_adapt_simulation(worker, "sim_ok", plan_msg, py_sim)
            sim_base = worker.call(
                compare_pb2.Request(
                    adapt=compare_pb2.AdaptRequest(
                        simulation=compare_pb2.AdaptSimulationRequest(
                            simulation=plan_msg
                        )
                    )
                )
            ).adapt.simulation

        sim_mutations: list[
            tuple[str, Callable[[compare_pb2.AdaptSimulationResponse], object], str]
        ] = [
            (
                "dc_start",
                lambda r: setattr(r.analyses[1].dc, "start", -0.2),
                "analysis\\[1\\] Dc mismatch",
            ),
            (
                "ac_ppd",
                lambda r: setattr(r.analyses[2].ac, "points_per_decade", 10),
                "analysis\\[2\\] Ac mismatch",
            ),
            (
                "tran_clear_max",
                lambda r: r.analyses[3].tran.ClearField("max_step_s"),
                "analysis\\[3\\] Tran mismatch",
            ),
            (
                "tran_method",
                lambda r: setattr(r.analyses[3].tran, "method", "trapezoidal"),
                "analysis\\[3\\] Tran mismatch",
            ),
            (
                "noise_out",
                lambda r: setattr(r.analyses[4].noise, "output", "other"),
                "analysis\\[4\\] Noise mismatch",
            ),
            ("probes", lambda r: r.probes.pop(), "probes mismatch"),
            (
                "drive_dc",
                lambda r: setattr(r.drives[0].value, "dc", 0.0),
                "drives\\[0\\] mismatch",
            ),
            (
                "rust_error",
                lambda r: setattr(r, "error", "sim boom"),
                "unexpected Rust adapt simulation error",
            ),
        ]
        for label, mutate, pattern in sim_mutations:
            mut = compare_pb2.AdaptSimulationResponse()
            mut.CopyFrom(sim_base)
            mutate(mut)
            with self.subTest(sim_mutation=label):
                with self.assertRaisesRegex(AssertionError, pattern):
                    compare._compare_adapt_simulation(
                        _StubWorker(
                            compare_pb2.Response(
                                adapt=compare_pb2.AdaptResponse(simulation=mut)
                            )
                        ),
                        label,
                        plan_msg,
                        py_sim,
                    )

        # 4. Driven fixture (non-empty drives -> canonicalized, renamed, remapped).
        py_driven = protocol_lib.driven(py_built, py_sim.drives)
        with _RecordingWorker(_compare_main_path()) as worker:
            compare._compare_adapt_driven(
                worker, "drv_ok", hier_fixture, plan_msg.drives, py_driven
            )
            drv_base = worker.call(
                compare_pb2.Request(
                    adapt=compare_pb2.AdaptRequest(
                        driven=compare_pb2.AdaptDrivenRequest(
                            fixture=hier_fixture, drives=list(plan_msg.drives)
                        )
                    )
                )
            ).adapt.driven

        self.assertEqual(drv_base.testbench.top, py_driven.testbench.package.top)
        bad_drv = compare_pb2.AdaptDrivenResponse()
        bad_drv.CopyFrom(drv_base)
        bad_drv.testbench.top = "tb_tampered"
        with self.assertRaisesRegex(AssertionError, "testbench Package bytes differ"):
            compare._compare_adapt_driven(
                _StubWorker(
                    compare_pb2.Response(
                        adapt=compare_pb2.AdaptResponse(driven=bad_drv)
                    )
                ),
                "drv_tampered",
                hier_fixture,
                plan_msg.drives,
                py_driven,
            )

        # 5. `_verify_adapt_coverage` catches every missing/extra set independently.
        ok_inv = preparation_pb2.PreparedInvocation(id="c1", complete=True, stages=1)
        compare._verify_adapt_coverage(
            {"c1": ok_inv},
            {"c1"},
            {("t", "f")},
            {("t", "f")},
            {("c1", 0, 0)},
            {("c1", 0, 0)},
            {("c1", 0, 0)},
        )
        with self.assertRaisesRegex(
            AssertionError, "adapt condition coverage mismatch"
        ):
            compare._verify_adapt_coverage(
                {"c1": ok_inv},
                set(),
                {("t", "f")},
                {("t", "f")},
                {("c1", 0, 0)},
                {("c1", 0, 0)},
                {("c1", 0, 0)},
            )
        with self.assertRaisesRegex(AssertionError, "adapt fixture coverage mismatch"):
            compare._verify_adapt_coverage(
                {"c1": ok_inv},
                {"c1"},
                {("t", "f")},
                set(),
                {("c1", 0, 0)},
                {("c1", 0, 0)},
                {("c1", 0, 0)},
            )
        with self.assertRaisesRegex(
            AssertionError, "adapt simulation coverage mismatch"
        ):
            compare._verify_adapt_coverage(
                {"c1": ok_inv},
                {"c1"},
                {("t", "f")},
                {("t", "f")},
                {("c1", 0, 0)},
                set(),
                {("c1", 0, 0)},
            )
        with self.assertRaisesRegex(AssertionError, "adapt driven coverage mismatch"):
            compare._verify_adapt_coverage(
                {"c1": ok_inv},
                {"c1"},
                {("t", "f")},
                {("t", "f")},
                {("c1", 0, 0)},
                {("c1", 0, 0)},
                set(),
            )
        with self.assertRaisesRegex(
            AssertionError, "adapt fixture coverage mismatch: unexpected"
        ):
            compare._verify_adapt_coverage(
                {"c1": ok_inv},
                {"c1"},
                {("t", "f")},
                {("t", "f"), ("t", "extra")},
                {("c1", 0, 0)},
                {("c1", 0, 0)},
                {("c1", 0, 0)},
            )

    def test_adapt_early_round_omission_unreferenced_fixture_and_validation_parity(
        self,
    ) -> None:
        """Verifies Step 4f-1a review fixes:
        1. An omitted early-round plan in a multi-stage search fails `compare_pool`
           (required plans come independently from the decoded round files).
        2. An unreferenced fixture in `CompileInputs.fixtures` is compared and
           fails `compare_pool` if omitted.
        3. Closure-before-annotations refusal matches Python `protocol.fixture_of`.
        4. An annotated schematic with a valid top referencing a missing child
           passes adaptation in both Python and Rust and fails only when read."""
        pdk = _minimal_pdk()
        fixture = _minimal_testbench_fixture()
        unused_fixture = _minimal_testbench_fixture()
        unused_fixture.testbench.top = "tb_unused"
        unused_fixture.testbench.modules[0].name = "tb_unused"

        r0_plan0 = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1.0, unit="ns"),
                        stop=Quantity(value=10.0, unit="ns"),
                        method=compile_pb2.Tran.TRAPEZOIDAL,
                    )
                )
            ]
        )
        r0_plan1 = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1.0, unit="ns"),
                        stop=Quantity(value=20.0, unit="ns"),
                        method=compile_pb2.Tran.TRAPEZOIDAL,
                    )
                )
            ]
        )
        r1_plan0 = compile_pb2.Simulation(
            analyses=[compile_pb2.Analysis(op=compile_pb2.Op())]
        )

        ci = protocol_pb2.CompileInputs(
            pdk=pdk,
            fixtures={"main": fixture, "unused": unused_fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id="search_0",
                    fixture="main",
                    condition=_minimal_condition(),
                )
            ],
        )

        with tempfile.TemporaryDirectory() as td:
            cd_path, manifest, inputs, plans, finals = self._write_pool_files(
                Path(td),
                compile_inputs=ci,
                stages=2,
                search_stages=2,
                type_name="offset",
                plans_by_call_stage={
                    ("search_0", 0): [r0_plan0, r0_plan1],
                    ("search_0", 1): [r1_plan0],
                },
            )

            # Baseline: all 3 plans across rounds 0..1 and both fixtures (including
            # unreferenced `unused`) are compared and pass.
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cd_path,
                    manifest_path=manifest,
                    stages=2,
                    expected_types=("offset",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                self.assertEqual(stats.adapt.fixtures, 2)
                self.assertEqual(stats.adapt.simulations, 3)
                self.assertEqual(stats.adapt.driven, 3)

            # 1. Filtering out round 0's second plan during the comparison loop
            #    MUST fail because required plans are derived independently from
            #    the raw round files beforehand.
            orig_paired = compare.compile_lib._paired

            def _drop_round0_second_plan(
                compile_inputs: protocol_pb2.CompileInputs,
                plan_responses: protocol_pb2.Responses,
                *,
                subset: bool = False,
            ) -> list[tuple[protocol_pb2.Response, protocol_pb2.CompileCall]]:
                pairs = orig_paired(compile_inputs, plan_responses, subset=subset)
                if not subset:
                    filtered: list[
                        tuple[protocol_pb2.Response, protocol_pb2.CompileCall]
                    ] = []
                    for resp, call in pairs:
                        copy = protocol_pb2.Response()
                        copy.CopyFrom(resp)
                        if (
                            copy.WhichOneof("outcome") == "planned"
                            and len(copy.planned.plans) > 1
                        ):
                            del copy.planned.plans[1:]
                        filtered.append((copy, call))
                    return filtered
                return pairs

            with (
                mock.patch.object(
                    compare.compile_lib, "_paired", _drop_round0_second_plan
                ),
                _RecordingWorker(_compare_main_path()) as worker,
            ):
                with self.assertRaisesRegex(
                    AssertionError,
                    r"coverage mismatch: missing 1 planned simulation\(s\) "
                    r"\(e\.g\. \[\('search_0', 0, 1\)\]\)",
                ):
                    compare.compare_pool(
                        worker,
                        cd_path,
                        manifest_path=manifest,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

            # 2. Omitting the unreferenced fixture `unused` from the comparison
            #    loop MUST fail because `_required_adapt_fixtures` reads every
            #    `CompileInputs.fixtures` entry independently.
            orig_from_string = protocol_pb2.CompileInputs.FromString
            ci_reads = 0

            def _drop_unused_in_loop(data: bytes) -> protocol_pb2.CompileInputs:
                nonlocal ci_reads
                ci_reads += 1
                parsed = orig_from_string(data)
                # Read 1 is `_required_adapt_fixtures`; read 2 is the main loop.
                if ci_reads >= 2 and "unused" in parsed.fixtures:
                    del parsed.fixtures["unused"]
                return parsed

            with (
                mock.patch.object(
                    protocol_pb2.CompileInputs, "FromString", _drop_unused_in_loop
                ),
                _RecordingWorker(_compare_main_path()) as worker,
            ):
                with self.assertRaisesRegex(
                    AssertionError,
                    r"adapt fixture coverage mismatch: missing fixture\(s\) "
                    r"\[\('offset', 'unused'\)\]",
                ):
                    compare.compare_pool(
                        worker,
                        cd_path,
                        manifest_path=manifest,
                        stages=2,
                        expected_types=("offset",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )

        # 3. Closure-before-annotations refusal parity with Python: a child whose
        #    first instance carries a `cmos` place and whose second instance
        #    references a missing module reports `the testbench has no module 'missing'`
        #    in both Python and Rust.
        closure_bad = compile_pb2.Fixture(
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
                            instances=[circuit_pb2.Instance(name="X1", module="child")],
                        ),
                    ),
                    circuit_pb2.Module(
                        name="child",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        netlist=circuit_pb2.Netlist(
                            instances=[
                                circuit_pb2.Instance(name="I1", module="bad_leaf"),
                                circuit_pb2.Instance(name="I2", module="missing"),
                            ]
                        ),
                    ),
                    circuit_pb2.Module(
                        name="bad_leaf",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        netlist=circuit_pb2.Netlist(),
                    ),
                ],
            ),
            annotated=[
                compile_pb2.Annotated(
                    module="bad_leaf",
                    places=compile_pb2.Places(
                        places=[
                            compile_pb2.Place(
                                device="M1",
                                polarity="cmos",
                                x=Quantity(value=0.0, unit="nm"),
                                y=Quantity(value=0.0, unit="nm"),
                            )
                        ]
                    ),
                )
            ],
        )
        with self.assertRaises(compare.ProtocolError) as py_err:
            protocol_lib.fixture_of(closure_bad, pdk)
        self.assertEqual(str(py_err.exception), "the testbench has no module 'missing'")
        with _RecordingWorker(_compare_main_path()) as worker:
            rs_resp = worker.call(
                compare_pb2.Request(
                    adapt=compare_pb2.AdaptRequest(
                        fixture=compare_pb2.AdaptFixtureRequest(fixture=closure_bad)
                    )
                )
            ).adapt.fixture
            self.assertEqual(rs_resp.error, str(py_err.exception))

        # 4. Annotated schematic whose top is present but references a missing
        #    child passes adaptation in both Python and Rust and fails only when
        #    the schematic is actually read (`simulator._inner_nets`).
        deferred_schem = circuit_pb2.Package(
            top="schem_top",
            modules=[
                circuit_pb2.Module(
                    name="schem_top",
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    netlist=circuit_pb2.Netlist(
                        nets=["a"],
                        instances=[
                            circuit_pb2.Instance(
                                name="XINNER", module="missing_schem_child"
                            )
                        ],
                    ),
                )
            ],
        )
        deferred_fix = compile_pb2.Fixture(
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
                                circuit_pb2.Instance(name="DUT", module="dut_ext")
                            ],
                        ),
                    ),
                    circuit_pb2.Module(
                        name="dut_ext",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        external_spice=circuit_pb2.ExternalSpice(
                            subckt="dut_ext",
                            spice=".subckt dut_ext\n.ends\n",
                        ),
                    ),
                ],
            ),
            annotated=[
                compile_pb2.Annotated(module="dut_ext", schematic=deferred_schem)
            ],
        )
        py_deferred = protocol_lib.fixture_of(deferred_fix, pdk)
        with _RecordingWorker(_compare_main_path()) as worker:
            compare._compare_adapt_fixture(
                worker, "deferred", deferred_fix, py_deferred
            )
        with self.assertRaises(KeyError) as read_err:
            compare.simulator._inner_nets(py_deferred.testbench, pdk)
        self.assertEqual(read_err.exception.args, ("missing_schem_child",))

    def test_deck_compile_simulation_parity_and_injected_diffs(self) -> None:
        """Verifies Step 4f-1b `deck::compile_simulation` parity (inline and
        `RegisterContext`-keyed, `omit_matching_request=False` and `True`,
        driven/shared/Noise/gradient/multi-seed MC/StressedSession) and
        catches injected differences on every compared output field."""
        pdk = _minimal_pdk(mc_session=2)
        pdk.resistor_classes[0].noise.thermal = True
        pdk.simulation.spiceinit.append("set ngbehavior=hs")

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

        cd_map = {"nfet": ("m0",), "cap_mim": ("c0",), "res_cell": ("r0",)}
        rb = readback_lib.named("show")
        pdk_obj = compare.compile_lib.Pdk(pdk)
        built = protocol_lib.fixture_of(fixture, pdk)

        op_driven_plan = compile_pb2.Simulation(
            analyses=[compile_pb2.Analysis(op=compile_pb2.Op())],
            probes=["DUT.mid"],
            drives=[
                compile_pb2.Drive(
                    source="VIN",
                    value=circuit_pb2.SourceValue(dc=0.9, ac_magnitude=1.0),
                )
            ],
        )
        noise_plan = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    noise=compile_pb2.Noise(
                        output="out",
                        source="VIN",
                        start=Quantity(value=1.0, unit="kHz"),
                        stop=Quantity(value=1.0, unit="MHz"),
                        points_per_decade=10,
                    )
                )
            ],
        )
        grad = compile_pb2.Gradient(
            polarity="nmos",
            dx=1.0,
            dy=0.0,
            threshold=Quantity(value=10.0, unit="V/m"),
        )
        mc_cond1 = _minimal_condition(sample=1, mismatch=True)
        mc_cond1.estimated.add(
            name="est_r", cell="res_cell", parameter="r0", parallel="par", scale=0.01
        )
        mc_cond2 = compile_pb2.Condition()
        mc_cond2.CopyFrom(mc_cond1)
        mc_cond2.sample = 2
        grad_cond = _minimal_condition(gradient=grad)

        pdk_key = hashlib.sha256(pdk.SerializeToString(deterministic=True)).digest()
        fix_key = hashlib.sha256(fixture.SerializeToString(deterministic=True)).digest()
        cd_key = compare._cell_devices_digest(cd_map)

        with _RecordingWorker(_compare_main_path()) as worker:
            compare._register_context(
                worker,
                pdk_key=pdk_key,
                pdk=pdk,
                fixture_key=fix_key,
                fixture=fixture,
                cell_devices_key=cd_key,
                cell_devices=cd_map,
            )

            # 1a. Parity across driven Op, Noise, gradient, and multi-seed MC
            #     (both sample=1 and sample=2), inline & keyed, full & omitted request.
            cases = [
                ("nominal_op", _minimal_condition(), op_driven_plan, False, False),
                ("nominal_op_keyed", _minimal_condition(), op_driven_plan, True, True),
                ("noise", _minimal_condition(), noise_plan, True, False),
                ("gradient", grad_cond, op_driven_plan, True, True),
                ("mc_s1", mc_cond1, op_driven_plan, False, False),
                ("mc_s2", mc_cond2, op_driven_plan, True, True),
            ]
            mc1_planned: protocol_pb2.PlannedSimulation | None = None
            mc1_record: compare._DeckRecord | None = None
            base_resp: compare_pb2.CompileSimulationResponse | None = None
            for label, cond_msg, plan_msg, use_keys, omit_req in cases:
                py_cond = protocol_lib.condition_of(cond_msg, pdk_obj)
                py_planned = protocol_lib.planned(
                    built,
                    py_cond,
                    protocol_lib.simulation_of(plan_msg),
                    read_back=rb,
                    cell_devices=cd_map,
                )
                rec = compare._compare_compiled_simulation(
                    worker,
                    label,
                    cond_msg,
                    plan_msg,
                    py_planned,
                    read_back_name=rb.name,
                    fixture_msg=None if use_keys else fixture,
                    fixture_key=fix_key if use_keys else b"",
                    pdk_msg=None if use_keys else pdk,
                    pdk_key=pdk_key if use_keys else b"",
                    cell_devices=None if use_keys else cd_map,
                    cell_devices_key=cd_key if use_keys else b"",
                    omit_matching_request=omit_req,
                )
                self.assertFalse(rec.differing_mc)
                self.assertEqual(rec.seed, cond_msg.sample)
                if label == "mc_s1":
                    mc1_planned = py_planned
                    mc1_record = rec
                    base_resp = worker.call(worker.requests[-1]).compile_simulation

            assert mc1_planned is not None
            assert mc1_record is not None
            assert base_resp is not None

            # 1b. Cached fast path for sample=2 passes with real Rust worker.
            cached_s2 = compare._compare_compiled_simulation_against_cached(
                worker,
                "mc_s2_cached",
                mc_cond2,
                op_driven_plan,
                mc1_record,
                expected_seed=2,
                read_back_name=rb.name,
                fixture_key=fix_key,
                pdk_key=pdk_key,
                cell_devices_key=cd_key,
            )
            assert cached_s2 is not None
            self.assertEqual(cached_s2.seed, 2)
            self.assertEqual(cached_s2.digest, mc1_record.digest)

        # 2. Injected diffs on EVERY compared field of CompileSimulationResponse.
        def _run_stub(
            mutated: compare_pb2.CompileSimulationResponse,
            *,
            planned_msg: protocol_pb2.PlannedSimulation = mc1_planned,
            cond_msg: compile_pb2.Condition = mc_cond1,
            omit_req: bool = False,
        ) -> compare._DeckRecord:
            return compare._compare_compiled_simulation(
                _StubWorker(compare_pb2.Response(compile_simulation=mutated)),
                "stub",
                cond_msg,
                op_driven_plan,
                planned_msg,
                read_back_name=rb.name,
                fixture_msg=fixture,
                pdk_msg=pdk,
                cell_devices=cd_map,
                omit_matching_request=omit_req,
            )

        def _clone() -> compare_pb2.CompileSimulationResponse:
            c = compare_pb2.CompileSimulationResponse()
            c.CopyFrom(base_resp)
            return c

        # Error, request_matched misuse, digest mismatch.
        err_resp = _clone()
        err_resp.error = "injected rust error"
        with self.assertRaisesRegex(
            AssertionError, "unexpected Rust compile_simulation error"
        ):
            _run_stub(err_resp)

        bad_matched_unasked = _clone()
        bad_matched_unasked.request_matched = True
        with self.assertRaisesRegex(
            AssertionError, "request_matched=True when full request was required"
        ):
            _run_stub(bad_matched_unasked, omit_req=False)

        bad_matched_digest = _clone()
        bad_matched_digest.request_matched = True
        bad_matched_digest.digest = "0" * 64
        with self.assertRaisesRegex(
            AssertionError, "request_matched=True with mismatched digest"
        ):
            _run_stub(bad_matched_digest, omit_req=True)

        bad_digest = _clone()
        bad_digest.digest = "0" * 64
        with self.assertRaisesRegex(
            AssertionError, "Rust compile_simulation digest .* != sha256"
        ):
            _run_stub(bad_digest)

        # Reviewer P1 stale-digest injection: deck changed `.options klu` ->
        # `.options sparse` while `digest` stayed equal to Python's digest.
        # Because `compare_main` hashes the final request bytes apart from
        # `compiled.digest`, `request_matched` is False and the real mutated
        # request is returned; Python MUST fail on the digest mismatch.
        stale_klu = _clone()
        stale_klu.request.deck = stale_klu.request.deck.replace(
            ".options klu", ".options sparse", 1
        )
        stale_klu.request_matched = False
        with self.assertRaisesRegex(
            AssertionError, "Rust compile_simulation digest .* != sha256"
        ):
            _run_stub(stale_klu, omit_req=True)

        # Every scalar/list/stressed metadata field.
        field_cases: list[
            tuple[str, Callable[[compare_pb2.CompileSimulationResponse], object], str]
        ] = [
            ("seed", lambda r: setattr(r, "seed", 99), "seed mismatch"),
            (
                "commands",
                lambda r: r.commands.__setitem__(0, "op"),
                "commands mismatch",
            ),
            (
                "plot_prefixes",
                lambda r: r.plot_prefixes.__setitem__(0, "wrong"),
                "plot_prefixes mismatch",
            ),
            (
                "mismatch_models",
                lambda r: setattr(r, "mismatch_models", False),
                "mismatch_models mismatch",
            ),
            ("shared", lambda r: setattr(r, "shared", r.shared + 1), "shared length"),
            ("seams", lambda r: r.seams.append(123), "seams mismatch"),
            (
                "estimates",
                lambda r: r.estimates.append("bogus"),
                "estimates mismatch",
            ),
            ("added", lambda r: r.added.append("bogus"), "added mismatch"),
            (
                "read_back",
                lambda r: setattr(r, "read_back", "other"),
                "read_back mismatch",
            ),
            (
                "mosfets",
                lambda r: setattr(r, "mosfets", r.mosfets + 1),
                "mosfets/fingers mismatch",
            ),
            (
                "fingers",
                lambda r: setattr(r, "fingers", r.fingers + 1),
                "mosfets/fingers mismatch",
            ),
            ("probes", lambda r: r.probes.append("DUT.y"), "probes mismatch"),
            (
                "stressed_missing",
                lambda r: r.ClearField("stressed"),
                "StressedSession presence mismatch",
            ),
            (
                "stressed_count",
                lambda r: r.stressed.add(module="extra"),
                "StressedSession module count mismatch",
            ),
            (
                "stressed_scaled",
                lambda r: setattr(r.stressed[0], "scaled", 0),
                r"StressedSession\[0\] mismatch",
            ),
            (
                "stressed_neg_zero",
                lambda r: r.stressed[0].scales.__setitem__(0, -0.0),
                r"StressedSession\[0\] mismatch",
            ),
            (
                "stressed_nan",
                lambda r: r.stressed[0].scales.__setitem__(0, float("nan")),
                r"StressedSession\[0\] mismatch",
            ),
        ]
        for name, mutate, pattern in field_cases:
            with self.subTest(field=name):
                mut = _clone()
                mutate(mut)
                with self.assertRaisesRegex(AssertionError, pattern):
                    _run_stub(mut)

        # Cached fast path catches seed=1 when sample=2 (seeds[0] bug) and
        # returns None on request_matched=False so caller falls back.
        bad_s2_seed = _clone()
        bad_s2_seed.request_matched = True
        bad_s2_seed.ClearField("request")
        bad_s2_seed.seed = 1
        with self.assertRaisesRegex(AssertionError, "seed mismatch: python=2, rust=1"):
            compare._compare_compiled_simulation_against_cached(
                _StubWorker(compare_pb2.Response(compile_simulation=bad_s2_seed)),
                "s2_bad_seed",
                mc_cond2,
                op_driven_plan,
                mc1_record,
                expected_seed=2,
                read_back_name=rb.name,
                fixture_key=fix_key,
                pdk_key=pdk_key,
                cell_devices_key=cd_key,
            )
        unmatched_s2 = _clone()
        unmatched_s2.request_matched = False
        self.assertIsNone(
            compare._compare_compiled_simulation_against_cached(
                _StubWorker(compare_pb2.Response(compile_simulation=unmatched_s2)),
                "s2_unmatched",
                mc_cond2,
                op_driven_plan,
                mc1_record,
                expected_seed=2,
                read_back_name=rb.name,
                fixture_key=fix_key,
                pdk_key=pdk_key,
                cell_devices_key=cd_key,
            )
        )

    def test_deck_decided4_paired_comparison_accepts_dealt_value_and_rejects_else(
        self,
    ) -> None:
        """Verifies Decided 4 paired comparison on dealt Monte Carlo decks:
        accepts a numeric value difference ONLY on declared
        `alterparam ledare_mm_<i>=<val>` lines with consistent normalized
        `shared`/`seams`, and rejects every non-dealt, non-MC, malformed, or
        offset-mismatched change."""
        pdk = _minimal_pdk(mc_session=2)
        pdk.simulation.ClearField("stress_subcircuits")
        dut_ext = (
            ".subckt dut a y\nXM1 y a y y nfet w=1 l=0.28 sa=0.265 sb=0.265\n.ends\n"
        )
        fixture = _minimal_testbench_fixture(external_spice=dut_ext)
        fixture.annotated[0].units.units.add(
            instance="XM1", device="M1", index=0, cell="nfet"
        )
        pdk_obj = compare.compile_lib.Pdk(pdk)
        built = protocol_lib.fixture_of(fixture, pdk)
        plan_msg = compile_pb2.Simulation(
            analyses=[compile_pb2.Analysis(op=compile_pb2.Op())]
        )
        mc_cond = _minimal_condition(sample=2, mismatch=True)
        nom_cond = _minimal_condition(sample=0, mismatch=False)
        py_mc = protocol_lib.planned(
            built,
            protocol_lib.condition_of(mc_cond, pdk_obj),
            protocol_lib.simulation_of(plan_msg),
        )
        py_nom = protocol_lib.planned(
            built,
            protocol_lib.condition_of(nom_cond, pdk_obj),
            protocol_lib.simulation_of(plan_msg),
        )

        with _RecordingWorker(_compare_main_path()) as worker:
            compare._compare_compiled_simulation(
                worker,
                "mc_base",
                mc_cond,
                plan_msg,
                py_mc,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )
            mc_base_resp = worker.call(worker.requests[-1]).compile_simulation
            compare._compare_compiled_simulation(
                worker,
                "nom_base",
                nom_cond,
                plan_msg,
                py_nom,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )
            nom_base_resp = worker.call(worker.requests[-1]).compile_simulation

        # Ensure fixture actually produced nonzero shared, nonzero seams, and dealt params.
        self.assertGreater(mc_base_resp.shared, 0)
        self.assertGreater(len(mc_base_resp.seams), 0)
        self.assertIn("alterparam ledare_mm_0=", mc_base_resp.request.deck)

        def _recompute_digest(resp: compare_pb2.CompileSimulationResponse) -> None:
            raw = resp.request.SerializeToString(deterministic=True)
            resp.digest = hashlib.sha256(raw).hexdigest()

        def _replace_first_dealt_value(
            resp: compare_pb2.CompileSimulationResponse, new_val: str
        ) -> int:
            """Replaces the first `alterparam ledare_mm_0=<old>` value with
            `new_val` and returns the char-length delta `len(new_val) - len(old)`."""
            m = re.search(r"(alterparam ledare_mm_0=)([^\r\n]+)", resp.request.deck)
            assert m is not None
            old_val = m.group(2)
            assert old_val != new_val
            start, end = m.span(2)
            resp.request.deck = (
                resp.request.deck[:start] + new_val + resp.request.deck[end:]
            )
            return len(new_val) - len(old_val)

        # 1. Positive Decided 4 acceptance: mutating ONLY the first dealt
        #    numeric value (with a different string length so shared & seams shift)
        #    MUST pass and report differing_mc=True.
        ok_mc = compare_pb2.CompileSimulationResponse()
        ok_mc.CopyFrom(mc_base_resp)
        delta = _replace_first_dealt_value(ok_mc, "0.123456789012345")
        self.assertNotEqual(delta, 0)
        # First alterparam precedes both `shared` and all `seams`.
        ok_mc.shared = ok_mc.shared + delta
        ok_mc.seams[:] = [s + delta for s in ok_mc.seams]
        _recompute_digest(ok_mc)
        rec = compare._compare_compiled_simulation(
            _StubWorker(compare_pb2.Response(compile_simulation=ok_mc)),
            "mc_decided4_ok",
            mc_cond,
            plan_msg,
            py_mc,
            read_back_name="",
            fixture_msg=fixture,
            pdk_msg=pdk,
        )
        self.assertTrue(rec.differing_mc)
        self.assertNotEqual(rec.rust_digest, rec.digest)

        # 2. Non-MC simulation with a 1-byte deck difference MUST fail (no exception).
        bad_nom = compare_pb2.CompileSimulationResponse()
        bad_nom.CopyFrom(nom_base_resp)
        bad_nom.request.deck = bad_nom.request.deck.replace(".temp 27.0", ".temp 27.00")
        _recompute_digest(bad_nom)
        with self.assertRaisesRegex(
            AssertionError, "non-MC-mismatch SessionRequest bytes differ"
        ):
            compare._compare_compiled_simulation(
                _StubWorker(compare_pb2.Response(compile_simulation=bad_nom)),
                "nom_diff",
                nom_cond,
                plan_msg,
                py_nom,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )

        # 3. MC spiceinit / outputs / non-dealt line / wrong offset MUST fail.
        bad_init = compare_pb2.CompileSimulationResponse()
        bad_init.CopyFrom(ok_mc)
        bad_init.request.spiceinit.append("set extra=1")
        _recompute_digest(bad_init)
        with self.assertRaisesRegex(
            AssertionError, "MC-mismatch SessionRequest spiceinit mismatch"
        ):
            compare._compare_compiled_simulation(
                _StubWorker(compare_pb2.Response(compile_simulation=bad_init)),
                "mc_bad_init",
                mc_cond,
                plan_msg,
                py_mc,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )

        bad_out = compare_pb2.CompileSimulationResponse()
        bad_out.CopyFrom(ok_mc)
        bad_out.request.outputs[0].name = "wrong.raw"
        _recompute_digest(bad_out)
        with self.assertRaisesRegex(
            AssertionError, "MC-mismatch SessionRequest outputs mismatch"
        ):
            compare._compare_compiled_simulation(
                _StubWorker(compare_pb2.Response(compile_simulation=bad_out)),
                "mc_bad_out",
                mc_cond,
                plan_msg,
                py_mc,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )

        bad_sign = compare_pb2.CompileSimulationResponse()
        bad_sign.CopyFrom(ok_mc)
        bad_sign.request.deck = bad_sign.request.deck.replace(
            "alterparam ledare_sign=1", "alterparam ledare_sign=2", 1
        )
        _recompute_digest(bad_sign)
        with self.assertRaisesRegex(
            AssertionError, "without positive dealt-MC eligibility"
        ):
            compare._compare_compiled_simulation(
                _StubWorker(compare_pb2.Response(compile_simulation=bad_sign)),
                "mc_bad_sign",
                mc_cond,
                plan_msg,
                py_mc,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )

        bad_non_dealt = compare_pb2.CompileSimulationResponse()
        bad_non_dealt.CopyFrom(ok_mc)
        bad_non_dealt.request.deck = bad_non_dealt.request.deck.replace(
            ".temp 27.0", ".temp 28.0", 1
        )
        _recompute_digest(bad_non_dealt)
        with self.assertRaisesRegex(
            AssertionError, "stripped deck differs outside dealt values"
        ):
            compare._compare_compiled_simulation(
                _StubWorker(compare_pb2.Response(compile_simulation=bad_non_dealt)),
                "mc_bad_temp",
                mc_cond,
                plan_msg,
                py_mc,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )

        bad_shared = compare_pb2.CompileSimulationResponse()
        bad_shared.CopyFrom(ok_mc)
        bad_shared.shared += 1
        with self.assertRaisesRegex(AssertionError, "normalized shared/seams mismatch"):
            compare._compare_compiled_simulation(
                _StubWorker(compare_pb2.Response(compile_simulation=bad_shared)),
                "mc_bad_shared",
                mc_cond,
                plan_msg,
                py_mc,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )

        # 4. Malformed / non-finite / undeclared / unstripped dealt values MUST fail.
        for bad_val in ("nan", "inf", "1_000", " 0.5", "1u"):
            with self.subTest(bad_val=bad_val):
                bad_num = compare_pb2.CompileSimulationResponse()
                bad_num.CopyFrom(mc_base_resp)
                _replace_first_dealt_value(bad_num, bad_val)
                _recompute_digest(bad_num)
                with self.assertRaisesRegex(
                    AssertionError, "without positive dealt-MC eligibility"
                ):
                    compare._compare_compiled_simulation(
                        _StubWorker(compare_pb2.Response(compile_simulation=bad_num)),
                        f"mc_bad_val_{bad_val}",
                        mc_cond,
                        plan_msg,
                        py_mc,
                        read_back_name="",
                        fixture_msg=fixture,
                        pdk_msg=pdk,
                    )

        bad_undecl = compare_pb2.CompileSimulationResponse()
        bad_undecl.CopyFrom(mc_base_resp)
        bad_undecl.request.deck = bad_undecl.request.deck.replace(
            "alterparam ledare_mm_0=", "alterparam ledare_mm_999=", 1
        )
        _recompute_digest(bad_undecl)
        with self.assertRaisesRegex(
            AssertionError, "without positive dealt-MC eligibility"
        ):
            compare._compare_compiled_simulation(
                _StubWorker(compare_pb2.Response(compile_simulation=bad_undecl)),
                "mc_undecl",
                mc_cond,
                plan_msg,
                py_mc,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )

        # 5. Unknown top-level protobuf field (field 100) on a dealt MC
        #    SessionRequest MUST fail even when the dealt value difference is valid
        #    and `digest` is recomputed.
        unknown_field_resp = compare_pb2.CompileSimulationResponse()
        unknown_field_resp.CopyFrom(ok_mc)
        # Field 100, wire type 0 (varint): tag = (100 << 3) | 0 = 800 -> b"\xa0\x06\x01".
        raw_with_unknown = (
            unknown_field_resp.request.SerializeToString(deterministic=True)
            + b"\xa0\x06\x01"
        )
        unknown_field_resp.request.Clear()
        unknown_field_resp.request.ParseFromString(raw_with_unknown)
        self.assertEqual(
            unknown_field_resp.request.SerializeToString(deterministic=True),
            raw_with_unknown,
        )
        _recompute_digest(unknown_field_resp)
        with self.assertRaisesRegex(
            AssertionError, "MC-mismatch normalized SessionRequest bytes differ"
        ):
            compare._compare_compiled_simulation(
                _StubWorker(
                    compare_pb2.Response(compile_simulation=unknown_field_resp)
                ),
                "mc_unknown_field_100",
                mc_cond,
                plan_msg,
                py_mc,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )

        # 6. Stray `alterparam ledare_mm_0=...` outside the compiler's `setseed`
        #    draw block is NEVER stripped and MUST fail.
        stray_alter = compare_pb2.CompileSimulationResponse()
        stray_alter.CopyFrom(ok_mc)
        stray_alter.request.deck = stray_alter.request.deck.replace(
            ".endc\n", "alterparam ledare_mm_0=0.5\n.endc\n", 1
        )
        _recompute_digest(stray_alter)
        with self.assertRaisesRegex(
            AssertionError, "stripped deck differs outside dealt values"
        ):
            compare._compare_compiled_simulation(
                _StubWorker(compare_pb2.Response(compile_simulation=stray_alter)),
                "mc_stray_alter",
                mc_cond,
                plan_msg,
                py_mc,
                read_back_name="",
                fixture_msg=fixture,
                pdk_msg=pdk,
            )

        # Direct `_strip_dealt_mc_request` unit checks: missing sign, out-of-bounds
        # offset, and declared param without matching setseed block all return None.
        out_seed1 = [session_pb2.Output(name="1_0.raw", plot_prefix="operating point")]
        self.assertIsNone(
            compare._strip_dealt_mc_request(
                session_pb2.SessionRequest(
                    deck=".param ledare_mm_0=0\nalterparam ledare_mm_0=0.5\n",
                    outputs=out_seed1,
                ),
                0,
                (),
            )
        )
        self.assertIsNone(
            compare._strip_dealt_mc_request(
                session_pb2.SessionRequest(
                    deck=(
                        ".param ledare_sign=1\n.param ledare_mm_0=0\n"
                        ".param ledare_mm_1=0\n.control\nset filetype=binary\n"
                        "setseed 1\nalterparam ledare_sign=1\n"
                        "alterparam ledare_mm_0=0.5\nmc_source\nsave v(a)\n.endc\n"
                    ),
                    outputs=out_seed1,
                ),
                0,
                (),
            )
        )
        self.assertIsNone(
            compare._strip_dealt_mc_request(
                session_pb2.SessionRequest(
                    deck=(
                        ".param ledare_sign=1\n.param ledare_mm_0=0\n"
                        ".control\nset filetype=binary\nsetseed 1\n"
                        "alterparam ledare_sign=1\nalterparam ledare_mm_0=0.5\n"
                        "mc_source\nsave v(a)\n.endc\n"
                    ),
                    outputs=out_seed1,
                ),
                9999,
                (),
            )
        )

    def test_deck_coverage_and_compare_pool_sample2_seed_guard(self) -> None:
        """Verifies `_verify_deck_coverage` checks every round, every
        `PreparedSession` field, and every stage's `StressedSession`s, AND that
        `compare_pool` invokes Rust `compile_simulation` on every distinct
        `(fixture, condition, plan)` including `sample=2` in an MC chunk."""
        # 1. Direct `_verify_deck_coverage` checks.
        ok_st = preparation_pb2.StressedSession(
            digest="d" * 64,
            mismatch_models=False,
            read_back="show",
            mosfets=1,
            fingers=1,
            modules=[
                preparation_pb2.StressedModule(
                    module="dut", instances=1, scaled=1, scales=[0.0]
                )
            ],
        )
        ok_deck = compare._DeckRecord(
            digest="d" * 64,
            rust_digest="d" * 64,
            seed=2,
            commands=("option reltol=1e-4\nop",),
            plot_prefixes=("operating point",),
            mismatch_models=False,
            shared=100,
            seams=(150,),
            estimates=(),
            added=(),
            read_back="show",
            mosfets=1,
            fingers=1,
            probes=(),
            stressed=ok_st,
            differing_mc=False,
            request_bytes=200,
        )
        ok_inv = preparation_pb2.PreparedInvocation(
            id="c1",
            complete=True,
            stages=1,
            sessions=[
                preparation_pb2.PreparedSession(
                    digest="d" * 64,
                    seed=2,
                    commands=["option reltol=1e-4\nop"],
                    plot_prefixes=["operating point"],
                    mismatch_models=False,
                    shared=100,
                    seams=[150],
                    read_back="show",
                    mosfets=1,
                    fingers=1,
                )
            ],
            stressed=[ok_st],
        )
        req_keys = {("c1", 0, 0)}
        compare._verify_deck_coverage({"c1": ok_inv}, req_keys, {("c1", 0, 0): ok_deck})

        # Decided 4 allows rust_digest != session.digest ONLY when
        # mismatch_models=True, seed > 0, and differing_mc=True.
        ok_mc_st = preparation_pb2.StressedSession()
        ok_mc_st.CopyFrom(ok_st)
        ok_mc_st.mismatch_models = True
        ok_mc_inv = preparation_pb2.PreparedInvocation()
        ok_mc_inv.CopyFrom(ok_inv)
        ok_mc_inv.sessions[0].mismatch_models = True
        ok_mc_inv.stressed[0].mismatch_models = True
        diff_mc_ok = replace(
            ok_deck,
            mismatch_models=True,
            stressed=ok_mc_st,
            rust_digest="e" * 64,
            differing_mc=True,
        )
        compare._verify_deck_coverage(
            {"c1": ok_mc_inv}, req_keys, {("c1", 0, 0): diff_mc_ok}
        )
        diff_non_mc = replace(ok_deck, rust_digest="e" * 64, differing_mc=False)
        with self.assertRaisesRegex(
            AssertionError, "non-MC-mismatch simulation .* distinct Rust digest"
        ):
            compare._verify_deck_coverage(
                {"c1": ok_inv}, req_keys, {("c1", 0, 0): diff_non_mc}
            )
        # Digest bijection collision: two distinct Python digests mapping to the
        # same Rust digest MUST fail.
        inv2 = preparation_pb2.PreparedInvocation()
        inv2.CopyFrom(ok_mc_inv)
        inv2.id = "c2"
        inv2.sessions[0].digest = "f" * 64
        inv2.stressed[0].digest = "f" * 64
        st2 = preparation_pb2.StressedSession()
        st2.CopyFrom(ok_mc_st)
        st2.digest = "f" * 64
        colliding = replace(diff_mc_ok, digest="f" * 64, stressed=st2)
        with self.assertRaisesRegex(
            AssertionError, "Decided 4 digest bijection collision"
        ):
            compare._verify_deck_coverage(
                {"c1": ok_mc_inv, "c2": inv2},
                {("c1", 0, 0), ("c2", 0, 0)},
                {("c1", 0, 0): diff_mc_ok, ("c2", 0, 0): colliding},
            )

        with self.assertRaisesRegex(AssertionError, "deck coverage mismatch: missing"):
            compare._verify_deck_coverage({"c1": ok_inv}, req_keys, {})

        bad_seed_inv = preparation_pb2.PreparedInvocation()
        bad_seed_inv.CopyFrom(ok_inv)
        bad_seed_inv.sessions[0].seed = 1
        with self.assertRaisesRegex(AssertionError, "deck PreparedSession"):
            compare._verify_deck_coverage(
                {"c1": bad_seed_inv}, req_keys, {("c1", 0, 0): ok_deck}
            )

        bad_st_inv = preparation_pb2.PreparedInvocation()
        bad_st_inv.CopyFrom(ok_inv)
        bad_st_inv.stressed[0].modules[0].scales[:] = [-0.0]
        with self.assertRaisesRegex(
            AssertionError, r"deck StressedSession\[0\] module"
        ):
            compare._verify_deck_coverage(
                {"c1": bad_st_inv}, req_keys, {("c1", 0, 0): ok_deck}
            )

        # 2. End-to-end `compare_pool` on a 2-sample MC chunk (`sample=1` and
        #    `sample=2` sharing `mc_session=2`): Rust MUST be called for BOTH
        #    samples, and an injected seed=1 bug on sample=2 MUST fail.
        pdk = _minimal_pdk(mc_session=2)
        pdk.simulation.ClearField("stress_subcircuits")
        dut_ext = (
            ".subckt dut a y\nXM1 y a y y nfet w=1 l=0.28 sa=0.265 sb=0.265\n.ends\n"
        )
        fixture = _minimal_testbench_fixture(external_spice=dut_ext)
        fixture.annotated[0].units.units.add(
            instance="XM1", device="M1", index=0, cell="nfet"
        )
        ci = protocol_pb2.CompileInputs(
            pdk=pdk,
            fixtures={"ext": fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id="mc_1",
                    fixture="ext",
                    condition=_minimal_condition(sample=1, mismatch=True),
                ),
                protocol_pb2.CompileCall(
                    id="mc_2",
                    fixture="ext",
                    condition=_minimal_condition(sample=2, mismatch=True),
                ),
            ],
        )
        with tempfile.TemporaryDirectory() as td:
            cd_path, manifest, inputs, plans, finals = self._write_pool_files(
                Path(td),
                compile_inputs=ci,
                stages=1,
                type_name="mc_chunk",
            )
            with _RecordingWorker(_compare_main_path()) as worker:
                stats = compare.compare_pool(
                    worker,
                    cd_path,
                    manifest_path=manifest,
                    stages=1,
                    expected_types=("mc_chunk",),
                    empty_pool=False,
                    inputs_by_type=inputs,
                    plans_by_stage=plans,
                    final_plans_by_type=finals,
                )
                self.assertEqual(stats.deck.planned_simulations, 2)
                self.assertEqual(stats.deck.unique_calls, 2)
                self.assertEqual(stats.deck.byte_identical, 2)
                self.assertEqual(stats.deck.mc_mismatch, 2)
                self.assertEqual(stats.deck.differing_mc_sims, 0)
                cs_reqs = [
                    r.compile_simulation
                    for r in worker.requests
                    if r.WhichOneof("kind") == "compile_simulation"
                ]
                self.assertEqual([r.condition.sample for r in cs_reqs], [1, 2])

            # Inject a Rust bug that returns seed=1 on sample=2 -> MUST fail.
            with _RecordingWorker(_compare_main_path()) as real_worker:
                orig_call = real_worker.call

                def _bad_s2_seed_call(
                    req: compare_pb2.Request,
                ) -> compare_pb2.Response:
                    resp = orig_call(req)
                    if (
                        req.WhichOneof("kind") == "compile_simulation"
                        and req.compile_simulation.condition.sample == 2
                    ):
                        mut = compare_pb2.Response()
                        mut.CopyFrom(resp)
                        mut.compile_simulation.seed = 1
                        return mut
                    return resp

                with mock.patch.object(
                    real_worker, "call", side_effect=_bad_s2_seed_call
                ):
                    with self.assertRaisesRegex(
                        AssertionError, "seed mismatch: python=2, rust=1"
                    ):
                        compare.compare_pool(
                            real_worker,
                            cd_path,
                            manifest_path=manifest,
                            stages=1,
                            expected_types=("mc_chunk",),
                            empty_pool=False,
                            inputs_by_type=inputs,
                            plans_by_stage=plans,
                            final_plans_by_type=finals,
                        )

            # Inject a Rust non-dealt deck bug ONLY on sample=2 -> cached fast
            # path sees request_matched=False, falls back, and MUST fail.
            with _RecordingWorker(_compare_main_path()) as real_worker:
                orig_call = real_worker.call

                def _bad_s2_deck_call(
                    req: compare_pb2.Request,
                ) -> compare_pb2.Response:
                    if (
                        req.WhichOneof("kind") == "compile_simulation"
                        and req.compile_simulation.condition.sample == 2
                    ):
                        # Fetch full request from Rust, mutate non-dealt line.
                        full_req = compare_pb2.Request()
                        full_req.CopyFrom(req)
                        full_req.compile_simulation.expected_request_sha256 = ""
                        resp = orig_call(full_req)
                        mut = compare_pb2.Response()
                        mut.CopyFrom(resp)
                        mut.compile_simulation.request_matched = False
                        mut.compile_simulation.request.deck = (
                            mut.compile_simulation.request.deck.replace(
                                ".temp 27.0", ".temp 27.00"
                            )
                        )
                        mut.compile_simulation.digest = hashlib.sha256(
                            mut.compile_simulation.request.SerializeToString(
                                deterministic=True
                            )
                        ).hexdigest()
                        return mut
                    return orig_call(req)

                with mock.patch.object(
                    real_worker, "call", side_effect=_bad_s2_deck_call
                ):
                    with self.assertRaisesRegex(
                        AssertionError, "stripped deck differs outside dealt values"
                    ):
                        compare.compare_pool(
                            real_worker,
                            cd_path,
                            manifest_path=manifest,
                            stages=1,
                            expected_types=("mc_chunk",),
                            empty_pool=False,
                            inputs_by_type=inputs,
                            plans_by_stage=plans,
                            final_plans_by_type=finals,
                        )

            # 3. Reviewer P1 split-session injection: mutating ONE dealt value
            #    in Rust ONLY for sample=1 (while sample=2 keeps Python's digest)
            #    splits the shared MC session across two digests and MUST fail
            #    Decided 4's 1-to-1 bijection check; mutating BOTH samples
            #    identically MUST pass.
            def _mutate_dealt_value(
                orig_fn: Callable[[compare_pb2.Request], compare_pb2.Response],
                req: compare_pb2.Request,
                *,
                samples: set[int],
            ) -> compare_pb2.Response:
                if (
                    req.WhichOneof("kind") == "compile_simulation"
                    and req.compile_simulation.condition.sample in samples
                ):
                    full_req = compare_pb2.Request()
                    full_req.CopyFrom(req)
                    full_req.compile_simulation.expected_request_sha256 = ""
                    resp = orig_fn(full_req)
                    mut = compare_pb2.Response()
                    mut.CopyFrom(resp)
                    cs = mut.compile_simulation
                    m = re.search(
                        r"(alterparam ledare_mm_0=)([^\r\n]+)", cs.request.deck
                    )
                    assert m is not None
                    new_val = "0.123456789012345"
                    delta = len(new_val) - len(m.group(2))
                    start, end = m.span(2)
                    cs.request.deck = (
                        cs.request.deck[:start] + new_val + cs.request.deck[end:]
                    )
                    cs.shared += delta
                    cs.seams[:] = [s + delta for s in cs.seams]
                    cs.request_matched = False
                    cs.digest = hashlib.sha256(
                        cs.request.SerializeToString(deterministic=True)
                    ).hexdigest()
                    return mut
                return orig_fn(req)

            with _RecordingWorker(_compare_main_path()) as real_worker:
                orig_call = real_worker.call
                with mock.patch.object(
                    real_worker,
                    "call",
                    side_effect=lambda req: _mutate_dealt_value(
                        orig_call, req, samples={1}
                    ),
                ):
                    with self.assertRaisesRegex(
                        AssertionError, "Decided 4 digest bijection split"
                    ):
                        compare.compare_pool(
                            real_worker,
                            cd_path,
                            manifest_path=manifest,
                            stages=1,
                            expected_types=("mc_chunk",),
                            empty_pool=False,
                            inputs_by_type=inputs,
                            plans_by_stage=plans,
                            final_plans_by_type=finals,
                        )

            with _RecordingWorker(_compare_main_path()) as real_worker:
                orig_call = real_worker.call
                with mock.patch.object(
                    real_worker,
                    "call",
                    side_effect=lambda req: _mutate_dealt_value(
                        orig_call, req, samples={1, 2}
                    ),
                ):
                    stats_paired = compare.compare_pool(
                        real_worker,
                        cd_path,
                        manifest_path=manifest,
                        stages=1,
                        expected_types=("mc_chunk",),
                        empty_pool=False,
                        inputs_by_type=inputs,
                        plans_by_stage=plans,
                        final_plans_by_type=finals,
                    )
                    self.assertEqual(stats_paired.deck.differing_mc_sims, 2)
                    self.assertEqual(stats_paired.deck.byte_identical, 0)

    def test_deck_unicode_soacheck_and_missing_schematic_child_refusal_parity(
        self,
    ) -> None:
        """Verifies Step 4f-1b P3 review fixes:
        1. `set \\u017foacheck` (U+017F) in `spiceinit` is refused by both
           Python and Rust with identical error text.
        2. Missing child `'review_missing_schem_child'` in an extracted
           fixture's annotated schematic raises `KeyError: 'review_missing_schem_child'`
           in Python and emits exact `KeyError: 'review_missing_schem_child'`
           in Rust."""
        pdk_soacheck = _minimal_pdk()
        pdk_soacheck.simulation.ClearField("stress_subcircuits")
        pdk_soacheck.simulation.spiceinit.append("set \u017foacheck")
        fixture = _minimal_testbench_fixture()
        plan_msg = compile_pb2.Simulation(
            analyses=[compile_pb2.Analysis(op=compile_pb2.Op())]
        )
        cond_msg = _minimal_condition()

        pdk_obj = compare.compile_lib.Pdk(pdk_soacheck)
        built = protocol_lib.fixture_of(fixture, pdk_soacheck)
        with self.assertRaises(compare.simulator.SimulationError) as py_soa_err:
            protocol_lib.planned(
                built,
                protocol_lib.condition_of(cond_msg, pdk_obj),
                protocol_lib.simulation_of(plan_msg),
            )
        with _RecordingWorker(_compare_main_path()) as worker:
            rs_soa = worker.call(
                compare_pb2.Request(
                    compile_simulation=compare_pb2.CompileSimulationRequest(
                        fixture=fixture,
                        pdk=pdk_soacheck,
                        condition=cond_msg,
                        simulation=plan_msg,
                    )
                )
            ).compile_simulation
        self.assertEqual(rs_soa.error, str(py_soa_err.exception))

        # 2. Missing child in extracted fixture's annotated schematic.
        pdk_clean = _minimal_pdk()
        pdk_clean.simulation.ClearField("stress_subcircuits")
        deferred_schem = circuit_pb2.Package(
            top="schem_top",
            modules=[
                circuit_pb2.Module(
                    name="schem_top",
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    netlist=circuit_pb2.Netlist(
                        nets=["a"],
                        instances=[
                            circuit_pb2.Instance(
                                name="XINNER", module="review_missing_schem_child"
                            )
                        ],
                    ),
                )
            ],
        )
        missing_child_fix = _minimal_testbench_fixture(
            external_spice=".subckt dut a y\n.ends\n"
        )
        missing_child_fix.annotated[0].schematic.CopyFrom(deferred_schem)
        built_missing = protocol_lib.fixture_of(missing_child_fix, pdk_clean)
        pdk_clean_obj = compare.compile_lib.Pdk(pdk_clean)
        with self.assertRaises(KeyError) as py_key_err:
            protocol_lib.planned(
                built_missing,
                protocol_lib.condition_of(cond_msg, pdk_clean_obj),
                protocol_lib.simulation_of(plan_msg),
            )
        py_key_line = f"{type(py_key_err.exception).__name__}: {py_key_err.exception}"
        self.assertEqual(py_key_line, "KeyError: 'review_missing_schem_child'")
        with _RecordingWorker(_compare_main_path()) as worker:
            rs_key = worker.call(
                compare_pb2.Request(
                    compile_simulation=compare_pb2.CompileSimulationRequest(
                        fixture=missing_child_fix,
                        pdk=pdk_clean,
                        condition=cond_msg,
                        simulation=plan_msg,
                    )
                )
            ).compile_simulation
        self.assertEqual(rs_key.error, py_key_line)


if __name__ == "__main__":
    unittest.main()
