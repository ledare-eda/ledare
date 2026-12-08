# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stress-scale helpers for tools and tests that simulate an extracted block
again (`with_recorded_stress`, `with_stress`, `stress_scale`)."""

from __future__ import annotations

import dataclasses
from collections.abc import Collection, Mapping, Sequence

from ledare.pdk import estimate_part_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.spec import spec_report_pb2


def stress_scale(chosen: spec_report_pb2.ChosenStress) -> float:
    """The scale of an estimate of a finger's stress that the netlister
    writes on each extracted finger's instance, by the block's choice as
    its report records it (`SpecReport.stressed`): 0 where the block
    declines it, its own scale where it gives one, else the estimate's own,
    1."""
    if chosen.declined:
        return 0.0
    return chosen.own_scale or 1.0


def with_stress(
    dut: Block,
    pdk: pdk_lib.Pdk,
    stressed: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> Block:
    """`dut`, of an extracted netlist, with the scale of `stressed`,
    Ledare's estimate of a finger's stress that the PDK's models leave out
    (`stress_estimates.load(pdk)`), that the netlister writes on each of its
    MOSFETs' instances (`Block.stress_scale`): 0 where `declined` names it,
    the block's own scale where `overrides` gives one, else 1; a schematic
    as it is, as its fingers have no SA and SB, as on a PDK whose models
    have the stress (decisions/netlists_and_simulation.md, "A schematic's
    netlist gives its MOSFETs no sa or sb, ...")."""
    if not dut.module.HasField("cards") or not stressed:
        return dut
    if len(stressed) != 1:
        raise ValueError(
            f"{pdk.name} has {len(stressed)} estimates of a finger's stress, but "
            "its subcircuits take one scale"
        )
    (estimate,) = stressed
    if estimate.name in declined:
        scale = 0.0
    else:
        scale = overrides.get(estimate.name, 0.0) or 1.0
    return dataclasses.replace(dut, stress_scale=scale)


def with_recorded_stress(dut: Block, report: spec_report_pb2.SpecReport) -> Block:
    """`dut`, of an extracted netlist, with the scale of Ledare's estimate of
    a finger's stress that `report`, a check's or a sweep's report of the
    same netlist, records of the block's choice (`SpecReport.stressed`,
    `stress_scale`), as a tool that simulates a checked netlist again takes
    it, so that it simulates what the check did; as it is where `report`
    records none, as of a netlist without MOSFETs, whose instances then
    need none, or on a PDK without the estimate. Raises ValueError where
    `report` is of another netlist."""
    if not report.stressed:
        return dut
    if (
        report.netlist != spec_report_pb2.SpecReport.EXTRACTED
        or report.module != dut.name
    ):
        raise ValueError(
            f"the report records the stress of {report.module}, not of the "
            f"extracted {dut.name}"
        )
    (chosen,) = report.stressed
    return dataclasses.replace(dut, stress_scale=stress_scale(chosen))
