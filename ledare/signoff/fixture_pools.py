# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The readings that a sign-off check's test fixture's pools' targets wrote
(fixture_pools.bzl), as a test reads them from its runfiles: of the pools
`<pool>` of a package, each check's, `<pool>/<check>.binpb`
(`signoff_fixture_pools`), and the symmetry check's, `<pool>.binpb`
(`signoff_fixture_symmetry`). A test depends on the targets as its data."""

from __future__ import annotations

from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles


def _located(path: str) -> Path:
    location = ledare_runfiles.own_path(path)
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
    each file that its target wrote, by its check, in their names'
    order."""
    return {
        path.name.removesuffix(".binpb"): path.read_bytes()
        for path in sorted(_located(f"{package}/{pool}").iterdir())
    }


def symmetry(package: str, pool: str) -> bytes:
    """The symmetry check's readings of the fixture's calibration `pool` of
    `package`."""
    return _runfile(f"{package}/{pool}.binpb")
