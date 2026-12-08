# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds gf180mcuD's thick-oxide fixtures, as their blocks drew, filled and
checked them, to what step 4 of docs/proposals/mosfet_classes.md asks of
them beyond passing their own tests: every deck's report has no rule's
violation and no 6 V or Dualgate guideline's finding; each frame of 6 V
devices stands under a Dualgate band at its enclosures; the series node
stands at the marker's 0.40 um; G13 lengthens gates' free end caps under a
band, a stepped region's both; narrow fingers flare by the 6 V neck;
frames and cells side by side keep the 6 V and marker figures between
them, whose cost over two core frames the test prints; and the fill puts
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

# Words of the decks' outputs that would be a 6 V figure's or Dualgate's.
_SIX_VOLT_WORDS = ("_MV", "DV.", "PL.3b", "PL.9", "NW.2", "DF.16", "DF.17")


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

    def _drc(self, name: str) -> drc_report_pb2.DrcReport:
        (path,) = [
            p
            for p in os.environ[f"DRC_{name}"].split()
            if p.endswith("_drc_report.binpb")
        ]
        return drc_report_pb2.DrcReport.FromString(_runfile(path).read_bytes())

    def test_every_deck_finds_no_rule_broken_and_no_six_volt_guideline(self) -> None:
        """The foundry's deck, the package's own and its guidelines deck,
        with the fill: no violation, and of the guidelines' findings none of
        a 6 V figure or of Dualgate; the others the core frames have too."""
        for name in self.fixtures:
            with self.subTest(fixture=name):
                report = self._drc(name)
                self.assertEqual(report.violations, 0, report)
                kinds = {deck.deck for deck in report.decks}
                self.assertEqual(len(report.decks), 2, kinds)
                found = sorted({g.name for g in report.guidelines if g.violations})
                six_volt = [n for n in found if any(w in n for w in _SIX_VOLT_WORDS)]
                self.assertEqual(six_volt, [], found)

    def test_each_thick_oxide_frame_stands_under_its_band(self) -> None:
        """Each 6 V gate under a Dualgate band, which encloses the frame's
        diffusion and taps by DV.6's 0.24 um and its poly by DV.8's 0.40."""
        for name in [*_THICK_ALONE, "fill_mirrored", "fill_frames"]:
            if name not in self.fixtures:
                continue
            with self.subTest(fixture=name):
                shapes = self._cells(name)
                bands = _of(shapes, "dualgate")
                self.assertTrue(bands, name)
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

    def test_frames_and_cells_side_by_side_keep_the_six_volt_figures(self) -> None:
        """Between a thick-oxide frame or cell and its neighbour, no facing
        pair nearer than the larger view's figure or the band's outside
        space, and the gap's cost over two core frames, which it prints."""
        marker_space = {o.layer: o.space_nm for o in self.marker.outside}
        figures = {
            ("dualgate", "dualgate"): 440,
            ("nwell", "nwell"): 1700,
            ("nwell", "diff"): 600,
            ("diff", "nwell"): 600,
            ("nwell", "tap"): 160,
            ("tap", "nwell"): 160,
            ("diff", "diff"): 360,
            ("tap", "tap"): 360,
            ("diff", "tap"): 360,
            ("tap", "diff"): 360,
            ("poly", "diff"): 300,
            ("diff", "poly"): 300,
            ("poly", "tap"): 300,
            ("tap", "poly"): 300,
            ("poly", "poly"): 240,
        }
        for layer, space in marker_space.items():
            figures[("dualgate", layer)] = space
            figures[(layer, "dualgate")] = space
        measured: dict[str, int] = {}
        for name in (
            "beside_core",
            "two_thick",
            "two_core",
            "cells_beside",
            "child_seam",
        ):
            if name not in self.fixtures:
                continue
            with self.subTest(fixture=name):
                shapes = [
                    s for s in self._cells(name) if s.layer in {k[0] for k in figures}
                ]
                bands = _of(shapes, "dualgate")
                wells = sorted(_of(shapes, "nwell"), key=lambda s: s.x0)
                # The frames: the left one's shapes and the right one's,
                # split at the widest empty column between them.
                xs = sorted({s.x0 for s in shapes} | {s.x1 for s in shapes})
                best = None
                for a, b in zip(xs, xs[1:], strict=False):
                    mid = (a + b) / 2
                    if any(s.x0 < mid < s.x1 for s in shapes):
                        continue
                    if best is None or b - a > best[1] - best[0]:
                        best = (a, b)
                self.assertIsNotNone(best, name)
                assert best is not None
                left = [s for s in shapes if s.x1 <= best[0]]
                right = [s for s in shapes if s.x0 >= best[1]]
                measured[name] = best[1] - best[0]
                for gap, a, b in _gaps(left, right):
                    need = figures.get((a.layer, b.layer))
                    if need is None:
                        continue
                    if "dualgate" not in (a.layer, b.layer) and not bands:
                        continue
                    self.assertGreaterEqual(gap, need, f"{name}: {a} to {b}")
                binding = _gaps(left, right)[0]
                print(
                    f"{name}: frames {measured[name]} nm apart, the nearest pair "
                    f"{binding[1].layer} to {binding[2].layer} at {binding[0]} nm; "
                    f"bands {len(bands)}, n-wells {len(wells)}"
                )
        if "beside_core" in measured and "two_core" in measured:
            print(
                f"beside_core's gap costs {measured['beside_core'] - measured['two_core']} nm "
                f"over two core frames' ({measured['two_core']} nm)"
            )

    def test_the_fill_stands_inside_a_band_and_beside_it_mirrored(self) -> None:
        """Dummy COMP and dummy poly inside a band and, of fill_plain, beside
        it; of the mirrored fixtures, each band's fill its own image about
        the band's middle, which its frame's axis is, fill_frames' its dummy
        COMP alone."""
        for name in ("fill_plain", "fill_mirrored", "fill_frames"):
            if name not in self.fixtures:
                continue
            with self.subTest(fixture=name):
                library = gdstk.read_gds(str(_runfile(os.environ[f"GDS_{name}"])))
                (top,) = library.top_level()
                assert isinstance(top, gdstk.Cell)
                polygons = top.get_polygons()

                def boxes(
                    pair: tuple[int, int],
                ) -> list[tuple[float, float, float, float]]:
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
                # GF180MCU's dummy poly keeps 29.7 um inside the box (DPF.11),
                # which in fill_frames leaves its strips' mirrored fill none.
                pairs = (
                    (_DUMMY_COMP,)
                    if name == "fill_frames"
                    else (_DUMMY_COMP, _DUMMY_POLY)
                )
                for pair in pairs:
                    dummies = boxes(pair)
                    inside = [
                        d
                        for d in dummies
                        if any(
                            b[0] <= d[0]
                            and b[1] <= d[1]
                            and d[2] <= b[2]
                            and d[3] <= b[3]
                            for b in bands
                        )
                    ]
                    self.assertTrue(inside, f"{name}: no {pair} inside a band")
                    if name == "fill_plain":
                        beside = [
                            d
                            for d in dummies
                            if all(
                                d[0] >= b[2]
                                or d[2] <= b[0]
                                or d[1] >= b[3]
                                or d[3] <= b[1]
                                for b in bands
                            )
                        ]
                        self.assertTrue(beside, f"{name}: no {pair} beside the band")
                    else:
                        for b in bands:
                            axis2 = b[0] + b[2]
                            own = {d for d in inside if b[0] <= d[0] and d[2] <= b[2]}
                            images = {
                                (axis2 - d[2], d[1], axis2 - d[0], d[3]) for d in own
                            }
                            self.assertEqual(own, images, f"{name}: {pair} in {b}")


if __name__ == "__main__":
    FIXTURES = ""
    for arg in list(sys.argv[1:]):
        if arg.startswith("--fixtures="):
            FIXTURES = arg.removeprefix("--fixtures=")
            sys.argv.remove(arg)
    unittest.main()
