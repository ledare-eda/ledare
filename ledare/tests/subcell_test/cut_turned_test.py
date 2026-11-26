"""What `cut_turned`'s checks read of its subcells turned a quarter, on its
cells as its layout action drew them, on each PDK.

- The flatten keeps each subcell's scope with its placement: `ringed`
  turned 90, `first` turned 270 and `second` upright, each standing by its
  box's middle, as a lone cell of no axis does.
- The source taps' check reads each subcell's rows and taps in its frame,
  the nearest tap where its placement puts it: M2's, in `first`, at its
  row's left as the turn stands it, and M3's, in the upright `second`, at its
  row's bottom, each measured alike, as the two are drawn alike.
- The matching test reads M2's gate across, where `first`'s turn lays it,
  and M3's up: their group, which stands in both subcells, falls short of
  gate direction, and of nothing else.
- The block's `mirror_x` within `first`'s band, which takes n and g as
  each other's images, lists `first`'s pins of them, which its turn stands
  at its two sides at unlike heights, as without an image, and pairs
  nothing: the expansion compares the pins where the placement put them.
- On gf180mcuD, which answers it by its rules, the guard rings' check
  reads `ringed`'s ring in its frame, named by its path, and finds of it
  what it finds of `cut`'s upright one; with the scope's turn lost, its
  translation kept, it reads the ring's shapes elsewhere and finds it
  otherwise.

    cut_turned_test <pdk>|<cells>|<circuit>|<matching report> ... \
        <the files of cut_turned_<pdk>_stick> ...
"""

from __future__ import annotations

import dataclasses
import sys
import unittest
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, SubcellScope, from_library
from ledare.layout.geometry import Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import measuring
from ledare.signoff.matching import matching_report_pb2
from ledare.signoff.source_taps import source_taps


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@dataclass(frozen=True)
class _Drawn:
    """A PDK's cell as drawn, its circuit, and its matching report."""

    pdk: str
    library: cell_pb2.Library
    package: circuit_pb2.Package
    report: matching_report_pb2.MatchingReport

    def cell(self) -> Cell:
        """The cell, read again, so that a test may change its scopes."""
        return from_library(self.library)


def _drawn() -> Iterator[_Drawn]:
    for argument in sys.argv[1:]:
        if "|" not in argument:
            continue
        pdk, cells, circuit, report = argument.split("|")
        yield _Drawn(
            pdk,
            cell_pb2.Library.FromString(_runfile(cells).read_bytes()),
            circuit_pb2.Package.FromString(_runfile(circuit).read_bytes()),
            matching_report_pb2.MatchingReport.FromString(
                _runfile(report).read_bytes()
            ),
        )


def _expanded(pdk: str) -> str:
    """The text of what the expansion of the block's own layout wrote on
    `pdk` (`cut_turned_<pdk>_stick_expanded.txt`)."""
    wanted = f"cut_turned_{pdk}_stick_expanded.txt"
    (found,) = [a for a in sys.argv[1:] if "|" not in a and a.endswith(wanted)]
    return _runfile(found).read_text()


def _scope(cell: Cell, path: str) -> SubcellScope:
    (found,) = [s for s in cell.subcells if s.path == path]
    return found


