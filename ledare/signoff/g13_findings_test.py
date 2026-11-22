"""Tests the G13 findings that the sign-off reports (`main.record_g13_lines`):
a line of the cell's own and another drawing's on it, a `pass_through`'s copy
of a placed cell's pin on the cell's own line, are two findings, each with its
drawing and its own reason, whichever the cell recorded first, after the cell's
round trip through its library, so that the copy's unexplained finding fails the
sign-off beside the line's stated one (decisions/verification.md, "G13's check
reads the finished cell ...")."""

from __future__ import annotations

import dataclasses
import unittest
from collections.abc import Sequence

from ledare.layout import relaxed_rules
from ledare.layout.cell import Cell, G13Line, Shape, from_library
from ledare.layout.geometry import Rect
from ledare.signoff import main, report_pb2

PDK = "gf180mcuD"

# The cell's own m3 line of a, which it states, and X1's copy on it, which
# has room and no outcome.
LINE = Shape("m3", Rect(0, -2000, 280, 2000), "a")
OWN = G13Line(LINE, 310, 280, relaxed_rules.STATED, "measured load")
COPY = G13Line(dataclasses.replace(LINE, scope="X1"), 310, 280)


def drawn(findings: Sequence[G13Line]) -> Cell:
    """The line with `findings`, in their order, through its library."""
    cell = Cell("g13")
    cell.add(LINE.layer, LINE.rect, LINE.net)
    cell.g13_lines = list(findings)
    cell.freeze()
    return from_library(cell.library(PDK))


class RecordG13LinesTest(unittest.TestCase):
    def test_two_drawings_findings_at_one_line_stay_two(self) -> None:
        for findings in ([OWN, COPY], [COPY, OWN]):
            with self.subTest(first=findings[0].line.scope):
                found = report_pb2.SignoffReport()
                main.record_g13_lines(found, drawn(findings))
                self.assertEqual(
                    sorted((f.scope, f.statement, f.why) for f in found.g13_lines),
                    [("", relaxed_rules.STATED, "measured load"), ("X1", "", "")],
                )

    def test_a_finding_is_recorded_once(self) -> None:
        found = report_pb2.SignoffReport()
        main.record_g13_lines(found, drawn([COPY, COPY]))
        self.assertEqual([f.scope for f in found.g13_lines], ["X1"])


if __name__ == "__main__":
    unittest.main()
