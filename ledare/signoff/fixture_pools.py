# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The readings that a sign-off check's test fixture's pools' targets wrote
(fixture_pools.bzl), as a test reads them from its runfiles: of the pools
`<pool>` of a package, each check's, `<pool>/<check>.binpb`
(`signoff_fixture_pools`), and the symmetry check's, `<pool>.binpb`
(`signoff_fixture_symmetry`). A test depends on the targets as its data,
and a test that reads every check's file of a pool is given them by file
(`FILES`), as a runfiles manifest lists a target's files, not its
directory."""

from __future__ import annotations

import os
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles

# The environment variable of the readings' files that a test reads every
# check's file of, by their paths in the runfiles, apart with spaces, as its
# BUILD file gives them (`$(rlocationpaths :<pool>)`).
FILES = "FIXTURE_READINGS"


def _located(path: str) -> Path:
    return _rlocation(ledare_runfiles.own_path(path))


def _rlocation(location: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(location) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(
            f"{location} is not in the runfiles: the test depends on its pool's "
            "target as its data"
        )
    return Path(found)


def _runfile(path: str) -> bytes:
    return _located(path).read_bytes()


def readings(package: str, pool: str, check: str) -> bytes:
    """`check`'s readings of the fixture's pools `pool` of `package`."""
    return _runfile(f"{package}/{pool}/{check}.binpb")


def every_reading(package: str, pool: str) -> dict[str, bytes]:
    """Every check's readings of the fixture's pools `pool` of `package`,
    each file that its target wrote, by its check, in their names' order,
    of the files that the test is given (`FILES`). Raises
    FileNotFoundError where it is given none of the pool's."""
    prefix = ledare_runfiles.own_path(f"{package}/{pool}/")
    found = {
        location.removeprefix(prefix).removesuffix(".binpb"): _rlocation(
            location
        ).read_bytes()
        for location in sorted(os.environ.get(FILES, "").split())
        if location.startswith(prefix)
    }
    if not found:
        raise FileNotFoundError(
            f"{FILES} names no file of {prefix}: the test's BUILD file gives "
            f"it $(rlocationpaths :{pool})"
        )
    return found


def symmetry(package: str, pool: str) -> bytes:
    """The symmetry check's readings of the fixture's calibration `pool` of
    `package`."""
    return _runfile(f"{package}/{pool}.binpb")
