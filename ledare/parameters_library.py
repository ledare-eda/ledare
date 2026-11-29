# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a block's parameters library runs: it reads the block's built
parameter and requirement files, typed by the block's messages.

Code that reads a block's parameters reads the block's built parameters,
`:<name>_<pdk>_parameters`, which are what the block's own targets use:
its parameter file with what `ledare_block` merges over it, and a
parent's children's filled in. The file in the block's package is only
part of that, so the code never builds a runfiles path to it. Its
requirements are `:<name>_<pdk>_requirements` alike.

ledare.bzl writes the library's module, `<name>_parameters.py`, which
makes a `Library` of the block's generator and spec and the files' paths
in the runfiles, and names its methods (see `ledare_block`):

    _LIBRARY = parameters_library.Library(_generator, _Spec, ...)

    PROCESSES = _LIBRARY.processes
    parameters = _LIBRARY.parameters
    ...

ty infers each function's type from the generator's and the spec's
messages (`Generator[P]` and `type[Spec[Any, R]]`), so a caller of
`ota_parameters.parameters` gets an `OtaParameters`. A block without a
spec makes `Parameters`, which has no requirements.
"""

from __future__ import annotations

from collections.abc import Mapping
from pathlib import Path
from types import MappingProxyType
from typing import Any, Generic, TypeVar, cast

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import parameters as parameters_lib
from ledare.schematic.schematic import Generator
from ledare.spec.spec import Spec, requirements_type

P = TypeVar("P", bound=Message)
R = TypeVar("R", bound=Message)
M = TypeVar("M", bound=Message)


class ProcessError(LookupError):
    """A process that a block has no built file on."""


class Files:
    """A block's built files of one kind, its parameters or its
    requirements, on each of its processes, by their paths in the
    runfiles (`$(rlocationpath)`)."""

    def __init__(self, source: str, kind: str, rlocations: Mapping[str, str]) -> None:
        # What the files are of, such as "//blocks/ota:ota", and which
        # kind, "parameters" or "requirements", as errors name them.
        self.source = source
        self.kind = kind
        self.rlocations: Mapping[str, str] = MappingProxyType(dict(rlocations))

    def path(self, process: str) -> Path:
        """The file on `process`, in the runfiles. Raises ProcessError,
        naming the processes that there are, for another."""
        if process not in self.rlocations:
            raise ProcessError(
                f"{self.source} has no {self.kind} on {process}, only on "
                f"{', '.join(self.rlocations) or 'none'}"
            )
        rlocation = self.rlocations[process]
        files = runfiles.Create()
        located = files.Rlocation(rlocation) if files is not None else None
        if located is None or not Path(located).exists():
            raise FileNotFoundError(f"{rlocation} is not in the runfiles")
        return Path(located)

    def read(self, process: str, message_type: type[M]) -> M:
        """The message on `process`, decoded afresh from its built `.binpb`
        file so that a caller may change it, with its required fields, bounds,
        and quantities checked."""
        return parameters_lib.read_binary(
            self.path(process),
            message_type,
            f"{self.source}'s {self.kind} on {process} ({self.rlocations[process]})",
        )


class Parameters(Generic[P]):
    """The built parameters of `source` on each process of `parameters`,
    of the message of `generator`."""

    def __init__(
        self, generator: Generator[P], source: str, parameters: Mapping[str, str]
    ) -> None:
        self._type = generator.parameters_type
        self._parameters = Files(source, "parameters", parameters)
        # The processes that it has parameters on, in BUILD's order.
        self.processes: tuple[str, ...] = tuple(parameters)

    def parameters(self, process: str) -> P:
        """The parameters on `process`, one of `processes`, a message of
        their own, with their required fields checked."""
        return self._parameters.read(process, self._type)

    def parameters_file(self, process: str) -> Path:
        """The file of the parameters on `process`, in the runfiles, for a
        tool that reads a file."""
        return self._parameters.path(process)


class Library(Parameters[P], Generic[P, R]):
    """A block's built parameters and requirements on each of its
    processes: the parameters of its generator's message, and the
    requirements of its spec's."""

    def __init__(
        self,
        generator: Generator[P],
        spec: type[Spec[Any, R]],
        source: str,
        parameters: Mapping[str, str],
        requirements: Mapping[str, str],
    ) -> None:
        super().__init__(generator, source, parameters)
        if list(requirements) != list(parameters):
            raise ValueError(
                f"{source} has parameters on {', '.join(parameters)}, but "
                f"requirements on {', '.join(requirements)}"
            )
        # The message that `spec` declares, `R`, which Spec's type
        # arguments give at run time.
        self._requirements_type = cast("type[R]", requirements_type(spec))
        self._requirements = Files(source, "requirements", requirements)

    def requirements(self, process: str) -> R:
        """The requirements on `process`, one of `processes`, a message of
        their own, which the spec reads."""
        return self._requirements.read(process, self._requirements_type)

    def requirements_file(self, process: str) -> Path:
        """The file of the requirements on `process`, in the runfiles, for
        a tool that reads a file."""
        return self._requirements.path(process)
