# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the build writes of a block for the Python that runs its schematic's
generator, read (docs/proposals/symbolic_block_macros.md, "The block's
description"): its generator file, which the framework's programs and the
drawers take by its path (`load_generator`), and its description, which tests
and tools read by the block's label (`load`).

    OTA = block.load("//blocks/ota:ota")
    parameters = OTA.parameters("sky130A", OtaParameters)
    schematic = OTA.generator(parameters, pdk)

A test or a tool depends on the block's `:<name>_description`, which has the
description, the generator file and the built files in its runfiles, and the
block's code, whose protos' modules and programs the generator needs. The
description is `testonly`, and the purity test refuses this module's
import, as block code may read no files.

A generator has one object in a process for each identity that its file
states (`identity`): the package of the block whose rule wrote it, its
schematic file, its parameters' message and its children's identities, which
is what the module that the build wrote of a schematic file was of. So two
blocks of one package on one schematic file (`ota` and `ota_low_offset`)
share a generator, a block and its variants do, and a block of another
package on the file has its own; and the comparisons by identity of the
children test, the matching check's origins, the sweep and a layout's child
cells hold as they did.
"""

from __future__ import annotations

import functools
import importlib
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from types import MappingProxyType
from typing import Any, TypeVar

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import parameters as parameters_lib
from ledare.block_pb2 import BlockDescription, SchematicGenerator
from ledare.schematic.procedural.script import ScriptGenerator

M = TypeVar("M", bound=Message)

# The extensions of a schematic file, whose name without one names its
# generator (script.bzl, `SCHEMATIC_KINDS`).
_EXTENSIONS = (".schi.star", ".schi")

# What a generator is one of, as `identity` gives it.
Identity = tuple[str, str, str, str, tuple[tuple[str, Any], ...]]

# Each generator that this process has made, by its identity.
_GENERATORS: dict[Identity, ScriptGenerator[Any]] = {}


class ProcessError(LookupError):
    """A process that a block has no built file on."""


def identity(message: SchematicGenerator) -> Identity:
    """What the generator of `message` is one of: the package of the block
    whose rule wrote it, its schematic file, its parameters' module and
    class, and its children's identities by their fields."""
    return (
        message.package,
        message.script,
        message.parameters_module,
        message.parameters_class,
        tuple((child.field, identity(child.generator)) for child in message.children),
    )


def generator(message: SchematicGenerator) -> ScriptGenerator[Any]:
    """The generator of `message`, one object for each identity in the
    process (`identity`), its children's alike: the parameters' class
    imported from its module, which the block's code carries."""
    key = identity(message)
    found = _GENERATORS.get(key)
    if found is not None:
        if found.text != message.text:
            raise ValueError(
                f"two generators of {message.script} in {message.package} hold "
                "different texts of the file, which one build can't write"
            )
        return found
    module = importlib.import_module(message.parameters_module)
    parameters_type = getattr(module, message.parameters_class)
    name = PurePosixPath(message.script).name
    stem = next(
        (name.removesuffix(e) for e in _EXTENSIONS if name.endswith(e)),
        name,
    )
    found = ScriptGenerator(
        stem,
        parameters_type,
        module=None,
        script=message.script,
        text=message.text,
        children={
            child.field: generator(child.generator) for child in message.children
        },
        host=message.host,
        finish=message.finish,
    )
    _GENERATORS[key] = found
    return found


def load_generator(path: Path | str) -> ScriptGenerator[Any]:
    """The generator of the generator file at `path`, a block's
    `<name>_generator.binpb`, as a program is given it (`generator`)."""
    return generator(SchematicGenerator.FromString(Path(path).read_bytes()))


def _located(path: str) -> Path:
    """The file at `path`, a path in the runfiles."""
    files = runfiles.Create()
    # The main repository's mapping, as a label of a test's own repository
    # names it, not this module's repository's.
    located = files.Rlocation(path, "") if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"cannot find {path} in the runfiles")
    return Path(located)


