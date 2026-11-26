"""The drawing program (`draw`) against stick_layout.py's `draw` step on the
build's own command lines (draw_compare.py): every `draw` step that an
aquery or an execution log holds, a block's own layout's of a diagram or a
script, with children's cells and subcells, and, from an execution log, a
subcell's own drawing, which a level's action runs at execution and no
aquery holds. Each is run by both in the execution root, where the build
wrote its inputs, twice: what each reads (`--read`), and the drawing's
state once each has placed the rows (`--placed`), field by field, each
refused alike counted apart from those placed alike; one whose inputs
aren't there is counted, not run, and one whose rows the program doesn't
place yet, rows of cells, is counted apart, where its declarations hold a
row of cells, and is apart where they hold none.

    bazel aquery --output=jsonproto 'mnemonic("LedareLayout", deps(//blocks/...))' \\
        > /tmp/actions.json
    bazel build --execution_log_json_file=/tmp/log.json //blocks/<block>:<layout>
    bazel run //ledare/layout/draw:draw_comparison -- \\
        --execroot="$(bazel info execution_root)" \\
        --aquery=/tmp/actions.json --execution-log=/tmp/log.json

A level's actions are logged only where they run, so build what holds
subcells after a change to its sources, or with the disk cache off. It
prints each command line that the two read or refuse apart, and their
counts, and exits 1 where any is."""

from __future__ import annotations

import argparse
import json
import os
import sys
import tempfile
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.draw import draw_compare
from ledare.layout.rows.declarations_pb2 import Declarations

# The flags whose values are files that a run reads, which must be there.
_READ = (
    "--declarations",
    "--statements",
    "--rows",
    "--parameters",
    "--parameters-text",
    "--descriptors",
    "--circuit-in",
    "--pdk-descriptor",
    "--part",
)


def _steps(arguments: list[str]) -> list[str] | None:
    """The `draw` step's command line of a program's `arguments`, from the
    step on, where they run stick_layout's."""
    for at, word in enumerate(arguments):
        if word == "draw" and any("stick_layout" in w for w in arguments[:at]):
            return arguments[at:]
    return None


def from_aquery(path: Path) -> list[list[str]]:
    """The `draw` steps of an aquery's actions, `--output=jsonproto`."""
    actions = json.loads(path.read_text()).get("actions", [])
    found = (_steps(action.get("arguments", [])) for action in actions)
    return [line for line in found if line is not None]


def from_log(path: Path) -> list[list[str]]:
    """The `draw` steps of an execution log's spawns,
    `--execution_log_json_file`: a stream of JSON objects."""
    decoder = json.JSONDecoder()
    text = path.read_text()
    found: list[list[str]] = []
    at = 0
    while True:
        while at < len(text) and text[at].isspace():
            at += 1
        if at == len(text):
            return found
        spawn, at = decoder.raw_decode(text, at)
        line = _steps(spawn.get("commandArgs", []))
        if line is not None:
            found.append(line)


def _given(line: list[str]) -> bool:
    """Whether the files that `line` reads are there."""
    paths = [w.split("=", 1)[1] for w in line if w.split("=", 1)[0] in _READ]
    paths += [
        w.split("=", 1)[1].split("|", 1)[-1]
        for w in line
        if w.startswith(("--child-cells=", "--callee="))
    ]
    return all(Path(p).exists() for p in paths)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="draw_comparison")
    parser.add_argument("--execroot", required=True)
    parser.add_argument("--aquery", type=Path)
    parser.add_argument("--execution-log", type=Path)
    args = parser.parse_args(argv)
    found = runfiles.Create()
    assert found is not None
    program = found.Rlocation(os.environ["DRAW"])
    assert program is not None
    lines = (from_aquery(args.aquery) if args.aquery else []) + (
        from_log(args.execution_log) if args.execution_log else []
    )
    # Each command line once, as an aquery of two configurations and a log
    # of an action run twice give one more than once.
    unique = list({json.dumps(line): line for line in lines}.values())
    os.chdir(args.execroot)
    counts = {
        "read alike": 0,
        "read apart": 0,
        "placed alike": 0,
        "refused alike": 0,
        "placed apart": 0,
        "not placed yet": 0,
        "not given": 0,
    }
    with tempfile.TemporaryDirectory() as work:
        for line in unique:
            if not _given(line):
                counts["not given"] += 1
                continue
            words = [os.fsencode(word) for word in line]
            expected = draw_compare.python(words)
            outcome = draw_compare.rust(program, words, Path(work))
            _count(counts, "read", line, draw_compare.differences(expected, outcome))
            outcome = draw_compare.rust_placed(program, words, Path(work))
            if draw_compare.not_yet(outcome):
                if _cells_declared(line):
                    counts["not placed yet"] += 1
                else:
                    _count(counts, "placed", line, ["not yet, of no row of cells"])
                continue
            expected = draw_compare.python_placed(words)
            apart = draw_compare.differences(expected, outcome)
            if not apart and expected.placed is None:
                counts["refused alike"] += 1
                continue
            _count(counts, "placed", line, apart)
    print(counts)
    return 1 if counts["read apart"] or counts["placed apart"] else 0


def _cells_declared(line: list[str]) -> bool:
    """Whether the declarations that `line` reads declare a row of cells,
    as the program's refusal of what it doesn't place yet says."""
    given = next(w.split("=", 1)[1] for w in line if w.startswith("--declarations="))
    declared = Declarations.FromString(Path(given).read_bytes())
    return any(
        row.WhichOneof("row") == "instances"
        for frame in declared.frames
        for row in frame.rows
    )


def _count(
    counts: dict[str, int], what: str, line: list[str], apart: list[str]
) -> None:
    """`line`'s comparison of `what`, alike or `apart`, counted, and printed
    where apart."""
    if apart:
        counts[f"{what} apart"] += 1
        print("APART", what, " ".join(line), *apart, sep="\n  ")
    else:
        counts[f"{what} alike"] += 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
