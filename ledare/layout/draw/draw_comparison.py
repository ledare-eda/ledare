"""The drawing program (`draw`) against stick_layout.py's `draw` step on the
build's own command lines (draw_compare.py): every `draw` step that an
aquery or an execution log holds, a block's own layout's of a diagram or a
script, with children's cells and subcells, and, from an execution log, a
subcell's own drawing, which a level's action runs at execution and no
aquery holds. Each is run by both in the execution root, where the build
wrote its inputs, three times: what each reads (`--read`); the drawing's
state once each has placed the rows (`--placed`), field by field; and,
where they placed alike, each request that each hands the lowering's
program, byte for byte, the program's lowering's program a stand-in that
replays the Python's runs, so that each solve runs once
(`draw_compare.rust_lowered`), with the requests and the decisions'
drawing requests counted. Each refused alike is counted apart from those
placed or lowered alike, and a lowering that the program doesn't draw
yet apart too; one whose inputs aren't there is counted, not run.

    bazel aquery --output=jsonproto 'mnemonic("LedareLayout", deps(//blocks/...))' \\
        > /tmp/actions.json
    bazel build --remote_download_outputs=all \\
        '--modify_execution_info=LedareSubcellsLevel.*=+no-remote-cache' \\
        --execution_log_json_file=/tmp/log.json --execution_log_sort=false \\
        //blocks/<block>:<layout>
    bazel run //ledare/layout/draw:draw_comparison -- \\
        --execroot="$(bazel info execution_root)" \\
        --aquery=/tmp/actions.json --execution-log=/tmp/log.json

A level's actions are logged where they run or the disk cache gives them,
not where the action cache holds them, so the build changes their
execution info, which runs them again; and the files that a command line
reads are in the execution root only where the build writes every output.
It prints each command line that the two read, place or lower apart, and
their counts, keeping the requests of a lowering apart in a directory of
their own that it names, and exits 1 where any is. Optimized, as the
build's tools are (`bazel run -c opt`), each solve takes the build's time."""

from __future__ import annotations

import argparse
import collections
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.draw import draw_compare
from ledare.layout.routing.lowering import lowering_pb2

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

# How near the text's end the decoder may fail within an object that the
# part ends within: a word cut short, as `tru`, or an escape, as `\u00`.
_TAIL = 8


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


