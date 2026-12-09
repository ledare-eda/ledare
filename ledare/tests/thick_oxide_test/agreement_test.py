# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What step 4 of docs/proposals/done/mosfet_classes.md asks of gf180mcuD's
thick-oxide frames as the rows first place them, before any lowering, and
of frames that the test changes: drawn by the fixtures' own diagrams and
schematics (this package's), placed, and checked by the DRC package's three
decks and by `finish`'s check of the MOSFET markers (`check_placed_rows`,
which runs it on placed rows):

- the frames as first placed pass `check_placed_rows`, and the decks, but
  for m1's least area of contacts that no wire lands on yet and the
  cut-enclosure guidelines that every core layout reports (guidelines.py);
- each band moved or cut so that it breaks a rule is refused by `finish`'s
  check and by the foundry's deck under the same rule: diffusion across the
  band (DV.7, with DV.6), its enclosure one grid step short (DV.6), a poly
  bridge across it (PL.9, with DV.8), and a core PMOS in the thick-oxide
  well (DV.9);
- a frame drawn with the base view's figures in place of its own, its band
  kept, fails the foundry's deck: it doesn't pass by incidental room;
- the series node drawn at the base's 0.26 um gives the guidelines deck's
  PL.3b_MV, which the marker's 0.40 um doesn't.

Usage: agreement_test.py
"""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from collections.abc import Callable, Iterable
from pathlib import Path

from ledare.layout import cell_pb2, gds, placed_rows_testing
from ledare.layout.cell import Cell, from_library
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import build_script
from ledare.schematic.schematic import Block
from ledare.signoff.drc import drc_report_pb2
from ledare.tests.thick_oxide_test.guidelines import CUT_ENCLOSURE_GUIDELINES
from ledare.toolbox.drc import drc_check

_PACKAGE = "ledare/tests/thick_oxide_test"
_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_CHECK_PLACED_ROWS = own_path("ledare/layout/draw/check_placed_rows")
_STICK_EXPAND = own_path("ledare/layout/stick/expansion/stick_expand")
_DRAW = own_path("ledare/layout/draw/draw")

# GF180MCU's least area of Metal1 (0.1444 um2), by its name in the
# foundry's and the package's own decks: the only rule that the frames as
# first placed may break, and only by the "m1" pad of a contact that no wire
# lands on yet, which routing gives a pad of that area at least. The decks
# place each violation; the test holds every place of it to a contact, and
# `check_placed_rows` finds no "m1" below the area that is no contact's
# (rows_check_test's `_UNLANDED`).
_UNLANDED = "M1.3"


def _text(name: str) -> str:
    return placed_rows_testing.runfile(own_path(f"{_PACKAGE}/{name}")).read_text()


def _block(schematic: str, pdk: pdk_lib.Pdk) -> Block:
    return build_script(schematic.removesuffix(".schi.star"), _text(schematic), pdk)


def _drc(cell: Cell, pdk: pdk_lib.Pdk, work: Path) -> drc_report_pb2.DrcReport:
    path = work / f"{cell.name}.gds"
    gds.write(cell, Tech(pdk), path)
    return drc_check.drc_report(pdk, path, work / "drc")


def _broken(report: drc_report_pb2.DrcReport, deck: int | None = None) -> set[str]:
    """The rules that `report`'s decks, or deck `deck`, find broken."""
    found: set[str] = set()
    for each in report.decks:
        if deck is not None and each.kind != deck:
            continue
        found |= {r.name for r in each.rules if r.violations}
    return found


def _guidelines(report: drc_report_pb2.DrcReport) -> set[str]:
    return {g.name for g in report.guidelines if g.violations}


def _places(
    report: drc_report_pb2.DrcReport, rule: str
) -> list[tuple[int, int, int, int]]:
    """Where `report`'s decks place their violations of `rule`."""
    return [
        (p.bounds_nm.x0, p.bounds_nm.y0, p.bounds_nm.x1, p.bounds_nm.y1)
        for deck in report.decks
        for r in deck.rules
        if r.name == rule
        for p in r.places
    ]


_FOUNDRY = drc_report_pb2.DrcDeck.KLAYOUT_DRC


