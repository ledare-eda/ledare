"""Characterize current-DAC sweep artifacts and explicitly unverified what-ifs.

The physical baseline is a selected variant of a SweepReport. Its actual
GDS must match the report's passing LVS result and the extracted netlist's
origin before simulation. Diagnostic circuit copies remove that origin and
use a different module name; their results never establish physical acceptance.
Each process runs one simulator at a time.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import re
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
from typing import Literal

import numpy as np
from google.protobuf import text_format

from ic.blocks.current_dac.current_dac import current_dac
from ic.blocks.current_dac.current_dac_bench import CurrentDacBench
from ic.blocks.current_dac.current_dac_pb2 import CurrentDacParams
from ic.ledare import parameters
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import extracted, verification_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.conditions import Condition, nominal
from ic.ledare.sweep import sweep_pb2

_CONTROLS = {"a", "an", "b", "bn", "c", "cn"}
_MODES = Literal["no_control_bias_caps", "short_vss_returns"]


def _number(value: str) -> float:
    """A value from Magic's extracted netlist, in SI units."""
    suffix = value[-1:].lower()
    if suffix in {"f", "p", "n", "u"}:
        return (
            float(value[:-1]) * {"f": 1e-15, "p": 1e-12, "n": 1e-9, "u": 1e-6}[suffix]
        )
    return float(value)


def _net(node: str) -> str:
    """The schematic net of one extracted wire's node."""
    return node.split(".")[0]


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


def coupling(spice: str) -> dict[str, float]:
    """Extracted wiring cross-capacitance in fF, excluding MOS intrinsic C."""
    sums: dict[str, float] = defaultdict(float)
    for line in spice.splitlines():
        words = line.split()
        if len(words) < 4 or not words[0].upper().startswith("C"):
            continue
        left, right = _net(words[1]), _net(words[2])
        value = _number(words[3]) / 1e-15
        if left == right:
            continue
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
    if block.module.WhichOneof("body") != "external_spice":
        raise ValueError("a diagnostic needs an extracted ExternalSpice block")
    module = circuit_pb2.Module()
    module.CopyFrom(block.module)
    old = module.name
    module.name = old + "_diagnostic_" + mode
    lines = [f"* UNVERIFIED DIAGNOSTIC ONLY: {mode}; not physical acceptance"]
    changed = 0
    total = 0.0
    for line in module.external_spice.spice.splitlines():
        # Remove GDS provenance, including the fingerprint and finger
        # positions. This derived circuit is no longer that extraction.
        if line.startswith("* ledare:"):
            continue
        words = line.split()
        if words and words[0].upper().startswith("C") and len(words) >= 4:
            ends = {_net(words[1]), _net(words[2])}
            if (
                mode == "no_control_bias_caps"
                and "ibias" in ends
                and bool(ends & _CONTROLS)
            ):
                changed += 1
                total += _number(words[3]) / 1e-15
                continue
        if words and words[0].upper().startswith("R") and len(words) >= 4:
            if (
                mode == "short_vss_returns"
                and _net(words[1]) == _net(words[2]) == "vss"
            ):
                changed += 1
                total += _number(words[3])
                words[3] = "0.001"
                line = " ".join(words)
        line = re.sub(
            rf"^(\.subckt\s+){re.escape(old)}\b",
            rf"\g<1>{module.name}",
            line,
            flags=re.IGNORECASE,
        )
        line = re.sub(
            rf"^(\.ends\s+){re.escape(old)}\b",
            rf"\g<1>{module.name}",
            line,
            flags=re.IGNORECASE,
        )
        lines.append(line)
    module.external_spice.subckt = module.name
    module.external_spice.spice = "\n".join(lines) + "\n"
    return Perturbation(
        block=Block(circuit_pb2.Package(top=module.name, modules=[module])),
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
    spice_path: Path,
    gds_path: Path,
    lvs: verification_pb2.LvsReport,
) -> Block:
    """Bind passing LVS and extracted provenance to the actual GDS file."""
    digest = hashlib.sha256(gds_path.read_bytes()).hexdigest()
    if digest != lvs.gds_sha256:
        raise ValueError(
            f"{gds_path}: GDS sha256 {digest} differs from LVS {lvs.gds_sha256}"
        )
    block = extracted.block(schematic, spice_path.read_text(), lvs)
    print("VERIFIED_GDS_LVS", str(gds_path), digest, flush=True)
    return block


