"""The symmetry check's gate (proposals/layout_in_rust.md, step 16h): holds
`signoff_symmetry`'s comparison of the pairs (gate.rs, run as a process) to
mirror.py's `compare` and `symmetric`, on every block's readings and
circuit: every name, count, unit and order the same, each value within the
tolerance of the largest of its unit (16h-2's, 1e-7), and the same
mismatches; and states the check's least margin, the comparison nearest its
limit as a fraction of the limit, and every comparison within the
tolerance of its limit, which a solver's rounding could decide (Decided 8).
A tool run by hand, with no test; its invocation, from the repository's
root:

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

# A value's tolerance, of the largest of its unit (16h-2's).
TOLERANCE = 1e-7


@dataclass(frozen=True)
class Block:
    """A symmetry report's inputs, as its action names them."""

    circuit: Path
    pdk: str
    readings: Path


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
    margin: float = math.inf
    nearest: str = ""
    near: list[str] = field(default_factory=list)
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


def rust_lines(
    program: str, block: Block, cells: dict[str, str]
) -> tuple[list[str], float]:
    """gate.rs's answers, and their time, its process's start among it."""
    start = time.perf_counter()
    done = subprocess.run(
        [
            program,
            "compare",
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
            p, r = unbits(x), unbits(y)
            unit = scale.get(wa[3], 0.0)
            if abs(p - r) > TOLERANCE * unit:
                return f"{wa[3]}: Python {p!r}, Rust {r!r}, the largest {unit!r}"
            if unit:
                tally.worst[wa[3]] = max(tally.worst.get(wa[3], 0.0), abs(p - r) / unit)
    return ""


def margins(name: str, expected: Sequence[str], tally: Tally) -> None:
    """The least margin of `expected`'s comparisons, and those within the
    tolerance of their limits."""
    scale = largest(expected)
    for line in expected:
        words = line.split(" ")
        if words[0] != "C":
            continue
        value, other, limit = (unbits(w) for w in words[4:7])
        gap = abs(abs(value - other) - limit)
        fraction = gap / limit if limit else math.inf
        quantity = f"{name}: {unhexed(words[1])} ({words[3]})"
        if fraction < tally.margin:
            tally.margin = fraction
            tally.nearest = f"{quantity}, {abs(value - other)!r} against {limit!r}"
        if gap <= TOLERANCE * scale.get(words[3], 0.0):
            tally.near.append(quantity)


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
    print(f"worst, of the largest of a unit: {tally.worst}")
    print(f"least margin: {tally.margin:.3g} of its limit, {tally.nearest}")
    print(f"within the tolerance of their limits: {len(tally.near)}", tally.near[:20])
    print(
        f"compare: Python {tally.python:.2f} s, Rust {tally.rust:.2f} s "
        "(its processes' starts among it)"
    )
    return 1 if tally.differ else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
