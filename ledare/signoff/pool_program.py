"""A Rust program of a check that reads the electromigration check's pool,
run as a process on the files that its action reads, as a sweep and a test
measure a block with it (proposals/layout_in_rust.md, Decided 18), where
they called its Python's `measure` in process: `run` writes those files of
what `given` (signoff/pool.py's `Given`) has, the circuit, the readings,
the PDK's descriptor, and its sign-off file of a check that reads it, the
pool's programs' answers of its own limits, and the check's answers as its
action reads them or filled from Ledare's estimates that the check's
listing gives (`pool.filled_descriptor`), and runs the program by
programs.py's helper, which raises what it failed with as the Python
raised it. The program's side is pool_program.rs.

The readings are a file's as a test reads them, or built in process, as a
sweep builds them, whose pool's part is read where the check reads it,
once, and kept (readings.py's `_pool`, `_read`). Of those, the program is
run first on the readings without their pool's part: it exits `DEFERRED`
where its check reads the pool, and only then is the pool read, so that it
is read where the Python read it and nowhere else, as the diode bias of a
block without a diode and a check whose spec declares nothing read none.
The part is then given apart, its own file (`--pool`), whose fields stand
for the readings' own whole, as readings.py's `_pool_part` read a part of
`_pool`: its `read` unasked, its readings in place of any that the
readings hold, which protobuf's merge of the two would have kept. What
reading it raises that the check's Python reported (`reported`) the
program is given instead, the file of its words (`--pool-error`), which it
reports where its check reads the pool, so that empty words stop the
measuring as the Python's `except` did; anything else is raised, as the
Python raised it. Each file is written as it is serialized, and its bytes
dropped; within `sharing`, as a sweep runs a variant's checks, readings
that several checks are given are written once, for all of them, and
their pool's part once. A check's own part, the hot carriers' channels,
is read anew each time the check reads it, as the Python read it, and so
written anew of each reading, its file removed after the run.

The program is told that it runs in process (`--in-process`), so that its
report is the Python's `measure`'s, its error as the check gave it, never
naming a declined column, which only the action's did (pool.py's
`main`)."""

from __future__ import annotations

import contextlib
import contextvars
import os
import tempfile
from collections.abc import Callable, Iterable, Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path

from ledare.pdk import check_estimates, descriptor_answers, planned_estimates
from ledare.signoff import pool, programs
from ledare.signoff.readings import Readings

# A program's `report` command's arguments of the files that `run` writes,
# after the target and the PDK.
ARGUMENTS = (
    "--circuit={circuit}",
    "--descriptor={descriptor}",
    "--readings={readings}",
    "--pool-answers={pool_answers}",
    "--report={report}",
)

# The status that a program exits with where its check reads the pool, of
# readings without its part (`DEFERRED` in pool_program.rs).
DEFERRED = 3


@dataclass
class _Shared:
    """The files written within `sharing`: their directory, and each
    readings' file and each cell's, by the readings or the cell, which it
    keeps, so that no other's id takes their place."""

    directory: Path
    files: dict[tuple[int, str], tuple[object, Path]]


_shared: contextvars.ContextVar[_Shared | None] = contextvars.ContextVar(
    "_shared", default=None
)


