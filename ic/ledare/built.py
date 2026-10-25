"""The built parameter and requirement files that BUILD passes a test or
binary.

Code that reads a block's parameters reads the block's built parameters,
`:<name>_<pdk>_parameters`, which are what the block's own targets use:
its parameter file with what `ledare_block` merges over it (`parameters`).
The file in the block's package is only part of that, so the code never
builds a runfiles path to it. BUILD passes each built file as an argument,
`--parameters-file=<pdk>=$(rlocationpath <target>)`, with the target in
`data`, which `built_parameters` in ic/ledare/ledare.bzl writes; where a
test reads several blocks' parameters, it keys each `<name>:<pdk>`:

    _PARAMETERS = built_parameters(":ota", _PARAMETERS_FILES)

    py_test(
        name = "ota_layout_test",
        srcs = ["ota_layout_test.py"],
        args = _PARAMETERS.args,
        data = _PARAMETERS.data,
        deps = ["//ic/ledare:built", ...],
    )

`parameter_files()` takes those arguments out of `sys.argv`, so that
`unittest.main` or a binary's parser doesn't see them. A test calls it as
its module is imported, a binary before it parses its arguments; a
library that a test uses takes the files from the test, so that importing
it leaves `sys.argv` alone.

    _PARAMETER_FILES = built.parameter_files()

    def params(pdk: str) -> OtaParameters:
        return _PARAMETER_FILES.read(pdk, OtaParameters)

A block's requirements are alike: `:<name>_<pdk>_requirements`, passed as
`--requirements-file=<pdk>=...` (`built_requirements`), which
`requirement_files()` takes.

A key given twice takes its last file, so that `bazel run <binary> --
--parameters-file=sky130A=<absolute path>` reads another file in place
of BUILD's.
"""

from __future__ import annotations

import functools
import sys
from collections.abc import Mapping
from pathlib import Path
from types import MappingProxyType
from typing import TypeVar

from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import parameters

M = TypeVar("M", bound=Message)

PARAMETERS = "--parameters-file="
REQUIREMENTS = "--requirements-file="


class NotPassedError(LookupError):
    """A key for which BUILD passes no file."""


class BuiltFiles:
    """The files that BUILD passes with one flag, by key: the PDK, or
    `<name>:<pdk>`."""

    def __init__(self, flag: str, rlocations: Mapping[str, str]) -> None:
        self.flag = flag
        self.rlocations: Mapping[str, str] = MappingProxyType(dict(rlocations))

    def keys(self) -> list[str]:
        """The keys passed, in the order of the arguments."""
        return list(self.rlocations)

    def path(self, key: str) -> Path:
        """The file passed for `key`, in the runfiles."""
        if key not in self.rlocations:
            passed = ", ".join(sorted(self.rlocations)) or "none"
            raise NotPassedError(
                f"BUILD passes no {self.flag}{key}=...; it passes {passed} "
                "(see ic/ledare/built.py)"
            )
        rlocation = self.rlocations[key]
        files = runfiles.Create()
        located = files.Rlocation(rlocation) if files is not None else None
        if located is None or not Path(located).exists():
            raise FileNotFoundError(f"{rlocation} is not in the runfiles")
        return Path(located)

    def read(self, key: str, message_type: type[M]) -> M:
        """The message passed for `key`, parsed afresh, so that a test may
        change it, with its required fields checked."""
        return parameters.parse(
            self.path(key).read_text(), message_type, self.rlocations[key]
        )


def take(argv: list[str], flag: str = PARAMETERS) -> BuiltFiles:
    """The files that `argv` passes, as `<flag><key>=<rlocationpath>`, the
    last for a key given more than once, which it removes from `argv`,
    leaving the other arguments in their order."""
    rlocations: dict[str, str] = {}
    rest: list[str] = []
    for argument in argv:
        if not argument.startswith(flag):
            rest.append(argument)
            continue
        key, separator, rlocation = argument.removeprefix(flag).partition("=")
        if not key or not separator or not rlocation:
            raise ValueError(f"{argument}: expected {flag}<key>=<rlocationpath>")
        rlocations[key] = rlocation
    argv[:] = rest
    return BuiltFiles(flag, rlocations)


@functools.cache
def parameter_files() -> BuiltFiles:
    """The parameter files that BUILD passes this process, which the first
    call takes out of `sys.argv` (see `take`)."""
    return take(sys.argv, PARAMETERS)


@functools.cache
def requirement_files() -> BuiltFiles:
    """The requirement files that BUILD passes this process, which the
    first call takes out of `sys.argv` (see `take`)."""
    return take(sys.argv, REQUIREMENTS)
