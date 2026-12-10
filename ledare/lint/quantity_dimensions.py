# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The check that every `ledare.Quantity` field of a proto states its
dimension, `(ledare.dimension)`, one that quantity.py takes (a unit that the
registry reads, of any kind, or "any"), which the `quantity_dimensions`
aspect runs on each proto_library's own files and `every_proto` on every
.proto file of the repository (quantity_dimensions.bzl). A field is a
message's, a nested message's or an extension's, singular, repeated or a
map's, whose option is the map field's.

    quantity_dimensions --descriptor-set=<file> --out=<file>
                        [--exempt=<field's full name> ...]

checks the files of a descriptor set, and

    quantity_dimensions --protoc=<protoc> --import-root=<dir> ...
                        --out=<file> [--exempt=...] <file.proto> ...

compiles each file, a path under one `--import-root`, from which its imports
come, on its own, as two of them may define one name, and checks them all. Either writes `--out` where
every field states one, but those that `--exempt` names, each of which must
be such a field that doesn't; and else prints each field and fails.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from collections.abc import Collection, Iterator, Sequence
from pathlib import Path
from typing import Any

from google.protobuf import descriptor_pb2, message_factory

from ledare.quantity import quantity, quantity_pb2

# A descriptor set, a protoc's FileDescriptorSet. (descriptor_pb2 has no
# stubs, so the class comes from its descriptor, and what it holds is Any.)
_FILE_SET: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorSet"]
)


def _type_name() -> str:
    """A Quantity field's type, as a descriptor set names it."""
    descriptor = quantity_pb2.Quantity.DESCRIPTOR
    assert descriptor is not None
    return "." + descriptor.full_name


_QUANTITY = _type_name()

WHERE = (
    "Every ledare.Quantity field states the dimension that it holds, "
    '`[(ledare.dimension) = "V/V"]`, or "any" where it differs from record '
    'to record (decisions/specs.md, "Every Quantity field of every proto '
    'states its dimension, ...").'
)


def read(data: bytes) -> list[Any]:
    """The FileDescriptorProtos of the descriptor set `data`."""
    return list(_FILE_SET.FromString(data).file)


def _fields(files: Sequence[Any]) -> Iterator[tuple[str, Any, bool]]:
    """Each field of `files`' messages, nested ones' and extensions, by its
    full name, and whether it holds quantities: a Quantity, or a map whose
    values are. A map's entry, which protoc writes as a nested message, is
    read through its field."""

    def of_message(prefix: str, message: Any) -> Iterator[tuple[str, Any, bool]]:
        name = f"{prefix}.{message.name}" if prefix else message.name
        entries = {
            f".{name}.{nested.name}": nested
            for nested in message.nested_type
            if nested.options.map_entry
        }
        for field in [*message.field, *message.extension]:
            entry = entries.get(field.type_name)
            holds = (
                field.type_name == _QUANTITY
                if entry is None
                else any(
                    value.name == "value" and value.type_name == _QUANTITY
                    for value in entry.field
                )
            )
            yield f"{name}.{field.name}", field, holds
        for nested in message.nested_type:
            if not nested.options.map_entry:
                yield from of_message(name, nested)

    for file in files:
        for field in file.extension:
            yield (
                f"{file.package}.{field.name}" if file.package else field.name,
                field,
                field.type_name == _QUANTITY,
            )
        for message in file.message_type:
            yield from of_message(file.package, message)


def problems(files: Sequence[Any], exempt: Collection[str]) -> list[str]:
    """What is wrong with the Quantity fields of `files`, a descriptor
    set's FileDescriptorProtos (`read`): each that states no dimension, or
    one that quantity.py refuses, but those that `exempt` names; and each
    of `exempt` that names no such field."""
    found: list[str] = []
    excused: set[str] = set()
    for name, field, holds in _fields(files):
        if not holds:
            continue
        if not field.options.HasExtension(quantity_pb2.dimension):
            wrong = "states no dimension"
        else:
            try:
                quantity.check_dimension(
                    field.options.Extensions[quantity_pb2.dimension]
                )
                continue
            except quantity.QuantityError as error:
                wrong = str(error)
        if name in exempt:
            excused.add(name)
        else:
            found.append(f"{name}: {wrong}")
    for name in sorted(set(exempt) - excused):
        found.append(
            f"{name} is exempt, but is no Quantity field of these files that "
            "states no dimension, or one that quantity.py refuses: remove its "
            "exemption"
        )
    return found


def compiled(
    protoc: str, import_roots: Sequence[str], protos: Sequence[str]
) -> list[Any]:
    """The FileDescriptorProtos of `protos`, paths under `import_roots`,
    each compiled by `protoc` on its own, its imports from `import_roots`:
    the source tree's and the well-known types'."""
    files: list[Any] = []
    with tempfile.TemporaryDirectory() as directory:
        out = Path(directory, "set.binpb")
        for proto in protos:
            subprocess.run(
                [
                    protoc,
                    *(f"--proto_path={root}" for root in import_roots),
                    f"--descriptor_set_out={out}",
                    proto,
                ],
                check=True,
            )
            files += read(out.read_bytes())
    return files


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--descriptor-set")
    parser.add_argument("--protoc")
    parser.add_argument("--import-root", action="append", default=[])
    parser.add_argument("--out", required=True)
    parser.add_argument("--exempt", action="append", default=[])
    parser.add_argument("protos", nargs="*")
    args = parser.parse_args(argv)
    if args.descriptor_set is not None:
        files = read(Path(args.descriptor_set).read_bytes())
    elif args.protoc and args.import_root:
        files = compiled(args.protoc, args.import_root, args.protos)
    else:
        parser.error("--descriptor-set, or --protoc and --import-root")
    found = problems(files, args.exempt)
    if found:
        print("\n".join([*found, WHERE]), file=sys.stderr)
        return 1
    Path(args.out).write_text("")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