class _Placed:
    """A diagram's rows as first placed, in a working directory, that a
    test changes and checks."""

    def __init__(
        self, work: Path, block: Block, pdk: pdk_lib.Pdk, diagram: str
    ) -> None:
        self.work = work
        self.block = block
        self.pdk = pdk
        self.run = placed_rows_testing.run_stick_placed(
            work,
            block,
            pdk,
            label=f"//{_PACKAGE}:{diagram.removesuffix('.stk')}",
            descriptors=placed_rows_testing.runfile(_DESCRIPTORS),
            text=_text(diagram),
            name=diagram,
        )
        self.placed = self.run.placed

    def shapes(self, layer: str) -> list[cell_pb2.Shape]:
        return [s for s in self.placed.cell.shapes if s.layer == layer]

    def changed(self, change: Callable[[draw_placed_pb2.Placed], None]) -> _Placed:
        """A copy of these rows with `change` made to their placed cell."""
        copy = object.__new__(_Placed)
        copy.work = self.work
        copy.block = self.block
        copy.pdk = self.pdk
        copy.run = self.run
        copy.placed = draw_placed_pb2.Placed()
        copy.placed.CopyFrom(self.placed)
        change(copy.placed)
        return copy

    def finish(self) -> list[str]:
        """`check_placed_rows`' problems of the rows, `finish`'s check of
        the MOSFET markers' among them."""
        path = self.work / "changed_placed.binpb"
        path.write_bytes(self.placed.SerializeToString())
        out = self.work / "problems.txt"
        ran = subprocess.run(
            [
                str(placed_rows_testing.runfile(_CHECK_PLACED_ROWS)),
                f"--placed={path}",
                f"--declarations={self.run.prepared.declared}",
                f"--circuit={self.run.prepared.circuit}",
                f"--pdk-descriptor={self.run.prepared.descriptor}",
                f"--output={out}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        assert ran.returncode == 0, ran.stderr
        return [line for line in out.read_text().splitlines() if line]

    def drc(self, name: str) -> drc_report_pb2.DrcReport:
        work = self.work / name
        work.mkdir()
        return _drc(
            placed_rows_testing.cell_of_placed(self.block, self.placed), self.pdk, work
        )


def _drawn(block: Block, pdk: pdk_lib.Pdk, diagram: str, work: Path) -> Cell:
    """`diagram` drawn and finished for `block` on `pdk`, as a block's
    layout draws it (`stick_declarations`, `place_rows`, `stick_expand`,
    `draw`), its rules the descriptor of `pdk` as given."""
    prep = placed_rows_testing.prepare_stick(
        work,
        block,
        pdk,
        label=f"//{_PACKAGE}:{diagram.removesuffix('.stk')}",
        descriptors=placed_rows_testing.runfile(_DESCRIPTORS),
        text=_text(diagram),
        name=diagram,
    )
    expanded = work / "expanded.binpb"
    cells = work / "cells.binpb"
    placed_rows_testing.run(
        [
            str(placed_rows_testing.runfile(_STICK_EXPAND)),
            f"--diagram={prep.diagram}",
            f"--descriptors={prep.descriptors}",
            f"--message={prep.message}",
            f"--pdks={prep.pdks_arg}",
            f"--pdk-descriptors={prep.pdk_descriptors}",
            prep.variant_flag,
            f"--rows={prep.rows}",
            f"--output={expanded}",
        ],
        f"stick_expand on {diagram}",
    )
    placed_rows_testing.run(
        [
            str(placed_rows_testing.runfile(_DRAW)),
            "draw",
            f"--block={prep.label}",
            f"--variant={block.name}",
            f"--pdk={pdk.name}",
            f"--diagram={prep.diagram}",
            f"--descriptors={prep.descriptors}",
            f"--pdks={prep.pdks_arg}",
            f"--pdk-descriptors={prep.pdk_descriptors}",
            f"--parameters-text={prep.parameters_text}",
            f"--parameters={prep.parameters}",
            f"--circuit-in={prep.circuit}",
            f"--images={prep.images}",
            f"--pdk-descriptor={prep.descriptor}",
            f"--declarations={prep.declared}",
            f"--statements={prep.statements}",
            f"--rows={prep.rows}",
            f"--expanded={expanded}",
            f"--gds={work / 'drawn.gds'}",
            f"--cells={cells}",
            f"--drawing={work / 'drawing.binpb'}",
            f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
            f"--circuit={work / 'circuit.binpb'}",
        ],
        f"draw on {diagram}",
    )
    return from_library(cell_pb2.Library.FromString(cells.read_bytes()))


def _varied(change: Callable[[pdk_pb2.MosMarker], None]) -> pdk_lib.Pdk:
    """gf180mcuD with its Dualgate marker changed by `change`."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk_testing.load("gf180mcuD").descriptor)
    (marker,) = descriptor.layout.mos_markers
    change(marker)
    return pdk_lib.Pdk(descriptor)


def _set(shape: cell_pb2.Shape, x0: int, y0: int, x1: int, y1: int) -> None:
    shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = x0, y0, x1, y1


def _bbox(shapes: Iterable[cell_pb2.Shape]) -> tuple[int, int, int, int]:
    rects = [s.rect for s in shapes]
    return (
        min(r.x0 for r in rects),
        min(r.y0 for r in rects),
        max(r.x1 for r in rects),
        max(r.y1 for r in rects),
    )


class AgreementTest(unittest.TestCase):
    pdk: pdk_lib.Pdk

    @classmethod
    def setUpClass(cls) -> None:
        cls.pdk = pdk_testing.load("gf180mcuD")
        outputs = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        cls.root = Path(outputs) if outputs else Path(tempfile.mkdtemp())

    def _work(self, name: str) -> Path:
        work = self.root / name
        work.mkdir(parents=True)
        return work

    def test_frames_as_first_placed_pass_the_decks_and_finish(self) -> None:
        """A thick-oxide frame alone, beside a core frame, and beside another
        thick-oxide frame, as native placement first places them: no problem
        of `check_placed_rows`, the marker's or any other; no rule broken
        but m1's least area (`_UNLANDED`), each place of it over a contact;
        no guideline's finding but the cut-enclosure ones (guidelines.py)."""
        for diagram, schematic in (
            ("alone.stk", "inverter.schi.star"),
            ("beside_core.stk", "mixed.schi.star"),
            ("two_thick.stk", "two_thick.schi.star"),
        ):
            with self.subTest(diagram=diagram):
                placed = _Placed(
                    self._work(f"placed_{diagram}"),
                    _block(schematic, self.pdk),
                    self.pdk,
                    diagram,
                )
                self.assertTrue(placed.shapes("dualgate"), diagram)
                self.assertEqual(placed.finish(), [], diagram)
                report = placed.drc("drc")
                self.assertLessEqual(_broken(report), {_UNLANDED}, diagram)
                contacts = [s.rect for s in placed.shapes("contact")]
                for x0, y0, x1, y1 in _places(report, _UNLANDED):
                    self.assertTrue(
                        any(
                            c.x0 < x1 and x0 < c.x1 and c.y0 < y1 and y0 < c.y1
                            for c in contacts
                        ),
                        f"{diagram}: {_UNLANDED} at {(x0, y0, x1, y1)} is over no contact",
                    )
                found = _guidelines(report)
                self.assertLessEqual(
                    found, CUT_ENCLOSURE_GUIDELINES, found - CUT_ENCLOSURE_GUIDELINES
                )

    def _negative(
        self,
        name: str,
        change: Callable[[draw_placed_pb2.Placed], None],
        finish_words: str,
        rules: set[str],
    ) -> None:
        """The alone frame as first placed, changed by `change`: refused by
        `finish`'s check, in words with `finish_words`, and by the foundry's
        deck under each of `rules`."""
        placed = _Placed(
            self._work(name),
            _block("inverter.schi.star", self.pdk),
            self.pdk,
            "alone.stk",
        )
        self.assertEqual([p for p in placed.finish() if "MOSFET marker" in p], [])
        changed = placed.changed(change)
        problems = [p for p in changed.finish() if "MOSFET marker" in p]
        self.assertTrue(any(finish_words in p for p in problems), problems)
        foundry = _broken(changed.drc("drc"), _FOUNDRY)
        self.assertLessEqual(rules, foundry, foundry)

    def test_diffusion_across_the_band(self) -> None:
        """The band moved right, so that the left end's diffusion crosses
        its edge: `finish` says it crosses, the deck DV.7 and DV.6."""

        def moved(placed: draw_placed_pb2.Placed) -> None:
            (band,) = [s for s in placed.cell.shapes if s.layer == "dualgate"]
            left = min(s.rect.x0 for s in placed.cell.shapes if s.layer == "diff")
            shift = left - band.rect.x0 + 100
            _set(
                band,
                band.rect.x0 + shift,
                band.rect.y0,
                band.rect.x1 + shift,
                band.rect.y1,
            )

        self._negative(
            "across", moved, "crosses MOSFET marker dualgate", {"DV.6", "DV.7"}
        )

    def test_enclosure_one_grid_step_short(self) -> None:
        """The band's top edge moved 5 nm down, so that the n-well's tap at
        the frame's top, which no substrate tap's exception covers, is
        enclosed one grid step short: DV.6 to both."""

        def short(placed: draw_placed_pb2.Placed) -> None:
            (band,) = [s for s in placed.cell.shapes if s.layer == "dualgate"]
            top = max(
                s.rect.y1 for s in placed.cell.shapes if s.layer in ("diff", "tap")
            )
            self.assertEqual(band.rect.y1 - top, 240)
            _set(band, band.rect.x0, band.rect.y0, band.rect.x1, band.rect.y1 - 5)

        self._negative(
            "short", short, "short of its 240 nm enclosure by 5 nm", {"DV.6"}
        )

    def test_poly_bridge_across_the_band(self) -> None:
        """Poly from the input's gate strap run out across the band's left
        edge, between the rows: `finish` says it crosses, the deck PL.9 and
        DV.8."""

        def bridged(placed: draw_placed_pb2.Placed) -> None:
            (band,) = [s for s in placed.cell.shapes if s.layer == "dualgate"]
            diff = [s for s in placed.cell.shapes if s.layer == "diff"]
            # Between the NMOS row's diffusion and the PMOS row's.
            below = sorted({s.rect.y1 for s in diff})[0]
            above = max(s.rect.y0 for s in diff)
            strap = next(
                s
                for s in placed.cell.shapes
                if s.layer == "poly" and below < s.rect.y0 and s.rect.y1 < above
            )
            bridge = placed.cell.shapes.add()
            bridge.CopyFrom(strap)
            _set(
                bridge,
                band.rect.x0 - 1000,
                strap.rect.y0,
                strap.rect.x1,
                strap.rect.y0 + 200,
            )

        self._negative(
            "bridge", bridged, "crosses MOSFET marker dualgate", {"DV.8", "PL.9"}
        )

    def test_core_pmos_in_the_thick_oxide_well(self) -> None:
        """The thick-oxide well run on past the band, a PMOS standing in it
        outside the band, a 3.3 V one to the deck: `finish` finds the well
        holding PMOS gates both inside and outside the band, the deck DV.9."""

        def shared(placed: draw_placed_pb2.Placed) -> None:
            (band,) = [s for s in placed.cell.shapes if s.layer == "dualgate"]
            (well,) = [s for s in placed.cell.shapes if s.layer == "nwell"]
            x0 = band.rect.x1 + 1000
            _set(well, well.rect.x0, well.rect.y0, x0 + 3000, well.rect.y1)
            cy = (well.rect.y0 + well.rect.y1) // 2
            for layer, rect in (
                ("diff", (x0 + 500, cy - 500, x0 + 2000, cy + 500)),
                ("pplus", (x0 + 270, cy - 730, x0 + 2230, cy + 730)),
                ("poly", (x0 + 1110, cy - 720, x0 + 1390, cy + 720)),
            ):
                added = placed.cell.shapes.add()
                added.layer = layer
                _set(added, *rect)

        self._negative(
            "shared_well", shared, "holds PMOS gates both inside and outside", {"DV.9"}
        )

    def test_base_view_figures_fail_the_foundry_deck(self) -> None:
        """A thick-oxide frame drawn with the base view's figures in place of
        its own, its band kept at the marker's enclosures: the foundry's deck
        finds its 6 V rules broken, so the fixtures don't pass by room that
        the 3.3 V figures would have left."""

        def figures_taken(marker: pdk_pb2.MosMarker) -> None:
            marker.ClearField("layers")
            marker.ClearField("rules")
            marker.ClearField("uncontacted_nm")

        base = _varied(figures_taken)
        for diagram, schematic in (
            ("narrow.stk", "narrow.schi.star"),
            ("stepped.stk", "stepped.schi.star"),
        ):
            with self.subTest(diagram=diagram):
                work = self._work(f"base_{diagram}")
                cell = _drawn(_block(schematic, base), base, diagram, work)
                foundry = _broken(_drc(cell, self.pdk, work), _FOUNDRY)
                six_volt = sorted(r for r in foundry if r.endswith("_MV"))
                print(f"{diagram} at the base view's figures breaks {six_volt}")
                self.assertTrue(six_volt, foundry)

    def test_the_series_node_at_the_base_length_gives_pl3b_mv(self) -> None:
        """The series node drawn at PL.3b's 3.3 V 0.26 um, the marker's
        length taken away: the guidelines deck's PL.3b_MV, which the
        marker's 0.40 um doesn't give."""

        def length_taken(marker: pdk_pb2.MosMarker) -> None:
            marker.ClearField("uncontacted_nm")

        for name, pdk, broken in (
            ("marker", self.pdk, False),
            ("base", _varied(length_taken), True),
        ):
            with self.subTest(length=name):
                work = self._work(f"series_{name}")
                cell = _drawn(_block("series.schi.star", pdk), pdk, "series.stk", work)
                report = _drc(cell, self.pdk, work)
                self.assertEqual(report.violations, 0, report)
                self.assertEqual(
                    "PL.3b_MV" in _guidelines(report), broken, _guidelines(report)
                )


if __name__ == "__main__":
    unittest.main()
