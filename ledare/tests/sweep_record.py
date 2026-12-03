# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the tests of Ledare's fixtures' sweeps (`ledare_sweep`) read of a
sweep's `<name>_all`: its record and its table, by their paths in the
runfiles, which the test is given as its arguments."""

from __future__ import annotations

from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.sweep import sweep_pb2


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(found)


def record(paths: Sequence[str]) -> sweep_pb2.SweepReport:
    """The record of `paths`, a sweep's `<name>_all`'s files."""
    (path,) = [_located(path) for path in paths if path.endswith(".txtpb")]
    return text_format.Parse(path.read_text(), sweep_pb2.SweepReport())


def table(paths: Sequence[str]) -> str:
    """The table of `paths`, a sweep's `<name>_all`'s files."""
    (path,) = [_located(path) for path in paths if path.endswith(".txt")]
    return path.read_text()
