"""The symmetry check's gate (proposals/layout_in_rust.md, step 16h): holds
`signoff_symmetry`'s comparison of the pairs and of the matched groups
(gate.rs, run as a process) to mirror.py's `compare`, `symmetric` and
`compare_groups`, at the readings' calibration, on every block's readings
and circuit: every name, count, unit and order the same, each figure that
is exact the same bits (a capacitance, the calibration's figures, a
group's limit), each solved figure (a resistance, a drop, a share) within
the tolerance of the largest of its unit (16h-2's, 1e-7), and the same
mismatches and shortfalls; and states each comparison's least margin, the
one nearest its limit as a fraction of the limit, of every comparison and
of those of solved figures, and every one within the tolerance of its
limit, the sum of its solved figures' tolerances, which a solver's
rounding could decide (Decided 8).
A tool run by hand, whose comparison of the lines gate_test.py tests; its
invocation, from the repository's root:

    bazel build --remote_download_outputs=all \\
        $(bazel query 'attr(name, "_symmetry_report$", //...)')
    bazel aquery --output=jsonproto \\
        'mnemonic("LedareSymmetryReport", //...)' > /tmp/symmetry_actions.json
    bazel run //ledare/signoff/symmetry:gate -- \\
        --actions=/tmp/symmetry_actions.json \\
        --execroot=$(bazel info execution_root)

The readings must be built at the commit gated, as the build of the reports
does, with their outputs downloaded, which a report's action reads."""

from __future__ import annotations

import argparse
import json
import math
import re
import struct
import subprocess
import sys
import time
from collections.abc import Sequence
from dataclasses import dataclass, field
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import eda
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.symmetry import mirror, symmetry_readings
from ledare.signoff.symmetry.symmetry_readings_pb2 import SymmetryReadings

# A solved value's tolerance, of the largest of its unit (16h-2's).
TOLERANCE = 1e-7

# The pairs' units whose figures are solved, a network's resistances; a
# capacitance is exact (parasitics.py's sums).
SOLVED_PAIRS = {"ohm"}

# The member comparisons' units, as gate.rs writes them (hex), whose values
# are solved, a drop's potentials and a passive's share of its voltage;
# a coupling's capacitances are exact, and so is every limit, of the
# calibration's spreads and the members' units.
SOLVED_GROUPS = {"56", "-"}


@dataclass(frozen=True)
class Block:
    """A symmetry report's inputs, as its action names them."""

    circuit: Path
    pdk: str
    readings: Path


@dataclass
class Margin:
    """The comparisons' least margin and those within the tolerance of their
    limits."""

    least: float = math.inf
    nearest: str = ""
    solved: float = math.inf
    nearest_solved: str = ""
    near: list[str] = field(default_factory=list)

    def add(
        self, name: str, gap: float, limit: float, solved: bool, tolerance: float
    ) -> None:
        """A comparison `gap` from its `limit`, `solved` where a figure of it
        is solved, `tolerance` the sum of its solved figures' tolerances,
        which is 0 where every figure is exact, or where the solved are all
        0."""
        fraction = gap / limit if limit else math.inf
        if fraction < self.least:
            self.least, self.nearest = fraction, name
        if solved and fraction < self.solved:
            self.solved, self.nearest_solved = fraction, name
        if solved and gap <= tolerance:
            self.near.append(name)


@dataclass
class Tally:
    """What the gate found over the blocks."""

    alike: int = 0
    differ: list[str] = field(default_factory=list)
    symmetric: int = 0
    comparisons: int = 0
    mismatched: int = 0
    python: float = 0.0
    rust: float = 0.0
    pairs: Margin = field(default_factory=Margin)
    groups: Margin = field(default_factory=Margin)
    group_count: int = 0
    member_comparisons: int = 0
    shortfalls: int = 0
    worst: dict[str, float] = field(default_factory=dict)


def blocks(actions: Path, execroot: Path) -> list[Block]:
    """Each symmetry report's inputs, of the actions that `bazel aquery
    --output=jsonproto` wrote, in their order."""
    found: list[Block] = []
    for action in json.loads(actions.read_text()).get("actions", []):
        words = " ".join(action.get("arguments", []))
        named = dict(re.findall(r"--(circuit|pdk|readings)=([^\s'\"]+)", words))
        if {"circuit", "pdk", "readings"} <= named.keys():
            found.append(
                Block(
                    execroot / named["circuit"],
                    named["pdk"],
                    execroot / named["readings"],
                )
            )
    return found


