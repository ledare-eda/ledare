# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Characterize current-DAC sweep artifacts and explicitly unverified what-ifs.

The physical baseline is a selected variant of a SweepReport, with its
parameters, GDS and extraction's typed result: a `ledare_sweep`'s variant's
own outputs, which `--parameters`, `--gds` and `--extraction` give, or, without
them, of a directory that an in-process sweep saved, the report's
parameters and the variant's folder beside it. Its actual GDS must match
the report's passing LVS result and the extracted netlist's origin before
simulation. Diagnostic circuit copies remove that origin and
use a different module name; their results never establish physical acceptance.
Each process runs one simulator at a time.

It measures the bench's instances as the spec's tests call them, at the
block's requirements on the report's process, as a sweep checks every
variant at them, and at the nominal condition (`data_run.call`): the
transfer with both outputs clamped at the middle of the receiver's range,
the transfer test's second output case, and the updates into the
receiver's resistance at the middle of its range, observed for a fifth
longer than the settling time and read at that time against its band, as
the spec measures them, and read at 20 ns and at the window's end too. The
refined measurements of fast peaks and skew keep their own 50 ns window,
at most 20 ps a step.
"""

from __future__ import annotations

import argparse
import hashlib
import os
from collections import defaultdict
from collections.abc import Collection, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Literal

import numpy as np
from google.protobuf import text_format
from google.protobuf.message import DecodeError
from python.runfiles import runfiles

from blocks.current_dac import bench_calls
from blocks.current_dac.current_dac_pb2 import (
    CurrentDacParameters,
    CurrentDacRequirements,
)
from blocks.current_dac.measurements.code_transfer import CodeTransfer
from blocks.current_dac.measurements.code_transfer_pb2 import TransferCurve
from blocks.current_dac.measurements.code_transition import MAX_STEP_S
from blocks.current_dac.measurements.code_transition import CodeTransition as Transition
from blocks.current_dac.measurements.code_transition_pb2 import (
    CodeTransition,
    CodeTransitionParameters,
)
from ledare import block as block_lib
from ledare import parameters
from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import extracted, names, parasitics
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.signoff import reports_pb2
from ledare.spec import data_run, data_spec, data_spec_pb2
from ledare.spec.dut import block as dut_block
from ledare.spec.dut import dut_pb2
from ledare.sweep import sweep_pb2

CURRENT_DAC = block_lib.load("//blocks/current_dac:current_dac")
current_dac = CURRENT_DAC.generator

_CONTROLS = {"a", "an", "b", "bn", "c", "cn"}
_MODES = Literal["no_control_bias_caps", "short_vss_returns"]

# A refined update's window and its longest step.
_FINE_OBSERVE_S = 50e-9
_FINE_MAX_STEP_S = 20e-12


@dataclass(frozen=True)
class Use:
    """What the block's requirements say of the receiver and the updates,
    which the bench's instances read too."""

    receiver_ohms: float
    settling_s: float
    band_lsb: float

    @staticmethod
    def of(required: CurrentDacRequirements) -> Use:
        return Use(
            receiver_ohms=value_in(required.receiver_resistance, "ohm"),
            settling_s=value_in(required.max_settling_time, "s"),
            band_lsb=value_in(required.max_sampled_error, "LSB"),
        )


def _update(value: str) -> tuple[int, int]:
    try:
        before, after = (int(code) for code in value.split(":"))
    except ValueError as error:
        raise argparse.ArgumentTypeError(
            "an update is two codes, for example 4:3"
        ) from error
    if not 0 <= before < 8 or not 0 <= after < 8 or before == after:
        raise argparse.ArgumentTypeError("an update needs different codes from 0 to 7")
    return before, after


def coupling(cards: circuit_pb2.Cards, nets: Collection[str]) -> dict[str, float]:
    """Extracted wiring cross-capacitance in fF, excluding MOS intrinsic C, of
    an extracted netlist's `cards`."""
    sums: dict[str, float] = defaultdict(float)
    for pair, farads in parasitics.capacitances(cards, nets).items():
        if len(pair) != 2:
            continue
        left, right = sorted(pair)
        value = farads / 1e-15
        for control, other in ((left, right), (right, left)):
            if control in _CONTROLS:
                sums[f"{control}->{other}"] += value
                sums[f"controls->{other}"] += value
        if {left, right} & {"outp", "outn"}:
            sums["outputs-cross-all"] += value
    return dict(sorted(sums.items()))


@dataclass(frozen=True)
class Perturbation:
    """A diagnostic copy and the number and sum of its changed elements."""

    block: Block
    changed: int
    total: float
    unit: str