@contextlib.contextmanager
def sharing() -> Iterator[None]:
    """Within it, each readings' file is written once, for every check that
    is given them, as a sweep gives a variant's checks that read the same
    of the pool the same readings, in a directory removed at its end: the
    test's temporary one where a test runs it (`TEST_TMPDIR`), else one of
    `tempfile`'s."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        token = _shared.set(_Shared(Path(directory), {}))
        try:
            yield
        finally:
            _shared.reset(token)


def _literal(words: str) -> str:
    """`words` as a literal of a template that `str.format` formats."""
    return words.replace("{", "{{").replace("}", "}}")


def _unread(readings: Readings) -> bool:
    """Whether `readings` were built in process with their pool's part still
    to read (readings.py's `_pool` and `_read`, as voltages.py's `pool_of`
    reads them)."""
    return readings._pool is not None and readings._read is None


# What serializes a part: its bytes, or its pieces in turn, which the file
# holds one after another, so that no copy of them all is held.
Data = Callable[[], bytes | Iterable[bytes]]


def _write(path: Path, data: Data) -> None:
    """The file at `path`, of `data()`."""
    found = data()
    if isinstance(found, bytes):
        path.write_bytes(found)
        return
    with path.open("wb") as file:
        for piece in found:
            file.write(piece)


def _file(shared: _Shared, of: object, kind: str, data: Data) -> Path:
    """The file of `of`'s `kind` (of readings, "readings", their message,
    or "pool", their pool's part read in process; of a cell, "cells", its
    library), written of `data()` once in `shared`'s directory, its bytes
    then dropped, for every check given them."""
    key = (id(of), kind)
    if key not in shared.files:
        path = shared.directory / f"{kind}_{len(shared.files)}.binpb"
        _write(path, data)
        shared.files[key] = (of, path)
    return shared.files[key][1]


def _part(
    readings: Readings, reported: tuple[type[BaseException], ...]
) -> tuple[Callable[[], bytes] | None, str | None]:
    """The pool's part of `readings` built in process, read once and kept,
    as what serializes it; or, of what reading it raises of `reported`, the
    error's words, which the check reports where it reads the pool, empty
    or not, as the Python's `except` did (the program's `--pool-error`)."""
    assert readings._pool is not None, "readings built in process"
    try:
        if readings._read is None:
            readings._read = readings._pool()
        part = readings._read
    except reported as error:
        # Not kept, as the Python read the pool again where it raised.
        return None, str(error)
    return part.SerializeToString, None


# What reads a part of readings built in process where the check reads it:
# what serializes the part, or the words of what reading it raised that the
# check reports (`_part`).
Reading = Callable[[], tuple[Data | None, str | None]]


@dataclass
class _Lazy:
    """A part of readings built in process that the program is given apart
    (`name`: "pool", the electromigration check's, or "channels", the hot
    carriers' own), and what reads it (`read`); still to give where
    `deferred`, which the program then asks for where its check reads
    it. A part `kept` once read is written once within `sharing`, for
    every check given the readings; one that isn't, anew each time, as
    what reads it may give another, and removed after the run (`fresh`)."""

    name: str
    read: Reading
    deferred: bool
    kept: bool

    def give(
        self,
        shared: _Shared,
        readings: Readings,
        arguments: list[str],
        inputs: dict[str, bytes | Path],
        fresh: list[Path],
    ) -> None:
        """The part, read now, given to the program: its file, or of what
        reading it raised, the file of its words."""
        part, refused = self.read()
        if part is not None:
            arguments.append(f"--{self.name}={{{self.name}}}")
            if self.kept:
                inputs[self.name] = _file(shared, readings, self.name, part)
            else:
                handle, name = tempfile.mkstemp(
                    prefix=f"{self.name}_", suffix=".binpb", dir=shared.directory
                )
                os.close(handle)
                fresh.append(Path(name))
                _write(fresh[-1], part)
                inputs[self.name] = fresh[-1]
        else:
            assert refused is not None
            arguments.append(f"--{self.name}-error={{{self.name}_error}}")
            inputs[f"{self.name}_error"] = refused.encode("utf-8", "surrogateescape")
        self.deferred = False


def run(
    name: str,
    given: pool.Given,
    listing: Mapping[str, tuple[tuple[str, ...], str, str, tuple[str, ...], str]]
    | None,
    reported: tuple[type[BaseException], ...],
    signoff: bytes | None = None,
    cells: bool = False,
    answers: bytes | Path | None = None,
    message: Callable[[], bytes] | None = None,
    channels: Reading | None = None,
    unrecorded: tuple[int, Exception] | None = None,
) -> bytes:
    """The report's bytes that the program at `name`, a path in the
    runfiles, writes of `given`, the check's answers filled from Ledare's
    estimates that `listing` gives where `given` names no answers file, of
    a check that reads answers of its own set (None of one that reads
    none), given the PDK's sign-off file, its bytes, where it reads it
    (`signoff`), and the cells that the layout action drew, its library, of
    a check that reads them (`cells`, `Given.drawn`); run first without the
    pool's part of readings still to read, which it reads only where the
    program's check reads it; what reading the pool raises of `reported`
    the report's error. A check that reads answers of its own file is given
    them as they are (`answers`, the hot carriers' filled catalogue), and a
    check of readings of its own writes them of `message` (the hot carriers'
    `HotCarriersReadings`, which hold the pool's readings), its own pool's
    part, of readings built in process, read where the check reads it,
    after the electromigration check's (`channels`). Of such answers made in
    process, the first fill whose record couldn't be made, and what making
    it raised (`unrecorded`): the program asks for it where its check makes
    that record, and reports what of `reported` it raised, and else it is
    raised there. Raises what the program failed with, as its Python raised
    it."""
    # The cells first, as the Python's `measure` asked for them.
    drawn = given.drawn() if cells else None
    own = check_estimates.Filled(given.pdk.descriptor.signoff, ())
    pool_answers = descriptor_answers.record(planned_estimates.Taken(own, {}, {}))
    # The target and the PDK as literal words, their braces escaped, as
    # programs.py's `run` formats each argument once.
    arguments = [
        "report",
        f"--block={_literal(given.target)}",
        f"--pdk={_literal(given.pdk.name)}",
        *ARGUMENTS,
        "--in-process",
    ]
    inputs: dict[str, bytes | Path] = {
        "circuit": given.package.SerializeToString(),
        "descriptor": given.pdk.descriptor.SerializeToString(),
        "pool_answers": pool_answers.SerializeToString(),
    }
    if listing is not None:
        filled = pool.filled_descriptor(given, listing)
        recorded = descriptor_answers.record(planned_estimates.Taken(filled, {}, {}))
        arguments.append("--answers={answers}")
        inputs["answers"] = recorded.SerializeToString()
    if answers is not None:
        arguments.append("--answers={answers}")
        inputs["answers"] = answers
    if signoff is not None:
        arguments.append("--signoff={signoff}")
        inputs["signoff"] = signoff
    if unrecorded is not None:
        first, error = unrecorded
        arguments.append(f"--unrecorded={first}")
        if isinstance(error, reported):
            # Empty or not, the words stop the measuring, as the Python's
            # `except` did.
            arguments.append("--unrecorded-error={unrecorded_error}")
            inputs["unrecorded_error"] = str(error).encode("utf-8", "surrogateescape")
    with contextlib.ExitStack() as stack:
        shared = _shared.get()
        if shared is None:
            directory = stack.enter_context(
                tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR"))
            )
            shared = _Shared(Path(directory), {})
        if drawn is not None:
            cell, pdk = drawn, given.pdk.name
            arguments.append("--cells={cells}")
            inputs["cells"] = _file(
                shared, cell, "cells", lambda: cell._library_bytes(pdk)
            )
        readings = given.readings
        inputs["readings"] = _file(
            shared, readings, "readings", message or readings.message.SerializeToString
        )
        # The parts apart, in the order that the check reads them: the
        # electromigration check's pool's, then the check's own. The
        # program exits `DEFERRED` where its check reads the first that it
        # isn't given, which is then read, and the program run again.
        parts: list[_Lazy] = []
        if readings._pool is not None:
            parts.append(
                _Lazy(
                    "pool",
                    lambda: _part(readings, reported),
                    _unread(readings),
                    kept=True,
                )
            )
        if channels is not None:
            parts.append(_Lazy("channels", channels, True, kept=False))
        fresh: list[Path] = []
        stack.callback(lambda: [path.unlink(missing_ok=True) for path in fresh])
        for lazy in parts:
            if not lazy.deferred:
                lazy.give(shared, readings, arguments, inputs, fresh)
        while True:
            deferred = [lazy for lazy in parts if lazy.deferred]
            asked = [f"--{lazy.name}-part=deferred" for lazy in deferred]
            try:
                found = programs.run(name, [*arguments, *asked], inputs, ["report"])
                return found["report"]
            except programs.ProgramError as error:
                if error.status != DEFERRED:
                    raise
                if not deferred:
                    # The check made the record that couldn't be made, all
                    # its parts given: what making it raised, as there.
                    if unrecorded is None or isinstance(unrecorded[1], reported):
                        raise
                    raise unrecorded[1] from None
            deferred[0].give(shared, readings, arguments, inputs, fresh)
