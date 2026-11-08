"""Conservative AC check with the MIM's extracted n/out overlap removed.

The source must be a completed physical sweep with a matching GDS and LVS
report. The perturbed circuit retains the explicit MIM model and all other
parasitics. It is an unverified sensitivity circuit, not a new extraction.
"""

from __future__ import annotations

import argparse
import hashlib
import math
import os
import re
import sys
from collections.abc import Sequence
from pathlib import Path
from unittest.mock import patch

from google.protobuf import text_format

from ic.blocks.miller_ota import miller_ota_parameters
from ic.blocks.miller_ota.miller_ota import miller_ota
from ic.blocks.miller_ota.miller_ota_pb2 import (
    MillerOtaParameters,
    MillerOtaRequirements,
)
from ic.blocks.miller_ota.miller_ota_spec import MillerOtaSpec
from ic.blocks.miller_ota.sky130_passive_sweep import passive_corner
from ic.ledare import parameters
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import extracted
from ic.ledare.pdk import mismatch_estimates
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec import runner, spec_report_pb2
from ic.ledare.sweep import sweep_pb2


def _farads(token: str) -> float:
    match = re.fullmatch(
        r"([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?)(meg|[tgkmunpfa]?)",
        token.lower(),
    )
    if match is None:
        raise ValueError(f"unsupported extracted capacitance {token!r}")
    scales = {
        "": 1.0,
        "t": 1e12,
        "g": 1e9,
        "meg": 1e6,
        "k": 1e3,
        "m": 1e-3,
        "u": 1e-6,
        "n": 1e-9,
        "p": 1e-12,
        "f": 1e-15,
        "a": 1e-18,
    }
    value = float(match[1]) * scales[match[2]]
    if not math.isfinite(value) or value <= 0:
        raise ValueError(f"invalid extracted capacitance {token!r}")
    return value


def _net(node: str, name: str) -> bool:
    return node == name or node.startswith(name + ".")


def without_overlap(spice: str) -> tuple[str, list[str], float]:
    """Remove only C devices joining n/out, including their resistor nodes.

    Removing all such C also removes any real fringe coupling between these
    nets, making this a conservative check of the documented MIM artifact.
    The returned capacitance is in farads.
    """
    kept: list[str] = []
    removed: list[str] = []
    total = 0.0
    mim_count = 0
    for line in spice.splitlines():
        words = line.split()
        if words and words[0].lower().startswith("x"):
            mim_count += "sky130_fd_pr__cap_mim_m3_1" in words
        if (
            len(words) >= 4
            and words[0].lower().startswith("c")
            and (
                (_net(words[1], "n") and _net(words[2], "out"))
                or (_net(words[1], "out") and _net(words[2], "n"))
            )
        ):
            total += _farads(words[3])
            removed.append(line)
        elif not line.startswith("* ledare: extracted from the GDS with sha256 "):
            kept.append(line)
    if not removed or mim_count != 1:
        raise ValueError("expected n/out parasitics and one explicit SKY130 MIM")
    return (
        "* Unverified sensitivity circuit: n/out parasitic capacitors removed.\n"
        + "\n".join(kept)
        + "\n",
        removed,
        total,
    )


def verified_source(
    path: Path, name: str, pdk: pdk_lib.Pdk
) -> tuple[MillerOtaParameters, Block, sweep_pb2.VariantReport]:
    """Load a named physical variant, checking both provenance links."""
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
    dut = extracted.block(
        miller_ota(params, pdk),
        (directory / "extracted.spice").read_text(),
        variant.lvs,
    )
    return params, dut, variant


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="physical SweepReport textproto")
    parser.add_argument("--variant", required=True)
    parser.add_argument("--out", type=Path, required=True, help="new output directory")
    parser.add_argument("--workers", type=int, default=4)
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
        requirements = miller_ota_parameters.requirements(pdk.name)
    elif not args.requirements_file.is_absolute():
        parser.error("--requirements-file must be absolute")
    else:
        requirements = parameters.parse(
            args.requirements_file.read_text(),
            MillerOtaRequirements,
            str(args.requirements_file),
        )
    params, original, variant = verified_source(source, args.variant, pdk)
    spice, removed, capacitance = without_overlap(original.module.external_spice.spice)
    # Give the derivative its own name and remove the extraction-origin marker;
    # its source remains verified, but the derivative has no LVS claim.
    package = circuit_pb2.Package()
    package.CopyFrom(original.package)
    module = package.modules[0]
    name = module.name + "_without_overlap"
    spice = re.sub(rf"\b{re.escape(module.name)}\b", name, spice)
    package.top = module.name = module.external_spice.subckt = name
    module.external_spice.spice = spice
    dut = Block(package)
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
    failed = False
    with patch.dict(os.environ, {"LEDARE_WORKERS": str(args.workers)}):
        for corner in ("ll", "lh", "hl", "hh"):
            selected = passive_corner(pdk, corner)
            directory = output / corner
            directory.mkdir()
            (directory / "pdk.txtpb").write_text(
                text_format.MessageToString(selected.descriptor)
            )
            report = spec_report_pb2.SpecReport(
                block="//ic/blocks/miller_ota:sky130_overlap_sensitivity",
                pdk=pdk.name,
                module=dut.name,
                netlist=spec_report_pb2.SpecReport.EXTRACTED,
                # Intentionally no LVS: this is a circuit perturbation.
            )
            for test in ("test_frequency_response", "test_output_swing"):
                runner.run_spec(
                    MillerOtaSpec,
                    dut,
                    selected,
                    params,
                    report,
                    tests=[test],
                    requirements=requirements,
                    estimated=mismatch_estimates.load(selected),
                    # SKY130's models have the stress of the diffusion's
                    # length: no estimate of it.
                    stressed=(),
                )
                (directory / "report.txtpb").write_text(
                    text_format.MessageToString(report)
                )
                print(f"{corner}: {test} complete", flush=True)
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
