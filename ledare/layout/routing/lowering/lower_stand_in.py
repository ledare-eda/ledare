# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Shared runfiles stand-in helpers for intercepting the lowering program (`lower`).

The drawing program (`draw`) locates the lowering program at
`ledare/layout/routing/lowering/program/lower` in Ledare's repository
under `RUNFILES_DIR`.
Tests that need to intercept `lower` — to rewrite `Request.completion` and
record `(LoweringRequest, Result)` pairs against the real `lower` binary
(`framework_tests`' `proof_soundness_test`), to rename requests in `stick/cases`
and `framework_tests`, or to record the requests and flags that `draw` hands
`lower` (`draw_test`) — place an executable `/bin/sh` launcher there and point
`draw`'s `RUNFILES_DIR` at that directory.
"""

from __future__ import annotations

import contextlib
import os
import shutil
from collections.abc import Iterator, Mapping, Sequence
from pathlib import Path
from typing import Literal

from python.runfiles import runfiles

from ledare.layout.routing.lowering import lowering_pb2
from ledare.runfiles import own_path

# The lowering's program, by its place in the runfiles.
LOWER_RLOCATION = own_path("ledare/layout/routing/lowering/program/lower")
_PROXY_RLOCATION = own_path("ledare/layout/routing/lowering/lower_proxy")
_ENV_VARS = (
    "RUNFILES_DIR",
    "RUNFILES_MANIFEST_FILE",
    "RUNFILES_MANIFEST_ONLY",
    "TEST_SRCDIR",
)

CompletionName = Literal["rule", "reversed"]
RenameMode = Literal["reversed"]


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _quote_bytes(arg: bytes) -> bytes:
    """POSIX-shell single-quoted bytes, handling arbitrary non-UTF-8 paths."""
    return b"'" + arg.replace(b"'", b"'\\''") + b"'"


def write_launcher(files: Path, argv: Sequence[bytes | str | Path]) -> Path:
    """Writes an executable `/bin/sh` launcher at `files / LOWER_RLOCATION`
    that `exec`s `argv` followed by `"$@"`, preserving arbitrary path bytes."""
    lower = files / LOWER_RLOCATION
    lower.parent.mkdir(parents=True, exist_ok=True)
    quoted = b" ".join(
        _quote_bytes(arg if isinstance(arg, bytes) else os.fsencode(arg))
        for arg in argv
    )
    lower.write_bytes(b"#!/bin/sh\nexec " + quoted + b' "$@"\n')
    lower.chmod(0o755)
    return lower


def env_for(files: Path, base: Mapping[str, str] | None = None) -> dict[str, str]:
    """Copy of `base` (default `os.environ`) with `RUNFILES_DIR` pointed at
    `files` and the other runfiles variables cleared so Rust `runfiles`
    resolves `LOWER_RLOCATION` from `files` alone."""
    env = dict(os.environ if base is None else base)
    for name in _ENV_VARS[1:]:
        env.pop(name, None)
    env["RUNFILES_DIR"] = str(files)
    return env


@contextlib.contextmanager
def installed(files: Path) -> Iterator[None]:
    """Temporarily points `os.environ` at `files` (`env_for`) and restores all
    four runfiles variables on exit."""
    saved = {name: os.environ.get(name) for name in _ENV_VARS}
    try:
        for name in _ENV_VARS[1:]:
            os.environ.pop(name, None)
        os.environ["RUNFILES_DIR"] = str(files)
        yield
    finally:
        for name, value in saved.items():
            if value is None:
                os.environ.pop(name, None)
            else:
                os.environ[name] = value


def wrap_draw(wrapper: Path, *, draw_bin: Path, files: Path) -> Path:
    """Writes an executable `/bin/sh` wrapper at `wrapper` that runs
    `draw_bin` with `RUNFILES_DIR` pointed at `files` (and the other runfiles
    variables unset), leaving the caller process's environment untouched."""
    wrapper.parent.mkdir(parents=True, exist_ok=True)
    wrapper.write_bytes(
        b"#!/bin/sh\n"
        b"unset RUNFILES_MANIFEST_FILE RUNFILES_MANIFEST_ONLY TEST_SRCDIR\n"
        b"export RUNFILES_DIR="
        + _quote_bytes(os.fsencode(files))
        + b"\nexec "
        + _quote_bytes(os.fsencode(draw_bin))
        + b' "$@"\n'
    )
    wrapper.chmod(0o755)
    return wrapper


def proxy(
    files: Path,
    record_dir: Path,
    *,
    completion: CompletionName | None = None,
    rename: RenameMode | None = None,
    proxy_bin: Path | None = None,
    real_lower: Path | None = None,
) -> Path:
    """Builds a fresh stand-in runfiles directory at `files` whose `lower`
    runs `lower_proxy` against the real `lower` binary, optionally rewriting
    `Request.completion` to `completion` and/or reversing every non-reserved
    routing name (`rename="reversed"`, strictly unmapping `draw`'s consumed
    fields of any returned `Result.drawn` back to the caller's names on stdout
    while clearing diagnostic/owner fields), while recording every
    `(forwarded_request, flags, raw_result)` in `record_dir`."""
    resolved_proxy = proxy_bin if proxy_bin is not None else _runfile(_PROXY_RLOCATION)
    resolved_lower = real_lower if real_lower is not None else _runfile(LOWER_RLOCATION)
    shutil.rmtree(files, ignore_errors=True)
    record_dir.mkdir(parents=True, exist_ok=True)
    argv: list[bytes | str | Path] = [
        resolved_proxy,
        b"--real-lower=" + os.fsencode(resolved_lower),
        b"--record-dir=" + os.fsencode(record_dir),
    ]
    if completion is not None:
        argv.append(f"--completion={completion}")
    if rename is not None:
        argv.append(f"--rename={rename}")
    argv.append("--")
    return write_launcher(files, argv)


def _numbered(record_dir: Path, suffix: str) -> list[Path]:
    if not record_dir.exists():
        return []
    return sorted(
        record_dir.glob(f"*{suffix}"),
        key=lambda p: int(p.name.split(".", 1)[0]),
    )


def recorded_request_bytes(record_dir: Path) -> list[bytes]:
    """Raw bytes of every `LoweringRequest` recorded in `record_dir`, in call
    order."""
    return [p.read_bytes() for p in _numbered(record_dir, ".request.binpb")]


def recorded_requests(record_dir: Path) -> list[lowering_pb2.LoweringRequest]:
    """Every `LoweringRequest` recorded in `record_dir`, in call order."""
    return [
        lowering_pb2.LoweringRequest.FromString(raw)
        for raw in recorded_request_bytes(record_dir)
    ]


def recorded_flags(record_dir: Path) -> list[list[str]]:
    """The limit flags handed to `lower` on each recorded call, in call order."""
    return [p.read_text().splitlines() for p in _numbered(record_dir, ".flags.txt")]


def recorded_drawn(
    record_dir: Path,
) -> list[tuple[lowering_pb2.LoweringRequest, lowering_pb2.Result]]:
    """Every `(LoweringRequest, Result)` pair recorded in `record_dir` whose
    `Result` is `drawn`, in call order."""
    pairs: list[tuple[lowering_pb2.LoweringRequest, lowering_pb2.Result]] = []
    for res_path in _numbered(record_dir, ".result.binpb"):
        index = res_path.name.split(".", 1)[0]
        req_path = record_dir / f"{index}.request.binpb"
        result = lowering_pb2.Result.FromString(res_path.read_bytes())
        if result.WhichOneof("result") == "drawn":
            request = lowering_pb2.LoweringRequest.FromString(req_path.read_bytes())
            pairs.append((request, result))
    return pairs