def bits(value: float) -> str:
    return struct.pack(">d", value).hex()


def within(p: float, r: float, tolerance: float) -> bool:
    """Whether a solved figure, Python's `p` and Rust's `r`, of other bits,
    is alike: both NaN, or apart by no more than `tolerance`, which a NaN
    of one alone never is."""
    if math.isnan(p) and math.isnan(r):
        return True
    return abs(p - r) <= tolerance


def unbits(text: str) -> float:
    value: float = struct.unpack(">d", bytes.fromhex(text))[0]
    return value


def hexed(text: str) -> str:
    return text.encode().hex() or "-"


def unhexed(text: str) -> str:
    return "" if text == "-" else bytes.fromhex(text).decode()


def raised(error: BaseException) -> str:
    """An error's class as a traceback names it."""
    kind = type(error)
    if kind.__module__ == "builtins":
        return kind.__qualname__
    return f"{kind.__module__}.{kind.__qualname__}"


def python_lines(block: Block, cells: dict[str, str]) -> tuple[list[str], float]:
    """mirror.py's answers, as gate.rs writes its own, and their time."""
    readings = SymmetryReadings.FromString(block.readings.read_bytes())
    package = circuit_pb2.Package.FromString(block.circuit.read_bytes())
    spice = symmetry_readings.SymmetryReadings(readings).spice
    lines: list[str] = []
    try:
        lines.append(f"SYMMETRIC {str(mirror.symmetric(package)).lower()}")
    except Exception as error:  # noqa: BLE001 - every error is an answer
        lines.append(f"SYMMETRIC ERR {raised(error)} {hexed(str(error))}")
    start = time.perf_counter()
    try:
        found = mirror.compare(spice, package, cells)
    except Exception as error:  # noqa: BLE001 - every error is an answer
        lines.append(f"ERR {raised(error)} {hexed(str(error))}")
        return lines, time.perf_counter() - start
    spent = time.perf_counter() - start
    lines.append(f"COUNT {found.compared}")
    lines.append("UNMIRRORED " + " ".join(hexed(n) for n in found.unmirrored))
    for c in found.comparisons:
        lines.append(
            f"C {hexed(c.quantity)} {hexed(c.mirror)} {c.unit} "
            f"{bits(c.value)} {bits(c.mirror_value)} {bits(c.limit)}"
        )
    for m in found.mismatches:
        lines.append(
            f"M {hexed(m.quantity)} {hexed(m.mirror)} {m.unit} "
            f"{bits(m.value)} {bits(m.mirror_value)}"
        )
    return lines, spent


def figure(value: float) -> str:
    return "~" + bits(value)


def python_groups(block: Block, cells: dict[str, str]) -> list[str]:
    """mirror.py's `compare_groups`, at the readings' calibration, as the
    report reads it, in gate.rs's lines."""
    readings = symmetry_readings.SymmetryReadings.read(block.readings)
    package = circuit_pb2.Package.FromString(block.circuit.read_bytes())
    lines: list[str] = []
    try:
        found = mirror.compare_groups(
            readings.spice,
            package,
            cells,
            readings.operating,
            without=readings.without,
            units=readings.units,
        )
    except Exception as error:  # noqa: BLE001 - every error is an answer
        return [f"ERR {raised(error)} {hexed(str(error))}"]
    for group in found:
        lines.append(
            f"G {hexed(group.group)} {hexed(group.level)} {hexed(group.not_checked)}"
        )
        for rule in group.rules:
            lines.append(
                f"R {hexed(rule.rule)} {hexed(rule.not_checked)} {rule.covered} "
                f"{figure(rule.finger_current)} {figure(rule.unit_sigma)} "
                f"{figure(rule.unit_spread)} {hexed(rule.resting)} "
                f"{str(rule.passive).lower()}"
            )
            for c in rule.comparisons:
                lines.append(
                    f"MC {hexed(c.net)} {hexed(c.member)} {hexed(c.other)} "
                    f"{hexed(c.unit)} {figure(c.value)} {figure(c.other_value)} "
                    f"{figure(c.limit)}"
                )
    return lines


