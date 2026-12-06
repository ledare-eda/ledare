# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The bench's fixtures simulated through its types, on both PDKs: its
instances as its spec's tests call them, at the nominal corner and
temperature, each run alone by its type (`data_run.call` and `measured`, on
the block under test of bench_calls.py), as the spec
measures it or with a finer step, another integration or other samples.
The types' arithmetic and plans are their own tests' (measurements/code_transfer_test.py,
measurements/code_transition_test.py)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import numpy as np

from blocks.current_dac import bench_calls
from blocks.current_dac.current_dac_pb2 import (
    CurrentDacParameters,
    CurrentDacRequirements,
)
from blocks.current_dac.measurements.code_transfer import CodeTransfer, levels
from blocks.current_dac.measurements.code_transfer_pb2 import (
    CodeTransferParameters,
    TransferCurve,
)
from blocks.current_dac.measurements.code_transition import CodeTransition as Transition
from blocks.current_dac.measurements.code_transition_pb2 import (
    CodeTransition,
    CodeTransitionParameters,
)
from ledare import block as block_lib
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim import kernel
from ledare.spec import data_run, data_spec
from ledare.spec.dut import dut_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import held
from ledare.spec.measurements.measurement_type import Fixture
from ledare.spec.measurements.protocol import results_of, simulation_proto
from ledare.spec.preparation_pb2 import WorkflowState
from third_party.python import sharded_unittest

CURRENT_DAC = block_lib.load("//blocks/current_dac:current_dac")
current_dac = CURRENT_DAC.generator


class _Dac:
    """The DAC's schematic on a PDK, as its spec's tests call its bench's
    instances, with the devices' mismatch where `sampled`."""

    def __init__(self, name: str, *, sampled: bool = False) -> None:
        self.pdk = pdk_testing.load(name)
        params = CURRENT_DAC.parameters(name, CurrentDacParameters)
        self.reference = value_in(params.reference_current, "A")
        self.block: dut_pb2.BlockUnderTest = bench_calls.under_test(
            params, self.pdk, current_dac(params, self.pdk), sampled=sampled
        )
        self.found = data_spec.found_of(bench_calls.SPEC)

    def call(
        self,
        test: str,
        *,
        supply_scale: float = 1.0,
        sample: int = 0,
        **swept: float,
    ) -> data_run.PlannedCalls:
        return data_run.call(
            self.found,
            self.block,
            test,
            self.pdk,
            supply_scale=supply_scale,
            sample=sample,
            swept=swept,
        )

    def transfer(self, requests: data_run.PlannedCalls) -> TransferCurve:
        return data_run.measured(CodeTransfer, requests, self.pdk, TransferCurve)

    def transition(
        self,
        *,
        supply_scale: float = 1.0,
        transition: int = 2,
        observe_s: float | None = None,
        max_step_s: float | None = None,
        trapezoidal: bool = False,
        sample_s: tuple[float, ...] | None = None,
    ) -> CodeTransition:
        """The spec's code transition `transition`, 3 to 4 unless another,
        observed for `observe_s`, at most `max_step_s` a step, read at
        `sample_s`, where given, otherwise as the spec measures it."""
        requests = self.call(
            "test_code_transition", supply_scale=supply_scale, transition=transition
        )
        parameters = data_run.parameters_of(requests, CodeTransitionParameters)
        if observe_s is not None:
            parameters.observe.CopyFrom(Quantity(value=observe_s, unit="s"))
        if max_step_s is not None:
            parameters.max_step.CopyFrom(Quantity(value=max_step_s, unit="s"))
        parameters.trapezoidal = trapezoidal
        if sample_s is not None:
            del parameters.samples[:]
            parameters.samples.extend(Quantity(value=t, unit="s") for t in sample_s)
        return data_run.measured(
            Transition,
            data_run.with_parameters(requests, parameters),
            self.pdk,
            CodeTransition,
        )


