# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Solver sessions' results that a sweep's variants share.

A sweep's variants simulate many sessions alike: a DC state's currents, an
activity's transients and the symmetry column's calibration are the
schematic's and the use's, which a sweep of widths keeps. So a sweep shares
a directory of results between its variants' processes (`share`), each
under its request and its models (`key`), which every simulation in process
reads (`execute`: the loop of a pool's stages', ledare/spec/stages.py, and a
call's answered alone, ledare/spec/data_run.py's), the first to ask
simulating it while the others wait. Each process takes its requests in
an order of its own (`spread`), so that variants checked at once simulate
different ones first and read each other's. It is the run's alone: the
sweep makes it for the run and removes it as the run ends, so that no
result of another kernel, ngspice or models is read. It is bounded
(`LIMIT_BYTES`), and best-effort: what it can't keep or read is simulated,
so it never fails a run. Only `share` turns it on, which nothing in a Bazel
action's program calls; a call site whose sessions no variant repeats
simulates them `alone`. A result read is the kernel's bytes, so a variant's
report is the same whatever it read.
"""

from __future__ import annotations

import contextlib
import contextvars
import fcntl
import hashlib
import os
import tempfile
from collections.abc import Iterator, Mapping, Sequence
from contextlib import contextmanager
from pathlib import Path
from typing import TypeVar

from ledare.sim import kernel, session_pb2

# The most that a run's shared results take on disk, beyond which the least
# recently used go first: several variants' results of the largest block
# here (a StrongARM variant's are about 0.25 GB on sky130A, a Monte Carlo
# session of it 18 MB), and a few percent of a disk. A sweep that changes
# the schematic reads none of its results again, and would keep them all.
LIMIT_BYTES = 4 << 30

T = TypeVar("T")

_directory: Path | None = None
_rank = 0
_ranks = 1
_alone: contextvars.ContextVar[bool] = contextvars.ContextVar(
    "ledare_sessions_alone", default=False
)


def share(directory: Path | None, rank: int = 0, ranks: int = 1) -> None:
    """Share sessions' results in this process through `directory`, which
    exists, or stop (None): a sweep's worker processes', which their
    executor's initializer calls, this one the `rank`th of the `ranks` that
    check variants at once."""
    global _directory, _rank, _ranks
    _directory, _rank, _ranks = directory, rank, ranks


def spread(items: Sequence[T]) -> list[T]:
    """`items`, in the order in which this process simulates them: where
    results are shared, from where its rank among the processes that check
    variants at once puts it, round to the start, so that those processes
    simulate different requests first and read each other's; as they are
    where none are shared."""
    if _directory is None or _ranks < 2 or len(items) < 2:
        return list(items)
    start = _rank % _ranks * len(items) // _ranks
    return [*items[start:], *items[:start]]


@contextmanager
def alone() -> Iterator[None]:
    """Within it, the sessions of this context and of the threads that
    `map_conditions` starts in it simulate without the shared results."""
    token = _alone.set(True)
    try:
        yield
    finally:
        _alone.reset(token)


def key(request: session_pb2.SessionRequest, model_root: Path) -> str:
    """Under what a result of `kernel.execute(request, model_root, ...)` is
    shared: every argument but ngspice, the environment and the timeout,
    which within a run don't change what it returns. A model root names the
    PDK's models or the copy that deals mismatch (`PreparedSession.
    mismatch_models`), which the request doesn't say."""
    found = hashlib.sha256(kernel.digest(request).encode())
    found.update(b"\0" + str(Path(model_root).resolve()).encode())
    return found.hexdigest()


def execute(
    request: session_pb2.SessionRequest,
    model_root: Path,
    ngspice: str,
    environment: Mapping[str, str],
    *,
    timeout: int | None,
) -> session_pb2.SessionResult:
    """`kernel.execute`, or where results are shared and its context isn't
    `alone`, the result shared for the request and `model_root`, which the
    first process or thread to ask simulates and keeps while the others wait
    for it. A failure of ngspice's is kept as well, and raised to every
    asker, but not a timeout, which a busy machine may make, nor the
    kernel's own I/O failure, an OSError (a full disk, too many open
    files), which says nothing of the session."""

    def simulate() -> session_pb2.SessionResult:
        return kernel.execute(
            request, model_root, ngspice, environment, timeout=timeout
        )

    directory = _directory
    if directory is None or _alone.get():
        return simulate()
    name = key(request, model_root)
    path, failed = directory / f"{name}.binpb", directory / f"{name}.failed"
    found = _kept(path, failed)
    if found is not None:
        return found
    try:
        lock = (directory / f"{name}.lock").open("w")
    except OSError:
        return simulate()
    with lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX)
        except OSError:
            return simulate()
        found = _kept(path, failed)
        if found is not None:
            return found
        try:
            result = simulate()
        except kernel.SimulationError as error:
            if not isinstance(error, kernel.SimulationTimeout):
                _keep(failed, str(error).encode())
            raise
        _keep(path, result.SerializeToString(deterministic=True))
        _evict(directory)
        return result


def _kept(path: Path, failed: Path) -> session_pb2.SessionResult | None:
    """The result kept at `path`, raising the failure kept at `failed`, or
    None where neither is, or what is can't be read."""
    try:
        message = failed.read_text()
    except OSError:
        pass
    else:
        raise kernel.SimulationError(message)
    try:
        data = path.read_bytes()
    except OSError:
        return None
    # Used, so that the least recently used go first (`_evict`).
    with contextlib.suppress(OSError):
        os.utime(path)
    return session_pb2.SessionResult.FromString(data)


def _keep(path: Path, payload: bytes) -> None:
    """`payload` at `path`, whole or not at all, where the disk allows."""
    try:
        handle, temporary = tempfile.mkstemp(dir=path.parent, suffix=".tmp")
    except OSError:
        return
    try:
        with os.fdopen(handle, "wb") as written:
            written.write(payload)
        os.replace(temporary, path)
    except OSError:
        Path(temporary).unlink(missing_ok=True)


def _evict(directory: Path) -> None:
    """The least recently used results of `directory` removed until what is
    left is within `LIMIT_BYTES`."""
    kept = []
    for path in directory.glob("*.binpb"):
        try:
            status = path.stat()
        except OSError:
            continue
        kept.append((status.st_mtime, status.st_size, path))
    total = sum(size for _, size, _ in kept)
    for _, size, path in sorted(kept):
        if total <= LIMIT_BYTES:
            break
        path.unlink(missing_ok=True)
        total -= size