class CutTurnedTest(unittest.TestCase):
    drawn: dict[str, _Drawn]

    @classmethod
    def setUpClass(cls) -> None:
        cls.drawn = {d.pdk: d for d in _drawn()}

    def test_both_processes(self) -> None:
        self.assertEqual(sorted(self.drawn), ["gf180mcuD", "sky130A"])

    def test_each_scope_stands_as_its_subcell_was_placed(self) -> None:
        for pdk, d in self.drawn.items():
            with self.subTest(pdk=pdk):
                cell = d.cell()
                self.assertEqual(
                    sorted((s.path, s.transform.rotation) for s in cell.subcells),
                    [("first", 270), ("ringed", 90), ("second", 0)],
                )
                self.assertFalse(any(s.transform.mirror for s in cell.subcells))
                grid = pdk_lib.load(pdk).descriptor.grid_nm
                for scope in cell.subcells:
                    box = scope.transform.rect(scope.box)
                    self.assertLessEqual(abs(box.x0 + box.x1), grid, scope.path)
                # No subcell's cell stands in it, nor any pin but the
                # block's.
                self.assertEqual(cell.instances, [])
                self.assertEqual(
                    {p.net for p in cell.pins}, {"d", "d1", "d2", "g", "n", "s"}
                )

    def test_the_source_taps_read_each_subcells_taps_where_it_stands(self) -> None:
        for pdk, d in self.drawn.items():
            with self.subTest(pdk=pdk):
                cell = d.cell()
                tech = Tech(pdk_lib.load(pdk))
                found = {
                    s.device: s for s in source_taps.sources(cell, d.package, tech)
                }
                self.assertEqual(sorted(found), ["M2", "M3"])
                for device, path, side in (
                    ("M2", "first", "left"),
                    ("M3", "second", "bottom"),
                ):
                    source = found[device]
                    scope = _scope(cell, path)
                    (row,) = scope.tap_rows
                    self.assertEqual(source.tap, scope.transform.rect(row.tap), device)
                    self.assertEqual(source.side, side, device)
                # Drawn alike, the turned one and the upright one measure
                # alike, each in its frame.
                self.assertEqual(
                    (found["M2"].distance, found["M2"].least),
                    (found["M3"].distance, found["M3"].least),
                )

    def test_the_matched_group_across_a_turned_cut_falls_short_of_gate_direction(
        self,
    ) -> None:
        for pdk, d in self.drawn.items():
            with self.subTest(pdk=pdk):
                (group,) = [g for g in d.report.groups if g.name == "M2/M3"]
                short = {r.rule: r for r in group.rules if not r.passed}
                self.assertEqual(sorted(short), ["gate direction"])
                detail = short["gate direction"].detail
                self.assertIn("along x: 1 of M2", detail)
                self.assertIn("along y: 1 of M3", detail)

    def test_the_mirror_x_lists_the_turned_subcells_pins_without_images(
        self,
    ) -> None:
        for pdk in self.drawn:
            with self.subTest(pdk=pdk):
                text = _expanded(pdk)
                self.assertNotIn("correspondences:", text)
                pins: list[str] = []
                for line in text.split("unpaired pins:\n", 1)[1].splitlines():
                    if not line.startswith("  "):
                        break
                    pins.append(line.split()[0])
                self.assertEqual(pins, ["b.first.g", "b.first.n"])

    def test_the_guard_ring_is_read_in_its_scopes_frame(self) -> None:
        d = self.drawn["gf180mcuD"]
        pdk = pdk_lib.load("gf180mcuD")

        def items(cell: Cell) -> set[str]:
            # The guard rings as the sign-off program reports them, by
            # gf180mcuD's own answer, which runs them.
            found = measuring.measure(cell.library(pdk.name), d.package, pdk)
            self.assertIn("guard_rings", found.checked)
            self.assertNotIn("guard_rings", [e.hazard for e in found.errors])
            return {f.item for f in found.findings if f.hazard == "guard_rings"}

        # cut's upright `ringed` falls short of these, which its BUILD
        # declines alike.
        upright = {
            "ringed/ring_top: bottom width",
            "ringed/ring_top: left width",
            "ringed/ring_top: right width",
            "ringed/ring_top: right room",
        }
        self.assertEqual(items(d.cell()), upright)
        lost = d.cell()
        t = _scope(lost, "ringed").transform
        lost.subcells = [
            dataclasses.replace(s, transform=Transform(t.x, t.y, 0, t.mirror))
            if s.path == "ringed"
            else s
            for s in lost.subcells
        ]
        self.assertNotEqual(items(lost), upright)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
