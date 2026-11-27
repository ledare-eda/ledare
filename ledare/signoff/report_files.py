"""The files of the tests of a layout's checks: the reports that their
actions wrote and the files that their arguments name, by their paths in
the runfiles, and where a test writes what it read, for people. Both of
their programs, reading.py and answers_reading.py, use them, and neither
contains the other (decisions/verification.md, "The tests of a layout's
checks whose verdicts read the PDK's sign-off answers have a program of
their own, ...").

A report's text, as Python's protobuf writes it, and the refusal of one
that names no cell are the crate `report_files`'s (report_files.rs), through
its binding, `ledare.signoff._report_files`, which this module gives until
the tests' programs are Rust (proposals/layout_in_rust.md, step 16i-15): a
report goes to it as the bytes of its known fields, with the descriptors of
its message's file and of those that it imports, by which the crate writes
it.
"""

from __future__ import annotations

import functools
import os
import tempfile
from pathlib import Path
from typing import Any, TypeVar

from google.protobuf import descriptor_pb2, message_factory
from google.protobuf.descriptor import Descriptor, FieldDescriptor, FileDescriptor
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import listing
from ledare.descriptor_set import FILE_SET, descriptor_set
from ledare.signoff import _report_files

# A check's report.
_Report = TypeVar("_Report", bound=Message)

# The type of every generated message class, and that of every message's
# descriptor, as protobuf's runtime makes them: a message's class and its
# descriptor are read only where their types are these, so that no hook of
# another type's runs.
_MESSAGE_CLASS = type(FILE_SET)
_DESCRIPTOR = type(FILE_SET.DESCRIPTOR)

# A file's descriptor as a message, whose syntax `_syntax` reads.
# (descriptor_pb2 has no stubs, as ledare/descriptor_set.py says.)
_FILE: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorProto"]
)

# The message that Python's text writes expanded, which the crate's
# doesn't (`_out_of_scope`).
_ANY = "google.protobuf.Any"


def runfile(path: str) -> Path:
    """The file at `path`, its path in the runfiles."""
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def undeclared_outputs() -> Path:
    """Where a test writes its report for people: its undeclared outputs."""
    directory = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    return Path(directory) if directory else Path(tempfile.mkdtemp())


def _generated(kind: object) -> Descriptor | None:
    """The descriptor of `kind` where it is a generated message class, else
    None: its type read first, so that no hook of another's runs, then its
    descriptor's, then that the descriptor's class is `kind` itself."""
    if type(kind) is not _MESSAGE_CLASS:
        return None
    descriptor = kind.DESCRIPTOR  # ty: ignore[unresolved-attribute]
    if type(descriptor) is not _DESCRIPTOR:
        return None
    if message_factory.GetMessageClass(descriptor) is not kind:
        return None
    return descriptor


@functools.cache
def _syntax(file: FileDescriptor) -> str:
    """The syntax of a message's file, "proto3", "proto2" or "editions", of
    its own descriptor."""
    proto = _FILE()
    file.CopyToProto(proto)
    return proto.syntax or "proto2"


@functools.cache
def _out_of_scope(message: Descriptor) -> str | None:
    """The first message that `message` holds, itself or one of its fields'
    at any depth, that the crate doesn't write as Python's protobuf writes
    it, None where there is none: an `Any`, which Python writes expanded; a
    message of a proto2 file, whose strings needn't be UTF-8; one of a
    required field, which Python's bytes leave out where it isn't set, or
    of a delimited one, a group; and one of extension ranges, whose
    extensions' files the descriptors that the crate is given needn't hold.
    No report holds one; a report's editions messages, as units.proto's,
    hold none."""
    seen = {message.full_name}
    pending = [message]
    while pending:
        held = pending.pop(0)
        if (
            held.full_name == _ANY
            or _syntax(held.file) == "proto2"
            or held.extension_ranges
        ):
            return held.full_name
        for field in held.fields:
            if field.is_required or field.type == FieldDescriptor.TYPE_GROUP:
                return held.full_name
            inner = field.message_type
            if inner is not None and inner.full_name not in seen:
                seen.add(inner.full_name)
                pending.append(inner)
    return None


def _message(report: object) -> Descriptor:
    """The descriptor of `report`'s message: a TypeError of a value that is
    no message of a generated class (`_generated`), and of one of a message
    that the crate doesn't write as Python's protobuf does
    (`_out_of_scope`)."""
    descriptor = _generated(type(report))
    if descriptor is None:
        raise TypeError(f"a report is a message, not {listing.type_name(report)}")
    held = _out_of_scope(descriptor)
    if held is not None:
        raise TypeError(
            f"a report holds no Any, no proto2 message, no required or "
            f"delimited field and no extensions: {held} is or has one"
        )
    return descriptor


@functools.cache
def _descriptors(message: Descriptor) -> bytes:
    """The bytes of a `FileDescriptorSet` of `message`'s file and of each
    file that it imports (`descriptor_set`), once a message."""
    return descriptor_set(message)


def text(report: Message) -> str:
    """`report` as textproto, as Python's protobuf writes it, its unknown
    fields left out, a field of a known number in another wire type among
    them, as the crate reads them."""
    descriptor = _message(report)
    return _report_files.text(
        _descriptors(descriptor), descriptor.full_name, report.SerializeToString()
    )


def write_report(report: Message, path: Path) -> None:
    """Writes `report` to `path` as textproto, saying where."""
    path.write_text(text(report))
    print(f"Report: {path}")


def read_report(message: type[_Report], rlocation: str) -> _Report:
    """The report of a check's action at `rlocation`, which must be one: an
    action that writes a report writes it whole, so an empty one is a bug,
    which no test may read as a pass. A TypeError, before any hook runs, of
    a `message` that is no generated message class and of an `rlocation`
    that isn't exactly a str; the words of the refusal of no cell the
    crate's, of their code points."""
    if _generated(message) is None:
        raise TypeError(
            f"a report's message is a generated class, not {listing.type_name(message)}"
        )
    if type(rlocation) is not str:
        raise TypeError(
            f"a report's rlocation is a str, not {listing.type_name(rlocation)}"
        )
    report = message.FromString(runfile(rlocation).read_bytes())
    if not getattr(report, "cell"):
        raise ValueError(
            _report_files.unnamed(
                rlocation.encode("utf-8", "surrogatepass"),
                message.__name__.encode("utf-8", "surrogatepass"),
            )
        )
    return report