class BenchTest(unittest.TestCase):
    def test_clamps_and_controls(self) -> None:
        """Code 5's operating point of the transfer with outp clamped at the
        lowest of the receiver's range and outn at its highest: the outputs
        at their clamps' voltages and every control at its code's level, on
        both PDKs."""
        for name in CURRENT_DAC.processes:
            dac = _Dac(name)
            planned = dac.call("test_transfer", output_case=3)
            (request,) = planned.requests.requests
            (compile_call,) = planned.compile_inputs.calls
            fixture_msg = planned.compile_inputs.fixtures[request.fixture]
            view = Fixture(planned.requests.views[request.fixture])
            parameters = data_run.parameters_of(planned, CodeTransferParameters)
            simulation = CodeTransfer().plan(parameters, view)[5]
            required = CURRENT_DAC.requirements(name, CurrentDacRequirements)
            (compiled_resp,) = compile_responses(
                planned.compile_inputs,
                protocol_pb2.Responses(
                    responses=[
                        protocol_pb2.Response(
                            id=request.id,
                            planned=protocol_pb2.Planned(
                                plans=[simulation_proto(simulation)]
                            ),
                        )
                    ]
                ),
                pdk=dac.pdk,
            ).responses
            assert compiled_resp.WhichOneof("outcome") == "planned", compiled_resp
            (compiled_sim,) = compiled_resp.planned.simulations
            ngspice, environment = kernel.ngspice()
            with self.subTest(pdk=name), tempfile.TemporaryDirectory() as directory:
                kernel.execute(
                    compiled_sim.request,
                    pdk_lib.models_root(dac.pdk),
                    ngspice,
                    environment,
                    timeout=120,
                    directory=Path(directory),
                )
                decoded = held(
                    compiled_sim.session,
                    Path(directory),
                    fixture_msg,
                    compiled_sim.probes,
                )
                (point,) = results_of(
                    [decoded.result], WorkflowState(), decoded.plots
                ).sessions[0]
                vdd = dac.pdk.device_class(
                    compile_call.condition.supply_class
                ).nominal_supply * value_in(compile_call.condition.supply_scale, "1")
                self.assertAlmostEqual(
                    point.scalar_v("outp"),
                    value_in(required.lowest_output_per_supply, "1") * vdd,
                )
                self.assertAlmostEqual(
                    point.scalar_v("outn"),
                    value_in(required.highest_output_per_supply, "1") * vdd,
                )
                for control, level in zip(
                    ("a", "an", "b", "bn", "c", "cn"),
                    levels(5, 6, vdd),
                    strict=True,
                ):
                    self.assertAlmostEqual(point.scalar_v(control), level)
                self.assertEqual(
                    [point.scalar_v(control) > vdd / 2 for control in ("a", "b", "c")],
                    [True, False, True],
                )

    def test_current_is_conserved(self) -> None:
        """Each output's current rises or falls with the code, and their sum
        stays the array's, both outputs at the middle of the receiver's
        range, on both PDKs."""
        for name in CURRENT_DAC.processes:
            dac = _Dac(name)
            with self.subTest(pdk=name):
                curve = dac.transfer(dac.call("test_transfer", output_case=1))
                outp, outn = np.array(curve.outp), np.array(curve.outn)
                self.assertTrue(np.all(np.diff(outp) > 0))
                self.assertTrue(np.all(np.diff(outn) < 0))
                total = outp + outn
                self.assertLess(float(np.ptp(total)), 1e-3 * dac.reference)
                np.testing.assert_allclose(total, 8 * dac.reference, rtol=0.03)

    def test_every_code_sees_one_realization(self) -> None:
        """A Monte Carlo sample's transfer, the matching test's, sees one
        realization of M0 at every code, each code's simulation alone, and
        another sample a different one, on both PDKs."""
        for name in CURRENT_DAC.processes:
            dac = _Dac(name, sampled=True)
            with self.subTest(pdk=name):
                # Each code must see the same physical realization of M0.
                # A second sample must differ, so a disabled mismatch model
                # cannot make this correlation check pass vacuously.
                first, second = (
                    dac.transfer(dac.call("test_matching", sample=k)) for k in (1, 2)
                )
                inputs = [value_in(v, "V") for v in first.input_voltage]
                self.assertLess(float(np.ptp(inputs)), 1e-8)
                self.assertGreater(
                    abs(inputs[0] - value_in(second.input_voltage[0], "V")), 1e-6
                )


class TransitionTest(unittest.TestCase):
    def test_transitions_converge(self) -> None:
        """A code's transition up and down settles to the operating points
        of its codes into the same receiver, the transfer's into it, alike
        at a finer step, on both PDKs."""
        for name in CURRENT_DAC.processes:
            dac = _Dac(name)
            reference = dac.reference
            with self.subTest(pdk=name):
                # The error at 500 ns, the settling time, and at the
                # window's end, 600 ns, and the settling into 0.05 LSB.
                samples = (5e-07, 6e-07)
                coarse = dac.transition(sample_s=samples)
                fine = dac.transition(max_step_s=5e-11, sample_s=samples)
                falling = dac.transition(transition=3, sample_s=samples)
                loaded = dac.transfer(
                    dac.call("test_transfer_into_receiver", output_case=5)
                )
                differential = np.array(loaded.outp) - np.array(loaded.outn)
                for response in (coarse, falling):
                    before, after = response.before_code, response.after_code
                    self.assertAlmostEqual(
                        float(response.differential[0]),
                        float(differential[before]),
                        delta=1e-6 * reference,
                    )
                    self.assertAlmostEqual(
                        value_in(response.final_differential, "A"),
                        float(differential[after]),
                        delta=1e-6 * reference,
                    )
                    self.assertLess(abs(value_in(response.error[1], "LSB")), 0.1)
                    self.assertAlmostEqual(float(response.time[-1]), 600e-9)
                self.assertEqual((coarse.before_code, coarse.after_code), (3, 4))
                self.assertEqual((falling.before_code, falling.after_code), (4, 3))
                self.assertGreater(
                    float(coarse.differential[-1] - coarse.differential[0]), 0
                )
                self.assertLess(
                    float(falling.differential[-1] - falling.differential[0]), 0
                )
                self.assertAlmostEqual(
                    value_in(coarse.error[0], "LSB"),
                    value_in(fine.error[0], "LSB"),
                    delta=0.005,
                )
                self.assertLessEqual(value_in(coarse.settling, "s"), 500e-9)
                self.assertLessEqual(value_in(fine.settling, "s"), 500e-9)
                self.assertGreater(value_in(coarse.drive_energy, "J"), 0)
                self.assertAlmostEqual(
                    value_in(coarse.drive_energy, "J"),
                    value_in(fine.drive_energy, "J"),
                    delta=0.05 * value_in(fine.drive_energy, "J"),
                )


