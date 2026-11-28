"""The drawing program (`draw`) against the Python's drawing step,
stick_layout.py's `draw` as draw_reference.py keeps it, on one command line,
as draw_test.py holds it: each run's outcome, compared whole, at three
points of the step.

The Python is run in the caller's process, as `draw_reference.main`. Its
reading (`python`) is stopped where it has read every input and would
place the rows (`diagram.place`, `script_layout.placed`), having seen what
the step read; the program is run as a process with `--read`, which writes
what it read (read.proto) and stops there (`rust`). Its placing
(`python_placed`) is stopped where it has placed the rows and checked them
against the rows that the build placed, and would read the expansion: the
state of its `Layout` then is written as the program writes its own with
`--placed` (placed.proto, `rust_placed`). Its lowering (`python_lowered`)
is stopped where it would apply what the lowering drew (`Layout.apply`),
each request that it handed the lowering's program recorded with the
program's run of it; the program, run with `--lowered`, is given a
stand-in for the lowering's program by its runfiles, a directory of them,
as Bazel gives a program its runfiles, which replays each run by its
request's bytes and keeps each request (`rust_lowered`): a request that
the Python didn't make ends it. So each solve runs once, and each request
is compared byte for byte; the program run with its own runfiles runs the
lowering's program itself.

Two outcomes are alike where their exit statuses, their stdout and their
stderr are the same bytes, and what they read or placed the same; or,
where the Python ended in a traceback, which the program writes as its
last line, `draw: <input>: <class>: <words>`, where their statuses, their
stdout and their stderr before the traceback's own words are the same
bytes, and the program ends of the same class, and of the same input where
it is known: an OSError's file, or the one that the caller names, and in
the same words, as the error's `str()` gave them."""

from __future__ import annotations

import contextlib
import hashlib
import io
import os
import shlex
import shutil
import subprocess
import sys
from collections.abc import Callable, Mapping
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any
from unittest import mock

from ledare.layout import cell_pb2, statements_messages
from ledare.layout import layout as layout_module
from ledare.layout.draw import draw_reference, placed_pb2, read_pb2
from ledare.layout.layout import Layout
from ledare.layout.procedural import script_layout
from ledare.layout.routing import lowered as lowering
from ledare.layout.routing.lowering import lowering_pb2, rows_messages
from ledare.layout.routing.lowering import messages as lowering_messages
from ledare.layout.stick import diagram
from ledare.schematic.schematic import Block

# The classes of the errors that ended the Python in a traceback, which the
# program names.
CLASSES = (
    "AssertionError",
    "DecodeError",
    "FileNotFoundError",
    "IndexError",
    "IsADirectoryError",
    "KeyError",
    "NotADirectoryError",
    "OSError",
    "OverflowError",
    "PermissionError",
    "ProgramError",
    "RecursionError",
    "RuntimeError",
    "StopIteration",
    "TypeError",
    "ValueError",
    "ZeroDivisionError",
)


class _Stop(Exception):
    """Where the Python is stopped, having read every input, or placed the
    rows."""


@dataclass(frozen=True)
class Outcome:
    """A run's exit status, its stdout and stderr, what it read where it
    read every input, and, of a traceback, its class and the input that
    failed, where it is known; and the drawing's state where it placed the
    rows."""

    status: int
    stdout: bytes
    stderr: bytes
    read: read_pb2.Read | None = None
    failed: tuple[str, str | None] | None = None
    placed: placed_pb2.Placed | None = None
    # A traceback's words, as its error's `str()` gave them.
    said: str | None = None
    # Each request that it handed the lowering's program, in its order, as
    # its bytes.
    requests: tuple[bytes, ...] = ()
    # The drawing's state as the program wrote it, its bytes, where it did
    # (`placed`, parsed), which draw_test's expectations hash.
    placed_bytes: bytes | None = None


def printed(text: str) -> str:
    """`text` as Python's stderr writes it, each lone surrogate, a byte of
    no UTF-8 of an argument, as `\\udcXX`."""
    return text.encode("utf-8", "backslashreplace").decode("utf-8")


def held(path: str | bytes | os.PathLike[str]) -> str:
    """`path` as `pathlib` holds it, printed."""
    return printed(str(Path(os.fsdecode(path))))


class _Seen:
    """What the Python's step read, as the comparison saw it."""

    def __init__(self) -> None:
        self.children: list[tuple[str, str, str]] = []
        self.subcells: list[tuple[str, str]] = []
        self.top = ""
        self.source = ""
        self.part = ""
        self.parameters = ""


