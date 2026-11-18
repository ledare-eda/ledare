"""Characterize current-DAC sweep artifacts and explicitly unverified what-ifs.

The physical baseline is a selected variant of a SweepReport. Its actual
GDS must match the report's passing LVS result and the extracted netlist's
origin before simulation. Diagnostic circuit copies remove that origin and
use a different module name; their results never establish physical acceptance.
Each process runs one simulator at a time.

It measures at the block's requirements on the report's process, as a
sweep checks every variant at them: the receiver's resistance, both
outputs at the middle of its range, and the updates observed for a fifth
longer than the settling time, read at that time against its band. The
refined measurements of fast peaks and skew keep their own 50 ns window.
"""

from __future__ import annotations

import argparse
import os
from collections import defaultdict
from collections.abc import Collection
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Literal

import numpy as np
from google.protobuf import text_format

from blocks.current_dac import current_dac_parameters
from blocks.current_dac.current_dac import current_dac
from blocks.current_dac.current_dac_bench import MAX_STEP_S, CurrentDacBench
from blocks.current_dac.current_dac_pb2 import (
    CurrentDacParameters,
    CurrentDacRequirements,
)
from ledare import parameters
from ledare.circuit import external_spice
from ledare.circuit.external_spice import Card, Spice
from ledare.layout import extracted, names, parasitics
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import value_in
from ledare.schematic.schematic import Block
from ledare.signoff import verification_pb2
from ledare.spec import runner
from ledare.spec.bench import use
from ledare.spec.conditions import Condition, nominal
from ledare.spec.preparation import prepare
from ledare.sweep import sweep_pb2

_CONTROLS = {"a", "an", "b", "bn", "c", "cn"}
_MODES = Literal["no_control_bias_caps", "short_vss_returns"]

# The updates are observed for a fifth longer than the settling time, as
# the spec observes them.
_OBSERVATION_PER_SETTLING = 1.2


