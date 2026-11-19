"""Writes the Python module of a schematic script's generator, for the
Python that imports one: the block's layout, bench and tests
(proposals/done/procedural_schematics.md, "The generated module").

The module is the script's path without `.star`, `/` as `.`,
`blocks.cdac.cdac`, and holds a `ScriptGenerator` under the script's name,
`cdac`: of the script's text, the class of the block's parameters, which it
imports from the Python module of the proto file that defines its message,
the generator of each child, and the paths in the runfiles of the host's
program and the finish's. So it needs no path of the block's, and finds
nothing by a place of its own.

Usage (see `generated_module` in script.bzl):

    generated_module --script=<script.star> --name=<blocks/cdac/cdac.star>
        --descriptors=<name_parameters_descriptors.binpb>
        --message=<the parameters message's full name> --block=<label>
        [--child=<field>=<module:function> ...]
        --host=<the host's path in the runfiles>
        --finish=<the finish's path in the runfiles> --output=<cdac.py>

It fails, saying why, on a message that the descriptor set lacks, or that
another message holds, whose class no module gives by its name alone.
"""

from __future__ import annotations

import argparse
import keyword
import re
import sys
import textwrap
from collections.abc import Mapping, Sequence
from pathlib import Path, PurePosixPath
from typing import Any

from ledare.descriptor_set import FILE_SET

_NAME = re.compile(r"[A-Za-z][A-Za-z0-9_]*\Z")


class ModuleError(Exception):
    """The module can't be written from the inputs, which says why."""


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
                raise ModuleError(
                    f"{message} is a message that {held} holds, and a block's "
                    "parameters are a message of their file's own"
                )
    raise ModuleError(
        f"the descriptor set of the block's protos has no message {message}: "
        "parameters_type is the full name of its parameters message, as "
        '"blocks.cdac.CdacParameters"'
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


def module_text(
    *,
    script: str,
    text: str,
    block: str,
    parameters: tuple[str, str],
    children: Mapping[str, str],
    host: str,
    finish: str,
) -> str:
    """The module of the script `script`, whose text is `text`, of the
    block `block`: its parameters' module and class, `parameters`, its
    children's generators, each `module:function` by its field, and the
    paths in the runfiles of the host's program, `host`, and the
    finish's, `finish`."""
    path = PurePosixPath(script)
    stem = path.name.removesuffix(".star")
    if path.suffix != ".star" or not _NAME.match(stem):
        raise ModuleError(
            f"{script} is no script whose name names a module: <name>.star, "
            "the name a letter, then letters, digits and _"
        )
    parameters_module, parameters_class = parameters
    # The name names the module and the generator in it, which a keyword
    # can't, and which would hide what the module imports. A soft keyword,
    # `match` or `type`, can name both.
    if keyword.iskeyword(stem):
        raise ModuleError(
            f"{script} is no script whose name names a module: {stem} is a "
            "keyword of Python's"
        )
    if stem in ("ScriptGenerator", parameters_class):
        raise ModuleError(
            f"{script} is no script whose name names a module: {stem} is a "
            "name that the module imports, which the generator would hide"
        )
    module = str(path.with_suffix("")).replace("/", ".")
    docstring = textwrap.fill(
        f'"""The schematic of {block}, its script {path.name}, as a '
        "generator, for the Python that imports one: the block's layout, "
        "bench and tests. ledare/schematic/procedural/generated_module.py "
        'writes it in the build: edit the script."""',
        width=74,
    )
    imports = [f"from {parameters_module} import {parameters_class}"]
    for field, reference in sorted(children.items()):
        child_module, _, function = reference.partition(":")
        if not function:
            raise ModuleError(
                f"the child {field}'s generator is {reference!r}, not module:function"
            )
        imports.append(f"from {child_module} import {function} as _{field}")
    imports.append("from ledare.schematic.procedural.script import ScriptGenerator")
    # A field is a proto field's name, which needs no escape.
    given = ", ".join(f'"{field}": _{field}' for field in sorted(children))
    return "\n".join(
        [
            docstring,
            "",
            *imports,
            "",
            f"{stem}: ScriptGenerator[{parameters_class}] = ScriptGenerator(",
            f'    "{stem}",',
            f"    {parameters_class},",
            f'    module="{module}",',
            f'    script="{script}",',
            f"    text={text!r},",
            f"    children={{{given}}},",
            f'    host="{host}",',
            f'    finish="{finish}",',
            ")",
            "",
        ]
    )


def _child(argument: str) -> tuple[str, str]:
    field, separator, reference = argument.partition("=")
    if not separator or not field or not reference:
        raise argparse.ArgumentTypeError(
            f"a child is <field>=<module:function>, not {argument!r}"
        )
    return field, reference


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--script", required=True, type=Path)
    parser.add_argument("--name", required=True)
    parser.add_argument("--descriptors", required=True, type=Path)
    parser.add_argument("--message", required=True)
    parser.add_argument("--block", required=True)
    parser.add_argument("--child", action="append", default=[], type=_child)
    parser.add_argument("--host", required=True)
    parser.add_argument("--finish", required=True)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args(argv)
    children = dict(args.child)
    if len(children) != len(args.child):
        parser.error("a child's field is given twice")
    try:
        text = module_text(
            script=args.name,
            text=args.script.read_text(encoding="utf-8"),
            block=args.block,
            parameters=python_class(args.descriptors.read_bytes(), args.message),
            children=children,
            host=args.host,
            finish=args.finish,
        )
    except ModuleError as error:
        print(f"{args.block}: {error}", file=sys.stderr)
        return 1
    args.output.write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