def _perturb(block: Block, mode: _MODES) -> Perturbation:
    if block.module.WhichOneof("body") != "cards":
        raise ValueError("a diagnostic needs an extracted block of cards")
    changed = 0
    total = 0.0

    def transform(cards: circuit_pb2.Cards) -> circuit_pb2.Cards:
        nonlocal changed, total
        kept = circuit_pb2.Cards()
        for card in cards.cards:
            element = card.WhichOneof("element")
            if element == "capacitor":
                ends = {names.net(node, ()) for node in card.capacitor.nets}
                if (
                    mode == "no_control_bias_caps"
                    and "ibias" in ends
                    and bool(ends & _CONTROLS)
                ):
                    changed += 1
                    total += cards_lib.number(card.capacitor.value, -15)
                    continue
            if element == "resistor":
                a, b = card.resistor.nets
                if (
                    mode == "short_vss_returns"
                    and names.net(a, ()) == names.net(b, ()) == "vss"
                ):
                    changed += 1
                    total += cards_lib.number(card.resistor.value)
                    card.resistor.value = "0.001"
            kept.cards.append(card)
        return kept

    return Perturbation(
        block=extracted.diagnostic(block, mode, transform),
        changed=changed,
        total=total,
        unit="fF" if mode == "no_control_bias_caps" else "ohm",
    )


def without_control_bias_caps(block: Block) -> Perturbation:
    """Remove only C elements between digital controls and ibias.

    This leaves transistor capacitances and every other extracted element
    unchanged. The renamed copy carries no extracted-layout provenance.
    """
    return _perturb(block, "no_control_bias_caps")


def short_vss_returns(block: Block) -> Perturbation:
    """Set all VSS-network resistors to 1 mΩ in an unverified copy.

    This includes return, tap and substrate connections. The measurement
    cannot separate source-potential and body effects or validate the PDK's
    substrate extraction. Other nets' resistors stay unchanged.
    """
    return _perturb(block, "short_vss_returns")


def verify_extraction(
    schematic: Block,
    extraction_path: Path,
    gds_path: Path,
    lvs: reports_pb2.LvsReport,
) -> Block:
    """Bind passing LVS and extracted provenance to the actual GDS file."""
    block = extracted.from_files(schematic, extraction_path, gds_path, lvs).block
    print("VERIFIED_GDS_LVS", str(gds_path), lvs.gds_sha256, flush=True)
    return block


@dataclass(frozen=True)
class VariantFiles:
    """A `ledare_sweep`'s variant's own outputs, which its record doesn't
    hold: its parameters, `<sweep>_<variant>_<pdk>_parameters.binpb`, its
    GDS, `<sweep>_<variant>_<pdk>.gds`, and its extraction's typed result,
    `<sweep>_<variant>_<pdk>_extraction.binpb`."""

    parameters: Path
    gds: Path
    extraction: Path


@dataclass(frozen=True)
class PhysicalVariant:
    name: str
    parameters: CurrentDacParameters
    schematic: Block
    extracted: Block
    extraction: extraction_pb2.Extraction
    # The extracted block's LVS report, which its sweep's report holds.
    lvs: reports_pb2.LvsReport


def _parameters_of(data: bytes, path: Path) -> CurrentDacParameters:
    """The parameters in `data`, the bytes of the file `path`, as
    `parameters.read_file` reads that file: deterministic binary
    (`.binpb`), every required field set, every bounded number within its
    range and every quantity whole and of its field's dimension
    (`parameters.check_fields`), or textproto (`parameters.parse`)."""
    source = str(path)
    if path.suffix != ".binpb":
        return parameters.parse(data.decode(), CurrentDacParameters, source)
    params = CurrentDacParameters()
    try:
        params.ParseFromString(data)
    except DecodeError as error:
        raise parameters.ParameterError(f"{source}: {error}") from error
    parameters.check_fields(params, source)
    return params


def variants_parameters(
    variant: sweep_pb2.VariantReport, path: Path
) -> CurrentDacParameters:
    """The parameters in the file `path`, which must be `variant`'s, a
    report's: of a `ledare_sweep`'s record, the file whose SHA-256 the
    record holds (`parameters_sha256`); of an in-process sweep's, the
    parameters that it embeds. Raises ValueError where they aren't, as the
    report's LVS report binds the GDS and the extraction but not the
    parameters, whose reference current the bench reads too."""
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
        if parameters.parse(variant.parameters, CurrentDacParameters) != params:
            raise ValueError(
                f"{path}: not the parameters of the variant {variant.name!r}, "
                "which its report embeds"
            )
    else:
        raise ValueError(
            f"the report holds neither the variant {variant.name!r}'s "
            "parameters nor their digest: build its sweep's record again"
        )
    return params


