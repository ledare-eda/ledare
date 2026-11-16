"""The lowering's requests as its callers make them, recorded as the
program reads them (lowering.proto's `LoweringRequest`), in their order:
within `recording`, each request that the caller's side hands the program
(routing/lowered.py's `result_of`), and each that reaches the library's
four entries (`passes.first`, `passes.drawing`, `passes.room_of`,
`passes.needed_room`) in this process, as the lowering's own tests call
them, is kept as its message, then lowered as before. The recorder of the
lowering's corpus (//ic/framework_tests:lowering_requests_record) reads
it; it changes nothing that the library or the program computes."""

from __future__ import annotations

import contextlib
from collections.abc import Callable, Iterator
from typing import Any
from unittest import mock

from ic.ledare.layout.routing import lowered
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
    """The requests that the program and the lowering's entries are given
    while it is open, in their order, each as its message. A request that
    its conversion refuses, which the program couldn't read either, raises
    its ValueError where an entry is given it."""
    kept: list[lowering_pb2.LoweringRequest] = []

    def kept_by(field: str, entry: Callable[[Any], Any]) -> Callable[[Any], Any]:
        def call(request: Any) -> Any:
            message = lowering_pb2.LoweringRequest()
            getattr(message, field).CopyFrom(messages.message_of(request))
            kept.append(message)
            return entry(request)

        return call

    program = lowered.result_of

    def handed(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(request)
        kept.append(message)
        return program(request)

    with contextlib.ExitStack() as patches:
        for name, field in ENTRIES:
            entry = getattr(passes, name)
            patches.enter_context(
                mock.patch.object(passes, name, kept_by(field, entry))
            )
        patches.enter_context(mock.patch.object(lowered, "result_of", handed))
        yield kept
