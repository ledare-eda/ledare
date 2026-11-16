"""The caller's side's lowerings by the Python library, in the caller's
process, for what observes the Python library while a layout draws: the
test-only hook (tracing.py), and the white-box tests that patch its
internals. Within `python_lowering`, the caller's side (routing/lowered.py)
hands each request to the Python program's own function (lower.py's
`lowered`) in place of the program, which it runs as a process of its own
(`lowered.result_of`). It goes with the Python lowering
(proposals/lowering_in_rust.md, step 10c); a test of what the lowering
promises reads the program's results instead."""

from __future__ import annotations

import contextlib
from collections.abc import Iterator
from unittest import mock

from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowering import lower


@contextlib.contextmanager
def python_lowering() -> Iterator[None]:
    """Within it, each request that the caller's side makes lowered by the
    Python library in this process, its result the Python program's."""
    with mock.patch.object(lowered, "result_of", lower.lowered):
        yield
