# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compare two independent evaluations of the same single-stage spec."""

import math
import sys
from collections import defaultdict
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit.circuit_pb2 import Module
from ledare.sim.index_pb2 import Compiled
from ledare.sim.simulations_pb2 import StageSimulations
from ledare.spec.measurement_pb2 import Measurement
from ledare.spec.spec_report_pb2 import SpecReport


def _components(dut: Module) -> dict[str, str]:
    # Label each resistor-connected set by the first device pin or port
    # on it. Taps can move along the same wire. A split or short between
    # terminals must change at least one label, even on a portless wire.
    edges: dict[str, list[str]] = defaultdict(list)
    pins = [p.name for p in dut.ports]
    for card in dut.cards.cards:
        if card.HasField("resistor"):
            a, b = card.resistor.nets
            edges[a].append(b)
            edges[b].append(a)
        elif card.HasField("device"):
            pins.extend(card.device.nets)
    labels: dict[str, str] = {}
    for i, pin in enumerate(pins):
        if pin in labels:
            assert i >= len(dut.ports), f"shorted port {pin}"
            continue
        pending = [pin]
        while pending:
            node = pending.pop()
            if node not in labels:
                labels[node] = str(i)
                pending.extend(edges[node])
    return labels


def _read(
    report: Path, stage: Path, compiled: Path
) -> tuple[SpecReport, StageSimulations, int]:
    spec = SpecReport()
    text_format.Parse(report.read_text(), spec)
    assert spec.netlist == SpecReport.EXTRACTED and spec.HasField("lvs")
    assert not spec.errors, list(spec.errors)[:3]
    assert spec.measurements and spec.expectations

    plan = StageSimulations.FromString(stage.read_bytes())
    index = Compiled.FromString(compiled.read_bytes())
    assert plan.simulations
    for call, entry in zip(plan.simulations, index.simulations, strict=True):
        assert entry.seed == call.condition.sample, call.invocation
        # The DUT was rewritten before planning. Restrict this experiment
        # to stimuli and observations at the boundary, as in experiment.rs.
        s = call.simulation
        assert not (
            s.probes or s.readings or s.saves or s.meters or s.kept or s.broken
        ), call.invocation

    # The generated top's name depends on the wiring. Discard that name
    # and specific tap positions. Compare connectivity, order and parameters
    # of the extracted devices, along with all simulation inputs.
    deck = None
    count = 0
    for fixture in plan.fixtures:
        circuit = fixture.testbench
        (top,) = [m for m in circuit.modules if m.name == circuit.top]
        assert top.name.startswith("testbench_") and top.HasField("netlist")
        top.name = circuit.top = "testbench"
        (dut,) = [m for m in circuit.modules if m.HasField("cards")]
        assert dut.name == spec.module
        if deck is None:
            deck = dut.cards.SerializeToString(deterministic=True)
            count = len(dut.cards.cards)
        else:
            assert dut.cards.SerializeToString(deterministic=True) == deck
        devices = [c for c in dut.cards.cards if c.HasField("device")]
        components = _components(dut)
        for card in devices:
            card.device.nets[:] = [components[n] for n in card.device.nets]
        del dut.cards.cards[:]
        dut.cards.cards.extend(devices)
    assert deck
    return spec, plan, count


def _scale(m: Measurement) -> float:
    # A regression screen for the named examples. Use the reference value
    # and finite limits in the reading's own unit, even on a failed check.
    limit = m.limit
    if limit.HasField("between"):
        bounds = [limit.between.low, limit.between.high]
    elif limit.HasField("at_least"):
        bounds = [limit.at_least]
    else:
        assert limit.HasField("at_most")
        bounds = [limit.at_most]
    return max(abs(v) for v in [m.value, *bounds] if math.isfinite(v))


def compare(files: list[Path], tests: list[str]) -> None:
    full, original, before = _read(*files[:3])
    trial, reduced, after = _read(*files[3:])
    assert original == reduced, "the two pools planned different simulations"
    assert 0 < after < before, (before, after)
    assert {m.test for m in full.measurements} == set(tests)
    (note,) = [s for s in trial.resting if s.startswith("RC sizing experiment ")]
    trial.resting.remove(note)
    print(full.block, full.pdk, note)
    print(len(original.simulations), "simulations per side")
    changes: list[str] = []
    errors: dict[tuple[str, str, str], list[float]] = defaultdict(list)
    for a, b in zip(full.measurements, trial.measurements, strict=True):
        key = (a.test, a.label, a.unit)
        assert key == (b.test, b.label, b.unit)
        assert a.condition == b.condition and a.group == b.group, key
        assert a.quantity == b.quantity and a.typed_unit == b.typed_unit, key
        assert a.limit == b.limit, f"expected fixed limits for {key}"
        assert math.isfinite(a.value) and math.isfinite(b.value), key
        delta = abs(a.value - b.value)
        errors[key].append(delta)
        if a.passed != b.passed or delta > 0.01 * _scale(a):
            changes.append(
                f"{key} {a.value} -> {b.value}, passed {a.passed} -> {b.passed}, {a.condition}"
            )
    for (test, label, unit), values in sorted(errors.items()):
        print(
            test, label, len(values), "max absolute change", f"{max(values):.7g}", unit
        )
    print(
        len(full.measurements),
        "checks,",
        sum(not a.passed for a in full.measurements),
        "reference failures,",
        len(changes),
        "disagreements or large changes",
    )
    assert not changes, changes[:5]

    # The worst condition can move. Compare counts and verdicts separately
    # from the two sets of values, then compare all remaining metadata.
    for a_summary, b_summary in zip(full.expectations, trial.expectations, strict=True):
        a_summary.ClearField("worst")
        b_summary.ClearField("worst")
    full.ClearField("measurements")
    trial.ClearField("measurements")
    assert full == trial, "different summary, corner coverage, estimates or provenance"


def _path(name: str) -> Path:
    files = runfiles.Create()
    path = files.Rlocation(name) if files else None
    if not path:
        raise FileNotFoundError(name)
    return Path(path)


if __name__ == "__main__":
    compare([_path(name) for name in sys.argv[1:7]], sys.argv[7:])