def python(argv: list[bytes]) -> Outcome:
    """`draw_reference.main` of `argv`, each word as Python's str of its
    bytes, stopped where it has read every input."""
    words = [os.fsdecode(word) for word in argv]
    seen = _Seen()
    children_of = draw_reference.children_of
    subcells_given = draw_reference._subcells_given  # noqa: SLF001
    of_package = Block.of_package

    def children(arguments: Any) -> Any:
        found = children_of(arguments)
        seen.children = [
            (printed(c.source), c.library.top, c.library.pdk) for c in found
        ]
        return found

    def subcells(args: Any, part: Any) -> Any:
        found = subcells_given(args, part)
        seen.subcells = [(s.part.name, s.cells.top) for s in found]
        return found

    def block(package: Any) -> Any:
        found = of_package(package)
        seen.top = package.top
        return found

    def placed(
        _layout: Any, parameters: Any, _d: Any, _s: Any, _b: Any, subcell: str
    ) -> Any:
        seen.parameters = parameters.DESCRIPTOR.full_name
        seen.part = subcell
        raise _Stop

    with (
        mock.patch.object(draw_reference, "children_of", children),
        mock.patch.object(draw_reference, "_subcells_given", subcells),
        mock.patch.object(Block, "of_package", staticmethod(block)),
        mock.patch.object(diagram, "place", placed),
        mock.patch.object(script_layout, "placed", placed),
    ):
        return _run(
            words, lambda out, errors: Outcome(0, out, errors, _read(words, seen))
        )


def _run(words: list[str], stopped: Callable[[bytes, bytes], Outcome]) -> Outcome:
    """`draw_reference.main` of `words`, its outcome: where it is stopped,
    what `stopped` gives of its stdout and its stderr."""
    out, errors = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(errors):
        try:
            status = draw_reference.main(words)
        except _Stop:
            return stopped(_bytes(out), _bytes(errors))
        except SystemExit as exit_:
            if isinstance(exit_.code, int):
                status = exit_.code
            else:
                # The interpreter's printing of a SystemExit's words.
                errors.write(f"{exit_.code}\n")
                status = 1
        except Exception as error:  # noqa: BLE001
            # What the Python didn't catch, which ended it in a traceback.
            # Its status is the interpreter's, 1, and its stderr what was
            # written before the traceback.
            filename = getattr(error, "filename", None)
            failed = None if filename is None else held(filename)
            name = type(error).__name__
            return Outcome(
                1,
                _bytes(out),
                _bytes(errors),
                None,
                (name, failed),
                said=printed(str(error)),
            )
    return Outcome(status, _bytes(out), _bytes(errors), None, None)


class _Unread(Path):
    """The expansion's file of a script's drawing (`Outputs.expanded`),
    where the Python is stopped as it would read it."""

    def read_bytes(self) -> bytes:
        raise _Stop


def python_placed(argv: list[bytes]) -> Outcome:
    """`draw_reference.main` of `argv`, each word as Python's str of its
    bytes, stopped where it has placed the rows and checked them against
    the build's, as it would read the expansion: of a diagram, after
    `_same_rows`, of a script, as `drawn_on` reads its `Expanded`; with its
    `Layout`'s state then (`placed_of`)."""
    words = [os.fsdecode(word) for word in argv]
    layouts: list[Layout] = []
    place = diagram.place
    script_placed = script_layout.placed
    same_rows = draw_reference._same_rows  # noqa: SLF001
    outputs = script_layout.Outputs

    def placed(layout: Layout, *given: Any) -> Any:
        layouts.append(layout)
        return place(layout, *given)

    def script(layout: Layout, *given: Any) -> Any:
        layouts.append(layout)
        return script_placed(layout, *given)

    def checked(*given: Any) -> None:
        same_rows(*given)
        raise _Stop

    def written(
        declarations: Path, statements: Path, rows: Path, expanded: Path
    ) -> Any:
        return outputs(declarations, statements, rows, _Unread(expanded))

    with (
        mock.patch.object(diagram, "place", placed),
        mock.patch.object(script_layout, "placed", script),
        mock.patch.object(draw_reference, "_same_rows", checked),
        mock.patch.object(script_layout, "Outputs", written),
    ):
        return _run(
            words,
            lambda out, errors: Outcome(0, out, errors, placed=placed_of(layouts[-1])),
        )


# A run of the lowering's program: its exit status, its stdout and its
# stderr.
Ran = tuple[int, bytes, bytes]


# `finish`'s records, in `finish_order`'s order, which `_Checking` runs
# without keeping what they return, none.
_RECORDS = frozenset(
    (
        "named_dummies",
        "turned",
        "single_cuts",
        "guard_rings",
        "tap_rows",
        "transistor_rows",
        "least_widths",
        "no_matched_enclosures",
        "allow_unrelated_conductors",
        "partial_same_metal",
        "gaps_alike",
        "no_end_pads",
        "least_rows",
        "named_cuts",
        "abutting",
        "flatten",
        "well_nets",
        "freeze",
    )
)


