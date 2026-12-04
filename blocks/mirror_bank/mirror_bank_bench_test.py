# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The bench's output step simulated through OutputStep on both PDKs: its
instance as its spec's test calls it, at the nominal corner and temperature,
each step direction, run alone by its type (`data_run.call` and
`measured`), with the window's end sampled too, another output stepped
down, and at a finer step. Its arithmetic, plan and refusals are its own
test's (measurements/output_step_test.py)."""

from __future__ import annotations

import math
import unittest
from typing import cast

import numpy as np
from google.protobuf.message import Message

from blocks.mirror_bank.measurements import output_step_pb2
from blocks.mirror_bank.measurements.output_step import OutputStep
from blocks.mirror_bank.measurements.output_step_pb2 import OutputStepParameters
from blocks.mirror_bank.mirror_bank_pb2 import (
    MirrorBankParameters,
    MirrorBankRequirements,
)
from ledare import block as block_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.runfiles import own_path
from ledare.schematic.schematic import Generator
from ledare.spec import data_run, data_spec
from ledare.spec.conditions import nominal
from ledare.spec.dut import dut as dut_lib
from ledare.spec.dut import dut_pb2
from ledare.spec.measurements import analysis

MIRROR_BANK = block_lib.load("//blocks/mirror_bank:mirror_bank")
mirror_bank = MIRROR_BANK.generator

# The bank's spec of data, by its path in the runfiles.
_SPEC = own_path("blocks/mirror_bank/mirror_bank_verification_data_spec.binpb")

# Each output's error at 20 ns, the spec's, and at the window's end; and
# its recovery within 1 % and 0.2 %, the spec's.
_SAMPLES_S = (2e-8, 4e-7)


class _Bank:
    """The bank's schematic on a PDK, as its spec's tests call its bench's
    instances."""

    def __init__(self, name: str) -> None:
        self.pdk = pdk_testing.load(name)
        params = MIRROR_BANK.parameters(name, MirrorBankParameters)
        schematic = mirror_bank(params, self.pdk)
        self.block: dut_pb2.BlockUnderTest = dut_lib.block_under_test(
            label="//blocks/mirror_bank:mirror_bank",
            reference=mirror_bank.reference,
            generator=cast(Generator[Message], mirror_bank),
            parameters=params,
            requirements=MIRROR_BANK.requirements(name, MirrorBankRequirements),
            pdk=self.pdk,
            schematic=schematic,
            dut=schematic,
            lvs=None,
            places=None,
            area=None,
            coupling=False,
            estimated=(),
            stressed=(),
            declined=(),
            overrides={},
            process="blocks.process",
            cases=False,
        )
        self.found = data_spec.found_of(_SPEC)

    def step(
        self,
        direction: float,
        *,
        stepped: str | None = None,
        max_step_s: float | None = None,
    ) -> output_step_pb2.OutputStep:
        """The spec's output step of `direction`, 1 up and -1 down, with
        the window's end sampled too, of the `stepped` ammeter's output
        unless the spec's, and at a longest step of `max_step_s` where
        given."""
        requests = data_run.call(
            self.found,
            self.block,
            "test_output_step",
            self.pdk,
            swept={"step_direction": direction},
        )
        parameters = data_run.parameters_of(requests, OutputStepParameters)
        del parameters.samples[:]
        parameters.samples.extend(Quantity(value=t, unit="s") for t in _SAMPLES_S)
        if stepped is not None:
            parameters.stepped.name = stepped
        if max_step_s is not None:
            parameters.max_step.CopyFrom(Quantity(value=max_step_s, unit="s"))
        return data_run.measured(
            OutputStep,
            data_run.with_parameters(requests, parameters),
            self.pdk,
            output_step_pb2.OutputStep,
        )


class BenchTest(unittest.TestCase):
    def test_output_selection_directions_and_time_step(self) -> None:
        """On both PDKs: the ramp reaches its stated endpoints, another
        output can be stepped down, and halving the maximum internal time
        step changes the kick and the error by less than 0.5 %, and
        recovery by at most 0.5 % or two coarse steps."""
        for name in MIRROR_BANK.processes:
            bank = _Bank(name)
            (condition,) = nominal.resolve(bank.pdk)
            # The outputs' middle, half the supply, at the nominal condition.
            low, high = condition.vdd / 2 - 0.5, condition.vdd / 2 + 0.5
            coarse = bank.step(1.0)
            fine = bank.step(1.0, max_step_s=50e-12)
            falling = bank.step(-1.0, stepped="AC")
            coarse_a, fine_a, falling_a = (
                r.outputs["outa"] for r in (coarse, fine, falling)
            )
            for response, before, after in (
                (coarse, low, high),
                (falling, high, low),
            ):
                outa = response.outputs["outa"]
                with self.subTest(pdk=name, output=response.output):
                    self.assertAlmostEqual(float(response.voltage[0]), before, places=9)
                    self.assertAlmostEqual(float(response.voltage[-1]), after, places=9)
                    self.assertAlmostEqual(
                        analysis.value_at(
                            np.array(response.time), np.array(response.voltage), -0.5e-9
                        ),
                        (before + after) / 2,
                        places=7,
                    )
                    self.assertAlmostEqual(float(response.time[-1]), 400e-9)
                    self.assertTrue(math.isfinite(value_in(outa.error[1], "1")))
                    self.assertGreater(value_in(response.bias_kick, "V"), 1e-3)
                    self.assertLess(value_in(outa.settling[1], "s"), 400e-9)
                    self.assertTrue(
                        all(float(r.current[0]) > 0 for r in response.outputs.values())
                    )
            with self.subTest(pdk=name):
                self.assertEqual((coarse.output, falling.output), ("outd", "outc"))
                self.assertGreater(value_in(coarse_a.error[0], "1"), 0.0)
                self.assertLess(value_in(falling_a.error[0], "1"), 0.0)
                self.assertAlmostEqual(
                    value_in(coarse.bias_kick, "V") / value_in(fine.bias_kick, "V"),
                    1,
                    delta=0.005,
                )
                self.assertAlmostEqual(
                    value_in(coarse_a.error[0], "1") / value_in(fine_a.error[0], "1"),
                    1,
                    delta=0.005,
                )
                for coarse_settled, fine_settled in zip(
                    coarse_a.settling, fine_a.settling, strict=True
                ):
                    settled = value_in(fine_settled, "s")
                    self.assertAlmostEqual(
                        value_in(coarse_settled, "s"),
                        settled,
                        delta=max(200e-12, 0.005 * settled),
                    )


if __name__ == "__main__":
    unittest.main()
