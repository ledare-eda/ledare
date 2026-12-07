# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Reproduce StrongARM thresholds and explicitly unverified RC interventions.

Consumes a Characterization textproto and completed physical sweep artifacts:
a sweep's record and its variant's parameters, GDS and extraction's typed
result, each a `ledare_sweep`'s variant's own output, which `--parameters`,
`--gds` and `--extraction` give, or, without them, of a directory that an in-process
sweep saved, the record's parameters and the variant's folder beside it.
Each threshold is the systematic offset's test's DecisionThreshold, as the
spec calls it (bench_calls.py), at the case's corner, temperature and
common mode, which the test sweeps, at the step and integration that the
case states, run alone. File I/O lives here, outside the block's pure
schematic, bench and spec.
"""

from __future__ import annotations

import argparse
import hashlib
import os
from collections.abc import Collection, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import DecodeError
from python.runfiles import runfiles

from blocks.strongarm import bench_calls, characterize_pb2
from blocks.strongarm.measurements.decision_threshold import DecisionThreshold
from blocks.strongarm.measurements.decision_threshold_pb2 import (
    DecisionThresholdParameters,
    DecisionThresholdResult,
)
from blocks.strongarm.strongarm_pb2 import StrongArmParameters, StrongArmRequirements
from ledare import block as block_lib
from ledare import parameters
from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import extracted, names, parasitics
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec import data_run, data_spec, data_spec_pb2
from ledare.spec.conditions import Condition
from ledare.spec.dut import block as dut_block
from ledare.sweep import sweep_pb2

STRONGARM = block_lib.load("//blocks/strongarm:strongarm")
strongarm = STRONGARM.generator


def equal_coupling(
    original: Block, known: Collection[str], references: Sequence[str]
) -> Block:
    """Equalize output totals to references, preserving their RC distribution.

    Only selected wiring capacitors change. This diagnostic copy has no
    extraction identity; it cannot establish acceptance of a physical layout.
    """
    totals = parasitics.capacitances(original.module.cards, known)
    factors: dict[frozenset[str], float] = {}
    for reference in references:
        pairs = [frozenset((reference, net)) for net in ("outn", "outp")]
        if any(totals.get(pair, 0.0) <= 0 for pair in pairs):
            raise ValueError(f"both outputs need positive coupling to {reference}")
        target = sum(totals[pair] for pair in pairs) / 2
        factors.update({pair: target / totals[pair] for pair in pairs})

    def transform(cards: circuit_pb2.Cards) -> circuit_pb2.Cards:
        for card in cards.cards:
            if card.WhichOneof("element") != "capacitor":
                continue
            a, b = card.capacitor.nets
            pair = frozenset((names.net(a, known), names.net(b, known)))
            if pair in factors:
                value = cards_lib.number(card.capacitor.value, -15)
                card.capacitor.value = f"{value * factors[pair] * 1e-15:.17g}"
        return cards

    return extracted.diagnostic(original, "equal_" + "_".join(references), transform)


@dataclass(frozen=True)
class VariantFiles:
    """A `ledare_sweep`'s variant's own outputs, which its record doesn't
    hold: its parameters, `<sweep>_<variant>_<pdk>_parameters.binpb`, its
    GDS, `<sweep>_<variant>_<pdk>.gds`, and its extraction's typed result,
    `<sweep>_<variant>_<pdk>_extraction.binpb`."""

    parameters: Path
    gds: Path
    extraction: Path


def _parameters_of(data: bytes, path: Path) -> StrongArmParameters:
    """The parameters in `data`, the bytes of the file `path`, as
    `parameters.read_file` reads that file: deterministic binary
    (`.binpb`), every required field set, every bounded number within its
    range and every quantity whole and of its field's dimension
    (`parameters.check_fields`), or textproto (`parameters.parse`)."""
    source = str(path)
    if path.suffix != ".binpb":
        return parameters.parse(data.decode(), StrongArmParameters, source)
    params = StrongArmParameters()
    try:
        params.ParseFromString(data)
    except DecodeError as error:
        raise parameters.ParameterError(f"{source}: {error}") from error
    parameters.check_fields(params, source)
    return params


def variants_parameters(
    variant: sweep_pb2.VariantReport, path: Path
) -> StrongArmParameters:
    """The parameters in the file `path`, which must be `variant`'s, a
    record's: of a `ledare_sweep`'s record, the file whose SHA-256 the
    record holds (`parameters_sha256`); of an in-process sweep's, the
    parameters that it embeds. Raises ValueError where they aren't, as the
    record's LVS report binds the GDS and the extraction but not the
    parameters, which the bench reads too."""
    # One read of the file, whose bytes are both hashed and parsed, so that
    # the parameters measured are those whose digest is held.
    data = path.read_bytes()
    params = _parameters_of(data, path)
    if variant.parameters_sha256:
        digest = hashlib.sha256(data).hexdigest()
        if digest != variant.parameters_sha256:
            raise ValueError(
                f"{path}: its sha256 {digest} isn't that of the variant "
                f"{variant.name!r}'s parameters, {variant.parameters_sha256}, "
                "which its record holds"
            )
    elif variant.parameters:
        if parameters.parse(variant.parameters, StrongArmParameters) != params:
            raise ValueError(
                f"{path}: not the parameters of the variant {variant.name!r}, "
                "which its record embeds"
            )
    else:
        raise ValueError(
            f"the record holds neither the variant {variant.name!r}'s "
            "parameters nor their digest: build its sweep's record again"
        )
    return params


def verified(
    variant: sweep_pb2.VariantReport,
    directory: Path,
    files: VariantFiles | None,
    pdk: Pdk,
) -> tuple[StrongArmParameters, Block, Block]:
    """The parameters, the schematic and the extracted block of `variant`,
    a record's, whose parameters the record holds (`variants_parameters`)
    and whose GDS bytes and extraction its passing LVS report holds
    (`extracted.from_files`): of `files`, a `ledare_sweep`'s variant's, or,
    of none, of the in-process sweep's directory `directory`, the record's
    parameters and the variant's folder in it, its `layout.gds` and
    `extraction.binpb`."""
    if files is not None:
        params = variants_parameters(variant, files.parameters)
        gds, extraction = files.gds, files.extraction
    else:
        if not variant.parameters:
            raise ValueError(
                f"variant {variant.name!r} records no parameters, as a "
                "ledare_sweep's record holds none: give its --parameters, "
                "--gds and --extraction"
            )
        if Path(variant.name).name != variant.name or variant.name in ("", ".", ".."):
            raise ValueError("variant must be one directory name")
        params = parameters.parse(variant.parameters, StrongArmParameters)
        folder = directory / variant.name
        gds, extraction = folder / "layout.gds", folder / "extraction.binpb"
    schematic = strongarm(params, pdk)
    return (
        params,
        schematic,
        extracted.from_files(schematic, extraction, gds, variant.lvs).block,
    )


def _load_pdk(name: str, entries: Sequence[str]) -> Pdk:
    """Loads PDK `name` from `--pdk-manifest=<name>=<rlocationpath>` entries."""
    manifests: dict[str, str] = {}
    for entry in entries:
        pdk_name, sep, rlocation = entry.partition("=")
        if not sep or not pdk_name or not rlocation:
            raise ValueError(
                f"expected --pdk-manifest=<name>=<rlocationpath>, got {entry!r}"
            )
        manifests[pdk_name] = rlocation
    if name not in manifests:
        available = ", ".join(sorted(manifests)) or "none"
        raise ValueError(
            f"no --pdk-manifest given for PDK {name!r} (given: {available})"
        )
    files = runfiles.Create()
    located = files.Rlocation(manifests[name]) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{manifests[name]} is not in the runfiles")
    return pdk_lib.from_manifest(Path(located))


def characterize(
    found: data_spec_pb2.DataSpec,
    sweep: sweep_pb2.SweepReport,
    directory: Path,
    case: characterize_pb2.CharacterizationCase,
    pdk: Pdk,
    files: VariantFiles | None = None,
) -> characterize_pb2.CharacterizationResult:
    """One physical baseline or labelled intervention, with bounded
    threshold, the spec of data `found`'s, of the variant's `files` or of
    the in-process sweep's `directory` (`verified`)."""
    result = characterize_pb2.CharacterizationResult(case=case)
    try:
        variant = next((v for v in sweep.variants if v.name == case.variant), None)
        if variant is None:
            raise ValueError(f"no variant {case.variant!r} in the sweep")
        if variant.error:
            raise ValueError(variant.error)
        params, schematic, dut = verified(variant, directory, files, pdk)
        # The block's choice of Ledare's estimate of the stress, as the
        # sweep's post-layout spec simulated it, which the interventions'
        # copies keep.
        dut = dut_block.with_recorded_stress(dut, variant.extracted)
        result.baseline_gds_sha256 = variant.lvs.gds_sha256
        references = {
            case.BASELINE: (),
            case.EQUAL_CLOCK: ("clk",),
            case.EQUAL_SUPPLIES: ("vdd", "vss"),
            case.EQUAL_CLOCK_AND_SUPPLIES: ("clk", "vdd", "vss"),
        }[case.intervention]
        if references:
            dut = equal_coupling(dut, names.flat_nets(schematic.package), references)
            result.verified_layout = False
            result.module = dut.name
            block = bench_calls.under_test(params, pdk, dut)
        else:
            extraction_path = (
                files.extraction
                if files is not None
                else directory / variant.name / "extraction.binpb"
            )
            extraction = extraction_pb2.Extraction.FromString(
                extraction_path.read_bytes()
            )
            result.verified_layout = True
            result.module = dut.name
            block = bench_calls.under_test(
                params,
                pdk,
                extraction=extraction,
                lvs=variant.lvs,
                stress_scale=dut.stress_scale,
            )
        condition = Condition(
            pdk,
            corner=case.corner or "tt",
            temperature_c=case.temperature_c,
            values=(("common_mode", case.common_mode_fraction, "1"),),
        )
        requests = bench_calls.call(found, block, "test_systematic_offset", condition)
        threshold = data_run.parameters_of(requests, DecisionThresholdParameters)
        # The spec's step, a 400th of the clock's period, which the
        # requirements give, unless the case refines it.
        period = value_in(
            STRONGARM.requirements(pdk.name, StrongArmRequirements).clock_period, "s"
        )
        result.max_step_s = period / (case.steps_per_period or 400)
        if case.steps_per_period:
            threshold.max_step.CopyFrom(Quantity(value=result.max_step_s, unit="s"))
        threshold.gear = case.integration == case.GEAR
        bracket = data_run.measured(
            DecisionThreshold,
            data_run.with_parameters(requests, threshold),
            pdk,
            DecisionThresholdResult,
        )
        result.lower_v, result.upper_v = (
            value_in(bracket.lower, "V"),
            value_in(bracket.upper, "V"),
        )
        result.undecided = bracket.undecided
    except Exception as error:
        result.error = str(error)
    return result


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__.splitlines()[0],
        allow_abbrev=False,
    )
    parser.add_argument("config", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument(
        "--record",
        type=Path,
        help="the sweep's record, in place of the configuration's sweep_report",
    )
    for flag, output in (
        ("--parameters", "_parameters.binpb"),
        ("--gds", ".gds"),
        ("--extraction", "_extraction.binpb"),
    ):
        parser.add_argument(
            flag,
            type=Path,
            help=f"of a ledare_sweep's variant, its <sweep>_<variant>_<pdk>{output}, "
            "with the other two of --parameters, --gds and --extraction",
        )
    parser.add_argument(
        "--spec",
        required=True,
        help="the block's spec of data, by its path in the runfiles, which the BUILD gives",
    )
    parser.add_argument(
        "--pdk-manifest",
        action="append",
        default=[],
        dest="pdk_manifests",
        metavar="NAME=RLOCATION",
        help="runfiles PdkManifest for a PDK, as <name>=<rlocationpath>, which the BUILD gives",
    )
    args = parser.parse_args()
    found = data_spec.found_of(args.spec)
    root = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    config = text_format.Parse(
        (root / args.config).read_text(), characterize_pb2.Characterization()
    )
    given = (args.parameters, args.gds, args.extraction)
    files = None
    if any(given):
        if not all(given):
            parser.error("--parameters, --gds and --extraction go together")
        if len({case.variant for case in config.cases}) != 1:
            parser.error(
                "--parameters, --gds and --extraction are one variant's, and "
                "the configuration's cases name more than one"
            )
        files = VariantFiles(*(root / path for path in given))
    source = root / (args.record or config.sweep_report)
    sweep = text_format.Parse(source.read_text(), sweep_pb2.SweepReport())
    try:
        pdk = _load_pdk(sweep.pdk, args.pdk_manifests)
    except ValueError as error:
        parser.error(str(error))
    report = characterize_pb2.CharacterizationReport(
        pdk=sweep.pdk, sweep_report=str(source)
    )
    for case in config.cases:
        measured = characterize(found, sweep, source.parent, case, pdk, files)
        report.results.add().CopyFrom(measured)
        (root / args.out).write_text(text_format.MessageToString(report))
        print(
            case.variant,
            case.corner or "tt",
            case.temperature_c,
            case.common_mode_fraction,
            "VERIFIED_LAYOUT" if measured.verified_layout else "UNVERIFIED_DIAGNOSTIC",
            measured.lower_v,
            measured.upper_v,
            measured.error,
            flush=True,
        )
    if any(result.error for result in report.results):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