class EdgeTest(unittest.TestCase):
    def test_the_edge_converges(self) -> None:
        """The nanosecond peak and the initial band entry, at two fine steps
        and with the trapezoidal method, on both PDKs."""
        for name in CURRENT_DAC.processes:
            dac = _Dac(name)
            with self.subTest(pdk=name):
                # The transitions' sampled recovery (TransitionTest)
                # converges with a coarser step than the nanosecond peak and
                # initial band entry. Refine those measurements in a shorter
                # window, which the spec's sample at the settling time is
                # beyond.
                peak_coarse = dac.transition(
                    observe_s=5e-08, max_step_s=2e-11, sample_s=()
                )
                peak_fine = dac.transition(
                    observe_s=5e-08, max_step_s=1e-11, sample_s=()
                )
                self.assertAlmostEqual(
                    value_in(peak_coarse.bias_kick, "V"),
                    value_in(peak_fine.bias_kick, "V"),
                    delta=max(1e-6, 0.01 * value_in(peak_fine.bias_kick, "V")),
                )
                self.assertAlmostEqual(
                    value_in(peak_coarse.settling, "s"),
                    value_in(peak_fine.settling, "s"),
                    delta=50e-12,
                )
                self.assertAlmostEqual(
                    value_in(peak_coarse.drive_energy, "J"),
                    value_in(peak_fine.drive_energy, "J"),
                    delta=0.02 * value_in(peak_fine.drive_energy, "J"),
                )
                # A second integration method guards against Gear merely
                # damping a real edge response. Compare at a refined step.
                trapezoidal = dac.transition(
                    observe_s=5e-08, max_step_s=1e-11, trapezoidal=True, sample_s=()
                )
                self.assertAlmostEqual(
                    value_in(peak_fine.bias_kick, "V"),
                    value_in(trapezoidal.bias_kick, "V"),
                    delta=max(1e-6, 0.01 * value_in(trapezoidal.bias_kick, "V")),
                )
                self.assertAlmostEqual(
                    value_in(peak_fine.drive_energy, "J"),
                    value_in(trapezoidal.drive_energy, "J"),
                    delta=0.02 * value_in(trapezoidal.drive_energy, "J"),
                )


class FiniteReceiverTest(unittest.TestCase):
    def test_finite_receiver_has_no_late_raw_current_excursions(self) -> None:
        """A sampled interpolation must not conceal alternating late errors.

        At GF180's high nominal-corner supply, the full-scale transition
        with a zero-impedance clamp exhibited trapezoidal numerical ringing.
        Check every late raw sample of the spec's transition from 0 to 7
        into the receiver's 100 ohm, and repeat with a 50 ps maximum time
        step.
        """
        dac = _Dac("gf180mcuD")
        coarse = dac.transition(supply_scale=1.1, transition=0)
        fine = dac.transition(supply_scale=1.1, transition=0, max_step_s=5e-11)
        self.assertEqual((coarse.before_code, coarse.after_code), (0, 7))
        for response in (coarse, fine):
            late = np.array(response.time) >= 500e-9
            self.assertGreater(int(np.count_nonzero(late)), 100)
            final = value_in(response.final_differential, "A")
            error_lsb = (np.array(response.differential)[late] - final) / (
                2 * dac.reference
            )
            self.assertLess(float(np.max(np.abs(error_lsb))), 0.05)
            self.assertLessEqual(value_in(response.settling, "s"), 500e-9)
        self.assertAlmostEqual(
            value_in(coarse.error[0], "LSB"),
            value_in(fine.error[0], "LSB"),
            delta=0.005,
        )


if __name__ == "__main__":
    sharded_unittest.main()