def _text(words: str) -> bytes:
    """`words` as the bytes of Python's str, a lone surrogate's among them
    (`surrogatepass`), as `finish_order` reads a problem's words."""
    return words.encode("utf-8", "surrogatepass")


class _Checking:
    """`finish`'s steps (`_Finishing`), as `_core.finish` runs them, each
    check's problems kept in `found`, and the step at which they stopped:
    the last record, where every check passed; where the checks refuse the
    layout, its words kept; or a check or a record that fails, which fails
    the step as it fails it."""

    def __init__(self, steps: object, found: placed_pb2.Placed) -> None:
        self._steps = steps
        self._found = found

    def __getattr__(self, name: str) -> Callable[..., Any]:
        method = getattr(self._steps, name)
        if name.startswith("has_") or name == "description":
            return method
        found = self._found
        if name == "refuse":

            def refused(text: str) -> None:
                found.refusal = _text(text)
                found.terminal = "refuse"
                raise _Stop

            return refused
        if name in _RECORDS:

            def recorded() -> object:
                found.terminal = name
                return method()

            return recorded

        def run() -> object:
            found.terminal = name
            problems = method()
            found.checked.add(step=name, problems=[_text(p) for p in problems])
            return problems

        return run


# Every file that the step writes, by its flag, which the comparison holds
# to the Python's byte for byte, each run writing it into a directory of its
# own, never where the build wrote it: of a block's own layout the GDS; the
# cells, the Drawing and, of a block's own layout, the circuit as drawn and
# the circuit (generate.py); what its lowering chose, in the diagram's names
# (`--choices`); and what the lowering drew and the rows that it drew on
# (`--drawn`, `--lowered-rows`).
WRITTEN = (
    "--gds",
    "--cells",
    "--drawing",
    "--drawn-circuit",
    "--circuit",
    "--choices",
    "--drawn",
    "--lowered-rows",
)


def written_into(argv: list[bytes], into: Path) -> list[bytes]:
    """`argv` with each file that the step writes in `into`, by its flag's
    name, in either of argparse's forms, `--cells=PATH` and `--cells PATH`,
    so that neither run writes where the build wrote it."""
    found: list[bytes] = []
    k = 0
    while k < len(argv):
        word = argv[k]
        flag, given, _ = word.partition(b"=")
        name = os.fsdecode(flag)
        if name in WRITTEN and given:
            found.append(flag + b"=" + bytes(into / name.lstrip("-")))
        elif name in WRITTEN and k + 1 < len(argv):
            found += [word, bytes(into / name.lstrip("-"))]
            k += 1
        else:
            found.append(word)
        k += 1
    return found


# What stands where a run would write a file of `WRITTEN` and that is no
# file, a directory, which both runs must leave alike, as a file's bytes.
DIRECTORY = "a directory"

# A file of `WRITTEN` as a run left it: its bytes, `DIRECTORY`, or None
# where nothing stands at its place.
Left = bytes | str | None


def files_of(into: Path) -> dict[str, Left]:
    """What a run left in `into` of `WRITTEN`, by flag: each file's bytes,
    `DIRECTORY` where a directory stands in its place, None where nothing
    does."""
    found: dict[str, Left] = {}
    for flag in WRITTEN:
        path = into / flag.lstrip("-")
        if path.is_dir():
            found[flag] = DIRECTORY
        else:
            found[flag] = path.read_bytes() if path.exists() else None
    return found


def _described(left: Left) -> str:
    """What a run left of a file, in words."""
    if left is None:
        return "nothing"
    if isinstance(left, str):
        return left
    return f"{len(left)} bytes"