@dataclass(frozen=True)
class Use:
    """What the block's requirements say of the receiver and the updates."""

    # The middle of the receiver's range, as a fraction of the supply,
    # where the static transfer and the updates hold both outputs.
    middle: float
    receiver_ohms: float
    settling_s: float
    band_lsb: float

    @staticmethod
    def of(required: CurrentDacRequirements) -> Use:
        return Use(
            middle=(
                value_in(required.lowest_output_per_supply, "1")
                + value_in(required.highest_output_per_supply, "1")
            )
            / 2,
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


def coupling(spice: Spice, nets: Collection[str]) -> dict[str, float]:
    """Extracted wiring cross-capacitance in fF, excluding MOS intrinsic C, of
    `spice`, an extracted netlist, parsed."""
    sums: dict[str, float] = defaultdict(float)
    for pair, farads in parasitics.capacitances(spice, nets).items():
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


def _perturb(block: Block, mode: _MODES, pdk: Pdk) -> Perturbation:
    if block.module.WhichOneof("body") != "external_spice":
        raise ValueError("a diagnostic needs an extracted ExternalSpice block")
    changed = 0
    total = 0.0

    def transform(spice: Spice) -> Spice:
        nonlocal changed, total
        body: list[Card | str] = []
        for item in spice.body:
            if isinstance(item, Card) and item.kind == "C":
                ends = {names.net(node, ()) for node in item.nodes}
                if (
                    mode == "no_control_bias_caps"
                    and "ibias" in ends
                    and bool(ends & _CONTROLS)
                ):
                    changed += 1
                    total += external_spice.number(item.value, -15)
                    continue
            if isinstance(item, Card) and item.kind == "R":
                a, b = item.nodes
                if (
                    mode == "short_vss_returns"
                    and names.net(a, ()) == names.net(b, ()) == "vss"
                ):
                    changed += 1
                    total += external_spice.number(item.value)
                    item = replace(item, words=(*item.words[:3], "0.001"))
            body.append(item)
        return replace(spice, body=tuple(body))

    return Perturbation(
        block=extracted.diagnostic(block, mode, transform, pdk),
        changed=changed,
        total=total,
        unit="fF" if mode == "no_control_bias_caps" else "ohm",
    )


def without_control_bias_caps(block: Block, pdk: Pdk) -> Perturbation:
    """Remove only C elements between digital controls and ibias.

    This leaves transistor capacitances and every other extracted element
    unchanged. The renamed copy carries no extracted-layout provenance.
    """
    return _perturb(block, "no_control_bias_caps", pdk)


def short_vss_returns(block: Block, pdk: Pdk) -> Perturbation:
    """Set all VSS-network resistors to 1 mΩ in an unverified copy.

    This includes return, tap and substrate connections. The measurement
    cannot separate source-potential and body effects or validate the PDK's
    substrate extraction. Other nets' resistors stay unchanged.
    """
    return _perturb(block, "short_vss_returns", pdk)


def verify_extraction(
    schematic: Block,
    spice_path: Path,
    gds_path: Path,
    lvs: verification_pb2.LvsReport,
    pdk: Pdk,
) -> Block:
    """Bind passing LVS and extracted provenance to the actual GDS file."""
    block = extracted.from_files(schematic, spice_path, gds_path, lvs, pdk)
    print("VERIFIED_GDS_LVS", str(gds_path), lvs.gds_sha256, flush=True)
    return block


@dataclass(frozen=True)
class PhysicalVariant:
    name: str
    parameters: CurrentDacParameters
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
    params = parameters.parse(found.parameters, CurrentDacParameters)
    schematic = current_dac(params, pdk)
    folder = directory / name
    block = verify_extraction(
        schematic, folder / "extracted.spice", folder / "layout.gds", found.lvs, pdk
    )
    # The block's choice of Ledare's estimate of the stress, as the sweep's
    # post-layout spec simulated it, which the diagnostics' copies keep.
    block = runner.with_recorded_stress(block, found.extracted)
    return PhysicalVariant(name, params, schematic, block)


def _static(
    label: str, block: Block, condition: Condition, reference: float, need: Use
) -> None:
    level = need.middle * condition.vdd
    curve = prepare(
        use(
            CurrentDacBench(block, condition, reference),
            CurrentDacBench.transfer.call(level),
        )
    ).transfer(level)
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
    bench: CurrentDacBench,
    before: int,
    after: int,
    need: Use,
    *,
    skew: float = 0.0,
    fine: bool = False,
) -> dict[str, float]:
    observe = 50e-9 if fine else _OBSERVATION_PER_SETTLING * need.settling_s
    level = need.middle * bench.condition.vdd
    bench = prepare(
        use(
            bench,
            CurrentDacBench.transition.call(
                before,
                after,
                skew_s=skew,
                observe_s=observe,
                output_voltage=level,
                receiver_resistance_ohms=need.receiver_ohms,
                max_step_s=20e-12 if fine else None,
            ),
        )
    )
    result = bench.transition(
        before,
        after,
        skew_s=skew,
        observe_s=observe,
        output_voltage=level,
        receiver_resistance_ohms=need.receiver_ohms,
        max_step_s=20e-12 if fine else None,
    )
    error = (result.differential_a - result.final_differential_a) / (
        2 * bench.reference
    )
    tail = result.time >= (20e-9 if fine else need.settling_s)
    values = {
        "bias_peak_v": value_in(result.bias_kick, "V"),
        "error_20ns_lsb": value_in(result.error(2e-08), "LSB"),
        "error_final_lsb": value_in(result.error(observe), "LSB"),
        "raw_tail_max_lsb": float(np.max(np.abs(error[tail]))),
        f"settle_{need.band_lsb:g}lsb_s".replace(".", "p"): value_in(
            result.settling(need.band_lsb), "s"
        ),
        "residual_charge_c": value_in(result.residual_charge(observe), "C"),
        "drive_energy_j": value_in(result.drive_energy, "J"),
    }
    if not fine:
        values[f"error_{need.settling_s * 1e9:g}ns_lsb"] = value_in(
            result.error(need.settling_s), "LSB"
        )
    print(
        "TRANSITION",
        label,
        f"{before}->{after}",
        "SKEW_S",
        skew,
        "MAXSTEP_S",
        20e-12 if fine else min(observe / 1000, MAX_STEP_S),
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
    need: Use,
) -> None:
    reference = value_in(variant.parameters.reference_current, "A")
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
    variant: PhysicalVariant,
    condition: Condition,
    selected: list[tuple[int, int]] | None,
    need: Use,
) -> None:
    reference = value_in(variant.parameters.reference_current, "A")
    print(
        "COUPLING_FF",
        label,
        coupling(
            extracted.parsed(variant.extracted, condition.pdk),
            names.flat_nets(variant.schematic.package),
        ),
        flush=True,
    )
    _static(label, variant.extracted, condition, reference, need)
    bench = CurrentDacBench(variant.extracted, condition, reference)
    updates = selected if selected is not None else [(3, 4), (4, 3), (0, 7), (7, 0)]
    for before, after in updates:
        _transition(label, bench, before, after, need, fine=True)
    reduced = without_control_bias_caps(variant.extracted, condition.pdk)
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
        _transition(
            label + ":no_control_bias_caps", bench, before, after, need, fine=True
        )
    shorted = short_vss_returns(variant.extracted, condition.pdk)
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
    _static(label + ":short_vss_returns", shorted.block, condition, reference, need)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("report", type=Path, help="physical SweepReport textproto")
    parser.add_argument(
        "--phase",
        choices=("all", "static", "transitions", "diagnostics"),
        default="all",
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
    reference = value_in(base.parameters.reference_current, "A")
    need = Use.of(current_dac_parameters.requirements(report.pdk))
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
            extracted.parsed(base.extracted, pdk),
            names.flat_nets(base.schematic.package),
        ),
        flush=True,
    )
    if args.phase in ("all", "static"):
        for kind, block in (
            ("schematic", base.schematic),
            ("extracted", base.extracted),
        ):
            _static(label + ":" + kind, block, condition, reference, need)
    if args.phase in ("all", "transitions"):
        _transitions(label, base, condition, args.updates, need)
    if args.phase in ("all", "diagnostics"):
        _diagnostics(label, base, condition, args.updates, need)
    print("COMPLETE", label, args.phase, flush=True)


if __name__ == "__main__":
    main()
