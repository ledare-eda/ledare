# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Conservative AC check with the MIM's extracted n/out overlap removed.

The source must be a completed physical sweep with a matching GDS and LVS
report. The perturbed circuit retains the explicit MIM model and all other
parasitics. It is an unverified sensitivity circuit, not a new extraction.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import sys
import tempfile
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path
from typing import cast
from unittest.mock import patch

from google.protobuf import text_format
from google.protobuf.message import Message

from blocks.miller_ota.miller_ota_pb2 import (
    MillerOtaParameters,
    MillerOtaRequirements,
)
from blocks.miller_ota.sky130_passive_sweep import passive_corner
from ledare import block as block_lib
from ledare import parameters
from ledare.circuit import circuit_pb2, external_spice
from ledare.circuit.external_spice import Card, Spice
from ledare.layout import extracted
from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Generator
from ledare.spec import data_run, data_spec, spec_report_pb2
from ledare.spec.dut import dut as dut_lib
from ledare.spec.dut import dut_pb2
from ledare.sweep import sweep_pb2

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


def verified_source(
    path: Path, name: str, pdk: pdk_lib.Pdk
) -> tuple[MillerOtaParameters, Block, Block, sweep_pb2.VariantReport]:
    """Load a named physical variant, checking both provenance links: its
    parameters, its schematic, its extracted block and its report."""
    report = text_format.Parse(path.read_text(), sweep_pb2.SweepReport())
    variants = [variant for variant in report.variants if variant.name == name]
    if report.pdk != "sky130A" or len(variants) != 1:
        raise ValueError("expected one named SKY130 physical variant")
    variant = variants[0]
    if variant.error or not variant.HasField("drc") or variant.drc.violations:
        raise ValueError("source variant did not complete clean DRC")
    directory = path.parent / name
    digest = hashlib.sha256((directory / "layout.gds").read_bytes()).hexdigest()
    if digest != variant.lvs.gds_sha256:
        raise ValueError("source GDS does not match its LVS report")
    params = text_format.Parse(variant.parameters, MillerOtaParameters())
    schematic = miller_ota(params, pdk)
    dut = extracted.block(
        schematic,
        (directory / "extracted.spice").read_text(),
        variant.lvs,
        pdk,
    )
    return params, schematic, dut, variant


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
) -> dut_pb2.BlockUnderTest:
    """What the runner reads of `dut`, the sensitivity circuit of the
    variant of `params`, whose schematic is `schematic`, on `pdk`, a passive
    corner's: without its LVS, as it is a perturbation of the circuit, and
    without the layout, which the tests don't read."""
    return dut_lib.block_under_test(
        label="//blocks/miller_ota:sky130_overlap_sensitivity",
        reference="blocks.miller_ota.miller_ota:miller_ota",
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
        estimated=mismatch_estimates.load(pdk),
        # SKY130's models have the stress of the diffusion's length: no
        # estimate of it.
        stressed=(),
        declined=(),
        overrides={},
        process=None,
        cases=False,
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="physical SweepReport textproto")
    parser.add_argument("--variant", required=True)
    parser.add_argument("--out", type=Path, required=True, help="new output directory")
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument(
        "--spec",
        required=True,
        help="the block's spec of data, by its path in the runfiles, which the BUILD gives",
    )
    parser.add_argument(
        "--requirements-file",
        type=Path,
        help="other requirements than the block's on sky130A, an absolute path",
    )
    args = parser.parse_args(argv)
    if args.workers < 1:
        parser.error("--workers must be positive")
    working = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    source = (working / args.source).resolve()
    output = (working / args.out).resolve()
    pdk = pdk_lib.load("sky130A")
    if args.requirements_file is None:
        requirements = MILLER_OTA.requirements(pdk.name, MillerOtaRequirements)
    elif not args.requirements_file.is_absolute():
        parser.error("--requirements-file must be absolute")
    else:
        requirements = parameters.read_file(
            args.requirements_file,
            MillerOtaRequirements,
            str(args.requirements_file),
        )
    params, schematic, original, variant = verified_source(source, args.variant, pdk)
    dut, spice, removed, capacitance = derived(original, pdk, params.cc_multiplier)
    output.mkdir(parents=True, exist_ok=False)
    (output / "source_report.txtpb").write_text(source.read_text())
    (output / "source_lvs.txtpb").write_text(text_format.MessageToString(variant.lvs))
    (output / "parameters.txtpb").write_text(variant.parameters)
    (output / "source_layout.gds").write_bytes(
        (source.parent / args.variant / "layout.gds").read_bytes()
    )
    (output / "source_extracted.spice").write_text(
        (source.parent / args.variant / "extracted.spice").read_text()
    )
    (output / "source_pdk.txtpb").write_text(
        text_format.MessageToString(pdk.descriptor)
    )
    (output / "removed_parasitics.spice").write_text("\n".join(removed) + "\n")
    (output / "derived_unverified_sensitivity.spice").write_text(spice)
    print(
        f"Source GDS {variant.lvs.gds_sha256}; removed {capacitance * 1e15:g} fF",
        flush=True,
    )
    found = data_spec.found_of(args.spec)
    failed = False
    with patch.dict(os.environ, {"LEDARE_WORKERS": str(args.workers)}):
        for corner in ("ll", "lh", "hl", "hh"):
            selected = passive_corner(pdk, corner)
            directory = output / corner
            directory.mkdir()
            (directory / "pdk.txtpb").write_text(
                text_format.MessageToString(selected.descriptor)
            )
            block = under_test(params, requirements, schematic, dut, selected)
            with tempfile.TemporaryDirectory(prefix="ledare-overlap-") as rounds:
                report = data_run.run(
                    found,
                    data_run.measurement_types(found),
                    block,
                    selected,
                    list(TESTS),
                    Path(rounds),
                )
            # Of the extracted block, as its netlist is, without its LVS.
            report.netlist = spec_report_pb2.SpecReport.EXTRACTED
            (directory / "report.txtpb").write_text(text_format.MessageToString(report))
            print(f"{corner}: complete", flush=True)
            for summary in report.expectations:
                worst = summary.worst
                print(
                    f"{corner} {summary.label}: {worst.value:.9g} {worst.unit}, failures={summary.failures}",
                    flush=True,
                )
            for error in report.errors:
                print(error.message, flush=True)
            failed |= bool(report.errors) or any(
                not m.passed for m in report.measurements
            )
    return int(failed)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
