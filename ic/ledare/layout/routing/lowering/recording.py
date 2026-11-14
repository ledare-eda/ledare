"""The lowering's requests as its callers make them, recorded as the
program reads them (lowering.proto's `LoweringRequest`), in their order:
within `recording`, the library's four entries (`passes.first`,
`passes.drawing`, `passes.room_of`, `passes.needed_room`) each keep the
message of the request that reaches them, then lower it as before. The
recorder of the lowering's corpus (//ic/framework_tests:
lowering_requests_record) reads it; it changes nothing that the library
computes."""

from __future__ import annotations

import contextlib
from collections.abc import Callable, Iterator
from typing import Any
from unittest import mock

from ic.ledare.layout.routing.lowering import lowering_pb2, messages, passes

# Each entry, by its name in passes.py, and the field of a LoweringRequest
# that holds its request.
ENTRIES = (
    ("first", "first"),
    ("drawing", "drawing"),
    ("room_of", "room"),
    ("needed_room", "needed_room"),
)


@contextlib.contextmanager
def recording() -> Iterator[list[lowering_pb2.LoweringRequest]]:
    """The requests that reach the lowering's entries while it is open, in
    their order, each as its message. A request that its conversion
    refuses, which the program couldn't read either, raises its ValueError
    there."""
    kept: list[lowering_pb2.LoweringRequest] = []

    def kept_by(field: str, entry: Callable[[Any], Any]) -> Callable[[Any], Any]:
        def call(request: Any) -> Any:
            message = lowering_pb2.LoweringRequest()
            getattr(message, field).CopyFrom(messages.message_of(request))
            kept.append(message)
            return entry(request)

        return call

    with contextlib.ExitStack() as patches:
        for name, field in ENTRIES:
            entry = getattr(passes, name)
            patches.enter_context(
                mock.patch.object(passes, name, kept_by(field, entry))
            )
        yield kept
