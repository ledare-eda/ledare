# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compare the two splices, plans, compiled indices and complete reports."""

import math
import re
import sys
from pathlib import Path

from google.protobuf import text_format

from framework_tests.private.reduction.replay import compare
from ledare.circuit.circuit_pb2 import Module
from ledare.sim.compile.compile_pb2 import Fixture
from ledare.spec.dut.dut_pb2 import BlockUnderTest
from ledare.spec.spec_report_pb2 import ChildForm, SpecReport


def _remove_notes(report: SpecReport, fields: set[str]) -> dict[str, str]:
    assert report.netlist == SpecReport.SCHEMATIC and not report.HasField("lvs")
    modules: dict[str, str] = {}
    for entry in report.child_forms:
        if entry.field not in fields:
            continue
        assert entry.form == ChildForm.EXTRACTED and not entry.unplaced
        assert entry.lvs_cell and entry.lvs_gds_sha256 and entry.module
        (line,) = [t for t in entry.resting if t.startswith("RC sizing experiment ")]
        note = f"{entry.field}: {line}"
        print(note)
        entry.resting.remove(line)
        report.resting.remove(note)
        modules[entry.field] = entry.module
    assert modules.keys() == fields
    return modules


def _wiring(original: Module, reduced: Module, pins: set[str]) -> bool:
    # Each marked child must either shrink or remain byte-identical.
    assert original.HasField("cards") and reduced.HasField("cards")
    if original == reduced:
        print(original.name, "kept full")
        return False
    assert 0 < len(reduced.cards.cards) < len(original.cards.cards)
    a, b = compare._components(original), compare._components(reduced)
    assert pins <= a.keys() & b.keys(), "lost pin tap"
    assert all(a[n] == b[n] for n in pins), "moved pin tap to another wire"
    cap, other = compare._charge(original, a), compare._charge(reduced, b)
    assert cap.keys() == other.keys()
    for pair, value in cap.items():
        assert math.isclose(value, other[pair], rel_tol=1e-10), pair
    for module, components in [(original, a), (reduced, b)]:
        compare.terminals(module, components)
    assert original == reduced, original.name
    return True


def _fixture(
    f: Fixture, block: BlockUnderTest, names: set[str], canonical: str, *, bench: bool
) -> None:
    pkg = f.testbench
    parent = block.report.module
    assert parent and parent == block.dut.testbench.top
    if bench:
        (tb,) = [m for m in pkg.modules if m.name == pkg.top]
        assert re.fullmatch(r"testbench_[0-9a-f]{12}", tb.name)
        tb.name = pkg.top = "testbench"
        (dut,) = [i for i in tb.netlist.instances if i.name == "DUT"]
        assert dut.module == parent
        dut.module = canonical
        # The plan must use the exact spliced decks we check below.
        for name in names:
            (placed,) = [m for m in pkg.modules if m.name == name]
            (source,) = [m for m in block.dut.testbench.modules if m.name == name]
            assert placed == source
            placed.ClearField("cards")
    else:
        pkg.top = canonical
    (top,) = [m for m in pkg.modules if m.name == parent]
    assert top.HasField("netlist")
    top.name = canonical
    for annotation in f.annotated:
        if annotation.module == parent:
            annotation.module = canonical
    # The parent hash can sort before a sibling in one splice and after
    # it in the other. Compare the same canonical order on both sides.
    pkg.modules.sort(key=lambda m: m.name)
    f.annotated.sort(key=lambda a: a.module)


def preflight(files: list[Path], fields: set[str]) -> tuple[str, str]:
    blocks = [BlockUnderTest.FromString(p.read_bytes()) for p in (files[0], files[3])]
    ref, trial = blocks
    original, candidate = ref.report.module, trial.report.module
    selected = _remove_notes(trial.report, fields)
    names = set(selected.values())
    assert fields and all(
        c.field in fields for c in trial.report.child_forms if c.module in names
    ), "one child module requested in two forms"
    plan, index = compare.inputs(files[1], files[2], parent=True)
    other, compiled = compare.inputs(files[4], files[5], parent=True)
    assert index == compiled, (
        "different seeds, sessions, outputs, bindings or estimates"
    )
    for block, stage in [(ref, plan), (trial, other)]:
        for f in stage.fixtures:
            _fixture(f, block, names, original, bench=True)
        _fixture(block.dut, block, names, original, bench=False)
        block.report.module = original
    assert plan == other, "different parent simulations"
    changed = set()
    for name in sorted(names):
        (old,) = [m for m in ref.dut.testbench.modules if m.name == name]
        (new,) = [m for m in trial.dut.testbench.modules if m.name == name]
        pins = {
            w.node
            for annotation in ref.dut.annotated
            if annotation.module == name
            for pin in annotation.pins
            for p in pin.points
            for w in p.nodes
        }
        if _wiring(old, new, pins):
            changed.add(name)
    assert changed, "no selected child was reduced"
    assert ref == trial, "unexpected splice or annotation change"
    print(len(plan.simulations), "simulations per side, changed", sorted(changed))
    return original, candidate


def check(files: list[Path], tests: list[str], fields: set[str]) -> None:
    original, candidate = preflight(files[1:4] + files[5:8], fields)
    full, trial = SpecReport(), SpecReport()
    text_format.Parse(files[0].read_text(), full)
    text_format.Parse(files[4].read_text(), trial)
    assert full.module == original and trial.module == candidate
    _remove_notes(trial, fields)
    trial.module = original
    compare.compare_readings(full, trial, tests)


if __name__ == "__main__":
    selected = set(sys.argv[1].split(","))
    if sys.argv[2] == "--preflight":
        preflight([compare._path(p) for p in sys.argv[3:]], selected)
    else:
        check([compare._path(p) for p in sys.argv[2:10]], sys.argv[10:], selected)