def _variant(
    report: sweep_pb2.SweepReport,
    directory: Path,
    name: str,
    pdk: pdk_lib.Pdk,
    files: VariantFiles | None = None,
) -> PhysicalVariant:
    """The variant `name` of `report`, whose parameters the report holds
    (`variants_parameters`) and whose GDS bytes and extraction its passing
    LVS report holds (`verify_extraction`): of `files`, a
    `ledare_sweep`'s variant's, or, of none, of the in-process sweep's
    directory `directory`, the report's parameters and the variant's folder
    in it, its `layout.gds` and `extraction.binpb`."""
    found = next((v for v in report.variants if v.name == name), None)
    if found is None:
        choices = ", ".join(v.name for v in report.variants)
        raise ValueError(f"no variant {name!r}; available variants: {choices}")
    if found.error:
        raise ValueError(f"variant {name}: {found.error}")
    if files is not None:
        params = variants_parameters(found, files.parameters)
        gds, extraction = files.gds, files.extraction
    else:
        if not found.parameters:
            raise ValueError(
                f"variant {name!r} records no parameters, as a ledare_sweep's "
                "record holds none: give its --parameters, --gds and --extraction"
            )
        if Path(name).name != name or name in (".", ".."):
            raise ValueError(f"variant name must be one directory name: {name!r}")
        params = parameters.parse(found.parameters, CurrentDacParameters)
        folder = directory / name
        gds, extraction = folder / "layout.gds", folder / "extraction.binpb"
    schematic = current_dac(params, pdk)
    block = verify_extraction(schematic, extraction, gds, found.lvs)
    # The block's choice of Ledare's estimate of the stress, as the sweep's
    # post-layout spec simulated it, which the diagnostics' copies keep.
    block = dut_block.with_recorded_stress(block, found.extracted)
    extraction_proto = extraction_pb2.Extraction.FromString(extraction.read_bytes())
    return PhysicalVariant(name, params, schematic, block, extraction_proto, found.lvs)


@dataclass(frozen=True)
class Bench:
    """The bench's instances, as the spec's tests call them, at the nominal
    condition, on one block under test (`bench_calls.under_test`), and the reference
    current of its variant, twice which is a nominal differential LSB."""

    found: data_spec_pb2.DataSpec
    pdk: Pdk
    block: dut_pb2.BlockUnderTest
    reference: float

    @staticmethod
    def of(
        found: data_spec_pb2.DataSpec,
        variant: PhysicalVariant,
        dut: Block,
        pdk: Pdk,
        lvs: reports_pb2.LvsReport | None = None,
    ) -> Bench:
        """Of `dut`, the variant's schematic, its extracted block, whose LVS
        report is `lvs`, or a diagnostic's copy, on `pdk`."""
        under = (
            bench_calls.under_test(
                variant.parameters,
                pdk,
                extraction=variant.extraction,
                lvs=lvs,
                stress_scale=dut.stress_scale,
            )
            if lvs is not None
            else bench_calls.under_test(variant.parameters, pdk, dut)
        )
        return Bench(
            found,
            pdk,
            under,
            value_in(variant.parameters.reference_current, "A"),
        )

    def transfer(self) -> TransferCurve:
        """The transfer with both outputs clamped at the middle of the
        receiver's range, the transfer test's second output case."""
        requests = data_run.call(
            self.found, self.block, "test_transfer", self.pdk, swept={"output_case": 1}
        )
        return data_run.measured(CodeTransfer, requests, self.pdk, TransferCurve)

    def transition(
        self, before: int, after: int, *, skew_s: float, fine: bool
    ) -> tuple[CodeTransition, float]:
        """The update from `before` to `after`, the complements' edges
        `skew_s` after the true controls', the code transition test's
        update into the receiver otherwise: observed as the spec observes
        it, read at 20 ns, at the window's end and at the settling time, the
        spec's sample; or, `fine`, for `_FINE_OBSERVE_S` at most
        `_FINE_MAX_STEP_S` a step, read at 20 ns and at its end; with its
        window, in seconds."""
        requests = data_run.call(
            self.found,
            self.block,
            "test_code_transition",
            self.pdk,
            swept={"before": 0, "after": 7},
        )
        parameters = data_run.parameters_of(requests, CodeTransitionParameters)
        parameters.before, parameters.after = before, after
        parameters.skew.CopyFrom(Quantity(value=skew_s, unit="s"))
        if fine:
            parameters.observe.CopyFrom(Quantity(value=_FINE_OBSERVE_S, unit="s"))
            parameters.max_step.CopyFrom(Quantity(value=_FINE_MAX_STEP_S, unit="s"))
        observe = value_in(parameters.observe, "s")
        settling = list(parameters.samples)
        del parameters.samples[:]
        parameters.samples.extend(
            [Quantity(value=2e-08, unit="s"), Quantity(value=observe, unit="s")]
            + ([] if fine else settling)
        )
        result = data_run.measured(
            Transition,
            data_run.with_parameters(requests, parameters),
            self.pdk,
            CodeTransition,
        )
        return result, observe


