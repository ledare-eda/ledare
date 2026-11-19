"""Reproduce StrongARM thresholds and explicitly unverified RC interventions.

Consumes a Characterization textproto and completed physical sweep artifacts.
File I/O lives here, outside the block's pure schematic, bench and spec.
"""

from __future__ import annotations

import argparse
import os
from collections.abc import Collection, Sequence
from dataclasses import replace
from pathlib import Path

import numpy as np
from google.protobuf import text_format

from blocks.strongarm import characterize_pb2, strongarm_parameters
from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_bench import StrongArmBench
from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare import parameters
from ledare.circuit import external_spice
from ledare.circuit.external_spice import Card, Spice
from ledare.layout import extracted, names, parasitics
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import value_in
from ledare.schematic.schematic import Block
from ledare.sim.simulator import IntegrationMethod
from ledare.spec import runner
from ledare.spec.bench import use
from ledare.spec.conditions import Condition
from ledare.spec.preparation import prepare
from ledare.sweep import sweep_pb2


def equal_coupling(
    original: Block, known: Collection[str], references: Sequence[str], pdk: Pdk
) -> Block:
    """Equalize output totals to references, preserving their RC distribution.

    Only selected wiring capacitors change. This diagnostic copy has no
    extraction identity; it cannot establish acceptance of a physical layout.
    """
    totals = parasitics.capacitances(extracted.parsed(original, pdk), known)
    factors: dict[frozenset[str], float] = {}
    for reference in references:
        pairs = [frozenset((reference, net)) for net in ("outn", "outp")]
        if any(totals.get(pair, 0.0) <= 0 for pair in pairs):
            raise ValueError(f"both outputs need positive coupling to {reference}")
        target = sum(totals[pair] for pair in pairs) / 2
        factors.update({pair: target / totals[pair] for pair in pairs})

    def scaled(card: Card) -> Card:
        if card.kind != "C":
            return card
        a, b = card.nodes
        pair = frozenset((names.net(a, known), names.net(b, known)))
        if pair not in factors:
            return card
        value = external_spice.number(card.value, -15)
        return replace(
            card, words=(*card.words[:3], f"{value * factors[pair] * 1e-15:.17g}")
        )

    def transform(spice: Spice) -> Spice:
        return replace(
            spice,
            body=tuple(
                scaled(item) if isinstance(item, Card) else item for item in spice.body
            ),
        )

    return extracted.diagnostic(
        original, "equal_" + "_".join(references), transform, pdk
    )


def characterize(
    sweep: sweep_pb2.SweepReport,
    directory: Path,
    case: characterize_pb2.CharacterizationCase,
) -> characterize_pb2.CharacterizationResult:
    """One physical baseline or labelled intervention, with bounded threshold."""
    result = characterize_pb2.CharacterizationResult(case=case)
    try:
        if Path(case.variant).name != case.variant or case.variant in ("", ".", ".."):
            raise ValueError("variant must be one directory name")
        variant = next((v for v in sweep.variants if v.name == case.variant), None)
        if variant is None:
            raise ValueError(f"no variant {case.variant!r} in the sweep")
        if variant.error:
            raise ValueError(variant.error)
        pdk = pdk_lib.load(sweep.pdk)
        params = parameters.parse(variant.parameters, StrongArmParameters)
        schematic = strongarm(params, pdk)
        folder = directory / case.variant
        dut = extracted.from_files(
            schematic,
            folder / "extracted.spice",
            folder / "layout.gds",
            variant.lvs,
            pdk,
        )
        # The block's choice of Ledare's estimate of the stress, as the
        # sweep's post-layout spec simulated it, which the interventions'
        # copies keep.
        dut = runner.with_recorded_stress(dut, variant.extracted)
        result.baseline_gds_sha256 = variant.lvs.gds_sha256
        references = {
            case.BASELINE: (),
            case.EQUAL_CLOCK: ("clk",),
            case.EQUAL_SUPPLIES: ("vdd", "vss"),
            case.EQUAL_CLOCK_AND_SUPPLIES: ("clk", "vdd", "vss"),
        }[case.intervention]
        if references:
            dut = equal_coupling(
                dut, names.flat_nets(schematic.package), references, pdk
            )
        result.verified_layout = not references
        result.module = dut.name
        condition = Condition(
            pdk, corner=case.corner or "tt", temperature_c=case.temperature_c
        )
        common = case.common_mode_fraction * condition.vdd
        # The clock and the load that the spec's bench has, from the block's
        # requirements on the process.
        requirements = strongarm_parameters.requirements(pdk.name)
        period = value_in(requirements.clock_period, "s")
        methods: dict[int, IntegrationMethod] = {
            case.TRAPEZOIDAL: "trapezoidal",
            case.GEAR: "gear",
        }
        bench = StrongArmBench(
            dut,
            condition,
            period,
            value_in(requirements.load, "F"),
            max_step_s=period / (case.steps_per_period or 400),
            method=methods[case.integration],
        )
        result.max_step_s = bench.max_step
        bracket = prepare(
            use(bench, StrongArmBench.decision_threshold.call(common))
        ).decision_threshold(common)
        result.lower_v, result.upper_v = (
            value_in(bracket.lower, "V"),
            value_in(bracket.upper, "V"),
        )
        result.undecided = bracket.undecided
        if case.trace_inputs_v:
            differences = [case.trace_inputs_v[-1], *case.trace_inputs_v]
            # The cycles' decisions, and their raw transient, from the data
            # that the executor leaves on the bench as the cycles'.
            call = StrongArmBench.cycles.call(differences, common)
            prepared = prepare(use(bench, call))
            raw, rising = prepared.simulated(call.data(prepared), differences)
            cycles = call.read(prepared).cycles[1:]
            for cycle, start in zip(cycles, rising[1:], strict=True):
                window = (raw.x >= start) & (raw.x <= start + bench.period * 0.48)
                times = raw.x[window]
                trace = result.traces.add(
                    input_v=value_in(cycle.input_difference, "V"),
                    decision=cycle.decision,
                )
                trace.time_s.extend(map(float, times - start))
                trace.outp_v.extend(map(float, np.real(raw.v("outp"))[window]))
                trace.outn_v.extend(map(float, np.real(raw.v("outn"))[window]))
    except Exception as error:
        result.error = str(error)
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("config", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    root = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    config = text_format.Parse(
        (root / args.config).read_text(), characterize_pb2.Characterization()
    )
    source = root / config.sweep_report
    sweep = text_format.Parse(source.read_text(), sweep_pb2.SweepReport())
    report = characterize_pb2.CharacterizationReport(
        pdk=sweep.pdk, sweep_report=str(source)
    )
    for case in config.cases:
        measured = characterize(sweep, source.parent, case)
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
