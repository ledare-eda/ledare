# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests for `ledare/sim/compile/compare.py` covering manifest completeness
and non-empty-artifact refusals, fixture/gradient resolution, complete `Output`
parity, Monte Carlo session seed coverage, and signed-zero stress deduplication."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import cell_devices_pb2, pdk_pb2
from ledare.quantity.quantity import Quantity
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
        simulation=pdk_pb2.Simulation(
            monte_carlo_session=mc_session,
            mosfet_parameters=["w", "l", "sa", "sb"],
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
) -> compile_pb2.Fixture:
    modules = [
        circuit_pb2.Module(
            name="tb",
            kind=circuit_pb2.Module.TESTBENCH,
            netlist=circuit_pb2.Netlist(
                instances=[
                    circuit_pb2.Instance(name="DUT", module="dut"),
                ]
            ),
        ),
    ]
    if external_spice is not None:
        modules.append(
            circuit_pb2.Module(
                name="dut",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                external_spice=circuit_pb2.ExternalSpice(spice=external_spice),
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
    if with_places or stress_scale is not None:
        ann = fixture.annotated.add(module="dut")
        if with_places:
            ann.places.SetInParent()
            ann.places.places.extend(places)
        if stress_scale is not None:
            ann.stress_scale = stress_scale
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
        manifest = preparation_pb2.Preparation(
            identity=_TEST_IDENTITY,
            seen_requests=["d" * 64] if compile_inputs.calls else [],
            invocations=[
                preparation_pb2.PreparedInvocation(
                    id=call.id,
                    complete=True,
                    stages=inv_stages,
                    sessions=[preparation_pb2.PreparedSession(digest="d" * 64)],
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
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            ci = protocol_pb2.CompileInputs(
                pdk=_minimal_pdk(mc_session=8),
                fixtures={"f0": _minimal_testbench_fixture()},
                calls=[
                    protocol_pb2.CompileCall(
                        id="mc30",
                        fixture="f0",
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


if __name__ == "__main__":
    unittest.main()
