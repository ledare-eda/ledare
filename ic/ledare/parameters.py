"""Reading block parameter and requirement files: textproto, typed by the
block's proto."""

from __future__ import annotations

from typing import TypeVar

from google.protobuf import text_format
from google.protobuf.message import Message

M = TypeVar("M", bound=Message)


class ParameterError(ValueError):
    """A parameter or requirement file that does not parse, or lacks
    required fields."""


def parse(text: str, message_type: type[M], source: str = "parameters") -> M:
    """Parses parameters, or requirements, checking that every required
    field is set.

    Required fields are those marked `features.field_presence =
    LEGACY_REQUIRED`, also in nested messages.
    """
    params = message_type()
    try:
        text_format.Parse(text, params)
    except text_format.ParseError as error:
        raise ParameterError(f"{source}: {error}") from error
    _check_required(params, source)
    return params


def _check_required(message: Message, source: str) -> None:
    """Raises ParameterError, naming `source` and the fields, if a required
    field of `message` is not set."""
    # Every message has FindInitializationErrors at runtime, but the
    # Message base class's type stubs only declare IsInitialized.
    missing: list[str] = getattr(message, "FindInitializationErrors")()
    if missing:
        raise ParameterError(
            f"{source}: required fields are not set: {', '.join(missing)}"
        )


def overridden(base: M, overrides: str, source: str = "overrides") -> M:
    """`base` with the fields that the textproto snippet `overrides` sets
    replaced, recursing into nested messages, and everything else as in
    `base`: a scalar that it sets takes its value, a repeated field (or a
    map) that it sets takes its values in place of the base's, and a
    message that it sets is merged field by field (so `l { nm: 300 }`
    replaces only `l`, and within it the `um` of its oneof). Within the
    snippet a field set twice takes the later value, as text_format.Merge
    reads it, and a repeated field's values accumulate. The snippet is
    parsed as a message of `base`'s type, so a field that the type doesn't
    have is an error naming `source`; the result's required fields are
    checked as `parse` checks them.

    A snippet can't clear a field: an empty message, `size {}`, leaves the
    base's fields, and on a repeated field of messages `pins {}` adds an
    empty element, which then lacks its required fields; so a block that
    needs a field unset needs parameter files of its own."""
    merged = replaced(base, overrides, source)
    _check_required(merged, source)
    return merged


def replaced(base: M, overrides: str, source: str = "overrides") -> M:
    """`base` with the fields that `overrides` sets replaced, as
    `overridden` replaces them, without checking required fields: for
    snippets that combine before they meet the parameters that they
    change (a sweep's axes)."""
    changes = type(base)()
    try:
        text_format.Merge(overrides, changes)
    except text_format.ParseError as error:
        raise ParameterError(f"{source}: {error}") from error
    merged = type(base)()
    merged.CopyFrom(base)
    _replace(merged, changes)
    return merged


def _replace(message: Message, changes: Message) -> None:
    """Replaces the fields of `message` that `changes` sets (see
    `overridden`)."""
    for field, value in changes.ListFields():
        if field.is_repeated:
            message.ClearField(field.name)
            getattr(message, field.name).MergeFrom(value)
        elif field.message_type is not None:
            nested = getattr(message, field.name)
            nested.SetInParent()
            _replace(nested, value)
        else:
            setattr(message, field.name, value)
