# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's requirements: what a use requires of it, the conditions under
which its spec measures (a load) and the limits that the spec holds the
measurements to (a delay, an energy factor, an area). Built requirements reach
programs as deterministic binary protos (`.binpb`) produced by
`//ledare/params:merge_parameters`, typed by the message that the spec declares
(`Spec[MyParameters, MyRequirements]`), and the spec reads them as
`self.requirements`.

A use's requirements state where its chip runs for its lifetime in a
field of type `ledare.Lifetime`, of any name, which `lifetime`
finds by its type for the checks that read it: the electromigration test
and the children test's `cooler`.
"""

from __future__ import annotations

from collections.abc import Mapping
from pathlib import Path

from google.protobuf import message as proto_message
from google.protobuf import text_format
from google.protobuf.message import Message

from ledare import _parameters, parameters
from ledare.parameters_pb2 import Lifetime
from ledare.spec.spec import Spec, requirements_type


class RequirementError(ValueError):
    """A requirement file that does not parse, lacks required fields,
    holds a number outside the range that its field states, or holds a
    quantity without its value or its unit, or one that its field doesn't
    take; or
    requirements that state no lifetime where a check needs one
    (`lifetime`)."""


def parse(
    text: str,
    spec_class: type[Spec],
    source: str,
    values: Mapping[str, object] | None = None,
    values_source: str = "values",
    base: Message | None = None,
) -> Message:
    """The requirements in `text`, a textproto of the message that
    `spec_class` declares, with `values` merged over them, checking that
    every required field is set, every bounded number within its range,
    and every quantity has its value and its unit of its field's dimension.
    With `base`, a variant's block's requirements, `text` merges over those
    first. Errors name `source`, or, in `values`, `values_source`."""
    message_type: type[Message] = (
        requirements_type(spec_class) if base is None else type(base)
    )
    parsed = message_type()
    try:
        text_format.Parse(text, parsed)
    except text_format.ParseError as error:
        raise RequirementError(f"{source}: {error}") from error
    return _merge(parsed, source, values, values_source, base)


def _merge(
    parsed: Message,
    source: str,
    values: Mapping[str, object] | None = None,
    values_source: str = "values",
    base: Message | None = None,
) -> Message:
    message_type = type(parsed)
    descriptor = message_type.DESCRIPTOR
    assert descriptor is not None
    messages: tuple[Message, ...] = (parsed,) if base is None else (parsed, base)
    fds = parameters._descriptor_sets((descriptor,), messages)
    try:
        raw = _parameters.merge_requirements(
            fds,
            descriptor.full_name,
            parsed.SerializePartialToString(),
            source,
            values,
            values_source,
            None if base is None else base.SerializePartialToString(),
            None,
        )
    except ValueError as error:
        raise RequirementError(str(error)) from None
    result = message_type()
    result.ParseFromString(raw)
    return result


def _full_name(message: type[Message]) -> str:
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    return descriptor.full_name


# The full name of the message in which a use's requirements state where its
# chip runs for its lifetime, its junction temperature and its supplies,
# which the electromigration and voltage checks and the children test find
# by its type (`lifetime`).
LIFETIME = _full_name(Lifetime)


def lifetime(requirements: Message, target: str, pdk: str) -> Lifetime:
    """The use's `ledare.Lifetime`, found by its type among the
    top-level fields of its requirements message, never by a field's
    name. Raises RequirementError, naming the target, the PDK and the
    field, for none, two, one that the use's file doesn't set, one that
    leaves out the temperature or the supplies, or one whose temperature
    doesn't convert to `"degC"`."""
    descriptor = requirements.DESCRIPTOR
    assert descriptor is not None
    fds = parameters._descriptor_sets((descriptor,), (requirements,))
    try:
        raw = _parameters.extract_lifetime(
            fds,
            descriptor.full_name,
            requirements.SerializePartialToString(),
            target,
            pdk,
        )
    except ValueError as error:
        raise RequirementError(str(error)) from None
    found = Lifetime()
    found.ParseFromString(raw)
    return found


def read_binary(spec_class: type[Spec], path: Path, source: str) -> Message:
    """The requirements in the binary proto (`.binpb`) at `path`, of the
    message that `spec_class` declares, checking required fields, numeric
    bounds, and quantities."""
    try:
        return parameters.read_binary(
            path, requirements_type(spec_class), f"{source} ({path})"
        )
    except parameters.ParameterError as error:
        raise RequirementError(str(error)) from None


def read(
    spec_class: type[Spec],
    path: Path | None,
    source: str,
    values: Mapping[str, object] | None = None,
    base: Path | None = None,
) -> Message:
    """The requirements in the file at `path` (`.binpb` binary proto or
    `.txtpb` textproto), with `values` merged over them; with no file, as an
    empty one, which only a message without required fields, such as
    NoRequirements, accepts without values. With `base`, the built
    requirements of a variant's block, the file and the values merge over
    those."""
    if path is not None and path.suffix == ".binpb" and values is None and base is None:
        return read_binary(spec_class, path, source)
    values_source = f"{source}, requirements"
    if base is None:
        built: Message | None = None
    elif base.suffix == ".binpb":
        try:
            built = parameters.read_binary(
                base, requirements_type(spec_class), str(base)
            )
        except parameters.ParameterError as error:
            raise RequirementError(str(error)) from None
    else:
        built = parse(base.read_text(), spec_class, str(base))
    if path is None:
        return parse(
            "",
            spec_class,
            f"{source}, which has no requirement file",
            values,
            values_source,
            built,
        )
    if path.suffix == ".binpb":
        message_type: type[Message] = (
            requirements_type(spec_class) if built is None else type(built)
        )
        parsed = message_type()
        file_source = f"{source} ({path})"
        try:
            parsed.ParseFromString(path.read_bytes())
        except proto_message.DecodeError as error:
            raise RequirementError(f"{file_source}: {error}") from error
        return _merge(parsed, file_source, values, values_source, built)
    return parse(
        path.read_text(),
        spec_class,
        f"{source} ({path})",
        values,
        values_source,
        built,
    )
