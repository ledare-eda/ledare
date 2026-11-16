"""The lowering's requests as its callers make them, recorded as the
program reads them (lowering.proto's `LoweringRequest`), in their order:
within `recording`, each request that the caller's side hands the program
(routing/lowered.py's `result_of`) is kept as its message, then lowered as
before. The recorder of the lowering's requests
(//ic/framework_tests:lowering_requests_record) reads it; it changes nothing
that the program computes."""

from __future__ import annotations

import contextlib
from collections.abc import Iterator
from unittest import mock

from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowering import lowering_pb2


@contextlib.contextmanager
def recording() -> Iterator[list[lowering_pb2.LoweringRequest]]:
    """The requests that the program is given while it is open, in their
    order, each as its message."""
    kept: list[lowering_pb2.LoweringRequest] = []
    program = lowered.result_of

    def handed(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
        message = lowering_pb2.LoweringRequest()
        message.CopyFrom(request)
        kept.append(message)
        return program(request)

    with mock.patch.object(lowered, "result_of", handed):
        yield kept
