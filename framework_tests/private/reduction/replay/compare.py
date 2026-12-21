# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compare two independent evaluations of the same single-stage spec."""

import math
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit.cards import number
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


def _comparable(index: Compiled) -> None:
    # ngspice packs members in content hash order. The hash of each deck
    # changes when its wiring changes. Normalize just the content names
    # and member slots, keeping the result suffixes and all seed numbers.
    keys: set[tuple[str, str]] = set()
    sessions: dict[tuple[str, str], str] = {}
    slots: dict[tuple[str, str], int] = {}
    owners: dict[int, str] = {}

    def member_name(i: int, name: str) -> str:
        if not name:
            return ""
        prefix, sep, suffix = name.partition("_")
        slot = prefix if sep and prefix.startswith("m") and prefix[1:].isdigit() else ""
        session = index.members[i].session
        assert slots.setdefault((session, slot), i) == i, "two members in one slot"
        assert owners.setdefault(i, slot) == slot, "one member in two slots"
        return suffix if slot else name

    for j, m in enumerate(index.members):
        assert m.key and m.session and (m.set, m.key) not in keys
        keys.add((m.set, m.key))
        m.key = ""
        m.session = sessions.setdefault((m.set, m.session), str(len(sessions)))
        for rec in m.records:
            # A stress read-back can describe the whole session. Compare
            # its name verbatim. It does not occupy a member slot.
            if not rec.shared:
                rec.record = member_name(j, rec.record)
    for entry in index.simulations:
        i = entry.member
        assert entry.seed in index.members[i].seeds
        out = entry.outputs
        out.analyses[:] = [member_name(i, a) for a in out.analyses]
        out.noise_totals[:] = [member_name(i, a) for a in out.noise_totals]
        out.capture = member_name(i, out.capture)
        out.devices = member_name(i, out.devices)
        out.shunt = member_name(i, out.shunt)


def _charge(dut: Module, components: dict[str, str]) -> dict[tuple[str, str], float]:
    buckets: dict[tuple[str, str], list[float]] = defaultdict(list)
    for card in dut.cards.cards:
        if card.HasField("capacitor"):
            i, j = sorted(components[n] for n in card.capacitor.nets)
            value = number(card.capacitor.value)
            assert math.isfinite(value) and value >= 0
            if i != j and value:
                buckets[i, j].append(value)
    return {key: math.fsum(values) for key, values in buckets.items()}


def terminals(dut: Module, components: dict[str, str]) -> None:
    """Replace the detailed wires by a canonical terminal partition in place."""
    devices = [c for c in dut.cards.cards if c.HasField("device")]
    for card in devices:
        card.device.nets[:] = [components[n] for n in card.device.nets]
    del dut.cards.cards[:]
    dut.cards.cards.extend(devices)


def inputs(
    stage: Path, compiled: Path, *, parent: bool = False, verified: bool = False
) -> tuple[StageSimulations, Compiled]:
    plan = StageSimulations.FromString(stage.read_bytes())
    index = Compiled.FromString(compiled.read_bytes())
    assert plan.simulations
    _comparable(index)
    for call, entry in zip(plan.simulations, index.simulations, strict=True):
        assert entry.seed == call.condition.sample, call.invocation
        # A mixed parent can probe its own nodes. A flat DUT can also
        # have probes and breaks if we checked the actual physical taps.
        s = call.simulation
        if not verified:
            for probe in s.probes:
                assert parent and probe.startswith("DUT/") and probe.count("/") == 1, (
                    call.invocation,
                    probe,
                )
            assert not s.broken, call.invocation
        assert not (s.readings or s.saves or s.meters or s.kept), call.invocation

    return plan, index


def _plan(
    stage: Path, compiled: Path, *, verified: bool
) -> tuple[StageSimulations, Compiled, str, int, dict[tuple[str, str], float]]:
    plan, index = inputs(stage, compiled, verified=verified)

    # Compare every device's connectivity and parameters. Allow only the
    # generated top name and detailed wiring to differ.
    deck = None
    count = 0
    name = ""
    charge: dict[tuple[str, str], float] = {}
    for fixture in plan.fixtures:
        circuit = fixture.testbench
        (top,) = [m for m in circuit.modules if m.name == circuit.top]
        assert top.name.startswith("testbench_") and top.HasField("netlist")
        top.name = circuit.top = "testbench"
        (dut,) = [m for m in circuit.modules if m.HasField("cards")]
        components = _components(dut)
        if deck is None:
            name = dut.name
            deck = dut.cards.SerializeToString(deterministic=True)
            count = len(dut.cards.cards)
            charge = _charge(dut, components)
        else:
            assert (
                name == dut.name
                and dut.cards.SerializeToString(deterministic=True) == deck
            )
        terminals(dut, components)
    assert deck
    return plan, index, name, count, charge


def preflight(files: list[Path], verifier: Path | None = None) -> str:
    if verifier is not None:
        subprocess.run(
            [verifier, "--verify-observations", files[0], files[2]], check=True
        )
    original, index, module, before, caps = _plan(
        files[0], files[1], verified=verifier is not None
    )
    reduced, trial, name, after, other = _plan(
        files[2], files[3], verified=verifier is not None
    )
    assert original == reduced and name == module, (
        "the two pools planned different simulations"
    )
    assert index == trial, (
        "different compiled seeds, outputs, bindings, estimates or sessions"
    )
    assert caps.keys() == other.keys()
    for pair, value in caps.items():
        assert math.isclose(value, other[pair], rel_tol=1e-10), pair
    assert 0 < after < before, (before, after)
    print(len(original.simulations), "simulations per side")
    return module


