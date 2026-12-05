# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A Rust program of a check that reads the electromigration check's pool,
run as a process on the files that its action reads, as a sweep and a test
measure a block with it (proposals/done/layout_in_rust.md, Decided 18), where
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
import re
import tempfile
from collections.abc import Callable, Collection, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from ledare.pdk import (
    check_estimates,
    descriptor_answers,
    descriptor_answers_pb2,
    estimated_figure_pb2,
    planned_estimates,
)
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


def words_of(error: BaseException) -> bytes:
    """The words of `error`, which a check reports, as its report's message
    holds them: `str(error)` in UTF-8, strictly, so that what formatting
    them raises, or encoding them, as a lone surrogate, raises as where the
    Python assigned them to its report, within its `except`; a `str` of
    an `encode` of its own encoded as `str`, as protobuf encoded the text
    itself."""
    return str.encode(str(error), "utf-8")


def _handling(error: BaseException) -> bytes:
    """`words_of(error)`, formatted while `error` is the exception being
    handled, as the Python formatted the words within its `except`, so that
    what formatting them raises has the context that it had there; the
    error's own traceback and context kept as they were."""
    kept = (error.__traceback__, error.__context__, error.__suppress_context__)
    try:
        try:
            raise error
        except BaseException:
            return words_of(error)
    finally:
        error.__traceback__, error.__context__, error.__suppress_context__ = kept


def _part(
    readings: Readings, reported: tuple[type[BaseException], ...]
) -> tuple[Callable[[], bytes] | None, bytes | None]:
    """The pool's part of `readings` built in process, read once and kept,
    as what serializes it; or, of what reading it raises of `reported`, the
    error's words (`words_of`), which the check reports where it reads the
    pool, empty or not, as the Python's `except` did (the program's
    `--pool-error`)."""
    assert readings._pool is not None, "readings built in process"
    try:
        if readings._read is None:
            readings._read = readings._pool()
        part = readings._read
    except reported as error:
        # Not kept, as the Python read the pool again where it raised.
        return None, words_of(error)
    return part.SerializeToString, None


# What reads a part of readings built in process where the check reads it:
# what serializes the part, or the words of what reading it raised that the
# check reports (`_part`).
Reading = Callable[[], tuple[Data | None, bytes | None]]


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
            inputs[f"{self.name}_error"] = refused
        self.deferred = False


# The line that a program writes where its check asks for a record that
# couldn't be made, before it exits `DEFERRED` (pool_program.rs's
# `unrecorded_line`).
_UNRECORDED = re.compile(r"^unrecorded fill (\d+)$", re.MULTILINE)


def recorded(
    fills: Sequence[check_estimates.Fill],
) -> tuple[list[estimated_figure_pb2.EstimatedFigure], dict[int, Exception]]:
    """`fills`, made in process, as an answers file keeps them: each fill's
    record, and of each whose record couldn't be made, what making it
    raised, by its index, its record holding its hazard, figure and field
    alone, which a check reads of it before it asks for its record; so that
    the program raises what the Python raised where its check made that
    record, and nowhere else (check_estimates.py's `Fill.words`)."""
    records: list[estimated_figure_pb2.EstimatedFigure] = []
    unmade: dict[int, Exception] = {}
    for k, fill in enumerate(fills):
        try:
            records.append(fill.record)
            continue
        except Exception as error:  # noqa: BLE001 - raised where it's asked
            unmade[k] = error
        records.append(
            estimated_figure_pb2.EstimatedFigure(
                hazard=fill.hazard, figure=fill.figure, field=fill.field
            )
        )
    return records, unmade


