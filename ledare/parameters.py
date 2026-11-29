# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Reading block parameter and requirement files: deterministic binary protos
(`.binpb`) as built by `//ledare/params:merge_parameters`, and textproto
snippets (`.txtpb`), typed by the block's proto, with inline values merged
over them.

Every function here that reads a file, a snippet or a dict delegates all
validation, merging, and clearing to the descriptor-driven Rust core
(`ledare._parameters`, `//ledare/params:params_rust`), holding its quantities
(`ledare.Quantity`) whole and to their fields' dimensions, its required fields
present, and its bounded numbers within their stated ranges."""

from __future__ import annotations

from collections.abc import Iterable, Mapping, Sequence
from pathlib import Path
from typing import TypeVar

from google.protobuf import message as proto_message
from google.protobuf import text_format
from google.protobuf.descriptor import Descriptor, FileDescriptor
from google.protobuf.message import Message

from ledare import _parameters, descriptor_set

M = TypeVar("M", bound=Message)

# Serialized `FileDescriptorSet` per defining `FileDescriptor` (with all its
# transitive imports), paired with the exact `FileDescriptor` objects it covers.
# Keyed by `FileDescriptor` identity (not `file.name`) so distinct pools
# defining the same filename are never coalesced before Rust conflict checks.
_FILE_FDS_CACHE: dict[FileDescriptor, tuple[frozenset[FileDescriptor], bytes]] = {}
_FILE_FDS_CACHE_CAP = 256


class ParameterError(ValueError):
    """A parameter or requirement file that does not parse, lacks
    required fields, holds a number outside the range that its field
    states or a quantity that its field doesn't take, or has values merged
    over it that its message doesn't take."""


def _file_fds(file: FileDescriptor) -> tuple[frozenset[FileDescriptor], bytes]:
    cached = _FILE_FDS_CACHE.get(file)
    if cached is not None:
        return cached
    ordered: list[FileDescriptor] = []
    seen: set[FileDescriptor] = set()

    def visit(current: FileDescriptor) -> None:
        if current in seen:
            return
        seen.add(current)
        for imported in current.dependencies:
            visit(imported)
        ordered.append(current)

    visit(file)
    files = descriptor_set.FILE_SET()
    for current in ordered:
        current.CopyToProto(files.file.add())
    entry = (frozenset(seen), files.SerializeToString(deterministic=True))
    if len(_FILE_FDS_CACHE) >= _FILE_FDS_CACHE_CAP:
        _FILE_FDS_CACHE.clear()
    _FILE_FDS_CACHE[file] = entry
    return entry


def _collect_extension_files(
    message: Message,
    seen_files: set[FileDescriptor],
    sets: list[bytes],
) -> None:
    """Appends descriptor sets for any extension defining files present on
    `message` or its nested submessages not already covered by `seen_files`."""
    for field, value in message.ListFields():
        if field.is_extension:
            ext_file = field.file
            if ext_file not in seen_files:
                covered, data = _file_fds(ext_file)
                seen_files.update(covered)
                sets.append(data)
        msg_desc = field.message_type
        if msg_desc is None:
            continue
        if msg_desc.GetOptions().map_entry:
            if msg_desc.fields_by_name["value"].message_type is not None:
                for item in value.values():
                    _collect_extension_files(item, seen_files, sets)
        elif field.is_repeated:
            for item in value:
                _collect_extension_files(item, seen_files, sets)
        else:
            _collect_extension_files(value, seen_files, sets)


def _descriptor_sets(
    descriptors: Iterable[Descriptor],
    messages: Iterable[Message] = (),
) -> list[bytes]:
    """Serialized `FileDescriptorSet` blobs covering `descriptors` and any
    extensions set anywhere on `messages`, tracking files by `FileDescriptor`
    identity so conflicting files across pools are both passed to Rust."""
    seen_files: set[FileDescriptor] = set()
    sets: list[bytes] = []
    for descriptor in descriptors:
        if descriptor.file not in seen_files:
            covered, data = _file_fds(descriptor.file)
            seen_files.update(covered)
            sets.append(data)
    for message in messages:
        _collect_extension_files(message, seen_files, sets)
    return sets


def _descriptor_of(message_or_type: Message | type[Message]) -> Descriptor:
    descriptor = message_or_type.DESCRIPTOR
    assert descriptor is not None
    return descriptor


def parse(
    text: str,
    message_type: type[M],
    source: str = "parameters",
    values: Mapping[str, object] | None = None,
    values_source: str = "values",
    *,
    checked: bool = True,
) -> M:
    """Parses parameters, or requirements, with `values` merged over them
    (see `with_values`), checking that every required field of the result
    is set, every bounded number within its range and every quantity whole
    and of its field's dimension (`check_fields`), unless `checked` is
    False: for parameters that are completed before they are checked.
    The text's own quantities are checked so before `values` merge over
    them, also unchecked, so that a dict can't hide a file's error.

    Required fields are those marked `features.field_presence =
    LEGACY_REQUIRED`, also in nested messages. Errors in `text`, and a
    field unset or out of range, name `source`; a value of the wrong kind
    in `values`, `values_source`.
    """
    params = message_type()
    try:
        text_format.Parse(text, params)
    except text_format.ParseError as error:
        raise ParameterError(f"{source}: {error}") from error
    descriptor = _descriptor_of(message_type)
    fds = _descriptor_sets((descriptor,), (params,))
    raw = params.SerializePartialToString()
    try:
        _parameters.check_quantities(fds, descriptor.full_name, raw, source, False)
        if values is not None:
            raw = _parameters.with_values(
                fds, descriptor.full_name, raw, values, values_source
            )
        if checked:
            _parameters.check_fields(fds, descriptor.full_name, raw, source)
    except ValueError as error:
        raise ParameterError(str(error)) from None
    if values is None:
        return params
    merged = message_type()
    merged.ParseFromString(raw)
    return merged


