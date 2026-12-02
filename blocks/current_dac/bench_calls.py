# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The current DAC's block under test and its spec of data, on which its
bench's tests (current_dac_bench_test.py) and the characterization of a
sweep's variants beyond the spec (characterize.py) run its bench's
instances as its spec's tests call them, each picked at one condition and
run alone by its type (ledare/spec/data_run.py, `call` and `measured`), its
parameters as the spec calls it or changed, so that both measure the
fixtures that the spec checks (decisions/specs.md, "A block's test or
script that measures beyond its spec runs its bench's instances as its
spec's tests call them, ...").
"""

from __future__ import annotations

from typing import cast

from google.protobuf.message import Message

from blocks.current_dac.current_dac_pb2 import (
    CurrentDacParameters,
    CurrentDacRequirements,
)
from ledare import block as block_lib
from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block, Generator
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec.dut import dut as dut_lib
from ledare.spec.dut import dut_pb2

CURRENT_DAC = block_lib.load("//blocks/current_dac:current_dac")
current_dac = CURRENT_DAC.generator

# The DAC's spec of data, by its path in the runfiles, which a test reads;
# a script is given it (`--spec`).
SPEC = own_path("blocks/current_dac/current_dac_data_spec.binpb")


def under_test(
    params: CurrentDacParameters,
    pdk: pdk_lib.Pdk,
    dut: Block,
    *,
    lvs: lvs_report_pb2.LvsReport | None = None,
    sampled: bool = False,
) -> dut_pb2.BlockUnderTest:
    """What the runner reads of `dut`, the DAC of `params` on `pdk`: its
    schematic, or a block extracted from its layout, whose LVS report is
    `lvs`, or a copy of either that a diagnostic changes, without one; at
    the block's requirements, with Ledare's estimates of the devices'
    mismatch where `sampled`, by which a Monte Carlo sample deals it, and
    none of a finger's stress, which an extracted `dut` carries as the
    check that it repeats chose it (`ledare.spec.dut.block.with_recorded_stress`)."""
    return dut_lib.block_under_test(
        label="//blocks/current_dac:current_dac",
        reference="blocks.current_dac.current_dac:current_dac",
        generator=cast(Generator[Message], current_dac),
        parameters=params,
        requirements=CURRENT_DAC.requirements(pdk.name, CurrentDacRequirements),
        pdk=pdk,
        schematic=current_dac(params, pdk),
        dut=dut,
        lvs=lvs,
        places=None,
        area=None,
        coupling=False,
        estimated=mismatch_estimates.load(pdk) if sampled else (),
        stressed=(),
        declined=(),
        overrides={},
        # The gradients that the spec assumes (blocks/process.py).
        process="blocks.process",
        cases=False,
    )
