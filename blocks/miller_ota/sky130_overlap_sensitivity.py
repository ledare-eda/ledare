# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Conservative AC check with the MIM's extracted n/out overlap removed.

The block under test of a spec check of the block's own extraction on
sky130A, `:sky130_overlap_sensitivity_sky130A_report` (BUILD.bazel), which
takes ledare/spec/dut/dut.py's arguments: the extraction is checked against
its LVS report, as dut.py checks it, and the perturbed circuit derived from
it, which retains the explicit MIM model and all other parasitics. It is an
unverified sensitivity circuit, not a new extraction.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path
from typing import cast

from google.protobuf.message import Message

from blocks.miller_ota.miller_ota_pb2 import (
    MillerOtaParameters,
    MillerOtaRequirements,
)
from ledare import block as block_lib
from ledare import parameters
from ledare.circuit import circuit_pb2, external_spice, extraction_pb2
from ledare.circuit.external_spice import Card, Spice
from ledare.layout import extracted
from ledare.pdk import estimate_part_pb2
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Generator
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec.dut import dut as dut_lib
from ledare.spec.dut import dut_pb2

MILLER_OTA = block_lib.load("//blocks/miller_ota:miller_ota")
miller_ota = MILLER_OTA.generator


def _net(node: str, name: str) -> bool:
    return node == name or node.startswith(name + ".")


def without_overlap(spice: Spice, units: int = 1) -> tuple[Spice, list[str], float]:
    """Remove only C devices joining n/out, including their resistor nodes,
    from `spice`, an extracted netlist, parsed, whose CC is `units` explicit
    SKY130 MIMs in parallel (`cc_multiplier`).

    Removing all such C also removes any real fringe coupling between these
    nets, making this a conservative check of the documented MIM artifact.
    The returned capacitance is in farads.
    """
    removed: list[str] = []
    total = 0.0
    mim_count = sum(
        card.kind == "X" and card.cell == "sky130_fd_pr__cap_mim_m3_1"
        for card in spice.cards
    )
    body: list[Card | str] = []
    for item in spice.body:
        if isinstance(item, Card) and item.kind == "C":
            a, b = item.nodes
            if (_net(a, "n") and _net(b, "out")) or (_net(a, "out") and _net(b, "n")):
                value = external_spice.number(item.value)
                if value <= 0:
                    raise ValueError(f"invalid extracted capacitance {item.value!r}")
                total += value
                removed.append(item.text())
                continue
        body.append(item)
    if not removed or mim_count != units:
        raise ValueError(
            f"expected n/out parasitics and {units} explicit SKY130 MIMs, "
            f"not {mim_count}"
        )
    head = [
        "* Unverified sensitivity circuit: n/out parasitic capacitors removed.",
        *(
            line
            for line in spice.head
            if not line.startswith("* ledare: extracted from the GDS with sha256 ")
        ),
    ]
    return replace(spice, head=tuple(head), body=tuple(body)), removed, total


# The spec's tests that the check runs, of the gains and the phase margins.
TESTS = ("test_frequency_response", "test_output_swing")


def derived(
    original: Block, pdk: pdk_lib.Pdk, units: int = 1
) -> tuple[Block, str, list[str], float]:
    """The sensitivity circuit of `original`, a block extracted on `pdk`:
    its netlist without the n/out parasitics (`without_overlap`), under a
    name of its own, without the extraction's mark, so that its source
    remains verified but it has no LVS claim; with its netlist's text, the
    lines removed and their capacitance, in farads. CC is `units` MIMs in
    parallel."""
    parsed, removed, capacitance = without_overlap(
        extracted.parsed(original, pdk), units
    )
    package = circuit_pb2.Package()
    package.CopyFrom(original.package)
    module = package.modules[0]
    name = module.name + "_without_overlap"
    renamed = replace(
        parsed,
        subckt=name,
        ends=(parsed.ends[0], name) if len(parsed.ends) == 2 else parsed.ends,
    )
    spice = "\n".join(renamed.text().splitlines()) + "\n"
    package.top = module.name = module.external_spice.subckt = name
    module.external_spice.spice = spice
    return Block(package), spice, removed, capacitance


def under_test(
    params: MillerOtaParameters,
    requirements: MillerOtaRequirements,
    schematic: Block,
    dut: Block,
    pdk: pdk_lib.Pdk,
    estimated: Sequence[estimate_part_pb2.EstimatePart],
) -> dut_pb2.BlockUnderTest:
    """What the runner reads of `dut`, the sensitivity circuit of the
    variant of `params`, whose schematic is `schematic`, on `pdk`: without
    its LVS, as it is a perturbation of the circuit, and without the layout,
    which the tests don't read; with `estimated`, the PDK package's
    estimates of the devices' mismatch that the action names."""
    return dut_lib.block_under_test(
        label="//blocks/miller_ota:sky130_overlap_sensitivity",
        reference=miller_ota.reference,
        generator=cast(Generator[Message], miller_ota),
        parameters=params,
        requirements=requirements,
        pdk=pdk,
        schematic=schematic,
        dut=dut,
        lvs=None,
        places=None,
        area=None,
        coupling=False,
        estimated=estimated,
        # SKY130's models have the stress of the diffusion's length: no
        # estimate of it.
        stressed=(),
        declined=(),
        overrides={},
        process=None,
        cases=False,
    )


def main(argv: Sequence[str]) -> int:
    """Writes the block under test of the sensitivity circuit of the block's
    extraction, given dut.py's arguments, as its spec check's action runs
    it."""
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    for flag in ("--generator", "--block", "--descriptors", "--cells", "--process"):
        parser.add_argument(flag)
    for flag in (
        "--pdk-manifest",
        "--parameters-file",
        "--requirements-file",
        "--requirements-type",
        "--extraction",
        "--lvs",
        "--out",
    ):
        parser.add_argument(flag, required=True)
    parser.add_argument("--taken-estimates", action="append", default=[])
    # The estimates that the action names, as dut.py takes them.
    parser.add_argument("--mismatch-estimate", action="append", default=[])
    parser.add_argument("--stress-estimate", action="append", default=[])
    args = parser.parse_args(argv)
    pdk = pdk_lib.from_manifest(Path(args.pdk_manifest))
    if pdk.name != "sky130A":
        parser.error(
            f"--pdk-manifest={args.pdk_manifest}: the sensitivity circuit is sky130A's, not {pdk.name}'s"
        )
    if args.stress_estimate:
        parser.error(
            "--stress-estimate: SKY130's models have the stress of the diffusion's length, "
            "so the sensitivity circuit takes no estimate of it"
        )
    estimated = estimates_lib.load(
        pdk, sorted(args.mismatch_estimate), estimate_part_pb2.EstimatePart
    )
    params = parameters.read_file(
        Path(args.parameters_file), MillerOtaParameters, args.parameters_file
    )
    requirements = parameters.read_file(
        Path(args.requirements_file), MillerOtaRequirements, args.requirements_file
    )
    schematic = miller_ota(params, pdk)
    lvs = lvs_report_pb2.LvsReport.FromString(Path(args.lvs).read_bytes())
    extraction = extraction_pb2.Extraction.FromString(
        Path(args.extraction).read_bytes()
    )
    original = extracted.of_extraction(schematic, extraction, lvs, pdk).block
    dut, _, _, _ = derived(original, pdk, params.cc_multiplier)
    found = under_test(params, requirements, schematic, dut, pdk, estimated)
    Path(args.out).write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