def python_written(
    argv: list[bytes], runs: dict[bytes, Ran], into: Path
) -> tuple[Outcome, dict[str, Left]]:
    """`draw_reference.main` of `argv` run whole, its files written into
    `into`, each request that it hands the lowering's program replayed from
    `runs` where they hold it: its outcome, with each request in its order,
    and the files that it wrote."""
    into.mkdir(parents=True, exist_ok=True)
    words = [os.fsdecode(word) for word in written_into(argv, into)]
    requests: list[bytes] = []

    def recorded(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
        data = request.SerializeToString()
        requests.append(data)
        given = runs.get(data)
        if given is not None:
            ran = subprocess.CompletedProcess([], *given)
        else:
            ran = subprocess.run(
                [lowering.program(), "-", "-"],
                input=data,
                capture_output=True,
                check=False,
            )
            runs[data] = (ran.returncode, ran.stdout, ran.stderr)
        return lowering.result_of_ran(ran)

    with mock.patch.object(lowering, "result_of", recorded):
        outcome = _run(words, lambda out, errors: Outcome(0, out, errors))
    return replace(outcome, requests=tuple(requests)), files_of(into)


def rust_written(
    program: str,
    argv: list[bytes],
    work: Path,
    runs: Mapping[bytes, Ran] | None,
    into: Path,
) -> tuple[Outcome, dict[str, Left]]:
    """The program run whole on `argv`, its files written into `into`, its
    lowering's program the stand-in that replays `runs` (`rust_lowered`):
    its outcome and the files that it wrote."""
    into.mkdir(parents=True, exist_ok=True)
    outcome = rust_lowered(program, written_into(argv, into), work, runs, flag=None)
    return outcome, files_of(into)


# The files of `WRITTEN` that a successful run writes wherever its command
# line names them: the block's own, and a diagram's choices (a script's run
# refuses `--choices`); `--drawn` and `--lowered-rows` only of the block's
# own layout, where there is a lowering and rows to write.
_REQUIRED = (
    "--gds",
    "--cells",
    "--drawing",
    "--drawn-circuit",
    "--circuit",
    "--choices",
)


def written_differences(
    expected: Outcome,
    found: Outcome,
    python: dict[str, Left],
    rust: dict[str, Left],
    argv: list[bytes],
) -> list[str]:
    """How the program's run whole on `argv` differs from the Python's: in
    their outcomes (`differences`), in each file of `WRITTEN`, byte for
    byte, and, where both succeeded, in a file that `argv` names and that
    either didn't write where `written_into` put it."""
    apart = differences(expected, found)
    named = {os.fsdecode(word.partition(b"=")[0]) for word in argv}
    if expected.status == 0 and found.status == 0:
        for flag in _REQUIRED:
            if flag in named and not (
                isinstance(python[flag], bytes) and isinstance(rust[flag], bytes)
            ):
                apart.append(f"{flag}: given, but a run wrote none where it was put")
    for flag in WRITTEN:
        if python[flag] != rust[flag]:
            apart.append(
                f"{flag}: the Python left {_described(python[flag])}, "
                f"the program {_described(rust[flag])}"
            )
    return apart


def python_checked(argv: list[bytes], runs: dict[bytes, Ran]) -> Outcome:
    """`python_lowered`, its `Layout` run on through `finish`
    (`_core.finish` with `_Finishing`), its checks and, where they pass, its
    records, stopped before it writes its files, or where the checks refuse
    the layout: its state then, with each check's problems, the refusal's
    words and the step at which they stopped; or, where a check or a record
    failed, its failure, with that state then."""
    return python_lowered(argv, runs, checked=True)


def python_lowered(
    argv: list[bytes],
    runs: dict[bytes, Ran],
    *,
    checked: bool = False,
) -> Outcome:
    """`draw_reference.main` of `argv`, each word as Python's str of its
    bytes, stopped where it would finish the cell (`Layout.finish`), once
    what its lowering drew is applied and the expansion's sayings of the
    drawn cell and of its rows of cells are done: its `Layout`'s state then
    (`placed_of`), or where `apply` failed the state that its steps before
    the failing one wrote; and each request that it handed the lowering's program,
    in its order, each request's run recorded in `runs` by the request's
    bytes, so that the program's runs of the same requests are these
    (`rust_lowered`); a request that `runs` holds already replayed, so that
    a test may give both the same result."""
    words = [os.fsdecode(word) for word in argv]
    requests: list[bytes] = []
    layouts: list[Layout] = []

    def recorded(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
        data = request.SerializeToString()
        requests.append(data)
        given = runs.get(data)
        if given is not None:
            ran = subprocess.CompletedProcess([], *given)
        else:
            ran = subprocess.run(
                [lowering.program(), "-", "-"],
                input=data,
                capture_output=True,
                check=False,
            )
            runs[data] = (ran.returncode, ran.stdout, ran.stderr)
        return lowering.result_of_ran(ran)

    def stopped(layout: Layout) -> None:
        layouts.append(layout)
        raise _Stop

    # The state that `apply`'s steps before a failing one wrote, on the
    # copy of the layout that the drawing's transaction then drops, which
    # the program writes as it ends (`--lowered`).
    unapplied: list[placed_pb2.Placed] = []
    apply = Layout.apply

    def applying(layout: Layout, routed: Any) -> None:
        try:
            apply(layout, routed)
        except Exception:
            unapplied.append(placed_of(layout))
            raise

    found = placed_pb2.Placed()
    finish = layout_module._core.finish  # noqa: SLF001

    # Whether a check or a record failed, after which the state then is the
    # outcome's, as the program writes it as it ends.
    unchecked: list[bool] = []

    def checking(name: str, steps: Any) -> None:
        layouts.append(steps._layout)  # noqa: SLF001
        try:
            finish(name, _Checking(steps, found))
        except _Stop:
            raise
        except BaseException:
            unchecked.append(True)
            raise
        # The cell finished: stopped before its files are written.
        raise _Stop

    def checked_state() -> placed_pb2.Placed:
        placed = placed_of(layouts[-1])
        placed.checked.extend(found.checked)
        placed.refusal = found.refusal
        placed.terminal = found.terminal
        return placed

    def outcome_of(out: bytes, errors: bytes) -> Outcome:
        if checked:
            return Outcome(0, out, errors, placed=checked_state())
        return Outcome(0, out, errors, placed=placed_of(layouts[-1]))

    with (
        mock.patch.object(lowering, "result_of", recorded),
        (
            mock.patch.object(layout_module._core, "finish", checking)  # noqa: SLF001
            if checked
            else mock.patch.object(Layout, "finish", stopped)
        ),
        mock.patch.object(Layout, "apply", applying),
    ):
        outcome = _run(words, outcome_of)
    if outcome.placed is None and unapplied:
        outcome = replace(outcome, placed=unapplied[-1])
    if outcome.placed is None and unchecked:
        outcome = replace(outcome, placed=checked_state())
    return replace(outcome, requests=tuple(requests))


# The lowering's program as `rust_lowered` stands it in: each request
# recorded, in its order, and the run of it that `runs` recorded replayed,
# by the request's bytes; a request of none ends it, status 5, its bytes
# kept among those recorded. A shell's script that runs the comparison's own
# interpreter on it (`_STAND_IN_RUN`), as an interpreter's path within a
# test's runfiles runs past the 255 bytes that a `#!` line holds.
_STAND_IN = """import hashlib, os, sys
# The program's own command line, `lower - -`, its request read from stdin
# and its result written to stdout, after the flags of its limits that the
# drawing program passes on, each `--name=value`; any other refused, status
# 2, as the program refuses it.
flags = sys.argv[1:-2]
if sys.argv[-2:] != ["-", "-"] or not all(f.startswith("--") and "=" in f for f in flags):
    sys.stderr.write("draw_compare: the stand-in of `lower` takes `- -`, not %r\\n" % sys.argv[1:])
    sys.exit(2)
root = {root!r}
# Its launcher, the program's place in the runfiles, which a test may make
# unrunnable from within.
launcher = {launcher!r}
request = sys.stdin.buffer.read()
asked = os.path.join(root, "requests")
number = str(len(os.listdir(asked)))
with open(os.path.join(asked, number), "wb") as kept:
    kept.write(request)
# A file that a test renames as this request is handled, as a diagram renamed
# while its room is found.
renamed = os.path.join(root, "renames", number)
if os.path.exists(renamed):
    with open(renamed, "rb") as given:
        old, new = given.read().split(b"\\0")
    os.rename(old, new)
# The flags that it was given, a line each, beside the request.
with open(os.path.join(root, "flags", number), "w") as kept:
    kept.write("".join(f + "\\n" for f in flags))
ran = os.path.join(root, "runs", hashlib.sha256(request).hexdigest())
if not os.path.exists(ran + ".status"):
    sys.stderr.write("draw_compare: a request that the Python didn't make\\n")
    sys.exit(5)
with open(ran + ".stdout", "rb") as out:
    sys.stdout.buffer.write(out.read())
with open(ran + ".stderr", "rb") as said:
    sys.stderr.buffer.write(said.read())
sys.stdout.flush()
sys.stderr.flush()
with open(ran + ".status") as status:
    code = int(status.read())
if code < 0:
    os.kill(os.getpid(), -code)
sys.exit(code)
"""

_STAND_IN_RUN = """#!/bin/sh
exec {python} {script} "$@"
"""

# The lowering's program, by its place in the runfiles.
_LOWER = "_main/ledare/layout/routing/lowering/program/lower"


def stand_in(
    files: Path,
    runs: Mapping[bytes, Ran],
    renames: Mapping[int, tuple[Path, Path]] | None = None,
) -> Path:
    """The runfiles `files` of a program whose lowering's program is a
    stand-in that replays `runs` (`_STAND_IN`), made anew: the stand-in's
    place in them, `_LOWER`. Each request that it is handed is kept in
    `files`' `requests`, in its order, and the flags of the limits that it
    is given with it in `flags`; as it handles the request of each number
    of `renames`, counted from 0, it renames that entry's first path to its
    second. Its launcher is written as the bytes of its paths, which may
    hold a byte of no UTF-8."""
    shutil.rmtree(files, ignore_errors=True)
    lower = files / _LOWER
    lower.parent.mkdir(parents=True)
    (files / "requests").mkdir()
    (files / "flags").mkdir()
    (files / "renames").mkdir()
    for number, (old, new) in (renames or {}).items():
        (files / "renames" / str(number)).write_bytes(
            os.fsencode(old) + b"\0" + os.fsencode(new)
        )
    (files / "runs").mkdir()
    for request, (status, out, said) in runs.items():
        ran = files / "runs" / hashlib.sha256(request).hexdigest()
        ran.with_suffix(".status").write_text(str(status))
        ran.with_suffix(".stdout").write_bytes(out)
        ran.with_suffix(".stderr").write_bytes(said)
    script = files / "stand_in.py"
    script.write_text(_STAND_IN.format(root=str(files), launcher=str(lower)))
    lower.write_bytes(
        os.fsencode(
            _STAND_IN_RUN.format(
                python=shlex.quote(sys.executable), script=shlex.quote(str(script))
            )
        )
    )
    lower.chmod(0o755)
    return lower


def rust_checked(
    program: str, argv: list[bytes], work: Path, runs: Mapping[bytes, Ran] | None
) -> Outcome:
    """`rust_lowered` with `--checked`: the program run on through
    `finish`'s checks, its state then, with what each check found."""
    return rust_lowered(program, argv, work, runs, flag=b"--checked")


def rust_lowered(
    program: str,
    argv: list[bytes],
    work: Path,
    runs: Mapping[bytes, Ran] | None,
    *,
    flag: bytes | None = b"--lowered",
    renames: Mapping[int, tuple[Path, Path]] | None = None,
) -> Outcome:
    """The program run on `argv`, with `--lowered` into `work`, given
    first: of `runs`, its lowering's program a stand-in that the runfiles
    give it, a directory of `work`'s, as Bazel's runfiles give a program,
    which replays each run by its request's bytes and records each request
    that it is handed (`_STAND_IN`); of None, the program's own runfiles',
    the lowering's program itself. A request that the Python didn't make
    ends the stand-in, so the program, its bytes kept in `work`'s
    `runfiles/requests`; the stand-in renaming `renames`' files as it
    handles their requests (`stand_in`)."""
    written = work / "lowered.binpb"
    written.unlink(missing_ok=True)
    env = dict(os.environ)
    files = work / "runfiles"
    asked = files / "requests"
    if runs is not None:
        stand_in(files, runs, renames)
        for name in ("RUNFILES_MANIFEST_FILE", "RUNFILES_MANIFEST_ONLY", "TEST_SRCDIR"):
            env.pop(name, None)
        env["RUNFILES_DIR"] = str(files)
    ran = subprocess.run(
        [program, *([flag + b"=" + bytes(written)] if flag is not None else []), *argv],
        capture_output=True,
        check=False,
        env=env,
    )
    requests: tuple[bytes, ...] = ()
    if runs is not None:
        requests = tuple(
            p.read_bytes() for p in sorted(asked.iterdir(), key=lambda p: int(p.name))
        )
    emitted = written.read_bytes() if written.exists() else None
    placed = placed_pb2.Placed.FromString(emitted) if emitted is not None else None
    return replace(
        _outcome(ran, placed=placed), requests=requests, placed_bytes=emitted
    )


def _rect(rect: Any) -> cell_pb2.Rect:
    return cell_pb2.Rect(x0=rect.x0, y0=rect.y0, x1=rect.x1, y1=rect.y1)


def _shape(shape: Any) -> cell_pb2.Shape:
    """`shape`, of cell.py's `Shape`, as cell.proto holds it."""
    return cell_pb2.Shape(
        layer=shape.layer,
        net=shape.net,
        rect=_rect(shape.rect),
        source=shape.source,
        relaxed_strip=shape.relaxed_strip,
        scope=shape.scope,
    )


def placed_of(layout: Layout) -> placed_pb2.Placed:
    """`layout`'s state once its rows are placed, as placed.proto holds it:
    its cell's whole message (`Cell.proto`), every field of it."""
    # The layout's own state, which no API but its own reads.
    state: Any = layout
    gaps, between = state._row_gap_sources  # noqa: SLF001
    drawn = layout.cell.proto().geometry
    found = placed_pb2.Placed(
        stated=[statements_messages.message_of(s) for s in state._stated],  # noqa: SLF001
        drawn=[
            placed_pb2.Count(name=n, count=c)
            for n, c in state._drawn.items()  # noqa: SLF001
        ],
        native_at=list(state._native_at),  # noqa: SLF001
        before_rows=list(state._before_rows),  # noqa: SLF001
        after_rows=list(state._after_rows),  # noqa: SLF001
        descriptions=list(state._descriptions),  # noqa: SLF001
        dummies=list(state._dummies),  # noqa: SLF001
        libraries=list(state._row_libraries),  # noqa: SLF001
        modules=list(state._row_modules),  # noqa: SLF001
        subcells=list(state._row_subcells),  # noqa: SLF001
        meets=list(state._row_meets),  # noqa: SLF001
        fill_groups=list(state._row_fill_groups),  # noqa: SLF001
        frame_gap_sources=[placed_pb2.Sources(sources=list(g)) for g in gaps],
        gap_sources=list(between),
        cell=drawn,
        instances=[
            cell_pb2.Placement(
                name=name,
                cell=instance.cell.name,
                x=instance.transform.x,
                y=instance.transform.y,
                rotation=instance.transform.rotation,
                mirror=instance.transform.mirror,
            )
            for name, instance in state._row_instances.items()  # noqa: SLF001
        ],
        row_cells=[
            placed_pb2.RowCell(
                name=placed.name,
                row=placed.row,
                shapes=[_shape(s) for s in placed.shapes],
                bbox=_rect(placed.bbox),
            )
            for placed in state._row_cells  # noqa: SLF001
        ],
    )
    native = state._native_rows  # noqa: SLF001
    if native is not None and native.placed is not None:
        found.rows.CopyFrom(native.placed)
    _lowerings_of(state, found)
    return found


def _lowerings_of(state: Any, found: placed_pb2.Placed) -> None:
    """What `state`, a `Layout`, states of itself and what its routing
    lowerings brought, into `found`, as the program's state writes them:
    the sets sorted, each record as the lowering's messages write it."""
    shape = rows_messages.shape_message
    edges = lowering_messages._EDGES  # noqa: SLF001
    found.abutting.extend(sorted(state._abutting))  # noqa: SLF001
    found.positions.extend(
        placed_pb2.Count(name=p, count=at)
        for p, at in state._positions.items()  # noqa: SLF001
    )
    found.lowerings = state._lowerings  # noqa: SLF001
    found.cuts_kept.extend(
        lowering_pb2.CutKept(choice=c, why=w)
        for c, w in state._cuts_kept.items()  # noqa: SLF001
    )
    found.vias_found.extend(sorted(state._vias_found))  # noqa: SLF001
    found.named_cuts.extend(
        cell_pb2.NamedCut(via=c.via, cut=shape(c.cut))
        for c in state._named_cuts  # noqa: SLF001
    )
    found.to_edges.extend(
        lowering_pb2.ToEdge(segment=g, side=edges[side], shape=shape(s))
        for g, side, s in state._to_edges  # noqa: SLF001
    )
    found.meeting.extend(
        lowering_pb2.Meeting(side=edges[side], shape=shape(s))
        for side, s in state._meeting  # noqa: SLF001
    )
    found.reserved_pads.extend(_rect(r) for r in state._reserved_pads)  # noqa: SLF001
    found.orders_found.extend(
        sorted(
            (
                statements_messages.message_of(o)
                for o in state._orders_found  # noqa: SLF001
            ),
            key=lambda m: m.SerializeToString(),
        )
    )
    found.choices.extend(
        lowering_messages.choices_message(c)
        for c in state._choices  # noqa: SLF001
    )
    found.fill_exclusions.extend(
        placed_pb2.FillExclusion(members=list(e.members), why=e.why)
        for e in state._fill_exclusions  # noqa: SLF001
    )


def _bytes(written: io.StringIO) -> bytes:
    return written.getvalue().encode("utf-8", "backslashreplace")


def _read(words: list[str], seen: _Seen) -> read_pb2.Read:
    args = draw_reference.parser().parse_args(words)
    script = args.script is not None
    seen.source = printed(
        Path(args.script).name if script else draw_reference.diagram_of(args).name
    )
    return read_pb2.Read(
        block=printed(args.block),
        pdk=printed(args.pdk),
        variant=printed(args.variant),
        script=script,
        source=seen.source,
        part=seen.part,
        parameters=seen.parameters,
        top=seen.top,
        children=[
            read_pb2.Read.Child(source=s, top=t, pdk=p) for s, t, p in seen.children
        ],
        subcells=[read_pb2.Read.Subcell(part=p, top=t) for p, t in seen.subcells],
    )


def rust(program: str, argv: list[bytes], work: Path) -> Outcome:
    """The program run on `argv`, with `--read` into `work`, given first, so
    that no `--` of `argv` makes it an argument."""
    written = work / "read.binpb"
    written.unlink(missing_ok=True)
    ran = subprocess.run(
        [program, b"--read=" + bytes(written), *argv],
        capture_output=True,
        check=False,
    )
    read = read_pb2.Read.FromString(written.read_bytes()) if written.exists() else None
    return _outcome(ran, read=read)


def rust_placed(program: str, argv: list[bytes], work: Path) -> Outcome:
    """The program run on `argv`, with `--placed` into `work`, given first."""
    written = work / "placed.binpb"
    written.unlink(missing_ok=True)
    ran = subprocess.run(
        [program, b"--placed=" + bytes(written), *argv],
        capture_output=True,
        check=False,
    )
    emitted = written.read_bytes() if written.exists() else None
    placed = placed_pb2.Placed.FromString(emitted) if emitted is not None else None
    return replace(_outcome(ran, placed=placed), placed_bytes=emitted)


def _outcome(
    ran: subprocess.CompletedProcess[bytes],
    read: read_pb2.Read | None = None,
    placed: placed_pb2.Placed | None = None,
) -> Outcome:
    """The outcome of the program's run `ran`, which wrote `read` or
    `placed`."""
    failed = None
    said = None
    # A traceback's own words are the program's last line, `draw: ...`.
    last = ran.stderr.removesuffix(b"\n").rpartition(b"\n")[2]
    if ran.returncode == 1 and last.startswith(b"draw: "):
        line = last.decode("utf-8").removeprefix("draw: ")
        at = [
            (line.find(f": {name}: "), name)
            for name in CLASSES
            if line.find(f": {name}: ") >= 0
        ]
        if at:
            where, name = min(at)
            failed = (name, line[:where])
            said = line[where + len(f": {name}: ") :]
    return Outcome(ran.returncode, ran.stdout, ran.stderr, read, failed, placed, said)


def differences(
    expected: Outcome, found: Outcome, failing: str | None = None
) -> list[str]:
    """How the program's outcome `found` differs from the Python's,
    `expected`: of a traceback, in its status, its stdout, its stderr before
    the traceback's own words, its class, and its input where the Python's
    error names it, or else where `failing` does; else in its status, its
    output and what it read or placed, each field of the state named where
    they differ (`placed_differences`)."""
    apart = _lowered_differences(expected, found)
    if apart:
        return apart
    if expected.failed is not None:
        if found.failed is None:
            return [f"Python ended in a {expected.failed[0]}, the program: {found}"]
        found_differs = []
        before = found.stderr.removesuffix(b"\n").rpartition(b"\n")[0]
        if before:
            before += b"\n"
        if (expected.status, expected.stdout, expected.stderr) != (
            found.status,
            found.stdout,
            before,
        ):
            found_differs.append(f"Python: {expected}\nthe program: {found}")
        if found.failed[0] != expected.failed[0]:
            found_differs.append(
                f"Python ended in a {expected.failed[0]}, the program in a "
                f"{found.failed[0]}"
            )
        wanted = expected.failed[1] if expected.failed[1] is not None else failing
        if wanted is not None and found.failed[1] != wanted:
            found_differs.append(
                f"Python failed on {wanted}, the program on {found.failed[1]}"
            )
        if expected.said != found.said:
            found_differs.append(
                f"Python said {expected.said!r}, the program {found.said!r}"
            )
        # The state that a failed `apply` left, where either holds one.
        if expected.placed is None or found.placed is None:
            if expected.placed is not found.placed:
                found_differs.append(
                    f"Python left {expected.placed}, the program {found.placed}"
                )
        else:
            found_differs += placed_differences(expected.placed, found.placed)
        return found_differs
    if (expected.status, expected.stdout, expected.stderr, expected.read) != (
        found.status,
        found.stdout,
        found.stderr,
        found.read,
    ):
        return [f"Python: {expected}\nthe program: {found}"]
    if expected.placed is None or found.placed is None:
        if expected.placed is not found.placed:
            return [f"Python placed {expected.placed}, the program {found.placed}"]
        return []
    return placed_differences(expected.placed, found.placed)


def _lowered_differences(expected: Outcome, found: Outcome) -> list[str]:
    """How the requests that the program handed the lowering's program, and
    the last result that it read, differ from the Python's: each request
    by its place, the first line of its text where they differ."""
    apart = []
    for at in range(max(len(expected.requests), len(found.requests))):
        wanted = expected.requests[at : at + 1]
        given = found.requests[at : at + 1]
        if wanted == given:
            continue
        if not wanted or not given:
            apart.append(
                f"request {at}: Python's {bool(wanted)}, the program's {bool(given)}"
            )
            continue
        lines = [
            str(lowering_pb2.LoweringRequest.FromString(r[0])).splitlines()
            for r in (wanted, given)
        ]
        first = next(
            (i for i, (a, b) in enumerate(zip(*lines, strict=False)) if a != b),
            min(map(len, lines)),
        )
        apart.append(
            f"request {at} differs at line {first}: Python "
            f"{lines[0][first : first + 1]}, the program {lines[1][first : first + 1]}"
        )
    return apart


def placed_differences(
    expected: placed_pb2.Placed, found: placed_pb2.Placed
) -> list[str]:
    """Each field of the state where the program's, `found`, differs from
    the Python's, `expected`."""
    fields = sorted(
        {(f.number, f.name) for f, _ in [*expected.ListFields(), *found.ListFields()]}
    )
    return [
        f"{name}: Python {getattr(expected, name)}, the program {getattr(found, name)}"
        for _, name in fields
        if getattr(expected, name) != getattr(found, name)
    ]
