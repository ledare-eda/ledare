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
their part once."""

from __future__ import annotations

import contextlib
import contextvars
import os
import tempfile
from collections.abc import Callable, Iterator, Mapping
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


def _file(shared: _Shared, of: object, kind: str, data: Callable[[], bytes]) -> Path:
    """The file of `of`'s `kind` (of readings, "readings", their message,
    or "pool", their pool's part read in process; of a cell, "cells", its
    library), written of `data()` once in `shared`'s directory, its bytes
    then dropped, for every check given them."""
    key = (id(of), kind)
    if key not in shared.files:
        path = shared.directory / f"{kind}_{len(shared.files)}.binpb"
        path.write_bytes(data())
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


def run(
    name: str,
    given: pool.Given,
    listing: Mapping[str, tuple[tuple[str, ...], str, str, tuple[str, ...], str]]
    | None,
    reported: tuple[type[BaseException], ...],
    signoff: bytes | None = None,
    cells: bool = False,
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
    the report's error. Raises what the program failed with, as its Python
    raised it."""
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
    ]
    inputs: dict[str, bytes | Path] = {
        "circuit": given.package.SerializeToString(),
        "descriptor": given.pdk.descriptor.SerializeToString(),
        "pool_answers": pool_answers.SerializeToString(),
    }
    if listing is not None:
        filled = pool.filled_descriptor(given, listing)
        answers = descriptor_answers.record(planned_estimates.Taken(filled, {}, {}))
        arguments.append("--answers={answers}")
        inputs["answers"] = answers.SerializeToString()
    if signoff is not None:
        arguments.append("--signoff={signoff}")
        inputs["signoff"] = signoff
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
            shared, readings, "readings", readings.message.SerializeToString
        )
        if readings._pool is None:
            # A file's, whole.
            return programs.run(name, arguments, inputs, ["report"])["report"]
        if _unread(readings):
            try:
                found = programs.run(
                    name, [*arguments, "--pool-part=deferred"], inputs, ["report"]
                )
                return found["report"]
            except programs.ProgramError as error:
                if error.status != DEFERRED:
                    raise
        part, refused = _part(readings, reported)
        if part is not None:
            arguments.append("--pool={pool}")
            inputs["pool"] = _file(shared, readings, "pool", part)
        else:
            assert refused is not None
            arguments.append("--pool-error={pool_error}")
            inputs["pool_error"] = refused.encode("utf-8", "surrogateescape")
        return programs.run(name, arguments, inputs, ["report"])["report"]