def groups_alike(expected: Sequence[str], got: Sequence[str], tally: Tally) -> str:
    """Why `got`, Rust's lines of the groups, aren't `expected`, Python's;
    "" where they are alike: each token the same but a figure's, within
    the tolerance of the largest of its unit's comparisons' figures where
    it is solved, a member's value of the drops or a share, and the same
    bits where it is exact, a rule's figures, a coupling's values and every
    limit; and each comparison's verdict the same."""
    if len(expected) != len(got):
        return f"{len(expected)} group lines, Rust {len(got)}"
    scale: dict[str, float] = {}
    for line in expected:
        words = line.split(" ")
        if words[0] == "MC":
            for word in words[5:7]:
                scale[words[4]] = max(scale.get(words[4], 0.0), abs(unbits(word[1:])))
    for a, b in zip(expected, got, strict=True):
        if a == b:
            continue
        wa, wb = a.split(" "), b.split(" ")
        if len(wa) != len(wb):
            return f"Python {a[:200]}; Rust {b[:200]}"
        for at, (x, y) in enumerate(zip(wa, wb, strict=True)):
            if x == y:
                continue
            if not (x.startswith("~") and y.startswith("~")):
                return f"Python {a[:200]}; Rust {b[:200]}"
            p, r = unbits(x[1:]), unbits(y[1:])
            # A member's value of a solved unit, not its limit (the last);
            # any other figure is exact, and its bits differ.
            solved = wa[0] == "MC" and wa[4] in SOLVED_GROUPS and at < len(wa) - 1
            if not solved:
                return f"an exact figure differs, Python {p!r}, Rust {r!r}: {a[:120]}"
            unit = scale.get(wa[4], 0.0)
            if not within(p, r, TOLERANCE * unit):
                return f"Python {p!r}, Rust {r!r}, the largest {unit!r}: {a[:120]}"
            if unit and not math.isnan(p):
                key = "group " + (unhexed(wa[4]) or "share")
                tally.worst[key] = max(tally.worst.get(key, 0.0), abs(p - r) / unit)
        if wa[0] == "MC":
            short = [
                abs(unbits(w[5][1:]) - unbits(w[6][1:])) > unbits(w[7][1:])
                for w in (wa, wb)
            ]
            if short[0] != short[1]:
                return f"a verdict differs: {a[:120]}"
    return ""


def group_margins(name: str, expected: Sequence[str], tally: Tally) -> None:
    """The member comparisons' margins, and their shortfalls."""
    scale: dict[str, float] = {}
    rows = [line.split(" ") for line in expected if line.startswith("MC ")]
    for words in rows:
        for word in words[5:7]:
            scale[words[4]] = max(scale.get(words[4], 0.0), abs(unbits(word[1:])))
    for words in rows:
        value, other, limit = (unbits(w[1:]) for w in words[5:8])
        tally.member_comparisons += 1
        tally.shortfalls += abs(value - other) > limit
        quantity = (
            f"{name}: {unhexed(words[2])} against {unhexed(words[3])} on "
            f"{unhexed(words[1]) or 'their ends'} ({unhexed(words[4]) or 'share'}), "
            f"{abs(value - other)!r} against {limit!r}"
        )
        # Two solved values, each within its tolerance, and an exact limit.
        solved = words[4] in SOLVED_GROUPS
        tally.groups.add(
            quantity,
            abs(abs(value - other) - limit),
            limit,
            solved,
            2 * TOLERANCE * scale[words[4]] if solved else 0.0,
        )
    tally.group_count += sum(line.startswith("G ") for line in expected)


