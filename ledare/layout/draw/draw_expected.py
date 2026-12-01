# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""draw_test's recorded expectations of the drawing program
(expectation.proto), case by case, which the test holds the program to:
each recorded while the test compared the program with the Python's drawing
step, and held alike of both, until that step went
(proposals/done/layout_in_rust.md, Follow-ups, "draw_test, as recorded
expectations").

Each run of the program that draw_test makes is recorded (`expectation`),
as draw_runs.py's `Outcome` holds it: its exit status,
its stdout and stderr, what it read, a traceback's class, input and words,
the drawing's state where it stopped with it, the sha256 of each request
that it handed the lowering's program, and each file that it left where a
run written whole writes. Small things are written whole, large ones as
their sha256 beside a summary that tells where they differ: the state's
statements, devices drawn, rows, cell and checks, and each cell of the cells
by its shapes on each layer, its pins and each cell that it places, where
and how turned. A binary output, a file, the drawing's state or a request,
is hashed exactly as the program wrote or sent it, so that a change of any
byte fails, a path's among them (Sol's review of !1630); a file that its
summary reads and that doesn't decode keeps its hash, beside why. In a run's
words, which are text, the paths of the test's temporary files and of its
runfiles are written as `<tmp>` and `<runfiles>`, and the lines of
draw_test.py that they name as `draw_test.py:<line>` (`normalized`), so
that an expectation holds from one run to the next and over an edit of the
test elsewhere.

