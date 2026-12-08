# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Conservative AC check with the MIM's extracted n/out overlap removed.

The block under test of a spec check of the block's own extraction on
sky130A, `:sky130_overlap_sensitivity_sky130A_report` (BUILD.bazel), which
takes `//ledare/spec/dut:block_under_test`'s arguments: the extraction is
checked against its LVS report, the perturbed circuit is derived from it
(retaining the explicit MIM model and all other parasitics), and
`//ledare/spec/dut:block_under_test` writes `BlockUnderTest` from that
derived module (`--dut-circuit`). It is an unverified sensitivity circuit,
not a new extraction.
"""

from __future__ import annotations

import argparse
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ledare import parameters
from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import extracted
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec.dut import program


def _net(node: str, name: str) -> bool:
    return node == name or node.startswith(name + ".")


def without_overlap(
    cards: circuit_pb2.Cards, units: int = 1
) -> tuple[circuit_pb2.Cards, list[str], float]:
    """Remove only C devices joining n/out, including their resistor nodes,
    from an extracted netlist's `cards`, whose CC is `units` explicit SKY130
    MIMs in parallel (`cc_multiplier`); with the removed cards, each by its
    name, its nets and its value.

    Removing all such C also removes any real fringe coupling between these
    nets, making this a conservative check of the documented MIM artifact.
    The returned capacitance is in farads.
    """
    removed: list[str] = []
    total = 0.0
    mim_count = sum(
        card.name[:1] == "X" and card.device.cell == "sky130_fd_pr__cap_mim_m3_1"
        for card in cards.cards
        if card.WhichOneof("element") == "device"
    )
    kept = circuit_pb2.Cards()
    for card in cards.cards:
        if card.WhichOneof("element") == "capacitor":
            a, b = card.capacitor.nets
            if (_net(a, "n") and _net(b, "out")) or (_net(a, "out") and _net(b, "n")):
                value = cards_lib.number(card.capacitor.value)
                if value <= 0:
                    raise ValueError(
                        f"invalid extracted capacitance {card.capacitor.value!r}"
                    )
                total += value
                removed.append(f"{card.name} {a} {b} {card.capacitor.value}")
                continue
        kept.cards.append(card)
    if not removed or mim_count != units:
        raise ValueError(
            f"expected n/out parasitics and {units} explicit SKY130 MIMs, "
            f"not {mim_count}"
        )
    return kept, removed, total


# The spec's tests that the check runs, of the gains and the phase margins.
TESTS = ("test_frequency_response", "test_output_swing")


def derived(original: Block, units: int = 1) -> tuple[Block, list[str], float]:
    """The sensitivity circuit of `original`, an extracted block of cards:
    its cards without the n/out parasitics (`without_overlap`), under a
    name of its own, so that its source remains verified but it has no LVS
    claim; with the cards removed and their capacitance, in farads. CC is
    `units` MIMs in parallel."""
    kept, removed, capacitance = without_overlap(original.module.cards, units)
    package = circuit_pb2.Package()
    package.CopyFrom(original.package)
    module = package.modules[0]
    package.top = module.name = module.name + "_without_overlap"
    module.cards.CopyFrom(kept)
    return Block(package), removed, capacitance


def main(argv: Sequence[str]) -> int:
    """Writes the block under test of the sensitivity circuit of the block's
    extraction, given `block_under_test`'s arguments, as its spec check's
    action runs it."""
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    for flag in ("--block", "--cells", "--process-data"):
        parser.add_argument(flag)
    for flag in (
        "--circuit",
        "--pdk-manifest",
        "--parameters-file",
        "--parameters-type",
        "--requirements-file",
        "--requirements-type",
        "--descriptors",
        "--extraction",
        "--lvs",
        "--out",
    ):
        parser.add_argument(flag, required=True)
    parser.add_argument("--taken-estimates", action="append", default=[])
    # The estimates that the action names, as block_under_test takes them.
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
    params = parameters.read_file(
        Path(args.parameters_file), MillerOtaParameters, args.parameters_file
    )
    schematic = Block(circuit_pb2.Package.FromString(Path(args.circuit).read_bytes()))
    lvs = lvs_report_pb2.LvsReport.FromString(Path(args.lvs).read_bytes())
    extraction = extraction_pb2.Extraction.FromString(
        Path(args.extraction).read_bytes()
    )
    original = extracted.of_extraction(schematic, extraction, lvs).block
    dut, _, _ = derived(original, params.cc_multiplier)
    with tempfile.TemporaryDirectory() as temporary:
        dut_path = Path(temporary) / "dut_circuit.binpb"
        dut_path.write_bytes(dut.package.SerializeToString(deterministic=True))
        # Build the sensitivity block under test without LVS, layout cells,
        # coupling, area, stress estimates, or block cases, matching the
        # diagnostic's scope.
        return program.run(
            [
                f"--circuit={args.circuit}",
                f"--dut-circuit={dut_path}",
                f"--pdk-manifest={args.pdk_manifest}",
                "--block=//blocks/miller_ota:sky130_overlap_sensitivity",
                f"--parameters-file={args.parameters_file}",
                f"--parameters-type={args.parameters_type}",
                f"--requirements-file={args.requirements_file}",
                f"--requirements-type={args.requirements_type}",
                f"--descriptors={args.descriptors}",
                *[
                    f"--mismatch-estimate={name}"
                    for name in sorted(args.mismatch_estimate)
                ],
                "--no-cases",
                "--no-coupling",
                "--no-area",
                f"--out={args.out}",
            ]
        )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