def rust_lines(
    program: str, block: Block, cells: dict[str, str], mode: str = "compare"
) -> tuple[list[str], float]:
    """gate.rs's answers, and their time, its process's start among it."""
    start = time.perf_counter()
    done = subprocess.run(
        [
            program,
            mode,
            str(block.readings),
            str(block.circuit),
            *(f"{k}={v}" for k, v in cells.items()),
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    return done.stdout.splitlines(), time.perf_counter() - start


def largest(lines: Sequence[str]) -> dict[str, float]:
    """The largest magnitude of each unit's values among `lines`'
    comparisons and mismatches."""
    found: dict[str, float] = {}
    for line in lines:
        words = line.split(" ")
        if words[0] in ("C", "M"):
            for word in words[4:6]:
                found[words[3]] = max(found.get(words[3], 0.0), abs(unbits(word)))
    return found


def alike(expected: Sequence[str], got: Sequence[str], tally: Tally) -> str:
    """Why `got`, Rust's lines, aren't `expected`, Python's; "" where they
    are alike: the same lines but each value within the tolerance of the
    largest of its unit."""
    if len(expected) != len(got):
        return f"{len(expected)} lines, Rust {len(got)}"
    scale = largest(expected)
    for a, b in zip(expected, got, strict=True):
        if a == b:
            continue
        wa, wb = a.split(" "), b.split(" ")
        if wa[0] not in ("C", "M") or wa[:4] != wb[:4] or len(wa) != len(wb):
            return f"Python {a[:200]}; Rust {b[:200]}"
        for x, y in zip(wa[4:], wb[4:], strict=True):
            if x == y:
                continue
            p, r = unbits(x), unbits(y)
            if wa[3] not in SOLVED_PAIRS:
                return f"an exact figure differs, Python {p!r}, Rust {r!r}: {a[:120]}"
            unit = scale.get(wa[3], 0.0)
            if not within(p, r, TOLERANCE * unit):
                return f"{wa[3]}: Python {p!r}, Rust {r!r}, the largest {unit!r}"
            if unit and not math.isnan(p):
                tally.worst[wa[3]] = max(tally.worst.get(wa[3], 0.0), abs(p - r) / unit)
    return ""


def margins(name: str, expected: Sequence[str], tally: Tally) -> None:
    """The least margin of `expected`'s comparisons of the pairs, and those
    within the tolerance of their limits: of a resistance, its two values'
    and its limit's, which is the relative tolerance of the larger."""
    scale = largest(expected)
    for line in expected:
        words = line.split(" ")
        if words[0] != "C":
            continue
        value, other, limit = (unbits(w) for w in words[4:7])
        quantity = (
            f"{name}: {unhexed(words[1])} ({words[3]}), "
            f"{abs(value - other)!r} against {limit!r}"
        )
        solved = words[3] in SOLVED_PAIRS
        _, relative = mirror.RESISTANCE_TOLERANCE
        tally.pairs.add(
            quantity,
            abs(abs(value - other) - limit),
            limit,
            solved,
            (2 + relative) * TOLERANCE * scale.get(words[3], 0.0) if solved else 0.0,
        )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--actions", type=Path, required=True)
    parser.add_argument("--execroot", type=Path, required=True)
    parser.add_argument("--rust", default="")
    args = parser.parse_args(argv)
    program = args.rust
    if not program:
        files = runfiles.Create()
        assert files is not None, "the gate runs with its runfiles"
        located = files.Rlocation("_main/ledare/signoff/symmetry/gate_rust")
        assert located is not None, "the gate's Rust side is in its runfiles"
        program = located
    tally = Tally()
    found = blocks(args.actions, args.execroot)
    for block in found:
        cells = eda.extracted_cells(pdk_lib.load(block.pdk))
        expected, python = python_lines(block, cells)
        got, rust = rust_lines(program, block, cells)
        tally.python += python
        tally.rust += rust
        tally.symmetric += "SYMMETRIC true" in expected
        tally.comparisons += sum(line.startswith("C ") for line in expected)
        tally.mismatched += any(line.startswith("M ") for line in expected)
        margins(block.readings.name, expected, tally)
        why = alike(expected, got, tally)
        grouped = python_groups(block, cells)
        group_margins(block.readings.name, grouped, tally)
        rust_grouped, _ = rust_lines(program, block, cells, "groups")
        why = why or groups_alike(grouped, rust_grouped, tally)
        if why:
            tally.differ.append(f"{block.readings.name}: {why}")
        else:
            tally.alike += 1
    print(
        f"{len(found)} readings: {tally.alike} alike, {len(tally.differ)} differ; "
        f"{tally.symmetric} symmetric, {tally.comparisons} comparisons, "
        f"{tally.mismatched} with mismatches"
    )
    for why in tally.differ:
        print("  differ:", why)
    print(
        f"{tally.group_count} matched groups, {tally.member_comparisons} member "
        f"comparisons, {tally.shortfalls} shortfalls"
    )
    print(f"worst, of the largest of a unit: {tally.worst}")
    for label, margin in (("pairs", tally.pairs), ("groups", tally.groups)):
        print(
            f"{label}' least margin: {margin.least:.3g} of its limit, {margin.nearest}"
        )
        print(
            f"{label}' least margin of solved figures: {margin.solved:.3g} of its "
            f"limit, {margin.nearest_solved}"
        )
        print(
            f"{label} within the tolerance of their limits: {len(margin.near)}",
            margin.near[:20],
        )
    print(
        f"compare: Python {tally.python:.2f} s, Rust {tally.rust:.2f} s "
        "(its processes' starts among it)"
    )
    return 1 if tally.differ else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