def _static(label: str, bench: Bench) -> None:
    curve = bench.transfer()
    print(
        "STATIC",
        label,
        "MAX_DNL_LSB",
        float(np.max(np.abs([value_in(q, "LSB") for q in curve.dnl]))),
        "MAX_INL_LSB",
        float(np.max(np.abs([value_in(q, "LSB") for q in curve.inl]))),
        "GAIN_ERROR",
        value_in(curve.gain_error, "1"),
        "OFFSET_LSB",
        value_in(curve.offset, "LSB"),
        "CURRENT_MIN_MAX_A",
        float(np.min([value_in(i, "A") for i in curve.current_budget])),
        float(np.max([value_in(i, "A") for i in curve.current_budget])),
        "DNL",
        [value_in(q, "LSB") for q in curve.dnl],
        "INL",
        [value_in(q, "LSB") for q in curve.inl],
        flush=True,
    )


def _transition(
    label: str,
    bench: Bench,
    before: int,
    after: int,
    need: Use,
    *,
    skew: float = 0.0,
    fine: bool = False,
) -> dict[str, float]:
    # The error at 20 ns, at the window's end and, unrefined, at the
    # settling time; the residual charge at the window's end.
    result, observe = bench.transition(before, after, skew_s=skew, fine=fine)
    final = value_in(result.final_differential, "A")
    error = (np.array(result.differential) - final) / (2 * bench.reference)
    tail = np.array(result.time) >= (20e-9 if fine else need.settling_s)
    values = {
        "bias_peak_v": value_in(result.bias_kick, "V"),
        "error_20ns_lsb": value_in(result.error[0], "LSB"),
        "error_final_lsb": value_in(result.error[1], "LSB"),
        "raw_tail_max_lsb": float(np.max(np.abs(error[tail]))),
        f"settle_{need.band_lsb:g}lsb_s".replace(".", "p"): value_in(
            result.settling, "s"
        ),
        "residual_charge_c": value_in(result.residual_charge[1], "C"),
        "drive_energy_j": value_in(result.drive_energy, "J"),
    }
    if not fine:
        values[f"error_{need.settling_s * 1e9:g}ns_lsb"] = value_in(
            result.error[2], "LSB"
        )
    print(
        "TRANSITION",
        label,
        f"{before}->{after}",
        "SKEW_S",
        skew,
        "MAXSTEP_S",
        _FINE_MAX_STEP_S if fine else min(observe / 1000, MAX_STEP_S),
        "INTEGRATION",
        "gear",
        "OBSERVE_S",
        observe,
        *[f"{key}={value:.12g}" for key, value in values.items()],
        flush=True,
    )
    return values


def _transitions(
    label: str,
    found: data_spec_pb2.DataSpec,
    variant: PhysicalVariant,
    pdk: Pdk,
    selected: list[tuple[int, int]] | None,
    need: Use,
) -> None:
    updates = (
        selected
        if selected is not None
        else (
            [(code, code + 1) for code in range(7)]
            + [(code + 1, code) for code in range(7)]
            + [(0, 7), (7, 0)]
        )
    )
    for kind, bench in (
        ("schematic", Bench.of(found, variant, variant.schematic, pdk)),
        ("extracted", Bench.of(found, variant, variant.extracted, pdk, variant.lvs)),
    ):
        measured = []
        for before, after in updates:
            values = _transition(label + ":" + kind, bench, before, after, need)
            measured.append((values, before, after))
        worst, before, after = max(measured, key=lambda item: item[0]["bias_peak_v"])
        print(
            "WORST_BASELINE_PEAK_COARSE", label, kind, before, after, worst, flush=True
        )
        _transition(
            label + ":" + kind + ":refined_peak",
            bench,
            before,
            after,
            need,
            fine=True,
        )
        for skew in (-0.5e-9, 0.5e-9):
            for before, after in ((3, 4), (4, 3)):
                if selected is not None and (before, after) not in selected:
                    continue
                _transition(
                    label + ":" + kind + ":skew",
                    bench,
                    before,
                    after,
                    need,
                    skew=skew,
                    fine=True,
                )


