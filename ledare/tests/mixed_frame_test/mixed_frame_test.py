# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds gf180mcuD's mixed-frame fixtures, as their blocks drew, filled and
checked them, to what step 6 of docs/proposals/done/mosfet_classes.md asks of
them beyond passing their own tests: every deck's report has no rule's
violation and no guideline's finding but the cut-enclosure ones that every
core layout has (thick_oxide_test's guidelines.py); each 6 V gate stands
under a Dualgate band at its enclosures, each 3.3 V gate at least the band's
outside space from every band, and two bands at least DV.2's space apart;
each tap row stands under a band where the transistors beside it do (in its
own well, for a well's taps), and the substrate's taps between the classes
under none, DV.3's 0.24 um from the band, where that bound sets their gap;
two wells of a frame at the larger of their n-well spaces; frames side by
side at each facing pair's own figures, a core well of a mixed frame at the
3.3 V NW.2b from a core frame's; and the fill puts dummy COMP and dummy poly
inside a band and beside it, mirrored about a mirrored frame's axis.

Usage: mixed_frame_test.py --fixtures=<name>,... and each fixture's files
in the environment (CELLS_<name>, DRC_<name>, its sign-off reports, and
GDS_<name>).
"""

from __future__ import annotations

import os
import sys
import unittest
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.pdk import testing as pdk_testing
from ledare.signoff.drc import drc_report_pb2
from ledare.tests.thick_oxide_test.guidelines import CUT_ENCLOSURE_GUIDELINES

# Ledare's names of gf180mcuD's layers, by the GDS pairs that the test reads
# of a filled GDS (the descriptor's `verification.fill`).
_DUMMY_COMP = (22, 4)
_DUMMY_POLY = (30, 4)
_DUALGATE = (55, 0)

# The fixtures' 3.3 V gates are the core class's least length, 280 nm, and
# their 6 V gates 700 nm or longer: a channel at least this long is a 6 V
# one.
_THICK_LENGTH_NM = 550

# The Dualgate bands that each fixture draws.
_BANDS = {
    "fill_mirrored": 1,
    "fill_plain": 1,
    "one_frame": 1,
    "ring": 1,
    "runs_apart": 2,
    "side_by_side": 2,
    "taps_nmos": 1,
    "taps_pmos": 1,
    "taps_wells": 1,
}

# Of each fixture's tap rows and ring columns, top down and then left to
# right, whether it stands under a band: under one where the transistors
# beside it are (in its own well, for a well's taps), and the substrate's
# taps between two classes under none.
_TAPS_BANDED = {
    "one_frame": [False, False, True],
    "ring": [False, True, True, True, True, False],
    "runs_apart": [True, True],
    "taps_nmos": [False],
    "taps_pmos": [True, False],
    "taps_wells": [True, False, False, False],
}

# The fixtures whose substrate taps between two classes stand at the band's
# outside space exactly, the band's bound setting their gap.
_TAPS_AT_THE_BAND = ("taps_nmos", "taps_pmos")


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


@dataclass(frozen=True)
class _Shape:
    layer: str
    x0: int
    y0: int
    x1: int
    y1: int
    net: str

    def contains(self, other: _Shape) -> bool:
        return (
            self.x0 <= other.x0
            and self.y0 <= other.y0
            and other.x1 <= self.x1
            and other.y1 <= self.y1
        )

    def overlaps(self, other: _Shape) -> bool:
        return (
            self.x0 < other.x1
            and other.x0 < self.x1
            and self.y0 < other.y1
            and other.y0 < self.y1
        )

    def grown(self, by: int) -> _Shape:
        return _Shape(
            self.layer, self.x0 - by, self.y0 - by, self.x1 + by, self.y1 + by, ""
        )

    def distance(self, other: _Shape) -> float:
        dx = max(other.x0 - self.x1, self.x0 - other.x1, 0)
        dy = max(other.y0 - self.y1, self.y0 - other.y1, 0)
        return float((dx * dx + dy * dy) ** 0.5)


def _flat(path: Path) -> list[_Shape]:
    """The cell's shapes and its subcells', where they stand in the top."""
    library = cell_pb2.Library.FromString(path.read_bytes())
    cells = {c.name: c for c in library.cells}
    found: list[_Shape] = []
    stack: list[tuple[str, int, int]] = [(library.top, 0, 0)]
    while stack:
        name, dx, dy = stack.pop()
        cell = cells[name]
        for s in cell.geometry.shapes:
            r = s.rect
            found.append(
                _Shape(s.layer, r.x0 + dx, r.y0 + dy, r.x1 + dx, r.y1 + dy, s.net)
            )
        for p in cell.geometry.placements:
            assert p.rotation == 0 and not p.mirror, f"{p.cell} is turned"
            stack.append((p.cell, dx + p.x, dy + p.y))
    return found


def _of(shapes: Iterable[_Shape], *layers: str) -> list[_Shape]:
    return [s for s in shapes if s.layer in layers]


def _within(inner: tuple[int, int, int, int], outer: tuple[int, int, int, int]) -> bool:
    return (
        outer[0] <= inner[0]
        and outer[1] <= inner[1]
        and inner[2] <= outer[2]
        and inner[3] <= outer[3]
    )


class MixedFrameFixturesTest(unittest.TestCase):
    fixtures: list[str]

    @classmethod
    def setUpClass(cls) -> None:
        cls.fixtures = [n for n in FIXTURES.split(",") if n]
        pdk = pdk_testing.load("gf180mcuD")
        (marker,) = pdk.descriptor.layout.mos_markers
        cls.marker = marker
        cls.outside = {o.layer: o.space_nm for o in marker.outside}

    def _cells(self, name: str) -> list[_Shape]:
        return _flat(_runfile(os.environ[f"CELLS_{name}"]))

    def _drc(self, name: str) -> drc_report_pb2.DrcReport:
        (path,) = [
            p
            for p in os.environ[f"DRC_{name}"].split()
            if p.endswith("_drc_report.binpb")
        ]
        return drc_report_pb2.DrcReport.FromString(_runfile(path).read_bytes())

    def test_every_deck_finds_no_rule_broken_and_no_other_guideline(self) -> None:
        """The foundry's deck, the package's own and its guidelines deck,
        with the fill: no violation, and of the guidelines no finding but
        the cut-enclosure ones that G13's check judges (guidelines.py)."""
        for name in self.fixtures:
            with self.subTest(fixture=name):
                report = self._drc(name)
                self.assertEqual(report.violations, 0, report)
                self.assertEqual(len(report.decks), 2, report.decks)
                found = {g.name for g in report.guidelines if g.violations}
                self.assertLessEqual(
                    found,
                    CUT_ENCLOSURE_GUIDELINES,
                    found - CUT_ENCLOSURE_GUIDELINES,
                )

    def test_each_gate_stands_by_its_class(self) -> None:
        """Each 6 V gate's channel under a band by DV.6's 0.24 um, each 3.3 V
        gate's channel at least DV.3's 0.24 um from every band, and every
        two bands at least DV.2's 0.44 um apart: as many bands as each
        fixture's runs."""
        diffusion = self.outside["diff"]
        for name in self.fixtures:
            with self.subTest(fixture=name):
                shapes = self._cells(name)
                bands = _of(shapes, "dualgate")
                self.assertEqual(len(bands), _BANDS[name], bands)
                channels = [s for s in _of(shapes, "diff") if s.net == ""]
                thick = [c for c in channels if c.x1 - c.x0 >= _THICK_LENGTH_NM]
                core = [c for c in channels if c.x1 - c.x0 < _THICK_LENGTH_NM]
                self.assertTrue(thick, name)
                self.assertTrue(core, name)
                for c in thick:
                    grown = c.grown(self.marker.diffusion_enclosure_nm)
                    self.assertTrue(
                        any(b.contains(grown) for b in bands), f"{name}: {c}"
                    )
                for c in core:
                    for b in bands:
                        self.assertGreaterEqual(
                            c.distance(b), diffusion, f"{name}: {c}"
                        )
                for i, a in enumerate(bands):
                    for b in bands[i + 1 :]:
                        self.assertGreaterEqual(a.distance(b), 440, f"{name}: {a}, {b}")

    def test_tap_rows_stand_under_their_neighbours_markers(self) -> None:
        """Each tap row and ring column under a band where the transistors
        beside it are, in its own well for a well's taps, and the substrate's
        taps between two classes under none; where those taps' gap is the
        band's bound, at DV.3's 0.24 um from it exactly."""
        tap_space = self.outside["tap"]
        for name, expected in _TAPS_BANDED.items():
            if name not in self.fixtures:
                continue
            with self.subTest(fixture=name):
                shapes = self._cells(name)
                bands = _of(shapes, "dualgate")
                taps = sorted(_of(shapes, "tap"), key=lambda t: (-t.y1, t.x0))
                banded = [any(b.contains(t) for b in bands) for t in taps]
                self.assertEqual(banded, expected, taps)
                for t, inside in zip(taps, banded, strict=True):
                    if not inside:
                        nearest = min(t.distance(b) for b in bands)
                        self.assertGreaterEqual(nearest, tap_space, f"{name}: {t}")
                if name in _TAPS_AT_THE_BAND:
                    (vss,) = [t for t in taps if t.net == "vss"]
                    self.assertEqual(
                        min(vss.distance(b) for b in bands), tap_space, name
                    )

    def test_two_wells_stand_at_the_larger_of_their_spaces(self) -> None:
        """taps_wells' thick well and its core well, a row of the
        substrate's taps between them, at NW.2b's 6 V 1.7 um, the larger of
        the two wells' figures, which binds there."""
        if "taps_wells" not in self.fixtures:
            return
        wells = sorted(_of(self._cells("taps_wells"), "nwell"), key=lambda w: w.y0)
        self.assertEqual(len(wells), 2, wells)
        self.assertEqual(wells[1].y0 - wells[0].y1, 1700)

    def test_frames_side_by_side_read_each_shape_by_its_view(self) -> None:
        """side_by_side's three frames' wells, left to right: the core
        frame's, the mixed frame's core well and the thick frame's. The
        mixed frame's core well stands NW.2b's 3.3 V 1.4 um from the core
        frame's, where one view for the frame would ask the 6 V 1.7 um, and
        the thick frame's well 1.7 um from it."""
        if "side_by_side" not in self.fixtures:
            return
        wells = sorted(_of(self._cells("side_by_side"), "nwell"), key=lambda w: w.x0)
        self.assertEqual(len(wells), 3, wells)
        gaps = [b.x0 - a.x1 for a, b in zip(wells, wells[1:], strict=False)]
        self.assertEqual(gaps, [1400, 1700])

    def test_the_fill_stands_inside_a_band_and_beside_it_mirrored(self) -> None:
        """Dummy COMP and dummy poly inside the band and beside it; of the
        mirrored frame, a layout of one frame, whose fill the generator
        mirrors about x = 0 (no strips, `Geometry.strips`), each layer's
        fill within the band about the axis its own image there."""
        for name, mirrored in (("fill_plain", False), ("fill_mirrored", True)):
            if name not in self.fixtures:
                continue
            with self.subTest(fixture=name):
                library = gdstk.read_gds(str(_runfile(os.environ[f"GDS_{name}"])))
                (top,) = library.top_level()
                assert isinstance(top, gdstk.Cell)
                polygons = top.get_polygons()

                def boxes(pair: tuple[int, int]) -> list[tuple[int, int, int, int]]:
                    found = []
                    for p in polygons:
                        if (p.layer, p.datatype) == pair:
                            (x0, y0), (x1, y1) = p.bounding_box()
                            found.append(
                                (
                                    round(x0 * 1000),
                                    round(y0 * 1000),
                                    round(x1 * 1000),
                                    round(y1 * 1000),
                                )
                            )
                    return found

                (band,) = boxes(_DUALGATE)
                path = _runfile(os.environ[f"CELLS_{name}"])
                cells = cell_pb2.Library.FromString(path.read_bytes())
                (cell,) = [c for c in cells.cells if c.name == cells.top]
                self.assertEqual(list(cell.geometry.strips), [], name)
                for pair in (_DUMMY_COMP, _DUMMY_POLY):
                    dummies = boxes(pair)
                    inside = [d for d in dummies if _within(d, band)]
                    self.assertTrue(inside, f"{name}: no {pair} inside {band}")
                    beside = [
                        d
                        for d in dummies
                        if d[0] >= band[2]
                        or d[2] <= band[0]
                        or d[1] >= band[3]
                        or d[3] <= band[1]
                    ]
                    self.assertTrue(beside, f"{name}: no {pair} beside the band")
                    if not mirrored:
                        continue
                    half = min(-band[0], band[2])
                    about = {d for d in inside if -half <= d[0] and d[2] <= half}
                    images = {(-d[2], d[1], -d[0], d[3]) for d in about}
                    self.assertTrue(about, f"{name}: no {pair} about the axis")
                    self.assertEqual(about, images, f"{name}: {pair} about x = 0")


if __name__ == "__main__":
    FIXTURES = ""
    for arg in list(sys.argv[1:]):
        if arg.startswith("--fixtures="):
            FIXTURES = arg.removeprefix("--fixtures=")
            sys.argv.remove(arg)
    unittest.main()
