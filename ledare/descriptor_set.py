# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Descriptor sets of messages' files, written from Python's own descriptors.

A program of Ledare's that is given a message that it hasn't compiled reads
it by a descriptor set: the measurement types' programs describe their
messages so (ledare/spec/measurements/program.py), and the generator of a
schematic script gives its host the block's parameters so
(ledare/schematic/procedural/script.py).
"""

from __future__ import annotations

from typing import Any

from google.protobuf import descriptor_pb2, message_factory
from google.protobuf.descriptor import Descriptor, FileDescriptor

# A descriptor set, a protoc's FileDescriptorSet. (descriptor_pb2 has no
# stubs, so the class comes from its descriptor, and what it holds is Any,
# as in ledare/lint/quantity_dimensions.py.)
FILE_SET: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorSet"]
)


def add_files(files: Any, *messages: Descriptor) -> None:
    """Adds to `files`, a FileDescriptorSet, the files of `messages` and
    every file that they import, each once, after what it imports."""
    ordered: list[FileDescriptor] = []
    seen: set[str] = set()

    def visit(file: FileDescriptor) -> None:
        if file.name in seen:
            return
        seen.add(file.name)
        for imported in file.dependencies:
            visit(imported)
        ordered.append(file)

    for message in messages:
        visit(message.file)
    for file in ordered:
        file.CopyToProto(files.file.add())


def descriptor_set(*messages: Descriptor) -> bytes:
    """A FileDescriptorSet in binary, deterministic, of the files of
    `messages` and every file that they import (`add_files`)."""
    files = FILE_SET()
    add_files(files, *messages)
    return files.SerializeToString(deterministic=True)
