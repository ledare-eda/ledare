# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The drawing program (`draw`) run by draw_test on one command line, each
run's outcome as draw_test's expectations record it (draw_expected.py): its
exit status, its stdout and stderr, what it read, a traceback's class, input
and words, the drawing's state where it stopped, each request that it handed
the lowering's program, and the files that it left.

The program is run as a process, stopped at one of four points of its step by
a flag of its own, given first, so that no `--` of the command line makes it
an argument: with `--read` where it has read every input (`read`), with
`--placed` where it has placed the rows (`placed`), with `--lowered` where it
would finish the cell once what its lowering drew is applied (`lowered`), and
with `--checked` past `finish`'s checks (`checked`); or run whole, its files
written into a directory of their own (`written`).

Given runs of the lowering, the program's lowering's program is a stand-in
that its runfiles give it, a directory of them, as Bazel gives a program its
runfiles (`stand_in`): it keeps each request that it is handed and the flags
of the limits that it is given, in their order, replays a given run of a
request by its bytes, a test's change of what the lowering's program returned,
and hands any other request to the lowering's program itself, keeping the run
that it returned (`runs`), so that a test changes a result that the lowering's
program returned live (proposals/done/layout_in_rust.md, "draw_test, as recorded
expectations")."""

from __future__ import annotations

import hashlib
import os
import shutil
import subprocess
import sys
from collections.abc import Mapping
from dataclasses import dataclass, replace
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.draw import placed_pb2, read_pb2
from ledare.layout.routing.lowering import lower_stand_in

# The classes of the errors that end the program in a traceback's words,
# which it names on its last line, `draw: <input>: <class>: <words>`.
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


# A run of the lowering's program: its exit status, its stdout and its
# stderr.
Ran = tuple[int, bytes, bytes]


def printed(text: str) -> str:
    """`text` as the program's stderr writes it, each lone surrogate, a
    byte of no UTF-8 of an argument, as `\\udcXX`, as Python's did."""
    return text.encode("utf-8", "backslashreplace").decode("utf-8")


def held(path: str | bytes | os.PathLike[str]) -> str:
    """`path` as `pathlib` holds it, printed, as the program names an input
    that it read by a path that it held so."""
    return printed(str(Path(os.fsdecode(path))))


# Every file that the step writes, by its flag, each run writing it into a
# directory of its own, never where the build wrote it: of a block's own
# layout the GDS; the cells, the Drawing and, of a block's own layout, the
# circuit as drawn and the circuit; what its lowering chose, in the diagram's
# names (`--choices`); and what the lowering drew and the rows that it drew
# on (`--drawn`, `--lowered-rows`).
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

# Additive sidecar outputs redirected into `into` by `written_into` so build
# command lines never attempt to write outside the test sandbox, without
# altering `WRITTEN` expectations in `draw_test_expected.txtpb`.
_SIDECAR_OUTPUTS = (
    "--authored-interface-out",
    "--drawing-bindings",
    "--subcell-interface-out",
)


def written_into(argv: list[bytes], into: Path) -> list[bytes]:
    """`argv` with each file that the step writes in `into`, by its flag's
    name, in either of argparse's forms, `--cells=PATH` and `--cells PATH`,
    so that no run writes where the build wrote it."""
    found: list[bytes] = []
    k = 0
    while k < len(argv):
        word = argv[k]
        flag, given, _ = word.partition(b"=")
        name = os.fsdecode(flag)
        if (name in WRITTEN or name in _SIDECAR_OUTPUTS) and given:
            found.append(flag + b"=" + bytes(into / name.lstrip("-")))
        elif (name in WRITTEN or name in _SIDECAR_OUTPUTS) and k + 1 < len(argv):
            found += [word, bytes(into / name.lstrip("-"))]
            k += 1
        else:
            found.append(word)
        k += 1
    return found


# What stands where a run would write a file of `WRITTEN` and that is no
# file, a directory, which an expectation records as it does a file's bytes.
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


def read(program: str, argv: list[bytes], work: Path) -> Outcome:
    """The program run on `argv`, with `--read` into `work`."""
    written = work / "read.binpb"
    written.unlink(missing_ok=True)
    ran = subprocess.run(
        [program, b"--read=" + bytes(written), *argv],
        capture_output=True,
        check=False,
    )
    found = read_pb2.Read.FromString(written.read_bytes()) if written.exists() else None
    return _outcome(ran, read=found)


def placed(program: str, argv: list[bytes], work: Path) -> Outcome:
    """The program run on `argv`, with `--placed` into `work`."""
    written = work / "placed.binpb"
    written.unlink(missing_ok=True)
    ran = subprocess.run(
        [program, b"--placed=" + bytes(written), *argv],
        capture_output=True,
        check=False,
    )
    emitted = written.read_bytes() if written.exists() else None
    found = placed_pb2.Placed.FromString(emitted) if emitted is not None else None
    return replace(_outcome(ran, placed=found), placed_bytes=emitted)


def lowered(
    program: str,
    argv: list[bytes],
    work: Path,
    given: Mapping[bytes, Ran] | None,
    *,
    flag: bytes | None = b"--lowered",
    renames: Mapping[int, tuple[Path, Path]] | None = None,
    lower: Path | None = None,
) -> Outcome:
    """The program run on `argv`, with `--lowered` into `work`, or `flag`,
    given first, or none where it is None: of `given`, its lowering's
    program the stand-in that `work`'s `runfiles` give it, which replays
    each run of `given` by its request's bytes, hands any other request to
    the lowering's program itself, and keeps each request and its run
    (`stand_in`, `runs`), renaming `renames`' files as it handles their
    requests, the lowering's program `lower`, by default the runfiles'; of
    None, the program's own runfiles', the lowering's program
    itself, no request kept. An AssertionError where a run of `given` was
    replayed of no request that the program made, as a case's change that
    reached none would pass unseen, its request run live."""
    written = work / "lowered.binpb"
    written.unlink(missing_ok=True)
    env = dict(os.environ)
    files = work / "runfiles"
    if given is not None:
        stand_in(files, given, renames, lower)
        env = lower_stand_in.env_for(files)
    ran = subprocess.run(
        [program, *([flag + b"=" + bytes(written)] if flag is not None else []), *argv],
        capture_output=True,
        check=False,
        env=env,
    )
    requests: tuple[bytes, ...] = ()
    if given is not None:
        requests = tuple(_numbered(files / "requests"))
        unused = sorted(
            hashlib.sha256(r).hexdigest() for r in set(given) - set(requests)
        )
        if unused:
            raise AssertionError(
                "draw_runs: given runs of requests that the program never handed "
                f"the lowering's program, by their sha256: {', '.join(unused)}"
            )
    emitted = written.read_bytes() if written.exists() else None
    found = placed_pb2.Placed.FromString(emitted) if emitted is not None else None
    return replace(_outcome(ran, placed=found), requests=requests, placed_bytes=emitted)


def checked(
    program: str, argv: list[bytes], work: Path, given: Mapping[bytes, Ran] | None
) -> Outcome:
    """`lowered` with `--checked`: the program run on through `finish`'s
    checks, its state then, with what each check found."""
    return lowered(program, argv, work, given, flag=b"--checked")


def written(
    program: str,
    argv: list[bytes],
    work: Path,
    given: Mapping[bytes, Ran] | None,
    into: Path,
) -> tuple[Outcome, dict[str, Left]]:
    """The program run whole on `argv`, its files written into `into`, its
    lowering's program the stand-in of `given` (`lowered`): its outcome and
    the files that it left."""
    into.mkdir(parents=True, exist_ok=True)
    outcome = lowered(program, written_into(argv, into), work, given, flag=None)
    return outcome, files_of(into)


def runs(work: Path) -> dict[bytes, Ran]:
    """Each run that the stand-in of the last run in `work` gave, by its
    request's bytes: a given one replayed, or the lowering's program's own,
    as it returned it."""
    files = work / "runfiles"
    found: dict[bytes, Ran] = {}
    for number, request in enumerate(_numbered(files / "requests")):
        ran = files / "runs" / str(number)
        found[request] = (
            int(ran.with_suffix(".status").read_text()),
            ran.with_suffix(".stdout").read_bytes(),
            ran.with_suffix(".stderr").read_bytes(),
        )
    return found


def _numbered(directory: Path) -> list[bytes]:
    """The files of `directory`, each named by its number, in its order."""
    return [
        p.read_bytes() for p in sorted(directory.iterdir(), key=lambda p: int(p.name))
    ]


# The lowering's program as `lowered` stands it in: each request kept, in
# its order, with the flags that it is given, and its run, a given run of
# its bytes replayed, any other the lowering's program's own, as it returned
# it; its exit status, its stdout and its stderr passed on. lower_stand_in's
# launcher runs the test's own interpreter on it (`write_launcher`), as an
# interpreter's path within a test's runfiles runs past the 255 bytes that a
# `#!` line holds.
_STAND_IN = """import hashlib, os, subprocess, sys
# The program's own command line, `lower - -`, its request read from stdin
# and its result written to stdout, after the flags of its limits that the
# drawing program passes on, each `--name=value`; any other refused, status
# 2, as the program refuses it.
flags = sys.argv[1:-2]
if sys.argv[-2:] != ["-", "-"] or not all(f.startswith("--") and "=" in f for f in flags):
    sys.stderr.write("draw_runs: the stand-in of `lower` takes `- -`, not %r\\n" % sys.argv[1:])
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
given = os.path.join(root, "given", hashlib.sha256(request).hexdigest())
if os.path.exists(given + ".status"):
    with open(given + ".status") as status:
        code = int(status.read())
    with open(given + ".stdout", "rb") as out:
        stdout = out.read()
    with open(given + ".stderr", "rb") as said:
        stderr = said.read()
else:
    ran = subprocess.run(
        [{lower!r}, *sys.argv[1:]], input=request, capture_output=True, check=False
    )
    code, stdout, stderr = ran.returncode, ran.stdout, ran.stderr
kept = os.path.join(root, "runs", number)
with open(kept + ".status", "w") as status:
    status.write(str(code))
with open(kept + ".stdout", "wb") as out:
    out.write(stdout)
with open(kept + ".stderr", "wb") as said:
    said.write(stderr)
sys.stdout.buffer.write(stdout)
sys.stderr.buffer.write(stderr)
sys.stdout.flush()
sys.stderr.flush()
if code < 0:
    os.kill(os.getpid(), -code)
sys.exit(code)
"""


def stand_in(
    files: Path,
    given: Mapping[bytes, Ran],
    renames: Mapping[int, tuple[Path, Path]] | None = None,
    lower: Path | None = None,
) -> Path:
    """The runfiles `files` of a program whose lowering's program is a
    stand-in (`_STAND_IN`), made anew: the stand-in's place in them,
    lower_stand_in's `LOWER_RLOCATION`. It replays each run of `given` by
    its request's bytes and hands any other request to the lowering's
    program itself, `lower`, by default the test's runfiles' own. Each
    request that it is handed is kept in `files`' `requests`, in its order,
    the flags of the limits that it is given with it in `flags`, and the run
    that it gave in `runs`; as it handles the request of each number of
    `renames`, counted from 0, it renames that entry's first path to its
    second. Its launcher is lower_stand_in's (`write_launcher`), which
    writes its paths as their bytes, which may hold a byte of no UTF-8."""
    real = lower if lower is not None else _lower()
    shutil.rmtree(files, ignore_errors=True)
    launcher = files / lower_stand_in.LOWER_RLOCATION
    for directory in ("requests", "flags", "renames", "given", "runs"):
        (files / directory).mkdir(parents=True)
    for number, (old, new) in (renames or {}).items():
        (files / "renames" / str(number)).write_bytes(
            os.fsencode(old) + b"\0" + os.fsencode(new)
        )
    for request, (status, out, said) in given.items():
        ran = files / "given" / hashlib.sha256(request).hexdigest()
        ran.with_suffix(".status").write_text(str(status))
        ran.with_suffix(".stdout").write_bytes(out)
        ran.with_suffix(".stderr").write_bytes(said)
    script = files / "stand_in.py"
    script.write_text(
        _STAND_IN.format(root=str(files), launcher=str(launcher), lower=str(real))
    )
    return lower_stand_in.write_launcher(files, [sys.executable, script])


def _lower() -> Path:
    """The lowering's program itself, in the test's runfiles."""
    found = runfiles.Create()
    located = (
        found.Rlocation(lower_stand_in.LOWER_RLOCATION) if found is not None else None
    )
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{lower_stand_in.LOWER_RLOCATION} is not in the runfiles"
        )
    return Path(located)


def _outcome(
    ran: subprocess.CompletedProcess[bytes],
    read: read_pb2.Read | None = None,
    placed: placed_pb2.Placed | None = None,
) -> Outcome:
    """The outcome of the program's run `ran`, which wrote `read` or
    `placed`: of a traceback's words, its last line, `draw: <input>:
    <class>: <words>`, the class, the input and the words apart."""
    failed = None
    said = None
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
