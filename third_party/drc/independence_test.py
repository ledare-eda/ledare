# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Every package source is independent of a particular user."""

from __future__ import annotations

import sys
from pathlib import Path

from python.runfiles import runfiles


def check_bytes(name: str, content: bytes) -> None:
    forbidden = "le" + "dare"
    if forbidden in name.lower() or forbidden.encode("ascii") in content.lower():
        raise AssertionError(f"package names a user: {name}")


def main() -> None:
    files = runfiles.Create()
    if files is None:
        raise AssertionError("runfiles were not supplied")
    paths: list[Path] = []
    for name in sys.argv[1:]:
        found = files.Rlocation(name)
        if found is None:
            raise AssertionError(f"missing runfile: {name}")
        path = Path(found)
        check_bytes(name, path.read_bytes())
        paths.append(path)
    if not paths or not any(path.name == "BUILD.bazel" for path in paths):
        raise AssertionError("source filegroups were not supplied")
    # Each subpackage must export its BUILD and its other source files.
    for path in paths:
        if path.name == "BUILD.bazel":
            if b"filegroup(" not in path.read_bytes():
                raise AssertionError(f"{path} has no source filegroup")


if __name__ == "__main__":
    main()
