# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Solver sessions' results that a test's simulations share in its process.

A test whose Monte Carlo samples simulate sessions alike, as the PDKs'
conformance tests, the stress subcircuits' test and `monte_carlo_test` do,
shares a directory of results (`share`), each under its request's bytes and
its set's models (`key`), which its simulations in process read (`solve`,
which the in-process adapter takes in place of `kernel.solve`), the first
thread to ask simulating it while the others wait. It is the test's alone:
the test makes it and removes it, so that no result of another solve
program, ngspice or models is read. It is bounded (`LIMIT_BYTES`), and
best-effort: what it can't keep or read is simulated, so it never fails a
simulation. Only `share` turns it on, which nothing in a Bazel action's
program calls. A result read is the solve program's files, copied into the
directory that its caller gives, so a report is the same whatever it read.

A result's directory there is whole whenever it is there under its key: it
is published by renaming a directory of all its files into place (`_keep`),
and evicted by renaming it away before it is removed (`_evict`), so that a
reader lists either all of a session's files or none, and a file that goes
while it copies fails its read, which then simulates (`_kept`).
"""

from __future__ import annotations

import contextlib
import fcntl
import hashlib
import os
import shutil
import tempfile
from collections.abc import Mapping, Sequence
from pathlib import Path

from ledare.sim import kernel, session_pb2

# The most that shared results take on disk, beyond which the least
# recently used go first: a few percent of a disk (a Monte Carlo session of
# the StrongARM is 18 MB on sky130A).
LIMIT_BYTES = 4 << 30

_directory: Path | None = None


def share(directory: Path | None) -> None:
    """Share sessions' results in this process through `directory`, which
    exists, or stop (None)."""
    global _directory
    _directory = directory


def key(request: bytes, model_root: Path) -> str:
    """Under what a result of `kernel.solve(request, ..., model_root, ...)`
    is shared: its request's bytes and its set's models, which within a run
    are all that change what it returns, not ngspice, the environment or the
    timeout. A model root names the directory of the set of models that the
    session simulates with (`PdkManifest.model_sets`), which the request doesn't
    say. Its plots' files are its request's, which names them."""
    found = hashlib.sha256(kernel.digest(request).encode())
    found.update(b"\0" + str(Path(model_root).resolve()).encode())
    return found.hexdigest()


def solve(
    request: bytes,
    plots: Sequence[str],
    model_root: Path,
    ngspice: str,
    environment: Mapping[str, str],
    *,
    timeout: int | None,
    directory: Path,
    program: str | None = None,
) -> session_pb2.SessionResult:
    """`kernel.solve`, or where results are shared, the result shared for
    the request and `model_root`, which the first thread to ask simulates
    and keeps while the others wait for it; either way the session's files
    in `directory`, the caller's, a fresh one of each session, absent or
    empty. A failure of ngspice's is kept as well, and raised to every
    asker, but not a timeout, which a busy machine may make, nor the solve
    program's own I/O failure, an OSError (a full disk, too many open
    files), which says nothing of the session."""

    def simulate() -> session_pb2.SessionResult:
        return kernel.solve(
            request,
            plots,
            model_root,
            ngspice,
            environment,
            timeout=timeout,
            directory=directory,
            program=program,
        )

    shared = _directory
    if shared is None:
        return simulate()
    name = key(request, model_root)
    path, failed = shared / name, shared / f"{name}.failed"
    found = _kept(plots, path, failed, directory)
    if found is not None:
        return found
    try:
        lock = (shared / f"{name}.lock").open("w")
    except OSError:
        return simulate()
    with lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX)
        except OSError:
            return simulate()
        found = _kept(plots, path, failed, directory)
        if found is not None:
            return found
        try:
            result = simulate()
        except kernel.SimulationError as error:
            if not isinstance(error, kernel.SimulationTimeout):
                _keep_failure(failed, str(error).encode())
            raise
        _keep(directory, path)
        _evict(shared)
        return result


def _emptied(directory: Path) -> None:
    """`directory` without the files that a read that failed copied."""
    for found in directory.iterdir():
        found.unlink()


def _kept(
    plots: Sequence[str], path: Path, failed: Path, directory: Path
) -> session_pb2.SessionResult | None:
    """The result kept in the directory `path`, its files copied into
    `directory`, which it makes where it isn't, raising the failure kept at
    `failed`, or None where neither is, or what is can't be read or lacks
    one of `plots`, the session's plots' files, which leaves `directory`
    empty."""
    try:
        message = failed.read_text()
    except OSError:
        pass
    else:
        raise kernel.SimulationError(message)
    try:
        directory.mkdir(exist_ok=True)
        for found in sorted(path.iterdir()):
            shutil.copyfile(found, directory / found.name)
        data = (directory / kernel.SESSION).read_bytes()
        # Every plot of the request copied, or none of it is a hit.
        for written in kernel.files(plots, directory)[1:]:
            if not written.is_file():
                raise FileNotFoundError(written)
    except OSError:
        with contextlib.suppress(OSError):
            _emptied(directory)
        return None
    # Used, so that the least recently used go first (`_evict`).
    with contextlib.suppress(OSError):
        os.utime(path)
    return session_pb2.SessionResult.FromString(data)


def _keep(source: Path, path: Path) -> None:
    """The session's files in `source` kept as the directory `path`, whole
    or not at all, where the disk allows."""
    try:
        temporary = Path(tempfile.mkdtemp(dir=path.parent, suffix=".tmp"))
    except OSError:
        return
    try:
        for found in sorted(source.iterdir()):
            shutil.copyfile(found, temporary / found.name)
        os.replace(temporary, path)
    except OSError:
        shutil.rmtree(temporary, ignore_errors=True)


def _keep_failure(path: Path, payload: bytes) -> None:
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
    left is within `LIMIT_BYTES`: each renamed away from its key first, so
    that no reader finds part of it there, and then removed."""
    kept = []
    for path in directory.iterdir():
        if not path.is_dir() or path.suffix in (".tmp", ".evicted"):
            continue
        try:
            status = path.stat()
            size = sum(found.stat().st_size for found in path.iterdir())
        except OSError:
            continue
        kept.append((status.st_mtime, size, path))
    total = sum(size for _, size, _ in kept)
    for _, size, path in sorted(kept):
        if total <= LIMIT_BYTES:
            break
        try:
            away = Path(tempfile.mkdtemp(dir=directory, suffix=".evicted"))
        except OSError:
            continue
        try:
            os.replace(path, away / path.name)
        except OSError:
            # Another thread or process took it first, or it can't be
            # moved: the directory made for it, empty, goes too.
            shutil.rmtree(away, ignore_errors=True)
            continue
        shutil.rmtree(away, ignore_errors=True)
        total -= size
