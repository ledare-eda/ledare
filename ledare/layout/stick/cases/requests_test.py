"""The lowering's rows of Ledare's cases on Stick (`lowered.rows_of`). The
requests, stated-back and program-path checks (`RequestsTest`,
`StatedBackTest`, `PathsTest`) moved to
`ledare/layout/draw/lowering_cases/stick_requests_tests.rs`;
routing/lowering's requests_test holds the requests on graphs and rows of
its own, with the checks that both share (request_checks.py).

Usage: requests_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import sys
import unittest
from typing import Any
from unittest import mock

from ledare.layout.layout import NativeRows
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.routing.lowering import request_checks
from ledare.layout.routing.lowering.request_checks import Lowering
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.case_drawing import drawn


def _case(family: str, name: str, pdk: str) -> Lowering:
    """What the drawing step lowers of the case ``name`` of ``family`` on
    ``pdk`` (`lowered.lower`'s arguments)."""
    calls: list[Lowering] = []
    lower = lowered.lower

    def lowering(
        snapshot: Any, graph: Any, pins: Any, objects: Any = None, **kwargs: Any
    ) -> DrawnGraph:
        calls.append(Lowering(snapshot, graph, pins, objects))
        return lower(snapshot, graph, pins, objects, **kwargs)

    with mock.patch.object(lowered, "lower", lowering):
        drawn(family, name, pdk)
    (call,) = calls
    return call


class RowsOfTest(request_checks.RowsOfChecks):
    """The lowering's rows (`lowered.rows_of`) on the cases' placements: the
    frames' top, the widths' square, the resistors' pair and the
    capacitors' over."""

    def natives(self) -> dict[str, NativeRows]:
        natives: dict[str, NativeRows] = {}
        for name, family, case in (
            ("top", "frames", "top gaps=auto"),
            ("square", "widths", "square"),
            ("resistors", "resistors", "pair"),
            ("capacitors", "capacitors", "over"),
        ):
            native = _case(family, case, "gf180mcuD").snapshot.native_rows
            assert native is not None
            natives[name] = native
        return natives


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
