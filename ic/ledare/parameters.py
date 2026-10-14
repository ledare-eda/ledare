"""Reading block parameter files: textproto, typed by the block's proto."""

from __future__ import annotations

from typing import TypeVar

from google.protobuf import text_format
from google.protobuf.message import Message

M = TypeVar("M", bound=Message)


class ParameterError(ValueError):
    """A parameter file that does not parse, or lacks required fields."""


def parse(text: str, message_type: type[M], source: str = "parameters") -> M:
    """Parses parameters, checking that every required field is set.

    Required fields are those marked `features.field_presence =
    LEGACY_REQUIRED`, also in nested messages.
    """
    params = message_type()
    try:
        text_format.Parse(text, params)
    except text_format.ParseError as error:
        raise ParameterError(f"{source}: {error}") from error
    # Every message has FindInitializationErrors at runtime, but the
    # Message base class's type stubs only declare IsInitialized.
    missing: list[str] = getattr(params, "FindInitializationErrors")()
    if missing:
        raise ParameterError(
            f"{source}: required parameters are not set: {', '.join(missing)}"
        )
    return params
