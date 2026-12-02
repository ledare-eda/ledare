# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The low-offset OTA's quads against a plain pair in the same places,
under gradients across the die: the regression of finding 10 in README.md,
whose spec, Monte Carlo samples and symmetry test passed the plain pair as
well as the quads.

The spec's gradient test (ota_low_offset.spec), run in process as a sweep
runs it (ledare/spec/data_run.py), measures both before layout, on the
schematic written a finger at a time at its fingers' places in the
low-offset cell, which its layout action drew from its stick diagram
(ota_low_offset.stk). The figures depend only on where each member's
fingers are, so the plain pair is that cell's fingers with each of the
pair's and the load's given to the member on its side of the axis
(`_plain`): M1 and M3 left, M2 and M4 right, as `M1 | M2` under `M3 | M4`
draws them. The quads' members' centroids are at one place, the pair's and
the load's alike, so what is left of their figures is small, which the
operating points under a gradient converge far below
(ledare/sim/tolerances.py): it is held under an absolute ceiling, a tenth
of what the plain pair gives at least. Until they converged so, the quads' figures were
the solver's error, which moved with any change of the fingers' places and
differed between machines, and took sky130A's current factor over the
ceiling on macOS alone (decisions/netlists_and_simulation.md). The plain
pair's pair's and load's centroids are ten micrometres apart or more, so
its figures are at least those of centroids that far apart. Whether the
plain pair also fails the spec's limits depends on the gradient that the
spec assumes; the test checks what README.md says of them, at the
gradients that the spec assumes now.
"""

from __future__ import annotations

import dataclasses
import os
import tempfile
import unittest
from pathlib import Path
from typing import cast

from google.protobuf.message import Message
from python.runfiles import runfiles

from blocks.ota.ota_pb2 import OtaLowOffsetRequirements, OtaParameters
from ledare import block as block_lib
from ledare.layout import cell_pb2, places
from ledare.layout.cell import from_library
from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block, Generator
from ledare.sim.gradient import Place, Places
from ledare.spec import data_run, data_spec, spec_report_pb2
from ledare.spec.dut import block as dut_block
from ledare.spec.dut import dut as dut_lib

OTA_LOW_OFFSET = block_lib.load("//blocks/ota:ota_low_offset")
ota = block_lib.load("//blocks/ota:ota").generator

# The low-offset OTA's spec of data, by its path in the runfiles.
_SPEC = own_path("blocks/ota/ota_low_offset_verification_data_spec.binpb")

# The least that the plain pair's figures are, by label: 5 um (uV of
# offset per mV/mm) and 5 uV per %/mm, under half of what it gives on
# either PDK (11.8 and 69.6 um, 14.3 and 41.3 uV per %/mm), with its
# pair's centroids 10.1 and 42.2 um apart.
_PLAIN_AT_LEAST = {
    "offset_per_threshold_gradient": 5e-6,
    "offset_per_current_factor_gradient": 5e-6,
}
# The most that the quads' figures are, by label, with their centroids at
# one place: a tenth of the plain pair's least, nearly four times the most
# that either PDK gives (0.027 um and 0.128 uV per %/mm on gf180mcuD, 0.053
# um and 0.037 uV per %/mm on sky130A, before layout).
_QUADS_AT_MOST = {
    "offset_per_threshold_gradient": 0.5e-6,
    "offset_per_current_factor_gradient": 0.5e-6,
}
# The limit that the plain pair fails, as README.md says ("Gradients"):
# the threshold's on sky130A, 69.6 against 17.6 um. It passes the others,
# on gf180mcuD 11.7 against 32.2 um.
_PLAIN_FAILS = {("sky130A", "offset_per_threshold_gradient")}

# Each member's side of the axis: the pair's and the load's fingers left of
# it go to the first, those right of it to the second.
_SIDES = {
    "M1": ("M1", "M2"),
    "M2": ("M1", "M2"),
    "M3": ("M3", "M4"),
    "M4": ("M3", "M4"),
}


def _params(pdk: str) -> OtaParameters:
    """The low-offset OTA's parameters."""
    return OTA_LOW_OFFSET.parameters(pdk, OtaParameters)


def _cells(pdk_name: str) -> cell_pb2.Library:
    """The cells that the block's layout action drew on `pdk_name`, from
    the runfile that the test's environment names (`CELLS_<pdk>`)."""
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(os.environ[f"CELLS_{pdk_name}"])
    assert path is not None
    with open(path, "rb") as f:
        return cell_pb2.Library.FromString(f.read())