@dataclass(frozen=True)
class PhysicalVariant:
    name: str
    params: CurrentDacParams
    schematic: Block
    extracted: Block


def _variant(
    report: sweep_pb2.SweepReport, directory: Path, name: str, pdk: pdk_lib.Pdk
) -> PhysicalVariant:
    found = next((v for v in report.variants if v.name == name), None)
    if found is None:
        choices = ", ".join(v.name for v in report.variants)
        raise ValueError(f"no variant {name!r}; available variants: {choices}")
    if found.error:
        raise ValueError(f"variant {name}: {found.error}")
    if Path(name).name != name or name in (".", ".."):
        raise ValueError(f"variant name must be one directory name: {name!r}")
    params = parameters.parse(found.params, CurrentDacParams)
    schematic = current_dac(params, pdk)
    folder = directory / name
    block = verify_extraction(
        schematic, folder / "extracted.spice", folder / "layout.gds", found.lvs
    )
    return PhysicalVariant(name, params, schematic, block)


def _static(label: str, block: Block, condition: Condition, reference: float) -> None:
    curve = CurrentDacBench(block, condition, reference).transfer()
    print(
        "STATIC",
        label,
        "MAX_DNL_LSB",
        float(np.max(np.abs(curve.dnl_lsb))),
        "MAX_INL_LSB",
        float(np.max(np.abs(curve.inl_lsb))),
        "GAIN_ERROR",
        curve.gain_error,
        "OFFSET_LSB",
        curve.offset_lsb,
        "CURRENT_MIN_MAX_A",
        float(np.min(curve.current_budget_a)),
        float(np.max(curve.current_budget_a)),
        "DNL",
        list(map(float, curve.dnl_lsb)),
        "INL",
        list(map(float, curve.inl_lsb)),
        flush=True,
    )


def _transition(
    label: str,
    bench: CurrentDacBench,
    before: int,
    after: int,
    *,
    skew: float = 0.0,
    fine: bool = False,
) -> dict[str, float]:
    observe = 50e-9 if fine else 600e-9
    result = bench.transition(
        before,
        after,
        skew_s=skew,
        observe_s=observe,
        max_step_s=20e-12 if fine else None,
    )
    error = (result.differential_a - result.final_differential_a) / (
        2 * bench.reference
    )
    tail = result.time >= (20e-9 if fine else 500e-9)
    values = {
        "bias_peak_v": result.bias_kick_v,
        "error_20ns_lsb": result.error_lsb(20e-9),
        "error_final_lsb": result.error_lsb(observe),
        "raw_tail_max_lsb": float(np.max(np.abs(error[tail]))),
        "settle_0p05lsb_s": result.settling_s(0.05),
        "residual_charge_c": result.residual_charge_c(observe),
        "drive_energy_j": result.drive_energy_j,
    }
    if not fine:
        values["error_500ns_lsb"] = result.error_lsb(500e-9)
    print(
        "TRANSITION",
        label,
        f"{before}->{after}",
        "SKEW_S",
        skew,
        "MAXSTEP_S",
        20e-12 if fine else observe / 1000,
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
    variant: PhysicalVariant,
    condition: Condition,
    selected: list[tuple[int, int]] | None,
) -> None:
    reference = variant.params.reference_current.amperes
    updates = (
        selected
        if selected is not None
        else (
            [(code, code + 1) for code in range(7)]
            + [(code + 1, code) for code in range(7)]
            + [(0, 7), (7, 0)]
        )
    )
    for kind, block in (
        ("schematic", variant.schematic),
        ("extracted", variant.extracted),
    ):
        bench = CurrentDacBench(block, condition, reference)
        measured = []
        for before, after in updates:
            values = _transition(label + ":" + kind, bench, before, after)
            measured.append((values, before, after))
        worst, before, after = max(measured, key=lambda item: item[0]["bias_peak_v"])
        print(
            "WORST_BASELINE_PEAK_COARSE", label, kind, before, after, worst, flush=True
        )
        _transition(
            label + ":" + kind + ":refined_peak", bench, before, after, fine=True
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
                    skew=skew,
                    fine=True,
                )


