# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Where a test finds a PDK's pools' answers file, as its action wrote it
(`ledare_pool_answers`, ledare/pool_answers.bzl), to give a pool check's
command line, as its action gives it."""

from __future__ import annotations

from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles


def path(pdk: str, answers: str) -> Path:
    """`pdk`'s answers file `<pdk>_<answers>_answers.binpb`, of `answers`
    "pool", its pools' answers, which must be in the runfiles: the test
    depends on `//ledare/pdk:answers_files`."""
    files = runfiles.Create()
    name = ledare_runfiles.own_path(f"pdks/{pdk}/{pdk}_{answers}_answers.binpb")
    located = files.Rlocation(name) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{name} is not in the runfiles; a test depends on "
            "//ledare/pdk:answers_files for it"
        )
    return Path(located)