def check_fields(message: Message, source: str) -> None:
    """Raises ParameterError, naming `source` and the fields, if a required
    field of `message` is not set, a number field is outside the range
    that its options state (`(ledare.at_least)`, `(ledare.at_most)`, see
    parameters.proto), or a quantity lacks its value or its unit or is of
    another dimension than its field's, also in nested messages. A required
    Quantity field that is set is present, so `{}` passes the required fields
    and fails the quantities."""
    descriptor = _descriptor_of(message)
    fds = _descriptor_sets((descriptor,), (message,))
    try:
        _parameters.check_fields(
            fds, descriptor.full_name, message.SerializePartialToString(), source
        )
    except ValueError as error:
        raise ParameterError(str(error)) from None


def outside_ranges(message: Message) -> list[str]:
    """What each number field of `message`, nested ones' too, that its
    options bound (`(ledare.at_least)`, `(ledare.at_most)`) holds outside
    its range, each by the field's path and what it must be, as
    `check_fields` says it; none where every one is within its range. A
    generator holds the parameters that it is called with to them too
    (`Generator._check` in ledare/schematic/schematic.py)."""
    descriptor = _descriptor_of(message)
    fds = _descriptor_sets((descriptor,), (message,))
    try:
        return _parameters.outside_ranges(
            fds, descriptor.full_name, message.SerializePartialToString()
        )
    except ValueError as error:
        raise ParameterError(str(error)) from None


def with_values(base: M, values: Mapping[str, object], source: str) -> M:
    """`base` with `values` merged over it, without checking its fields
    (`check_fields`): a dict that BUILD states inline, ledare_block's
    `parameters` or `requirements` on a process, as `json.encode` passes it."""
    descriptor = _descriptor_of(base)
    fds = _descriptor_sets((descriptor,), (base,))
    try:
        raw = _parameters.with_values(
            fds, descriptor.full_name, base.SerializePartialToString(), values, source
        )
    except ValueError as error:
        raise ParameterError(str(error)) from None
    merged = type(base)()
    merged.ParseFromString(raw)
    return merged


def overridden(base: M, changes: str, source: str = "changes") -> M:
    """`base` with the fields that the textproto snippet `changes` sets
    replaced, recursing into nested messages, and everything else as in
    `base`, checking required fields, ranges, and quantities on the result."""
    merged = replaced(base, changes, source)
    check_fields(merged, source)
    return merged


def cleared(base: M, paths: Sequence[str], source: str = "changes") -> M:
    """`base` with the fields that `paths` name cleared, each a path of
    field names joined by "." (`tail.w`): a message or a scalar unset, a
    repeated field or a map emptied, and everything else as in `base`; a
    path through a message that `base` doesn't set clears nothing. A path
    that names no field of `base`'s type, or a field inside a quantity,
    which is cleared whole, is an error naming `source`. The result's
    fields aren't checked: a snippet merged over it may set them again
    (`overridden`)."""
    descriptor = _descriptor_of(base)
    fds = _descriptor_sets((descriptor,), (base,))
    try:
        raw = _parameters.cleared(
            fds,
            descriptor.full_name,
            base.SerializePartialToString(),
            list(paths),
            source,
        )
    except ValueError as error:
        raise ParameterError(str(error)) from None
    result = type(base)()
    result.ParseFromString(raw)
    return result


def replaced(base: M, changes: str, source: str = "changes") -> M:
    """`base` with the fields that `changes` sets replaced, as
    `overridden` replaces them, without checking its fields: for
    snippets that combine before they meet the parameters that they
    change (a sweep's axes). Each quantity that `changes` sets is checked
    whole and of its field's dimension, as it merges whole."""
    parsed = type(base)()
    try:
        text_format.Parse(changes, parsed)
    except text_format.ParseError as error:
        raise ParameterError(f"{source}: {error}") from error
    descriptor = _descriptor_of(base)
    fds = _descriptor_sets((descriptor,), (base, parsed))
    try:
        raw = _parameters.replaced(
            fds,
            descriptor.full_name,
            base.SerializePartialToString(),
            parsed.SerializePartialToString(),
            source,
        )
    except ValueError as error:
        raise ParameterError(str(error)) from None
    merged = type(base)()
    merged.ParseFromString(raw)
    return merged


def read_binary(path: Path, message_type: type[M], source: str) -> M:
    """Decodes a binary parameter or requirement proto (`.binpb`) at `path`,
    checking that every required field is set, every bounded number within its
    range, and every quantity whole and of its field's dimension."""
    params = message_type()
    try:
        params.ParseFromString(path.read_bytes())
    except proto_message.DecodeError as error:
        raise ParameterError(f"{source}: {error}") from error
    check_fields(params, source)
    return params


def read_file(path: Path, message_type: type[M], source: str) -> M:
    """Reads a parameter or requirement proto at `path`: deterministic binary
    (`.binpb`, via `read_binary`) or textproto (via `parse`)."""
    if path.suffix == ".binpb":
        return read_binary(path, message_type, source)
    return parse(path.read_text(), message_type, source)