The expectations of a test are its runs in their order, "<test id>#<k>",
held after the test against the golden file (`Recorder.end`); the test
never writes it. Run with `--update` through `bazel run`, as
`golden_update` runs the tests tagged `layout_golden`, the test writes the
golden file into the source tree once every test has run and passed
(`Recorder.finish`), so that each expectation is what the test's
assertions held of the program. It takes the golden tests' flags
(`--golden`, `--source`, `--target`, `--update`, `--written`).
"""

from __future__ import annotations

import argparse
import difflib
import hashlib
import os
import re
from collections import Counter
from collections.abc import Iterable, Sequence
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import DecodeError

from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.draw import draw_runs, expectation_pb2, placed_pb2
from ledare.layout.draw.draw_runs import Left, Outcome
from ledare.layout.draw.read_pb2 import Read

# Updates every golden file at once; golden.rs's `UPDATE_ALL`.
UPDATE_ALL = "bazel run //ledare/layout:golden_update"

HEADER = """\
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# proto-file: ledare/layout/draw/expectation.proto
# proto-message: ledare.draw.DrawExpectations
#
# What the drawing program does in each of
#   {target}'s
# runs, as the test records them (draw_expected.py). After a change that is
# meant to change them, update
# this file with
#   bazel run {target} -- --update
"""

# A file's text written whole where it is at most this many bytes.
_SMALL = 4096

# A stream's output written whole where it is at most this many bytes.
_SHORT = 512

# The lines of an expectation's difference that a failure prints.
_SHOWN = 40


def _roots() -> list[tuple[bytes, bytes]]:
    """Each place that a run's words may name and that differs from one run
    to the next, and what stands for it: a temporary directory of the
    test's, made by `tempfile`, as `<tmp>`, and the test's runfiles as
    `<runfiles>`."""
    found: list[tuple[bytes, bytes]] = []
    for name, said in (("TEST_TMPDIR", b"<tmp>"), ("TEST_SRCDIR", b"<runfiles>")):
        value = os.environ.get(name)
        if value:
            found.append((os.fsencode(os.path.realpath(value)), said))
            found.append((os.fsencode(value), said))
    return found


# The directories that `tempfile` made in the test's temporary directory,
# by their random names, one within another (`self.work` and those made in
# it), only right after it, as `<tmp>`: no other part of a path.
_MADE = re.compile(rb"<tmp>(?:/tmp[a-z0-9_]{8}(?=[/\s'\":]|$))+")

# A place in draw_test.py, by its line, where the test writes a diagram's
# or a script's text that a run's words name: the test's own input, as its
# temporary files are, so that an edit of the test elsewhere leaves its
# expectations as they were.
_TEST_LINE = re.compile(rb"\bdraw_test\.py:\d+")


def normalized(data: bytes) -> bytes:
    """`data` with each place of `_roots` written as what stands for it,
    each directory that `tempfile` made right in the test's temporary
    directory as `<tmp>/tmp*`, whatever its random name, and each line of
    draw_test.py as `draw_test.py:<line>`."""
    for root, said in sorted(_roots(), key=lambda r: -len(r[0])):
        data = data.replace(root, said)
    return _TEST_LINE.sub(b"draw_test.py:<line>", _MADE.sub(b"<tmp>/tmp*", data))


def _text(text: str) -> str:
    """`normalized` of a str, each byte of no UTF-8 as its lone surrogate."""
    return os.fsdecode(normalized(os.fsencode(text)))


def _exact(data: bytes) -> str:
    """The sha256 of `data` exactly as the program wrote or sent it."""
    return hashlib.sha256(data).hexdigest()


def _output(data: bytes) -> expectation_pb2.Output:
    """What a run printed to a stream, `normalized`: whole where it is
    short, else its sha256, its size and its last line."""
    data = normalized(data)
    if len(data) <= _SHORT:
        return expectation_pb2.Output(whole=data)
    return expectation_pb2.Output(
        sha256=hashlib.sha256(data).hexdigest(),
        size=len(data),
        last_line=data.rstrip(b"\n").rpartition(b"\n")[2],
    )


def _counts(counter: Counter[str]) -> list[expectation_pb2.Tally]:
    return [expectation_pb2.Tally(name=k, count=n) for k, n in sorted(counter.items())]


def cell_summary(name: str, geometry: cell_pb2.Geometry) -> expectation_pb2.CellSummary:
    """A cell's summary: its shapes on each layer, its pins and each cell
    that it places, by its name, where and how turned, so that a cell placed
    elsewhere is named in a failure."""
    return expectation_pb2.CellSummary(
        name=name,
        shapes=_counts(Counter(s.layer for s in geometry.shapes)),
        pins=len(geometry.pins),
        placed=[
            expectation_pb2.PlacementSummary(
                name=p.name,
                cell=p.cell,
                x=p.x,
                y=p.y,
                rotation=p.rotation,
                mirror=p.mirror,
            )
            for p in geometry.placements
        ],
    )


def placed_summary(
    placed: placed_pb2.Placed, emitted: bytes
) -> expectation_pb2.PlacedSummary:
    """The drawing's state's summary: the sha256 of its bytes `emitted`,
    exactly as the program wrote them, of which `placed` is parsed, so that a
    field written twice or unknown fails too; its statements, devices drawn,
    rows, cell, lowerings and checks, the refusal's words and where the
    checks stopped."""
    return expectation_pb2.PlacedSummary(
        sha256=_exact(emitted),
        stated=len(placed.stated),
        drawn=[expectation_pb2.Tally(name=c.name, count=c.count) for c in placed.drawn],
        rows=[r.name for r in placed.rows.rows.rows],
        cell=cell_summary("", placed.cell),
        lowerings=placed.lowerings,
        checked=[
            expectation_pb2.Tally(name=c.step, count=len(c.problems))
            for c in placed.checked
        ],
        refusal=normalized(placed.refusal.encode()),
        terminal=placed.terminal,
    )


def _written(flag: str, left: Left) -> expectation_pb2.Written:
    """What a run left where `flag` writes: nothing, a directory, or a
    file, the sha256 of its bytes exactly as written and its size, a small
    file's text, the cells' summaries; or, of a file that its summary reads
    and that doesn't decode, why, its sha256 kept."""
    if left is None:
        return expectation_pb2.Written(flag=flag, left=expectation_pb2.Written.NOTHING)
    if isinstance(left, str):
        return expectation_pb2.Written(
            flag=flag, left=expectation_pb2.Written.DIRECTORY
        )
    found = expectation_pb2.Written(
        flag=flag,
        left=expectation_pb2.Written.FILE,
        sha256=_exact(left),
        size=len(left),
    )
    try:
        if flag == "--cells":
            library = cell_pb2.Library.FromString(left)
        elif flag == "--drawing":
            drawing = golden_pb2.Drawing.FromString(left)
    except DecodeError as error:
        found.undecoded = f"{type(error).__name__}: {error}"
        return found
    if flag == "--cells":
        found.cells.extend(cell_summary(c.name, c.geometry) for c in library.cells)
    elif flag == "--drawing":
        found.text = _text(
            text_format.MessageToString(golden_pb2.Drawing(devices=drawing.devices))
            + f"bbox {{ {text_format.MessageToString(drawing.bbox, as_one_line=True)} }}\n"
            + f"description: {drawing.description!r}\n"
        )
    elif flag == "--choices" and len(left) <= _SMALL:
        found.text = _text(left.decode("utf-8", "surrogateescape"))
    return found


def expectation(
    name: str, outcome: Outcome, written: dict[str, Left] | None = None
) -> expectation_pb2.DrawExpectation:
    """The run `outcome`, the program's as draw_runs.py holds it, and what
    it left where a run written whole writes, `written`, as an expectation
    named `name`."""
    found = expectation_pb2.DrawExpectation(
        name=name,
        status=outcome.status,
        stdout=_output(outcome.stdout),
        stderr=_output(outcome.stderr),
        requests=[_exact(r) for r in outcome.requests],
    )
    if outcome.read is not None:
        text = _text(text_format.MessageToString(outcome.read))
        found.read.CopyFrom(text_format.Parse(text, Read()))
    if outcome.failed is not None:
        found.failed_class = outcome.failed[0]
        if outcome.failed[1] is not None:
            found.failed_input = _text(outcome.failed[1])
    if outcome.said is not None:
        found.said = _text(outcome.said)
    if outcome.placed is not None:
        assert outcome.placed_bytes is not None, "the state's bytes as written"
        found.placed.CopyFrom(placed_summary(outcome.placed, outcome.placed_bytes))
    for flag in draw_runs.WRITTEN if written is not None else ():
        assert written is not None
        found.written.append(_written(flag, written[flag]))
    return found


