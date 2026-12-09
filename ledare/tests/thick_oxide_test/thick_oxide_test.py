# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds gf180mcuD's thick-oxide fixtures, as their blocks drew, filled and
checked them, to what step 4 of docs/proposals/done/mosfet_classes.md asks of
them beyond passing their own tests: every deck's report has no rule's
violation and no guideline's finding but the cut-enclosure ones that every
core layout has (guidelines.py); each frame of 6 V
devices stands under a Dualgate band at its enclosures; the series node
stands at the marker's 0.40 um; G13 lengthens gates' free end caps under a
band, a stepped region's both; narrow fingers flare by the 6 V neck;
frames and cells side by side keep the 6 V and marker figures between
them, a figure that the marker gives setting their gap, whose cost over two
core frames the test prints; and the fill puts
dummy COMP and dummy poly inside a band and beside it, mirrored about each
mirrored frame's own axis.

Usage: thick_oxide_test.py --fixtures=<name>,... and each fixture's files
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

# The fixtures whose every MOSFET is a 6 V one, each a frame alone.
_THICK_ALONE = (
    "alone",
    "butted",
    "matched",
    "narrow",
    "narrow_butted",
    "ring",
    "series",
    "stepped",
)

# Of the fill's fixtures of 6 V frames and core ones, the 6 V frames, by
# their strips' frames, each the frame's top rail.
_THICK_STRIPS = {"fill_frames": ("top1", "top2"), "fill_mirrored": ("top1",)}

# The least spaces between two frames, as the larger of the two frames'
# views gives them where one is of `thick_oxide` (rows/facing.rs), and the
# marker's outside spaces; and of the core view, where no frame has a band.
_FRAME_FIGURES = {
    ("nwell", "nwell"): (1700, 1400),
    ("nwell", "diff"): (600, 430),
    ("nwell", "tap"): (160, 120),
    ("diff", "diff"): (360, 280),
    ("tap", "tap"): (360, 280),
    ("diff", "tap"): (360, 280),
    ("poly", "diff"): (300, 100),
    ("poly", "tap"): (300, 100),
    ("poly", "poly"): (240, 240),
}

# At a seam of cells the seam table's figures (rows/seams.rs), which fold
# diffusion and taps into COMP, and take the marker's view where a side
# draws it: an n-well 0.60 um from either, as from diffusion.
_SEAM_FIGURES = {
    **_FRAME_FIGURES,
    ("nwell", "tap"): (600, 430),
    ("diff", "pplus"): (160, 160),
    ("tap", "pplus"): (160, 160),
    ("diff", "nplus"): (160, 160),
    ("tap", "nplus"): (160, 160),
    ("nwell", "pplus"): (430, 430),
    ("poly", "nplus"): (320, 320),
    ("poly", "pplus"): (320, 320),
}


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
    relaxed: bool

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


def _flat(path: Path) -> list[_Shape]:
    """The cell's shapes and its subcells', where they stand in the top."""
    library = cell_pb2.Library.FromString(path.read_bytes())
    cells = {c.name: c for c in library.cells}
    found: list[_Shape] = []
    stack: list[tuple[str, int, int, int, bool]] = [(library.top, 0, 0, 0, False)]
    while stack:
        name, dx, dy, rotation, mirror = stack.pop()
        assert rotation == 0 and not mirror, f"{name} is turned"
        cell = cells[name]
        for s in cell.geometry.shapes:
            r = s.rect
            found.append(
                _Shape(
                    s.layer,
                    r.x0 + dx,
                    r.y0 + dy,
                    r.x1 + dx,
                    r.y1 + dy,
                    s.net,
                    s.relaxed_strip,
                )
            )
        for p in cell.geometry.placements:
            stack.append((p.cell, dx + p.x, dy + p.y, p.rotation, p.mirror))
    return found


def _within(inner: tuple[int, int, int, int], outer: tuple[int, int, int, int]) -> bool:
    return (
        outer[0] <= inner[0]
        and outer[1] <= inner[1]
        and inner[2] <= outer[2]
        and inner[3] <= outer[3]
    )


def _of(shapes: Iterable[_Shape], *layers: str) -> list[_Shape]:
    return [s for s in shapes if s.layer in layers]


