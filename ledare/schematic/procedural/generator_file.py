# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes a block's generator file, `<name>_generator.binpb`, a binary
`ledare.SchematicGenerator` (ledare/block.proto), from its schematic file, a
script, `<name>.schi.star`, or a drawn schematic, `<name>.schi`, for the
Python that builds the block's schematic: the framework's programs, the
drawers and the tests, which read it with ledare/block.py
(docs/proposals/symbolic_block_macros.md, "The block's description").

The file is a flat table of generators, the block's first: of each, the
schematic file's text, with its path for a problem's place; the Python
module and class of the parameters message, which the writer finds in the
descriptor set of the block's protos; its children's, by their indices in
the table; the package of the block whose rule wrote it, by which a
generator's identity tells two blocks' of one file apart where their
packages differ; and the paths in the runfiles of the file's front end's
program, the scripts' host or `schi_declarations`, and of the finish's. The
block's children's records, and theirs, come from the children's own
generator files, each record once however many places name it, so that no
depth of a hierarchy nests the message deeper (`generator`). So it names no
file, and a program that reads it needs neither the schematic file nor the
descriptor set, nor its children's files.

Usage (see `generator_file_action` in script.bzl):

    generator_file --script=<cdac.schi.star> --name=<blocks/cdac/cdac.schi.star>
        --package=<//blocks/cdac>
        --descriptors=<name_parameters_descriptors.binpb>
        --message=<the parameters message's full name>
        [--child=<field>=<the child's generator file> ...]
        --host=<the front end's path in the runfiles>
        --finish=<the finish's path in the runfiles> --output=<cdac_generator.binpb>

It fails, saying why, on a message that the descriptor set lacks, or that
another message holds, whose class no module gives by its name alone.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path, PurePosixPath
from typing import Any

from ledare.block_pb2 import GeneratorIdentity, SchematicGenerator
from ledare.descriptor_set import FILE_SET

# The extensions of a schematic file (script.bzl, `SCHEMATIC_KINDS`).
_EXTENSIONS = (".schi.star", ".schi")


class GeneratorError(Exception):
    """The generator file can't be written from the inputs, which says why."""


def python_class(descriptors: bytes, message: str) -> tuple[str, str]:
    """The Python module and class of `message`, a full name, of the
    FileDescriptorSet `descriptors`: protoc's module of the file that
    defines it, `blocks/cdac/cdac.proto`'s `blocks.cdac.cdac_pb2`, and the
    message's name."""
    files: Any = FILE_SET.FromString(descriptors)
    for file in files.file:
        prefix = f"{file.package}." if file.package else ""
        for top in file.message_type:
            if f"{prefix}{top.name}" == message:
                module = file.name.removesuffix(".proto").replace("/", ".")
                return f"{module}_pb2", top.name
            held = _held(top, f"{prefix}{top.name}", message)
            if held:
                raise GeneratorError(
                    f"{message} is a message that {held} holds, and a block's "
                    "parameters are a message of their file's own"
                )
    raise GeneratorError(
        f"the descriptor set of the block's protos has no message {message}: "
        "parameters_type is the full name of its parameters message, as "
        '"blocks.cdac.CdacParameters", which the build finds among the '
        "proto libraries in the block's `deps`"
    )


def _held(outer: Any, name: str, message: str) -> str | None:
    """The message, `outer` or one that it holds, that holds `message`,
    or None."""
    for nested in outer.nested_type:
        if f"{name}.{nested.name}" == message:
            return name
        found = _held(nested, f"{name}.{nested.name}", message)
        if found:
            return found
    return None


# A record's content with its children by the keys of their records'
# contents (`_keys`): equal for two records that are one generator, which
# the table holds once.
_Key = tuple[str, str, str, str, str, str, str, str, tuple[tuple[str, int], ...]]


def _content(
    record: SchematicGenerator.Generator, children: tuple[tuple[str, int], ...]
) -> _Key:
    return (
        record.package,
        record.script,
        record.text,
        record.parameters_message,
        record.parameters_module,
        record.parameters_class,
        record.host,
        record.finish,
        children,
    )


def _children(
    table: Sequence[Any], index: int, local: Sequence[int], what: str
) -> tuple[tuple[str, int], ...]:
    """The children of `table`'s record at `index` by their fields, each by
    its key, `local`'s, of the records after it, which the table must have
    there; `what` names the table in an error."""
    record = table[index]
    for child in record.children:
        if not index < child.generator < len(table):
            raise GeneratorError(
                f"{what} names its record {child.generator} as {record.script}'s "
                f"child {child.field}, which isn't after it in its table"
            )
    return tuple((child.field, local[child.generator]) for child in record.children)


def _order(root: int, edges: Sequence[tuple[tuple[str, int], ...]]) -> list[int]:
    """The keys' reverse post-order from `root`, its children taken by field,
    with no recursion: `root` first and every key before its children's."""
    post: list[int] = []
    seen = {root}
    stack: list[tuple[int, int]] = [(root, 0)]
    while stack:
        found, next_child = stack[-1]
        below = edges[found]
        if next_child < len(below):
            stack[-1] = (found, next_child + 1)
            child = below[next_child][1]
            if child not in seen:
                seen.add(child)
                stack.append((child, 0))
        else:
            stack.pop()
            post.append(found)
    return list(reversed(post))


def generator(
    *,
    package: str,
    script: str,
    text: str,
    message: str,
    parameters: tuple[str, str],
    children: Mapping[str, SchematicGenerator],
    host: str,
    finish: str,
) -> SchematicGenerator:
    """The generator file of the schematic file `script`, whose text is
    `text`, of a block of `package`: its parameters message's full name,
    `message`, and its module and class, `parameters`, its children's
    generator files by their fields, whose records it takes, and the paths
    in the runfiles of its front end's program, `host`, and the finish's,
    `finish`.

    Its table holds each distinct record once, the block's first and every
    record before its children's: each record's content is keyed by its
    children's keys, which number the distinct contents from the files'
    last records up, with no recursion, and the table is the keys' reverse
    post-order from the block's, its children taken by field."""
    if not PurePosixPath(script).name.endswith(_EXTENSIONS):
        raise GeneratorError(
            f"{script} is no schematic file: a drawn schematic, <name>.schi, or "
            "a script, <name>.schi.star"
        )
    module, name = parameters
    # Each distinct content's key, its record and its children's keys.
    keys: dict[_Key, int] = {}
    records: list[SchematicGenerator.Generator] = []
    edges: list[tuple[tuple[str, int], ...]] = []

    def key(
        record: SchematicGenerator.Generator, children: tuple[tuple[str, int], ...]
    ) -> int:
        content = _content(record, children)
        found = keys.get(content)
        if found is None:
            found = keys[content] = len(records)
            records.append(record)
            edges.append(children)
        return found

    roots: dict[str, int] = {}
    for field, file in sorted(children.items()):
        table = file.generators
        if not table:
            raise GeneratorError(f"the child {field}'s generator file has no generator")
        local: list[int] = [0] * len(table)
        for index in reversed(range(len(table))):
            local[index] = key(
                table[index],
                _children(table, index, local, f"the child {field}'s generator file"),
            )
        roots[field] = local[0]
    own = SchematicGenerator.Generator(
        package=package,
        script=script,
        text=text,
        parameters_message=message,
        parameters_module=module,
        parameters_class=name,
        host=host,
        finish=finish,
    )
    root = key(own, tuple(sorted(roots.items())))
    order = _order(root, edges)
    index_of = {found: index for index, found in enumerate(order)}
    written = SchematicGenerator()
    for found in order:
        record = written.generators.add()
        record.CopyFrom(records[found])
        del record.children[:]
        for field, child in edges[found]:
            record.children.add(field=field, generator=index_of[child])
    return written


def identity(message: SchematicGenerator) -> GeneratorIdentity:
    """What the generator of the generator file `message` is one of: its
    table with each record's identity alone, the package of the block
    whose rule wrote it, its schematic file, its parameters message and its
    children, each distinct identity once, in the reverse post-order of the
    block's, as `generator` orders a table, so that two generator files of
    one identity, whatever else they hold, have it in one set of bytes, and
    its size grows with the hierarchy's distinct generators alone."""
    table = message.generators
    if not table:
        raise GeneratorError("a generator file without a generator")
    keys: dict[tuple[str, str, str, tuple[tuple[str, int], ...]], int] = {}
    records: list[SchematicGenerator.Generator] = []
    edges: list[tuple[tuple[str, int], ...]] = []
    local: list[int] = [0] * len(table)
    for index in reversed(range(len(table))):
        record = table[index]
        # By field, as the loader keys a generator, whatever order the
        # table gives them in.
        children = tuple(sorted(_children(table, index, local, "the generator file")))
        content = (
            record.package,
            record.script,
            record.parameters_message,
            children,
        )
        found = keys.get(content)
        if found is None:
            found = keys[content] = len(records)
            records.append(record)
            edges.append(children)
        local[index] = found
    order = _order(local[0], edges)
    index_of = {found: index for index, found in enumerate(order)}
    written = GeneratorIdentity()
    for found in order:
        record = records[found]
        added = written.generators.add(
            package=record.package,
            script=record.script,
            parameters_message=record.parameters_message,
        )
        for field, child in edges[found]:
            added.children.add(field=field, generator=index_of[child])
    return written


def _child(argument: str) -> tuple[str, Path]:
    field, separator, path = argument.partition("=")
    if not separator or not field or not path:
        raise argparse.ArgumentTypeError(
            f"a child is <field>=<its generator file>, not {argument!r}"
        )
    return field, Path(path)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--script", required=True, type=Path)
    parser.add_argument("--name", required=True)
    parser.add_argument("--package", required=True)
    parser.add_argument("--descriptors", required=True, type=Path)
    parser.add_argument("--message", required=True)
    parser.add_argument("--child", action="append", default=[], type=_child)
    parser.add_argument("--host", required=True)
    parser.add_argument("--finish", required=True)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args(argv)
    children = dict(args.child)
    if len(children) != len(args.child):
        parser.error("a child's field is given twice")
    try:
        written = generator(
            package=args.package,
            script=args.name,
            text=args.script.read_text(encoding="utf-8"),
            message=args.message,
            parameters=python_class(args.descriptors.read_bytes(), args.message),
            children={
                field: SchematicGenerator.FromString(path.read_bytes())
                for field, path in children.items()
            },
            host=args.host,
            finish=args.finish,
        )
    except GeneratorError as error:
        print(f"{args.name}: {error}", file=sys.stderr)
        return 1
    args.output.write_bytes(written.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