def _diagnostics(
    label: str,
    found: data_spec_pb2.DataSpec,
    variant: PhysicalVariant,
    pdk: Pdk,
    selected: list[tuple[int, int]] | None,
    need: Use,
) -> None:
    print(
        "COUPLING_FF",
        label,
        coupling(
            variant.extracted.module.cards,
            names.flat_nets(variant.schematic.package),
        ),
        flush=True,
    )
    bench = Bench.of(found, variant, variant.extracted, pdk, variant.lvs)
    _static(label, bench)
    updates = selected if selected is not None else [(3, 4), (4, 3), (0, 7), (7, 0)]
    for before, after in updates:
        _transition(label, bench, before, after, need, fine=True)
    reduced = without_control_bias_caps(variant.extracted)
    print(
        "UNVERIFIED_DIAGNOSTIC",
        "no_control_bias_caps",
        "CHANGED",
        reduced.changed,
        "SUM_ORIGINAL",
        reduced.total,
        reduced.unit,
        flush=True,
    )
    bench = Bench.of(found, variant, reduced.block, pdk)
    for before, after in ((3, 4), (4, 3)):
        if selected is not None and (before, after) not in selected:
            continue
        _transition(
            label + ":no_control_bias_caps", bench, before, after, need, fine=True
        )
    shorted = short_vss_returns(variant.extracted)
    print(
        "UNVERIFIED_DIAGNOSTIC",
        "short_vss_returns",
        "CHANGED",
        shorted.changed,
        "SUM_ORIGINAL",
        shorted.total,
        shorted.unit,
        flush=True,
    )
    _static(label + ":short_vss_returns", Bench.of(found, variant, shorted.block, pdk))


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


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__.splitlines()[0],
        allow_abbrev=False,
    )
    parser.add_argument("report", type=Path, help="physical SweepReport textproto")
    parser.add_argument(
        "--phase",
        choices=("all", "static", "transitions", "diagnostics"),
        default="all",
    )
    parser.add_argument(
        "--variant", default="centroid", help="baseline variant in the report"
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
    parser.add_argument(
        "--updates",
        type=_update,
        nargs="+",
        metavar="BEFORE:AFTER",
        help="restrict costly transient work, for example --updates 4:3",
    )
    args = parser.parse_args()
    root = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    given = (args.parameters, args.gds, args.extraction)
    files = None
    if any(given):
        if not all(given):
            parser.error("--parameters, --gds and --extraction go together")
        files = VariantFiles(*(root / path for path in given))
    report_path = root / args.report
    report = text_format.Parse(report_path.read_text(), sweep_pb2.SweepReport())
    try:
        pdk = _load_pdk(report.pdk, args.pdk_manifests)
    except ValueError as error:
        parser.error(str(error))
    found = data_spec.found_of(args.spec)
    base = _variant(report, report_path.parent, args.variant, pdk, files)
    label = report.pdk + ":" + base.name
    need = Use.of(CURRENT_DAC.requirements(report.pdk, CurrentDacRequirements))
    print(
        "CHARACTERIZE",
        label,
        args.phase,
        "SOURCE",
        base.schematic.name,
        "RECEIVER_OHMS",
        need.receiver_ohms,
        "DRIVER_OHMS",
        100,
        "UNVERIFIED_DIAGNOSTICS_EXCLUDED_FROM_ACCEPTANCE",
        flush=True,
    )
    print(
        "COUPLING_FF",
        label,
        coupling(
            base.extracted.module.cards,
            names.flat_nets(base.schematic.package),
        ),
        flush=True,
    )
    if args.phase in ("all", "static"):
        for kind, bench in (
            ("schematic", Bench.of(found, base, base.schematic, pdk)),
            ("extracted", Bench.of(found, base, base.extracted, pdk, base.lvs)),
        ):
            _static(label + ":" + kind, bench)
    if args.phase in ("all", "transitions"):
        _transitions(label, found, base, pdk, args.updates, need)
    if args.phase in ("all", "diagnostics"):
        _diagnostics(label, found, base, pdk, args.updates, need)
    print("COMPLETE", label, args.phase, flush=True)


if __name__ == "__main__":
    main()
