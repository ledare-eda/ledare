# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The `.bzl` files of the source tree as the tests of what Ledare's
framework names read them (`pdk_bzl_names_test`, `toolbox_bzl_labels_test`):
each file by its path under the repository, and which are a test's, a
fixture's or a test helper's, which neither test reads."""

from __future__ import annotations

import os
from pathlib import Path

from python.runfiles import runfiles


def is_test_bzl(relative: str) -> bool:
    """Whether `relative` (under `ledare/`) is a test, fixture or test helper."""
    if relative.startswith("ledare/tests/"):
        return True
    parts = Path(relative).parts
    if "testing" in parts:
        return True
    name = Path(relative).name
    return (
        name.endswith("_test.bzl")
        or name.endswith("_testing.bzl")
        or name.endswith("_fixture.bzl")
        or name.endswith("_fixtures.bzl")
        or name.startswith("fixture_")
        or name.startswith("check_fixtures")
    )


def locate(rlocation: str) -> Path:
    """The file of the runfiles' `rlocation`."""
    files = runfiles.Create()
    if files is None:
        raise AssertionError("runfiles were not supplied")
    found = files.Rlocation(rlocation)
    if found is None:
        raise FileNotFoundError(rlocation)
    return Path(found)


def framework_bzl_files() -> list[tuple[str, Path]]:
    """Each `.bzl` file of `ledare/` that isn't a test's, by its path under
    the repository, in order, of the runfiles' `@bzl_sources//:files`, which
    the environment's `BZL_SOURCES` names."""
    found = []
    for rlocation in sorted(path for path in os.environ["BZL_SOURCES"].split() if path):
        _, _, relative = rlocation.partition("/")
        if relative.startswith("ledare/") and not is_test_bzl(relative):
            found.append((relative, locate(rlocation)))
    return found