def _report(path: Path, module: str) -> SpecReport:
    spec = SpecReport()
    text_format.Parse(path.read_text(), spec)
    assert spec.netlist == SpecReport.EXTRACTED and spec.HasField("lvs")
    assert spec.module == module
    assert not spec.errors, list(spec.errors)[:3]
    assert spec.measurements and spec.expectations
    return spec


def _bounds(m: Measurement) -> tuple[float, float]:
    q = m.limit
    if q.HasField("between"):
        return q.between.low, q.between.high
    if q.HasField("at_least"):
        return q.at_least, math.inf
    assert q.HasField("at_most")
    return -math.inf, q.at_most


def _large(a: float, b: float, scale: float = 0.0) -> bool:
    assert math.isfinite(a) and math.isfinite(b), (a, b)
    return abs(a - b) > 0.01 * max(abs(a), scale)


def _members(a: Measurement, b: Measurement) -> bool:
    # Check every reported value, including non-worst collection entries
    # and point estimates behind confidence limits. Remove only compared
    # fields and the identities of extrema, which may change at near ties.
    # An intermediate reduction can have different units, so use its own
    # magnitude as the scale.
    assert a.limit.WhichOneof("kind") == b.limit.WhichOneof("kind")
    lo, hi = _bounds(a)
    x, y = _bounds(b)
    scale = max(abs(z) for z in (a.value, lo, hi) if math.isfinite(z))
    large = a.passed != b.passed or _large(a.value, b.value, scale)
    for p, q in [(lo, x), (hi, y)]:
        if p != q:
            large |= _large(p, q, scale)
    if a.HasField("sampled"):
        assert b.HasField("sampled")
        large |= _large(a.sampled.estimate, b.sampled.estimate, scale)
    for u, v in zip(a.every.members, b.every.members, strict=True):
        large |= _large(u.value, v.value, scale)
        large |= (lo <= u.value <= hi) != (x <= v.value <= y)
        if u.HasField("estimate"):
            assert v.HasField("estimate")
            large |= _large(u.estimate, v.estimate, scale)
    for c, d in zip(a.group.reductions, b.group.reductions, strict=True):
        large |= _large(c.value, d.value)
        for e, f in zip(c.members, d.members, strict=True):
            large |= _large(e.value, f.value)
    for m in (a, b):
        for field in ("value", "limit", "passed", "margin", "relative_margin"):
            m.ClearField(field)
        if m.HasField("sampled"):
            m.sampled.ClearField("estimate")
        if m.HasField("every"):
            assert len(m.every.members) == m.every.count
            m.every.ClearField("key")
            for item in m.every.members:
                item.ClearField("value")
                if item.HasField("estimate"):
                    item.estimate = 0.0
        if m.HasField("collection_reduction"):
            for field in ("greatest", "least"):
                m.collection_reduction.ClearField(field)
        for group in m.group.reductions:
            for field in ("value", "greatest", "least"):
                group.ClearField(field)
            for cell in group.members:
                cell.ClearField("value")
                if cell.HasField("collection"):
                    for field in ("greatest", "least"):
                        cell.collection.ClearField(field)
    assert a == b, (a.test, a.label, "measurement metadata or coverage changed")
    return large


def compare(files: list[Path], tests: list[str], verifier: Path | None = None) -> None:
    module = preflight([files[1], files[2], files[4], files[5]], verifier)
    full, trial = _report(files[0], module), _report(files[3], module)
    (note,) = [s for s in trial.resting if s.startswith("RC sizing experiment ")]
    trial.resting.remove(note)
    print(full.block, full.pdk, note)
    compare_readings(full, trial, tests)


def compare_readings(full: SpecReport, trial: SpecReport, tests: list[str]) -> None:
    assert not full.errors and not trial.errors, (full.errors[:3], trial.errors[:3])
    assert full.measurements and full.expectations
    assert {m.test for m in full.measurements} == set(tests)
    changes: list[str] = []
    errors: dict[tuple[str, str, str], list[float]] = defaultdict(list)
    failures = sum(not m.passed for m in full.measurements)
    for a, b in zip(full.measurements, trial.measurements, strict=True):
        key = (a.test, a.label, a.unit)
        errors[key].append(abs(a.value - b.value))
        old, new, passed, verdict = a.value, b.value, a.passed, b.passed
        if _members(a, b):
            changes.append(
                f"{key} {old} -> {new}, passed {passed} -> {verdict}, {a.condition}"
            )
    for (test, label, unit), values in sorted(errors.items()):
        print(
            test, label, len(values), "max absolute change", f"{max(values):.7g}", unit
        )
    print(
        len(full.measurements),
        "checks,",
        failures,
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
    verifier_path = None
    if sys.argv[1] == "--observations":
        verifier_path = _path(sys.argv[2])
        del sys.argv[1:3]
    if sys.argv[1] == "--preflight":
        preflight([_path(name) for name in sys.argv[2:]], verifier_path)
    else:
        compare([_path(name) for name in sys.argv[1:7]], sys.argv[7:], verifier_path)
