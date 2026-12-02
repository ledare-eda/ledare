# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the build writes of a block for the Python that runs its schematic's
generator, read (docs/proposals/done/symbolic_block_macros.md, "The block's
description"): its generator file, which the framework's programs and the
drawers take by its path (`load_generator`), and its description, which tests
and tools read by the block's label (`load`), whose `//` is the caller's
repository, or by its path in the runfiles (`load_description`).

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
schematic file, its parameters message's full name and its children's
identities, which is what the module that the build wrote of a schematic file
was of, and what the build's identity file states of it
(ledare/schematic/procedural/generator_file.rs). So two
blocks of one package on one schematic file (`ota` and `ota_low_offset`), of
one message and children, share a generator, a block and its variants do,
and a block of another package on the file has its own; and the comparisons
by identity of the children test, the matching check's origins, the sweep
and a layout's child cells hold as they did. Two threads that load an
identity first at once get one object, as its publication is one step
under a lock.
"""

from __future__ import annotations

import functools
import importlib
import threading
from collections.abc import Mapping, Sequence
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

# What a generator is one of, as `identity` gives it: its children by
# their objects, each its identity's one, which hash by their objects, so
# that a key's size and its hash's cost grow with its own fields alone, at
# any depth and with any sharing of a hierarchy.
Identity = tuple[str, str, str, tuple[tuple[str, ScriptGenerator[Any]], ...]]

# Each generator that this process has made, by its identity, with what
# its record held beside it, its text and its parameters' proto path,
# which a second record of the identity must hold too; `_LOCK` guards both,
# so that two threads that load one identity at once get one object.
_GENERATORS: dict[Identity, ScriptGenerator[Any]] = {}
_SOURCES: dict[Identity, tuple[str, str]] = {}
_LOCK = threading.Lock()


class ProcessError(LookupError):
    """A process that a block has no built file on."""


def _parameters_binding(record: SchematicGenerator.Generator) -> tuple[str, str]:
    """Python's `_pb2` module and top-level message class name derived from
    `record.parameters_proto` and `record.parameters_message`."""
    if not record.parameters_proto.endswith(".proto"):
        raise ValueError(
            f"{record.script}'s parameters_proto is {record.parameters_proto!r}, "
            "not a .proto file path"
        )
    module_name = (
        record.parameters_proto.removesuffix(".proto")
        .replace("-", "_")
        .replace("/", ".")
        + "_pb2"
    )
    class_name = record.parameters_message.rpartition(".")[2]
    if not class_name:
        raise ValueError(f"{record.script}'s parameters_message is empty")
    return module_name, class_name


def identity(
    record: SchematicGenerator.Generator,
    children: Mapping[str, ScriptGenerator[Any]],
) -> Identity:
    """What the generator of `record`, whose children's generators are
    `children`, each its identity's one object, is one of: the package of
    the block whose rule wrote it, its schematic file, its parameters
    message's full name, and its children by their fields. The pool's
    readings compare children by the same identity, which the build writes
    from the generator file (script.bzl, `generator_identity_action`), so
    the two can't disagree."""
    return (
        record.package,
        record.script,
        record.parameters_message,
        tuple(sorted(children.items())),
    )


def _made(
    record: SchematicGenerator.Generator,
    children: Mapping[str, ScriptGenerator[Any]],
) -> ScriptGenerator[Any]:
    """The generator of `record`, the one object of its identity in the
    process: made here and published unless another thread published one
    first, which is then returned, so that the cache's read and its write
    are one step."""
    key = identity(record, children)
    source = (record.text, record.parameters_proto)
    with _LOCK:
        found = _GENERATORS.get(key)
    if found is None:
        module_name, class_name = _parameters_binding(record)
        module = importlib.import_module(module_name)
        parameters_type = getattr(module, class_name)
        if parameters_type.DESCRIPTOR.full_name != record.parameters_message:
            raise ValueError(
                f"{record.script}'s parameters are a {record.parameters_message}, "
                f"but {module_name}.{class_name} is a "
                f"{parameters_type.DESCRIPTOR.full_name}"
            )
        name = PurePosixPath(record.script).name
        stem = next(
            (name.removesuffix(e) for e in _EXTENSIONS if name.endswith(e)),
            name,
        )
        made = ScriptGenerator(
            stem,
            parameters_type,
            module=None,
            script=record.script,
            text=record.text,
            children=children,
            host=record.host,
            finish=record.finish,
        )
        with _LOCK:
            found = _GENERATORS.setdefault(key, made)
            published = _SOURCES.setdefault(key, source)
    else:
        with _LOCK:
            published = _SOURCES[key]
    if published[0] != source[0]:
        raise ValueError(
            f"two generators of {record.script} in {record.package} hold "
            "different texts of the file, which one build can't write"
        )
    if published[1] != source[1]:
        raise ValueError(
            f"two generators of {record.script} in {record.package} name "
            f"different protos of {record.parameters_message}, "
            f"{published[1]} and {source[1]}"
        )
    return found


def _checked(table: Sequence[SchematicGenerator.Generator]) -> None:
    """Refuses a table that no writer writes, before any generator of it is
    made: a record's child that isn't a record after it, a field that a
    record names twice, a record that is another's twice, by its content
    and its children's, and a record that the first's hierarchy doesn't
    reach; one pass from the last record up and one from the first down,
    with no recursion."""
    if not table:
        raise ValueError("a generator file without a generator")
    # A record's children by their indices, which, as no record after it
    # is another's twice, stand for its children's content too.
    keys: dict[tuple[object, ...], int] = {}
    for index in reversed(range(len(table))):
        record = table[index]
        fields: set[str] = set()
        for child in record.children:
            if not index < child.generator < len(table):
                raise ValueError(
                    f"{record.script}'s child {child.field} is the generator file's "
                    f"record {child.generator}, which isn't after it in its table"
                )
            if child.field in fields:
                raise ValueError(
                    f"{record.script}'s record {index} names its child "
                    f"{child.field} twice"
                )
            fields.add(child.field)
        content = (
            record.package,
            record.script,
            record.text,
            record.parameters_message,
            record.parameters_proto,
            record.host,
            record.finish,
            tuple(sorted((child.field, child.generator) for child in record.children)),
        )
        earlier = keys.setdefault(content, index)
        if earlier != index:
            raise ValueError(
                f"the generator file's records {index} and {earlier} are one "
                f"generator of {record.script}, which a table holds once"
            )
    reached = [False] * len(table)
    reached[0] = True
    for index, record in enumerate(table):
        if not reached[index]:
            raise ValueError(
                f"the generator file's record {index}, of {record.script}, is no "
                "generator that its first places, at any depth"
            )
        for child in record.children:
            reached[child.generator] = True


def generator(message: SchematicGenerator) -> ScriptGenerator[Any]:
    """The block's generator of the generator file `message`, the first of
    its table, one object for each identity in the process (`identity`),
    its children's alike, built from the table's last record up, each
    child's before its parent's, with no recursion, so that no depth of a
    hierarchy limits it: the parameters' class imported from its module,
    which the block's code carries. A table that no writer writes is
    refused first (`_checked`)."""
    table = message.generators
    _checked(table)
    made: list[ScriptGenerator[Any] | None] = [None] * len(table)
    for index in reversed(range(len(table))):
        record = table[index]
        children: dict[str, ScriptGenerator[Any]] = {}
        for child in record.children:
            found = made[child.generator]
            assert found is not None
            children[child.field] = found
        made[index] = _made(record, children)
    first = made[0]
    assert first is not None
    return first


def load_generator(path: Path | str) -> ScriptGenerator[Any]:
    """The generator of the generator file at `path`, a block's
    `<name>_generator.binpb`, as a program is given it (`generator`)."""
    return generator(SchematicGenerator.FromString(Path(path).read_bytes()))


def _located(path: str, repository: str = "") -> Path:
    """The file at `path`, a path in the runfiles, whose first part, a
    repository, is canonical or one that `repository`'s mapping names: the
    main repository's by default, "", as the build writes a canonical
    path."""
    files = runfiles.Create()
    located = files.Rlocation(path, repository) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"cannot find {path} in the runfiles")
    return Path(located)


