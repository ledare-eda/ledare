# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes a block's generator file, `<name>_generator.binpb`, a binary
`ledare.SchematicGenerator` (ledare/block.proto), from its schematic file, a
script, `<name>.schi.star`, or a drawn schematic, `<name>.schi`, for the
Python that builds the block's schematic: the framework's programs, the
drawers and the tests, which read it with ledare/block.py
(docs/proposals/symbolic_block_macros.md, "The block's description").

The file holds the schematic file's text, with its path for a problem's
place; the Python module and class of the parameters message, which the
writer finds in the descriptor set of the block's protos; the generators of
the block's children, whole, each read from the child's own generator file;
the package of the block whose rule writes it, by which a generator's
identity tells two blocks' of one file apart where their packages differ;
and the paths in the runfiles of the file's front end's program, the
scripts' host or `schi_declarations`, and of the finish's. So it names no
file, and a program that reads it needs neither the schematic file nor the
descriptor set.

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

from ledare.block_pb2 import SchematicGenerator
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


def generator(
    *,
    package: str,
    script: str,
    text: str,
    parameters: tuple[str, str],
    children: Mapping[str, SchematicGenerator],
    host: str,
    finish: str,
) -> SchematicGenerator:
    """The generator of the schematic file `script`, whose text is `text`,
    of a block of `package`: its parameters' module and class,
    `parameters`, its children's generators by their fields, and the paths
    in the runfiles of its front end's program, `host`, and the finish's,
    `finish`."""
    if not PurePosixPath(script).name.endswith(_EXTENSIONS):
        raise GeneratorError(
            f"{script} is no schematic file: a drawn schematic, <name>.schi, or "
            "a script, <name>.schi.star"
        )
    module, name = parameters
    return SchematicGenerator(
        package=package,
        script=script,
        text=text,
        parameters_module=module,
        parameters_class=name,
        children=[
            SchematicGenerator.Child(field=field, generator=children[field])
            for field in sorted(children)
        ],
        host=host,
        finish=finish,
    )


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