def _gaps(left: list[_Shape], right: list[_Shape]) -> list[tuple[int, _Shape, _Shape]]:
    """Each pair of a shape of `left` and one of `right` that face each
    other across, their spans along y overlapping, by its gap."""
    found = []
    for a in left:
        for b in right:
            if a.y0 < b.y1 and b.y0 < a.y1 and a.x1 <= b.x0:
                found.append((b.x0 - a.x1, a, b))
    return sorted(found, key=lambda f: f[0])


class ThickOxideFixturesTest(unittest.TestCase):
    fixtures: list[str]

    @classmethod
    def setUpClass(cls) -> None:
        cls.fixtures = [n for n in FIXTURES.split(",") if n]
        pdk = pdk_testing.load("gf180mcuD")
        (marker,) = pdk.descriptor.layout.mos_markers
        cls.marker = marker

    def _cells(self, name: str) -> list[_Shape]:
        return _flat(_runfile(os.environ[f"CELLS_{name}"]))

    def _strips(self, name: str) -> list[cell_pb2.FillStrip]:
        """The top cell's strips of the fill, as its drawing records them."""
        path = _runfile(os.environ[f"CELLS_{name}"])
        library = cell_pb2.Library.FromString(path.read_bytes())
        (top,) = [c for c in library.cells if c.name == library.top]
        return list(top.geometry.strips)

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
        the cut-enclosure ones that G13's check judges, which the core
        frames of `two_core` report too (guidelines.py)."""
        found: dict[str, set[str]] = {}
        for name in self.fixtures:
            with self.subTest(fixture=name):
                report = self._drc(name)
                self.assertEqual(report.violations, 0, report)
                kinds = {deck.deck for deck in report.decks}
                self.assertEqual(len(report.decks), 2, kinds)
                found[name] = {g.name for g in report.guidelines if g.violations}
                self.assertLessEqual(
                    found[name],
                    CUT_ENCLOSURE_GUIDELINES,
                    found[name] - CUT_ENCLOSURE_GUIDELINES,
                )
        self.assertTrue(found.get("two_core"), "the core baseline reports none")

    def test_each_thick_oxide_frame_stands_under_its_band(self) -> None:
        """Each 6 V gate under a Dualgate band, which encloses the frame's
        diffusion and taps by DV.6's 0.24 um and its poly by DV.8's 0.40:
        every such shape of the fixtures of 6 V frames alone, and of the
        fill's fixtures every one in a 6 V frame's strip."""
        for name in [*_THICK_ALONE, *_THICK_STRIPS]:
            if name not in self.fixtures:
                continue
            with self.subTest(fixture=name):
                shapes = self._cells(name)
                bands = _of(shapes, "dualgate")
                self.assertTrue(bands, name)
                if name in _THICK_STRIPS:
                    spans = [
                        (s.x0, s.x1)
                        for s in self._strips(name)
                        if s.frame in _THICK_STRIPS[name]
                    ]
                    self.assertEqual(len(spans), len(_THICK_STRIPS[name]), name)
                    self.assertEqual(len(bands), len(spans), name)
                    shapes = [
                        s
                        for s in shapes
                        if any(x0 <= s.x0 and s.x1 <= x1 for x0, x1 in spans)
                    ]
                for s in _of(shapes, "diff", "tap", "poly"):
                    reach = (
                        self.marker.poly_enclosure_nm
                        if s.layer == "poly"
                        else self.marker.diffusion_enclosure_nm
                    )
                    grown = _Shape(
                        s.layer,
                        s.x0 - reach,
                        s.y0 - reach,
                        s.x1 + reach,
                        s.y1 + reach,
                        "",
                        False,
                    )
                    self.assertTrue(
                        any(b.contains(grown) for b in bands),
                        f"{name}: {s} not enclosed",
                    )

    def test_the_series_node_stands_at_the_markers_length(self) -> None:
        """The node between M1 and M2, drawn without a contact, at PL.3b's
        6 V figure, the marker's 0.40 um."""
        shapes = self._cells("series")
        channels = sorted(
            (s for s in _of(shapes, "diff") if s.net == ""), key=lambda s: s.x0
        )
        self.assertEqual(len(channels), 2, channels)
        self.assertEqual(channels[1].x0 - channels[0].x1, self.marker.uncontacted_nm)
        self.assertEqual(self.marker.uncontacted_nm, 400)

    def test_g13_lengthens_free_end_caps_under_the_band(self) -> None:
        """G13 lengthens gates' free end caps under a band where there is
        room, both gates' of a stepped region."""
        # The plain inverter's rows stand at the 6 V poly-to-tap space from
        # their rails, which leaves its caps no room.
        for name in [n for n in _THICK_ALONE if n != "alone"]:
            with self.subTest(fixture=name):
                shapes = self._cells(name)
                strips = [s for s in _of(shapes, "poly") if s.relaxed]
                self.assertTrue(strips, f"{name}: no end cap lengthened")
        shapes = self._cells("stepped")
        gates = [
            g
            for g in _of(shapes, "poly")
            if not g.relaxed
            and any(g.overlaps(c) for c in _of(shapes, "diff") if c.net == "")
        ]
        strips = [s for s in _of(shapes, "poly") if s.relaxed]
        lengthened = {
            (g.x0, g.x1)
            for g in gates
            if any(
                s.x0 >= g.x0 and s.x1 <= g.x1 and (s.y0 == g.y1 or s.y1 == g.y0)
                for s in strips
            )
        }
        self.assertEqual(len({(g.x0, g.x1) for g in gates}), 2, gates)
        self.assertEqual(len(lengthened), 2, (gates, strips))

    def test_narrow_fingers_flare_by_the_six_volt_neck(self) -> None:
        """300 nm fingers' contacted regions flare to a contact column, the
        butted ones' to the butting's 0.42 um, each the 6 V view's poly to
        diffusion, 0.30 um relaxed to 0.33, from its gate."""
        for name, pad in (("narrow", 360), ("narrow_butted", 420)):
            with self.subTest(fixture=name):
                shapes = self._cells(name)
                channels = [s for s in _of(shapes, "diff") if s.net == ""]
                self.assertTrue(channels)
                for c in channels:
                    self.assertEqual(c.y1 - c.y0, 300, c)
                pads = [s for s in _of(shapes, "diff") if s.net and s.y1 - s.y0 >= pad]
                self.assertTrue(pads, name)
                necks = sorted(
                    {
                        min(abs(p.x0 - c.x1), abs(c.x0 - p.x1))
                        for p in pads
                        for c in channels
                        if p.y0 < c.y1 and c.y0 < p.y1
                    }
                )
                self.assertEqual(necks[0], 330, necks)

    def test_frames_and_cells_side_by_side_stand_at_a_six_volt_figure(self) -> None:
        """Between a thick-oxide frame or cell and its neighbour, no facing
        pair nearer than its figure (the larger view's between frames, the
        seam table's between cells, the band's outside spaces), and the pair
        that sets their gap one whose figure the marker gives: NW.2b's 1.7
        um between frames' n-wells, DF.16's 0.60 um from a cell's n-well to
        the thick-oxide diffusion and taps; two core frames at the base's
        1.4 um. It prints the cost over two core frames."""
        expected = {
            "beside_core": (("nwell", "nwell"), 1700),
            "two_thick": (("nwell", "nwell"), 1700),
            "two_core": (("nwell", "nwell"), 1400),
            "cells_beside": (("COMP", "nwell"), 600),
            "child_seam": (("COMP", "nwell"), 600),
        }
        measured: dict[str, int] = {}
        for name, (pair, figure) in expected.items():
            if name not in self.fixtures:
                continue
            with self.subTest(fixture=name):
                table = (
                    _SEAM_FIGURES
                    if name in ("cells_beside", "child_seam")
                    else _FRAME_FIGURES
                )
                figures: dict[tuple[str, str], tuple[int, int]] = {}
                for (a, b), both in table.items():
                    figures[(a, b)] = both
                    figures[(b, a)] = both
                for target, space in (
                    (o.layer, o.space_nm) for o in self.marker.outside
                ):
                    figures[("dualgate", target)] = (space, 0)
                    figures[(target, "dualgate")] = (space, 0)
                figures[("dualgate", "dualgate")] = (440, 0)
                layers = {a for a, _ in figures}
                shapes = [s for s in self._cells(name) if s.layer in layers]
                banded = bool(_of(shapes, "dualgate"))
                # The two frames, split at the widest empty column between them.
                xs = sorted({s.x0 for s in shapes} | {s.x1 for s in shapes})
                best: tuple[int, int] | None = None
                for a, b in zip(xs, xs[1:], strict=False):
                    if any(s.x0 < (a + b) / 2 < s.x1 for s in shapes):
                        continue
                    if best is None or b - a > best[1] - best[0]:
                        best = (a, b)
                assert best is not None, name
                left = [s for s in shapes if s.x1 <= best[0]]
                right = [s for s in shapes if s.x0 >= best[1]]
                slacks = []
                for gap, a, b in _gaps(left, right):
                    both = figures.get((a.layer, b.layer))
                    if both is None:
                        continue
                    need = both[0] if banded else both[1]
                    self.assertGreaterEqual(gap, need, f"{name}: {a} to {b}")
                    slacks.append((gap - need, need, a, b))
                slack, need, a, b = min(slacks, key=lambda f: f[0])
                kind = tuple(
                    "COMP" if s.layer in ("diff", "tap") else s.layer for s in (a, b)
                )
                self.assertEqual(slack, 0, f"{name}: no pair stands at its figure")
                self.assertEqual(
                    (tuple(sorted(kind)), need),
                    (tuple(sorted(pair)), figure),
                    f"{name}: {a} to {b}",
                )
                measured[name] = best[1] - best[0]
                print(f"{name}: {a.layer} to {b.layer} at {need} nm sets the gap")
        if "beside_core" in measured and "two_core" in measured:
            print(
                f"beside_core's frames stand {measured['beside_core'] - measured['two_core']} nm "
                f"further apart than two core frames ({measured['two_core']} nm)"
            )

    def test_the_fill_stands_inside_a_band_and_beside_it_mirrored(self) -> None:
        """Dummy COMP and dummy poly inside every band and beside the bands,
        in every strip of a frame; of a strip whose frame has an axis (its
        `FillStrip.axis_x`, as the drawing records it), each layer's fill
        within the band that it spans about the axis its own image there."""
        expected_strips = {
            "fill_plain": {"top1": False, "top2": False},
            "fill_mirrored": {"top1": True, "top3": False},
            "fill_frames": {"top1": True, "top2": True, "top3": True},
        }
        for name, expected in expected_strips.items():
            if name not in self.fixtures:
                continue
            with self.subTest(fixture=name):
                library = gdstk.read_gds(str(_runfile(os.environ[f"GDS_{name}"])))
                (top,) = library.top_level()
                assert isinstance(top, gdstk.Cell)
                polygons = top.get_polygons()

                def boxes(
                    pair: tuple[int, int],
                ) -> list[tuple[int, int, int, int]]:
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

                bands = boxes(_DUALGATE)
                self.assertTrue(bands, name)
                strips = self._strips(name)
                self.assertEqual(len(strips), len(expected), strips)
                self.assertEqual(
                    {s.frame: s.HasField("axis_x") for s in strips},
                    expected,
                    name,
                )
                for pair in (_DUMMY_COMP, _DUMMY_POLY):
                    dummies = boxes(pair)
                    for b in bands:
                        inside = [d for d in dummies if _within(d, b)]
                        self.assertTrue(inside, f"{name}: no {pair} inside {b}")
                    beside = [
                        d
                        for d in dummies
                        if all(
                            d[0] >= b[2] or d[2] <= b[0] or d[1] >= b[3] or d[3] <= b[1]
                            for b in bands
                        )
                    ]
                    self.assertTrue(beside, f"{name}: no {pair} beside the bands")
                    for strip in strips:
                        own = {
                            d for d in dummies if strip.x0 <= d[0] and d[2] <= strip.x1
                        }
                        self.assertTrue(
                            own, f"{name}: no {pair} in {strip.frame}'s strip"
                        )
                        if not strip.HasField("axis_x"):
                            continue
                        axis = strip.axis_x
                        half = min(axis - strip.x0, strip.x1 - axis)
                        mirrored = {
                            d
                            for d in own
                            if axis - half <= d[0] and d[2] <= axis + half
                        }
                        images = {
                            (2 * axis - d[2], d[1], 2 * axis - d[0], d[3])
                            for d in mirrored
                        }
                        self.assertTrue(
                            mirrored, f"{name}: no {pair} about {strip.frame}'s axis"
                        )
                        self.assertEqual(
                            mirrored,
                            images,
                            f"{name}: {pair} about {strip.frame}'s axis {axis}",
                        )


if __name__ == "__main__":
    FIXTURES = ""
    for arg in list(sys.argv[1:]):
        if arg.startswith("--fixtures="):
            FIXTURES = arg.removeprefix("--fixtures=")
            sys.argv.remove(arg)
    unittest.main()