def parser() -> argparse.ArgumentParser:
    """The golden tests' flags, which `golden_update` gives a test tagged
    `layout_golden`."""
    found = argparse.ArgumentParser(add_help=False)
    found.add_argument("--golden", help="the golden file, by its rlocation path")
    found.add_argument("--source", required=True, help="its path in the workspace")
    found.add_argument("--target", required=True, help="the test's label")
    found.add_argument("--update", action="store_true")
    found.add_argument("--written")
    return found


class Recorder:
    """The test's expectations: those of the golden file (`--golden`), by
    name, and those that its runs made, by test, in their order."""

    def __init__(self, args: argparse.Namespace, golden: Path | None) -> None:
        self.args = args
        self.expected: dict[str, expectation_pb2.DrawExpectation] = {}
        self.unreadable = ""
        if golden is not None and golden.exists():
            try:
                found = text_format.Parse(
                    golden.read_text(), expectation_pb2.DrawExpectations()
                )
                self.expected = {c.name: c for c in found.cases}
            except text_format.ParseError as error:
                self.unreadable = f"{args.source} can't be parsed: {error}"
        self.made: dict[str, list[expectation_pb2.DrawExpectation]] = {}
        self.current = ""
        self.failed: set[str] = set()

    def begin(self, test: str) -> None:
        """The test `test` begins: its runs are named after it."""
        self.current = test
        self.made[test] = []

    def record(self, outcome: Outcome, written: dict[str, Left] | None = None) -> None:
        """A run of the current test, as draw_runs.py holds it."""
        runs = self.made[self.current]
        runs.append(expectation(f"{self.current}#{len(runs)}", outcome, written))

    def end(self, test: str) -> list[str]:
        """How the runs that `test` made differ from the golden file's, each
        difference's lines; none in `--update`, which writes them once every
        test has run (`finish`)."""
        if self.args.update:
            return []
        if self.unreadable:
            return [self.unreadable, *self._commands()]
        made = self.made.get(test, [])
        names = {c.name for c in made}
        lines: list[str] = []
        for case in made:
            old = self.expected.get(case.name)
            if old is None:
                lines.append(f"{case.name}: not in {self.args.source}")
            elif old != case:
                a = text_format.MessageToString(old).splitlines()
                b = text_format.MessageToString(case).splitlines()
                diff = list(
                    difflib.unified_diff(
                        a, b, f"{case.name} expected", f"{case.name} drawn", lineterm=""
                    )
                )
                lines.append(f"{case.name} differs from {self.args.source}:")
                lines += [f"  {d}" for d in diff[:_SHOWN]]
                if len(diff) > _SHOWN:
                    lines.append(f"  ... and {len(diff) - _SHOWN} more lines")
        prefix = f"{test}#"
        for name in self.expected:
            if name.startswith(prefix) and name not in names:
                lines.append(
                    f"{name}: in {self.args.source}, but the test made no such run"
                )
        if lines:
            self.failed.add(test)
            lines += self._commands()
        return lines

    def _commands(self) -> list[str]:
        """The commands that rewrite the golden file."""
        return [
            "If the change is intended, update every golden file with",
            f"  {UPDATE_ALL}",
            f"or this one with\n  bazel run {self.args.target} -- --update",
        ]

    def text(self) -> str:
        """The golden file of the runs made, in their order."""
        cases = [c for runs in self.made.values() for c in runs]
        return HEADER.format(target=self.args.target) + text_format.MessageToString(
            expectation_pb2.DrawExpectations(cases=cases)
        )

    def finish(self, ran: Iterable[str], every: Sequence[str], passed: bool) -> int:
        """The test's last word, the tests `ran` of `every` test that it
        has, all of which `passed` or not: with `--update`, the golden file
        written into the source tree, where every test ran and passed; else
        each name of the golden file of a test that no longer exists, where
        every test ran, and the golden file that `--update` would write in
        the test's outputs, where any differed. Its exit status."""
        ran = set(ran)
        if self.args.update:
            if ran != set(every) or not passed:
                print(
                    "--update writes what every test's assertions held: run "
                    f"every test, and fix those that fail ({len(every) - len(ran)} "
                    "didn't run)"
                )
                return 2
            workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
            if not workspace:
                print("--update writes into the source tree: run it with bazel run")
                return 2
            destination = Path(workspace, self.args.source)
            destination.write_text(self.text())
            if self.args.written:
                with Path(self.args.written).open("a") as written:
                    written.write(f"{self.args.source}\n")
            count = sum(len(r) for r in self.made.values())
            print(f"Wrote {self.args.source}: {count} runs")
            return 0
        status = 0
        if ran == set(every):
            tests = {c.name.rpartition("#")[0] for c in self.expected.values()}
            gone = sorted(tests - ran)
            if gone:
                print(f"{self.args.source} holds runs of tests that no longer exist:")
                print("".join(f"  {t}\n" for t in gone), end="")
                print("\n".join(self._commands()))
                status = 1
        outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        if outputs and (status or self.failed or self.unreadable):
            Path(outputs, Path(self.args.source).name).write_text(self.text())
        return status
