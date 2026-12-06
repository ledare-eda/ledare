# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's passives fixture as its tests read it: what the build wrote of
`two_diodes` on each process (`extracted`), with the paths that Bazel gives
the files (`built_files`, BUILD.bazel), and its parameters there, from its
description (`parameters`)."""

from __future__ import annotations

from pathlib import Path

from python.runfiles import runfiles

from ledare import block
from ledare.tests.passives_fixture import built_files
from ledare.tests.passives_fixture.passives_fixture_pb2 import TwoDiodesParameters

TWO_DIODES = block.load("//ledare/tests/passives_fixture:two_diodes")


def runfile(rlocation: str) -> Path:
    """The file at `rlocation` in the runfiles."""
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def extracted(pdk: str) -> Path:
    """The typed result that the post-layout extraction of `two_diodes` on
    `pdk`, with resistance and the schematic's names, wrote in its build, a
    binary `ledare.Extraction`."""
    return runfile(built_files.FILES[f"two_diodes_{pdk}_extraction.binpb"])


def parameters(pdk: str) -> TwoDiodesParameters:
    """`two_diodes`' built parameters on `pdk`: its diodes' sizes, filled
    in from their target."""
    return TWO_DIODES.parameters(pdk, TwoDiodesParameters)
