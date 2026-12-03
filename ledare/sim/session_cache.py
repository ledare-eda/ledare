# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Solver sessions' results that a test's simulations share in its process.

A test whose Monte Carlo samples simulate sessions alike, as the PDKs'
conformance tests and the stress subcircuits' test do, shares a directory
of results (`share`), each under its request and its models (`key`), which
every simulation in process reads (`execute`: the loop of a pool's
stages', ledare/spec/stages.py, and a call's answered alone,
ledare/spec/data_run.py's), the first thread to ask simulating it while
the others wait. It is the test's alone: the test makes it and removes it,
so that no result of another kernel, ngspice or models is read. It is
bounded (`LIMIT_BYTES`), and best-effort: what it can't keep or read is
simulated, so it never fails a simulation. Only `share` turns it on, which
nothing in a Bazel action's program calls. A result read is the kernel's
bytes, so a report is the same whatever it read.
"""

from __future__ import annotations

import contextlib
import fcntl
import hashlib
import os
import tempfile
from collections.abc import Mapping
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
    """`kernel.execute`, or where results are shared, the result shared for
    the request and `model_root`, which the first thread to ask simulates
    and keeps while the others wait for it. A failure of ngspice's is kept as well, and raised to every
    asker, but not a timeout, which a busy machine may make, nor the
    kernel's own I/O failure, an OSError (a full disk, too many open
    files), which says nothing of the session."""

    def simulate() -> session_pb2.SessionResult:
        return kernel.execute(
            request, model_root, ngspice, environment, timeout=timeout
        )

    directory = _directory
    if directory is None:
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