def from_log(
    path: Path, part: int = 1 << 24, longest: int = 1 << 28
) -> list[list[str]]:
    """The `draw` steps of an execution log's spawns,
    `--execution_log_json_file`: a stream of JSON objects, read `part`
    characters at a time, as a build's log, each spawn's inputs listed,
    runs to gigabytes. What isn't JSON is refused where the decoder meets
    it, before the parts after it are read, so that what is held is a part
    and the object that it ends within; and an object still unended past
    `longest` characters, as a string never closed would read the rest of
    the log, is refused as a ValueError. A spawn's record, its inputs
    listed, is a few megabytes at most."""
    decoder = json.JSONDecoder()
    found: list[list[str]] = []
    with path.open(encoding="utf-8") as log:
        text = ""
        at = 0
        ended = False
        while True:
            while at < len(text) and text[at].isspace():
                at += 1
            try:
                spawn, at = decoder.raw_decode(text, at)
            except json.JSONDecodeError as error:
                if ended and at == len(text):
                    return found
                # An object that the part ends within, or none, which the
                # decoder fails at the text's end, or in a string that runs
                # to it: the rest of it read on, unless the log has ended.
                # Anything else isn't JSON.
                within = error.pos >= len(text) - _TAIL or error.msg.startswith(
                    "Unterminated string"
                )
                if ended or not within:
                    raise
                if len(text) - at > longest:
                    raise ValueError(
                        f"{path}: a record unended past {longest} characters"
                    ) from error
                more = log.read(part)
                ended = not more
                text = text[at:] + more
                at = 0
                continue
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
        "lowered alike": 0,
        "lowered apart": 0,
        "lowering refused alike": 0,
        "lowering not yet": 0,
        "checked alike": 0,
        "checked apart": 0,
        "checks refused alike": 0,
        # Where the program doesn't draw a step yet: the checks before it,
        # compared with the Python's stopped there.
        "checks not yet, alike before": 0,
        "checks not yet, apart before": 0,
        "not given": 0,
        # The requests that the lowerings alike made, and those of them
        # that drew on rows placed again at a first request's decision.
        "requests": 0,
        "drawing requests": 0,
    }
    # What the program doesn't draw yet, by its words, and how often.
    waiting: collections.Counter[str] = collections.Counter()
    # Where the requests of a command line lowered apart are kept, each
    # line's in a directory of its own, for reading.
    kept = Path(tempfile.mkdtemp(prefix="draw_comparison_requests_"))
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
            expected = draw_compare.python_placed(words)
            apart = draw_compare.differences(expected, outcome)
            if not apart and expected.placed is None:
                counts["refused alike"] += 1
                continue
            _count(counts, "placed", line, apart)
            if apart:
                continue
            # The lowering, each request the Python's, the program's
            # lowering's program a stand-in that replays the Python's runs.
            runs: dict[bytes, draw_compare.Ran] = {}
            expected = draw_compare.python_lowered(words, runs)
            outcome = draw_compare.rust_lowered(program, words, Path(work), runs)
            if draw_compare.not_yet_alike(expected, outcome):
                counts["lowering not yet"] += 1
                continue
            apart = draw_compare.differences(expected, outcome)
            # A failure before `finish` that both agree on, the state that
            # a failed `apply` left among it, ends the line here (Sol's
            # review of !1310).
            if not apart and (expected.placed is None or expected.status != 0):
                counts["lowering refused alike"] += 1
                continue
            if apart:
                at = kept / str(counts["lowered apart"])
                shutil.copytree(Path(work) / "runfiles" / "requests", at / "program")
                (at / "python").mkdir()
                for n, request in enumerate(expected.requests):
                    (at / "python" / str(n)).write_bytes(request)
                apart.append(f"requests kept in {at}")
            _count(counts, "lowered", line, apart)
            if apart:
                continue
            counts["requests"] += len(expected.requests)
            counts["drawing requests"] += sum(
                lowering_pb2.LoweringRequest.FromString(r).WhichOneof("request")
                == "drawing"
                for r in expected.requests
            )
            # `finish`'s checks, on the same runs of the lowering.
            outcome = draw_compare.rust_checked(program, words, Path(work), runs)
            if outcome.status == 3 and outcome.stderr.startswith(b"draw: not yet: "):
                # What isn't drawn yet, without the block's name; and the
                # checks before it, held to the Python's stopped at the same
                # step (Sol's review of !1310).
                said = outcome.stderr.decode(errors="replace")
                said = said.removeprefix("draw: not yet: ").partition(": ")[2]
                waiting[said.strip()] += 1
                apart = draw_compare.deferred_differences(
                    words,
                    outcome,
                    lambda step: draw_compare.python_checked(words, runs, stop_at=step),
                )
                what = "checks not yet, " + (
                    "apart before" if apart else "alike before"
                )
                counts[what] += 1
                if apart:
                    print("APART", what, " ".join(line), *apart, sep="\n  ")
                continue
            expected = draw_compare.python_checked(words, runs)
            apart = draw_compare.differences(expected, outcome)
            if not apart and (expected.placed is None or expected.status != 0):
                counts["checks refused alike"] += 1
                continue
            _count(counts, "checked", line, apart)
    print(counts)
    for what, count in waiting.most_common():
        print(f"not yet, {count}: {what}")
    apart = (
        "read apart",
        "placed apart",
        "lowered apart",
        "checked apart",
        "checks not yet, apart before",
    )
    return 1 if any(counts[k] for k in apart) else 0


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