def _caller() -> str:
    """The canonical name of the repository of the code that called `load`,
    "" for the main repository, whose `//` a label of its means."""
    files = runfiles.Create()
    if files is None:
        return ""
    try:
        # This function, `load` and its caller.
        return files.CurrentRepository(frame=3)
    except ValueError:
        return ""


def description_path(label: str, repository: str = "") -> str:
    """The path in the runfiles of the description of the block or variant
    `label`, "//blocks/ota:ota", "//blocks/ota", "@repo//pkg:name" or
    "@@<canonical>//pkg:name": its `<name>_description.binpb`, which
    `:<name>_description` carries. `@@//` is the main repository's, `_main`
    in the runfiles, from any repository, as Bazel resolves it; `@//` is the
    main repository's from its own code alone, and refused from another
    repository's, where Bazel sees no repository of the empty name; `//` is
    `repository`'s, the canonical name of the label's writer's repository,
    "" for the main repository; `@repo` stays its apparent name, which the
    writer's repository's mapping resolves (`load`)."""
    written, separator, rest = label.partition("//")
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
    if written == "@" and repository:
        raise ValueError(
            f"{label!r} names the repository of the empty name, which the code "
            f"of {repository} sees none of: the main repository is "
            f'"@@//{rest}"'
        )
    if written in ("@", "@@"):
        found = "_main"
    elif written:
        found = written.lstrip("@")
    else:
        found = repository or "_main"
    directory = f"{found}/{package}" if package else found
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
def load_description(path: str, repository: str = "") -> Description:
    """The description at `path`, its path in the runfiles, as the build
    gives one, `$(rlocationpath :<name>_description_file)`, of a test's
    or a tool's runfiles; `repository` resolves its first part as
    `_located` does."""
    return read(BlockDescription.FromString(_located(path, repository).read_bytes()))


def load(label: str) -> Description:
    """The description of the block or variant `label`, "//blocks/ota:ota",
    from the runfiles of a test or a tool that depends on its
    `:<name>_description` (`description_path`): `//` is the repository of
    the code that calls it, as a label that it writes means, so that a
    test of another repository's finds its own blocks'."""
    repository = _caller()
    path = description_path(label, repository)
    try:
        return load_description(path, repository)
    except FileNotFoundError as error:
        raise FileNotFoundError(
            f"{error}: depend on the description of {label}, its `<name>_description`"
        ) from error