def description_path(label: str) -> str:
    """The path in the runfiles of the description of the block or variant
    `label`, "//blocks/ota:ota", "//blocks/ota" or "@repo//pkg:name":
    its `<name>_description.binpb`, which `:<name>_description` carries."""
    repository, separator, rest = label.partition("//")
    if not separator or not rest:
        raise ValueError(
            f"{label!r} is no block's label from a repository's root, as "
            '"//blocks/ota:ota"'
        )
    package, colon, name = rest.partition(":")
    if not colon:
        name = package.rpartition("/")[2]
    if not name:
        raise ValueError(f"{label!r} names no target")
    repository = repository.lstrip("@") or "_main"
    directory = f"{repository}/{package}" if package else repository
    return f"{directory}/{name}_description.binpb"


@dataclass(frozen=True)
class Description:
    """A block's or a variant's description: its label, `block`, its
    generator, and its built parameters and requirements on each of its
    `processes`, as every target of it uses them, by their paths in the
    runfiles."""

    block: str
    generator: ScriptGenerator[Any]
    processes: tuple[str, ...]
    parameters_message: str
    requirements_message: str
    _generator: str
    _parameters: Mapping[str, str]
    _requirements: Mapping[str, str]

    def generator_file(self) -> Path:
        """The block's generator file, a variant's its block's, for a tool
        that takes one, as the build's programs do."""
        return _located(self._generator)

    def parameters_file(self, process: str) -> Path:
        """The file of the parameters on `process`, one of `processes`, for
        a tool that reads a file. Raises ProcessError on another."""
        return _located(self._path(self._parameters, "parameters", process))

    def requirements_file(self, process: str) -> Path:
        """The file of the requirements on `process`, one of `processes`,
        for a tool that reads a file. Raises ProcessError on another, and
        for a block without a spec, which has no requirements."""
        return _located(self._path(self._requirements, "requirements", process))

    def parameters(self, process: str, message_type: type[M]) -> M:
        """The parameters on `process`, a message of `message_type`, the
        parameters' class, of their own, with their required fields,
        bounds and quantities checked."""
        return self._read(
            self._parameters,
            "parameters",
            process,
            message_type,
            self.parameters_message,
        )

    def requirements(self, process: str, message_type: type[M]) -> M:
        """The requirements on `process`, a message of `message_type`, the
        spec's requirements' class, of their own, as `parameters` reads
        them."""
        return self._read(
            self._requirements,
            "requirements",
            process,
            message_type,
            self.requirements_message,
        )

    def _path(self, files: Mapping[str, str], kind: str, process: str) -> str:
        if process not in files:
            raise ProcessError(
                f"{self.block} has no {kind} on {process}, only on "
                f"{', '.join(files) or 'none'}"
            )
        return files[process]

    def _read(
        self,
        files: Mapping[str, str],
        kind: str,
        process: str,
        message_type: type[M],
        expected: str,
    ) -> M:
        path = self._path(files, kind, process)
        descriptor = message_type.DESCRIPTOR
        assert descriptor is not None
        if descriptor.full_name != expected:
            raise TypeError(
                f"{self.block}'s {kind} are a {expected}, not a {descriptor.full_name}"
            )
        return parameters_lib.read_binary(
            _located(path),
            message_type,
            f"{self.block}'s {kind} on {process} ({path})",
        )


def read(message: BlockDescription) -> Description:
    """The description of `message`, its generator loaded from the
    runfiles (`load_generator`)."""
    return Description(
        block=message.block,
        generator=load_generator(_located(message.generator)),
        processes=tuple(process.name for process in message.processes),
        parameters_message=message.parameters_message,
        requirements_message=message.requirements_message,
        _generator=message.generator,
        _parameters=MappingProxyType(
            {process.name: process.parameters for process in message.processes}
        ),
        _requirements=MappingProxyType(
            {
                process.name: process.requirements
                for process in message.processes
                if process.requirements
            }
        ),
    )


@functools.cache
def load(label: str) -> Description:
    """The description of the block or variant `label`, "//blocks/ota:ota",
    from the runfiles of a test or a tool that depends on its
    `:<name>_description` (`description_path`)."""
    path = description_path(label)
    try:
        found = _located(path)
    except FileNotFoundError as error:
        raise FileNotFoundError(
            f"{error}: depend on the description of {label}, its `<name>_description`"
        ) from error
    return read(BlockDescription.FromString(found.read_bytes()))
