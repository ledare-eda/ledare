# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The pins that a `pass_through` passes, as built, on both PDKs
(`Layout.pass_pin`; decisions/verification.md, "G13's check reads the
finished cell ..."): each copy is the metal of the drawing that drew the
pin, generated, never the passing block's own intervention.

- `cut`, whose subcell `held` passes X1's pins and whose own vias land on
  them: a DMF.5 marker of such a via on m3 is a generated landing, which its
  end-pad outcome explains; the copies are X1's; and G13's widening strips
  along them, which `held`'s finishing draws, are `held`'s, generated.
- `cut_paired_nested`, whose subcell `both` passes its subcell `load`'s pin
  of bias, which the block passes in turn: every copy of it and every pin
  of it keeps the drawing that drew it, `both/load`, not the drawing that
  passed it last, so that the sign-off reads one drawing's line there
  (signoff/records/records.rs' `least_width_lines`), as the build's sign-off
  report of it records."""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, Shape, from_library
from ledare.layout.geometry import Rect
from ledare.signoff import report_pb2 as signoff_report_pb2
from ledare.signoff.drc import drc_check
from third_party.drc import report_pb2, rules_pb2

_CELLS: dict[tuple[str, str], Path] = {}
# The build's sign-off reports, by block and PDK.
_REPORTS: dict[tuple[str, str], Path] = {}
_PDKS = ("gf180mcuD", "sky130A")


def _cells(block: str, pdk: str) -> tuple[cell_pb2.Library, Cell]:
    library = cell_pb2.Library()
    library.ParseFromString(_CELLS[(block, pdk)].read_bytes())
    return library, from_library(library)


def _copies(cell: Cell) -> list[Shape]:
    """The shapes of `cut`'s own that stand where X1's pins do, which
    `held`'s `pass_through` copied."""
    (x1,) = [i for i in cell.instances if i.name == "X1"]
    pins = {(p.layer, x1.transform.rect(p.rect)) for p in x1.cell.pins}
    return [s for s in cell.shapes if (s.layer, s.rect) in pins]


def _along(strip: Shape, line: Shape) -> bool:
    """Whether `strip` lies beside one of `line`'s long sides, as long as
    it: a widening of the line."""
    a, b = strip.rect, line.rect
    if strip.layer != line.layer:
        return False
    if b.height > b.width:
        return (a.x1 == b.x0 or a.x0 == b.x1) and (a.y0, a.y1) == (b.y0, b.y1)
    return (a.y1 == b.y0 or a.y0 == b.y1) and (a.x0, a.x1) == (b.x0, b.x1)


def _marker(library: cell_pb2.Library, cut: Shape) -> int:
    """The source that the DRC report attributes to a DMF.5 marker of
    via3 on m3 at `cut`, in the top cell (`drc_check.adapt`)."""
    package = report_pb2.Report(cell=library.top, guideline_findings=1)
    deck = package.decks.add()
    deck.configuration.id = "guidelines"
    output = deck.rules.add(name="DMF.5_Via3_Metal3", kind=rules_pb2.guideline)
    r = cut.rect
    output.violations.add().places.add(
        cell=library.top,
        bounds_nm=report_pb2.Rect(x0=r.x0, y0=r.y0, x1=r.x1, y1=r.y1),
    )
    return drc_check.adapt(package, library).guideline_origins[0].source


class CutTest(unittest.TestCase):
    def test_a_landing_on_a_passed_pin_is_generated(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                library, cell = _cells("cut", pdk)
                copies = _copies(cell)
                self.assertTrue(copies)
                self.assertEqual(
                    {(s.source, s.scope) for s in copies},
                    {(cell_pb2.Shape.GENERATED, "X1")},
                )
                vias = [
                    s
                    for s in cell.shapes
                    if s.layer == "via3"
                    and any(c.layer == "m3" and c.rect.overlaps(s.rect) for c in copies)
                ]
                self.assertTrue(vias)
                for via in vias:
                    self.assertEqual(
                        _marker(library, via), cell_pb2.Shape.GENERATED, via
                    )

    def test_the_widening_of_a_passed_pin_is_the_passing_drawings(self) -> None:
        # G13's strips along a copy, each beside one of its long sides and
        # as long as it, which `held`'s own finishing draws: generated, as
        # Ledare draws them, and `held`'s, the drawing that widened the
        # line, not X1's, whose pin the copy is. Only gf180mcuD widens
        # lines (`relaxed_line_width_percent`).
        _, cell = _cells("cut", "gf180mcuD")
        copies = _copies(cell)
        strips = [
            s
            for s in cell.shapes
            if s.relaxed_strip and any(_along(s, c) for c in copies)
        ]
        self.assertTrue(strips)
        self.assertEqual(
            {(s.source, s.scope) for s in strips},
            {(cell_pb2.Shape.GENERATED, "held")},
        )


class NestedTest(unittest.TestCase):
    def test_a_pin_passed_twice_keeps_the_drawing_that_drew_it(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                _, cell = _cells("cut_paired_nested", pdk)
                pins = [p for p in cell.pins if p.net == "bias"]
                self.assertTrue(pins)
                self.assertEqual({p.scope for p in pins}, {"both/load"})
                places = {(p.layer, p.rect) for p in pins}
                copies = [
                    s
                    for s in cell.shapes
                    if (s.layer, s.rect) in places and not s.relaxed_strip
                ]
                # The block's copy and `both`'s, flattened, each the line
                # that `load` drew.
                self.assertGreaterEqual(len(copies), 2)
                self.assertEqual({s.scope for s in copies}, {"both/load"})
                # The lines that the sign-off program records of the cells,
                # in the build's report of them.
                found = signoff_report_pb2.SignoffReport.FromString(
                    _REPORTS[("cut_paired_nested", pdk)].read_bytes()
                )
                drawers = {
                    line.scope
                    for line in (
                        *found.stated_least_widths,
                        *found.unstated_least_widths,
                    )
                    if line.cell == cell.name
                    and (line.layer, Rect.of(line.line)) in places
                }
                # gf180mcuD draws the line at m3's least width, which the
                # sign-off reads as `load`'s alone; sky130A draws it wider.
                self.assertEqual(
                    drawers, {"both/load"} if pdk == "gf180mcuD" else set()
                )


def _main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--cells", action="append", default=[])
    parser.add_argument("--report", action="append", default=[])
    args, rest = parser.parse_known_args()
    files = runfiles.Create()
    assert files is not None
    for given in args.cells:
        key, rlocation = given.split("=", 1)
        block, pdk = key.split(":")
        located = files.Rlocation(rlocation)
        assert located is not None, rlocation
        _CELLS[(block, pdk)] = Path(located)
    for given in args.report:
        key, rlocation = given.split("=", 1)
        block, pdk = key.split(":")
        located = files.Rlocation(rlocation)
        assert located is not None, rlocation
        _REPORTS[(block, pdk)] = Path(located)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