def run(
    name: str,
    given: pool.Given,
    estimate_answers: Collection[str] | None,
    reported: tuple[type[BaseException], ...],
    signoff: bytes | None = None,
    cells: bool = False,
    answers: bytes | Path | None = None,
    message: Callable[[], bytes] | None = None,
    channels: Reading | None = None,
    unrecorded: Mapping[int, Exception] | None = None,
    records_reported: tuple[type[BaseException], ...] | None = None,
    limits: bool = False,
    in_process: bool = True,
    configs: Sequence[bytes | Path] = (),
    kind: str | None = None,
) -> bytes:
    """The report's bytes that the program at `name`, a path in the
    runfiles, writes of `given`, the check's answers filled from the PDK
    package's estimates of `estimate_answers` where `given` names no answers
    file, of a check that reads answers of its own set (None of one that reads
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
    after the electromigration check's (`channels`). Of answers made in
    process, `estimate_answers`' or such a check's own, each fill whose record
    couldn't be made, and what making it raised (`recorded`; `unrecorded`,
    of the check's own): where the program's check asks for that record,
    it reports what it raised of `records_reported`, the errors that the
    check reports where it makes its records (`reported` unless given; none
    of the voltage check, which made them before its `try`), and else it
    is raised there, as the Python raised it. A check whose own answers
    hold the electromigration limits, the electromigration check's, is given
    no answers of the pool's programs (`limits`); and one run as its action
    runs it, not `in_process`, names a declined column in its error, as the
    action's did. Raises what the program failed with, as its Python raised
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
        *(a for a in ARGUMENTS if not (limits and a.startswith("--pool-answers="))),
        *(["--in-process"] if in_process else []),
    ]
    inputs: dict[str, bytes | Path] = {
        "circuit": given.package.SerializeToString(),
        "descriptor": given.pdk.descriptor.SerializeToString(),
    }
    if not limits:
        inputs["pool_answers"] = pool_answers.SerializeToString()
    unmade: dict[int, Exception] = dict(unrecorded or {})
    if estimate_answers is not None:
        filled = pool.filled_descriptor(given, estimate_answers)
        records, unmade = recorded(filled.fills)
        found = descriptor_answers_pb2.DescriptorAnswers(
            answers=filled.answers, fills=records
        )
        arguments.append("--answers={answers}")
        inputs["answers"] = found.SerializeToString()
    if answers is not None:
        arguments.append("--answers={answers}")
        inputs["answers"] = answers
    if signoff is not None:
        arguments.append("--signoff={signoff}")
        inputs["signoff"] = signoff
    for i, config in enumerate(configs):
        arguments.append(f"--config={{config_{i}}}")
        inputs[f"config_{i}"] = config
    reports = reported if records_reported is None else records_reported
    # What each unmade fill raises where the check asks for its record: what
    # making it raised, of an error that the check doesn't report there; or
    # of one that it reports, what formatting or encoding its words raised
    # (`words_of`), as the Python raised it within its `except`, where it
    # assigned them. Of the others the words, which the program reports.
    refusals: dict[int, BaseException] = {}
    for k, error in sorted(unmade.items()):
        arguments.append(f"--unrecorded={k}")
        if not isinstance(error, reports):
            refusals[k] = error
            continue
        try:
            words = _handling(error)
        except Exception as failure:  # noqa: BLE001 - raised where it's asked
            # Another `BaseException`, as an interrupt, isn't held back.
            refusals[k] = failure
            continue
        # Empty or not, the words stop the measuring, as the Python's
        # `except` did.
        arguments.append(f"--unrecorded-error={k}:{{unrecorded_error_{k}}}")
        inputs[f"unrecorded_error_{k}"] = words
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
        serialized = message or readings.message.SerializeToString
        if kind is not None and message is None:
            stated = type(readings.message)()
            stated.CopyFrom(readings.message)
            setattr(stated, "kind", kind)
            serialized = stated.SerializeToString
        inputs["readings"] = _file(
            shared,
            readings,
            "readings" if kind is None else f"readings_{kind}",
            serialized,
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
            refused: BaseException | None = None
            try:
                found = programs.run(name, [*arguments, *asked], inputs, ["report"])
                return found["report"]
            except programs.ProgramError as error:
                if error.status != DEFERRED:
                    raise
                asked_fill = _UNRECORDED.search(str(error))
                if asked_fill is not None and int(asked_fill[1]) in refusals:
                    # The check asked for a record that couldn't be made,
                    # whatever parts it has yet to read: what it raised
                    # there, raised below, outside this handler, its cause
                    # and context its own.
                    refused = refusals[int(asked_fill[1])]
                elif not deferred:
                    raise
            if refused is not None:
                # Its context its own, as where the Python raised it, not
                # a caller's whose handler is active.
                kept = (refused.__context__, refused.__suppress_context__)
                try:
                    raise refused
                finally:
                    refused.__context__, refused.__suppress_context__ = kept
            deferred[0].give(shared, readings, arguments, inputs, fresh)