def _diagnostics(
    label: str,
    variant: PhysicalVariant,
    condition: Condition,
    selected: list[tuple[int, int]] | None,
) -> None:
    reference = variant.params.reference_current.amperes
    print(
        "COUPLING_FF",
        label,
        coupling(variant.extracted.module.external_spice.spice),
        flush=True,
    )
    _static(label, variant.extracted, condition, reference)
    bench = CurrentDacBench(variant.extracted, condition, reference)
    updates = selected if selected is not None else [(3, 4), (4, 3), (0, 7), (7, 0)]
    for before, after in updates:
        _transition(label, bench, before, after, fine=True)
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
    bench = CurrentDacBench(reduced.block, condition, reference)
    for before, after in ((3, 4), (4, 3)):
        if selected is not None and (before, after) not in selected:
            continue
        _transition(label + ":no_control_bias_caps", bench, before, after, fine=True)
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
    _static(label + ":short_vss_returns", shorted.block, condition, reference)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("report", type=Path, help="physical SweepReport textproto")
    parser.add_argument(
        "--phase", choices=("all", "static", "transitions", "variants"), default="all"
    )
    parser.add_argument(
        "--variant", default="centroid", help="baseline variant in the report"
    )
    parser.add_argument(
        "--updates",
        type=_update,
        nargs="+",
        metavar="BEFORE:AFTER",
        help="restrict costly transient work, for example --updates 4:3",
    )
    args = parser.parse_args()
    report_path = Path(os.environ.get("BUILD_WORKING_DIRECTORY", ".")) / args.report
    report = text_format.Parse(report_path.read_text(), sweep_pb2.SweepReport())
    pdk = pdk_lib.load(report.pdk)
    (condition,) = nominal.resolve(pdk)
    base = _variant(report, report_path.parent, args.variant, pdk)
    label = report.pdk + ":" + base.name
    reference = base.params.reference_current.amperes
    print(
        "CHARACTERIZE",
        label,
        args.phase,
        "SOURCE",
        base.schematic.name,
        "RECEIVER_OHMS",
        100,
        "DRIVER_OHMS",
        100,
        "UNVERIFIED_DIAGNOSTICS_EXCLUDED_FROM_ACCEPTANCE",
        flush=True,
    )
    print(
        "COUPLING_FF",
        label,
        coupling(base.extracted.module.external_spice.spice),
        flush=True,
    )
    if args.phase in ("all", "static"):
        for kind, block in (
            ("schematic", base.schematic),
            ("extracted", base.extracted),
        ):
            _static(label + ":" + kind, block, condition, reference)
    if args.phase in ("all", "transitions"):
        _transitions(label, base, condition, args.updates)
    if args.phase in ("all", "variants"):
        names = [base.name]
        if base.name != "digital_columns_inside":
            names.append("digital_columns_inside")
        for name in names:
            if not any(v.name == name for v in report.variants):
                print("SKIP_VARIANT", name, "not present in report", flush=True)
                continue
            variant = (
                base
                if name == base.name
                else _variant(report, report_path.parent, name, pdk)
            )
            _diagnostics(report.pdk + ":" + name, variant, condition, args.updates)
    print("COMPLETE", label, args.phase, flush=True)


if __name__ == "__main__":
    main()
