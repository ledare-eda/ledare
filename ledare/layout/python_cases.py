"""The messages of ledare/layout/extraction/python_cases.proto, built from
its descriptor set when first asked for: a module generated beside the
proto, under ledare/layout/extraction/, would be hidden by extraction.py,
the module of the package's name, until step 11d-2b deletes it with this
module and record_python_cases.py."""

from __future__ import annotations

import functools
from pathlib import Path
from typing import Any, cast

from google.protobuf import descriptor_pb2, descriptor_pool, message_factory
from python.runfiles import runfiles

# The proto's descriptor set, in the runfiles.
DESCRIPTOR_SET = (
    "_main/ledare/layout/extraction/python_cases_proto-descriptor-set.proto.bin"
)


# A protoc's FileDescriptorSet (descriptor_pb2's stubs have no class of it).
_FILE_SET: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorSet"]
)


@functools.cache
def _pool() -> Any:
    files = runfiles.Create()
    located = files.Rlocation(DESCRIPTOR_SET) if files is not None else None
    if located is None:
        raise FileNotFoundError(DESCRIPTOR_SET)
    found = _FILE_SET.FromString(Path(located).read_bytes())
    pool = cast(Any, descriptor_pool).DescriptorPool()
    for file in found.file:
        pool.Add(file)
    return pool


def message(name: str) -> Any:
    """A new message of the proto's message `name`."""
    found = _pool().FindMessageTypeByName(f"ledare.layout.extraction.{name}")
    return message_factory.GetMessageClass(found)()