def _drawn(pdk: pdk_lib.Pdk) -> list[Place]:
    """The places of the fingers of the low-offset cell that the layout
    action drew on `pdk`, of the schematic's devices."""
    package = ota(_params(pdk.name), pdk).package
    return places.drawn(from_library(_cells(pdk.name)), package)


def _plain(dut: Block, pdk: pdk_lib.Pdk) -> Block:
    """`dut` with the low-offset cell's fingers, each of the pair's and the
    load's given to the member on its side of the axis."""

    def find() -> list[Place]:
        return [
            dataclasses.replace(place, device=_SIDES[place.device][place.x > 0])
            if place.device in _SIDES
            else place
            for place in _drawn(pdk)
        ]

    return dataclasses.replace(dut, places=Places(find))


def _figures(
    pdk_name: str, plain: bool
) -> dict[str, spec_report_pb2.ExpectationSummary]:
    """The low-offset spec's gradient test's expectations, by label, with
    the fingers where the low-offset layout draws them, given to the
    members by side if `plain`: each one's worst offset per unit of
    gradient, and whether it passed."""
    pdk = pdk_lib.load(pdk_name)
    params = _params(pdk_name)
    schematic = ota(params, pdk)
    found = data_spec.found_of(_SPEC)
    block = dut_lib.block_under_test(
        label="//blocks/ota:ota_low_offset",
        reference=ota.reference,
        generator=cast(Generator[Message], ota),
        parameters=params,
        requirements=OTA_LOW_OFFSET.requirements(pdk_name, OtaLowOffsetRequirements),
        pdk=pdk,
        schematic=schematic,
        dut=_plain(schematic, pdk) if plain else schematic,
        lvs=None,
        # The plain pair's places are its own; the quads' the cell's.
        places=None if plain else dut_block.read_cell(_cells(pdk_name)),
        area=None,
        coupling=False,
        # The gradients' cases, which deal no mismatch, so no estimate; and
        # of a schematic, whose fingers take no stress.
        estimated=(),
        stressed=(),
        declined=(),
        overrides={},
        # The gradients that the spec assumes (blocks/process.py).
        process="blocks.process",
        cases=False,
    )
    with tempfile.TemporaryDirectory(prefix="ledare-gradient-") as directory:
        report = data_run.run(
            found,
            data_run.measurement_types(found),
            block,
            pdk,
            ["test_gradient"],
            Path(directory),
        )
    if report.errors:
        raise AssertionError(report.errors[0].message)
    return {e.label: e for e in report.expectations}


def _centroids(pdk_name: str) -> dict[str, tuple[float, float]]:
    """The centroids of the low-offset cell's pair's and load's members, M1
    to M4, by name, from the cell's centre, in nm."""
    found: dict[str, list[Place]] = {name: [] for name in _SIDES}
    for place in _drawn(pdk_lib.load(pdk_name)):
        if place.device in found:
            found[place.device].append(place)
    return {
        name: (
            sum(p.x for p in these) / len(these),
            sum(p.y for p in these) / len(these),
        )
        for name, these in found.items()
    }


class GradientTest(unittest.TestCase):
    def test_the_quads_cancel_what_the_plain_pair_takes(self) -> None:
        for pdk in OTA_LOW_OFFSET.processes:
            centroids = _centroids(pdk)
            for a, b in (("M1", "M2"), ("M3", "M4")):
                with self.subTest(pdk=pdk, members=(a, b)):
                    (ax, ay), (bx, by) = centroids[a], centroids[b]
                    self.assertLessEqual(abs(ax - bx) + abs(ay - by), 1)
            plain = _figures(pdk, plain=True)
            quads = _figures(pdk, plain=False)
            for label, least in _PLAIN_AT_LEAST.items():
                with self.subTest(pdk=pdk, figure=label):
                    figure = plain[label].worst.value
                    cancelled = quads[label].worst.value
                    self.assertGreaterEqual(figure, least, f"plain {figure:.4g}")
                    self.assertLessEqual(
                        cancelled, _QUADS_AT_MOST[label], f"quads {cancelled:.4g}"
                    )
                    self.assertEqual(
                        plain[label].passed,
                        (pdk, label) not in _PLAIN_FAILS,
                        f"the plain pair's {figure:.4g} against the spec's limit",
                    )


if __name__ == "__main__":
    unittest.main()
