# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Where a test finds a PDK's answers file of a set of readers, as the
answers action wrote it (answers.bzl), to give a check's command line, as
its action gives it."""

from __future__ import annotations

from pathlib import Path

from python.runfiles import runfiles


def path(pdk: str, answers: str) -> Path:
    """`pdk`'s answers file of the set `answers` (`ANSWERS` in
    answers.bzl), which must be in the runfiles: the test depends on
    `//ledare/pdk:answers_files`."""
    name = f"_main/ledare/pdk/{pdk}_{answers}_answers.binpb"
    files = runfiles.Create()
    located = files.Rlocation(name) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{name} is not in the runfiles; a test depends on "
            "//ledare/pdk:answers_files for it"
        )
    return Path(located)
