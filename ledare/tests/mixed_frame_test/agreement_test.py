# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What step 6 of docs/proposals/done/mosfet_classes.md asks of gf180mcuD's
mixed frames as the rows first place them, before any lowering, and of
frames that the test changes: drawn by the fixtures' own diagrams and
schematics (this package's), placed, and checked by the DRC package's three
decks, by `finish`'s check of the MOSFET markers (`check_placed_rows`,
which runs it on placed rows), and by LVS:

- the frames as first placed pass `check_placed_rows`, and the decks, but
  for m1's least area of contacts that no wire lands on yet and the
  cut-enclosure guidelines that every core layout reports
  (thick_oxide_test's guidelines.py);
- one_frame changed so that it breaks a rule is refused by `finish`'s check
  and by the foundry's deck under the same rule: a core PMOS in the thick
  well (DV.9), the band grown across the next core row's diffusion (DV.7),
  and the core rows and the substrate's taps between the classes moved
  towards the band, as a placement without the band's bounds would stand
  them (DV.3);
- one_frame drawn and its band grown over the core inverter whole, which no
  deck rule reads, fails LVS, whose extraction finds a 6 V cell for each
  core device, where the frame as drawn passes it;
- stepped's thick-oxide and core rows, each with a stepped shared region,
  pass `check_placed_rows`' techniques, each row held to its own class's
  figures, and are each refused there with their marks cleared.

Usage: agreement_test.py <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from collections.abc import Callable, Iterable
from pathlib import Path

import gdstk

from ledare.layout import cell_pb2, gds, placed_rows_testing, reference_netlist
from ledare.layout.cell import Cell
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.rows import declarations_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import build_script
from ledare.schematic.schematic import Block
from ledare.signoff.drc import drc_report_pb2
from ledare.tests.thick_oxide_test.guidelines import CUT_ENCLOSURE_GUIDELINES
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check

_PACKAGE = "ledare/tests/mixed_frame_test"
_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_CHECK_PLACED_ROWS = own_path("ledare/layout/draw/check_placed_rows")
_STICK_EXPAND = own_path("ledare/layout/stick/expansion/stick_expand")
_DRAW = own_path("ledare/layout/draw/draw")

# The Magic and netgen programs, by their runfiles paths (the arguments).
MAGIC = ""
NETGEN = ""

# GF180MCU's least area of Metal1 (0.1444 um2), by its name in the
# foundry's and the package's own decks: the only rule that the frames as
# first placed may break, and only by the "m1" pad of a contact that no wire
# lands on yet, which routing gives a pad of that area at least
# (thick_oxide_test's agreement_test.py).
_UNLANDED = "M1.3"

_FOUNDRY = drc_report_pb2.DrcDeck.KLAYOUT_DRC

# GF180MCU's Dualgate, by its GDS pair.
_DUALGATE = (55, 0)

# The fixtures as first placed, by diagram and schematic.
_PLACED = (
    ("one_frame.stk", "inverters.schi.star"),
    ("ring.stk", "ring.schi.star"),
    ("runs_apart.stk", "runs_apart.schi.star"),
    ("side_by_side.stk", "side_by_side.schi.star"),
    ("taps_nmos.stk", "taps_nmos.schi.star"),
    ("taps_pmos.stk", "taps_pmos.schi.star"),
    ("taps_wells.stk", "taps_wells.schi.star"),
)


def _runfile(path: str) -> Path:
    return placed_rows_testing.runfile(path)


def _text(name: str) -> str:
    return _runfile(own_path(f"{_PACKAGE}/{name}")).read_text()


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
            descriptors=_runfile(_DESCRIPTORS),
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

    def finish(
        self, declared: Callable[[declarations_pb2.Declarations], None] | None = None
    ) -> list[str]:
        """`check_placed_rows`' problems of the rows, `finish`'s check of
        the MOSFET markers' among them, of the declarations as placed, or
        changed by `declared`."""
        path = self.work / "changed_placed.binpb"
        path.write_bytes(self.placed.SerializeToString())
        declarations = self.run.prepared.declared
        if declared is not None:
            changed = declarations_pb2.Declarations.FromString(
                declarations.read_bytes()
            )
            declared(changed)
            declarations = self.work / "changed_declarations.binpb"
            declarations.write_bytes(changed.SerializeToString())
        out = self.work / "problems.txt"
        placed_rows_testing.run(
            [
                str(_runfile(_CHECK_PLACED_ROWS)),
                f"--placed={path}",
                f"--declarations={declarations}",
                f"--circuit={self.run.prepared.circuit}",
                f"--pdk-descriptor={self.run.prepared.descriptor}",
                f"--output={out}",
            ],
            "check_placed_rows",
        )
        return [line for line in out.read_text().splitlines() if line]

    def drc(self, name: str) -> drc_report_pb2.DrcReport:
        work = self.work / name
        work.mkdir()
        return _drc(
            placed_rows_testing.cell_of_placed(self.block, self.placed), self.pdk, work
        )


def _drawn(block: Block, pdk: pdk_lib.Pdk, diagram: str, work: Path) -> Path:
    """`diagram` drawn and finished for `block` on `pdk`, as a block's
    layout draws it (`stick_declarations`, `place_rows`, `stick_expand`,
    `draw`): its GDS."""
    prep = placed_rows_testing.prepare_stick(
        work,
        block,
        pdk,
        label=f"//{_PACKAGE}:{diagram.removesuffix('.stk')}",
        descriptors=_runfile(_DESCRIPTORS),
        text=_text(diagram),
        name=diagram,
    )
    expanded = work / "expanded.binpb"
    placed_rows_testing.run(
        [
            str(_runfile(_STICK_EXPAND)),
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
    drawn = work / "drawn.gds"
    placed_rows_testing.run(
        [
            str(_runfile(_DRAW)),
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
            f"--gds={drawn}",
            f"--cells={work / 'cells.binpb'}",
            f"--drawing={work / 'drawing.binpb'}",
            f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
            f"--circuit={work / 'circuit.binpb'}",
        ],
        f"draw on {diagram}",
    )
    return drawn


def _set(shape: cell_pb2.Shape, x0: int, y0: int, x1: int, y1: int) -> None:
    shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1 = x0, y0, x1, y1


def _channels(shapes: Iterable[cell_pb2.Shape], core: bool) -> list[cell_pb2.Shape]:
    """The gates' channels of the core devices, 280 nm long, or of the 6 V
    ones, 700 nm long, as the fixtures draw them."""
    return [
        s
        for s in shapes
        if s.layer == "diff" and s.net == "" and ((s.rect.x1 - s.rect.x0 < 550) == core)
    ]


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
        """Each mixed frame as native placement first places it: no problem
        of `check_placed_rows`, the marker's or any other; no rule broken
        but m1's least area (`_UNLANDED`), each place of it over a contact;
        no guideline's finding but the cut-enclosure ones."""
        for diagram, schematic in _PLACED:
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
        """one_frame as first placed, changed by `change`: refused by
        `finish`'s check, in words with `finish_words`, and by the foundry's
        deck under each of `rules`."""
        placed = _Placed(
            self._work(name),
            _block("inverters.schi.star", self.pdk),
            self.pdk,
            "one_frame.stk",
        )
        self.assertEqual([p for p in placed.finish() if "MOSFET marker" in p], [])
        changed = placed.changed(change)
        problems = [p for p in changed.finish() if "MOSFET marker" in p]
        self.assertTrue(any(finish_words in p for p in problems), problems)
        foundry = _broken(changed.drc("drc"), _FOUNDRY)
        self.assertLessEqual(rules, foundry, foundry)

    def test_core_pmos_in_the_thick_oxide_well(self) -> None:
        """The thick-oxide well, the lower one, run on past the band, a PMOS
        standing in it outside the band, a 3.3 V one to the deck: `finish`
        finds the well holding PMOS gates both inside and outside the band,
        the deck DV.9."""

        def shared(placed: draw_placed_pb2.Placed) -> None:
            (band,) = [s for s in placed.cell.shapes if s.layer == "dualgate"]
            well = min(
                (s for s in placed.cell.shapes if s.layer == "nwell"),
                key=lambda s: s.rect.y0,
            )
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

    def test_band_across_the_next_core_row(self) -> None:
        """The band's top edge raised to the middle of the core NMOS's
        diffusion, the core row nearest the band: `finish` says the
        diffusion crosses it, the deck DV.7."""

        def grown(placed: draw_placed_pb2.Placed) -> None:
            (band,) = [s for s in placed.cell.shapes if s.layer == "dualgate"]
            nearest = min(
                _channels(placed.cell.shapes, core=True), key=lambda s: s.rect.y0
            )
            middle = (nearest.rect.y0 + nearest.rect.y1) // 2
            middle -= middle % 5
            _set(band, band.rect.x0, band.rect.y0, band.rect.x1, middle)

        self._negative("across", grown, "crosses MOSFET marker dualgate", {"DV.7"})

    def test_bands_bounds_left_out(self) -> None:
        """Every shape above the band moved 100 nm down towards it, as a
        placement that left out the band's bound would stand the core rows
        and the substrate's taps between the classes: the taps 0.14 um from
        the band, which `finish` finds below its outside space and the deck
        breaks DV.3."""

        def nearer(placed: draw_placed_pb2.Placed) -> None:
            (band,) = [s for s in placed.cell.shapes if s.layer == "dualgate"]
            top = band.rect.y1
            for s in placed.cell.shapes:
                if s.rect.y0 >= top:
                    _set(s, s.rect.x0, s.rect.y0 - 100, s.rect.x1, s.rect.y1 - 100)

        self._negative(
            "nearer", nearer, "from MOSFET marker dualgate, below its 240 nm", {"DV.3"}
        )

    def test_band_over_the_core_inverter_fails_lvs(self) -> None:
        """one_frame drawn and routed passes LVS; its band grown over the
        whole cell, the core inverter under it with the thick-oxide one,
        which no deck rule reads, fails it: Magic's extraction finds a 6 V
        cell for every device, the core ones among them."""
        block = _block("inverters.schi.star", self.pdk)
        work = self._work("over_core")
        drawn = _drawn(block, self.pdk, "one_frame.stk", work)
        spice = work / "reference.spice"
        spice.write_text(reference_netlist.netlist(block.package, {}, self.pdk))
        magic = _runfile(MAGIC)
        netgen = _runfile(NETGEN)
        thick = {
            getattr(c, polarity).cell
            for c in self.pdk.descriptor.device_classes
            if c.name == "thick_oxide"
            for polarity in ("nmos", "pmos")
        }

        library = gdstk.read_gds(str(drawn))
        (top,) = library.top_level()
        assert isinstance(top, gdstk.Cell)
        box = top.bounding_box()
        assert box is not None
        (x0, y0), (x1, y1) = box
        top.add(
            gdstk.rectangle(
                (x0 - 1, y0 - 1),
                (x1 + 1, y1 + 1),
                layer=_DUALGATE[0],
                datatype=_DUALGATE[1],
            )
        )
        grown = work / "grown.gds"
        library.write_gds(str(grown))

        for name, path, matches in (("drawn", drawn, True), ("grown", grown, False)):
            with self.subTest(layout=name):
                report = lvs_check.lvs_report(
                    magic, netgen, self.pdk, path, spice, work / f"lvs_{name}"
                )
                self.assertEqual(report.netlists_match, matches, report.result)
                extracted = lvs_check.extract(
                    magic, self.pdk, path, work / f"extract_{name}"
                ).read_text()
                cells = [
                    line.split()[5].lower()
                    for line in extracted.splitlines()
                    if line[:1].upper() == "X" and len(line.split()) > 5
                ]
                six_volt = sum(1 for c in cells if c in thick)
                self.assertEqual(six_volt, 2 if matches else 4, cells)

    def test_each_rows_stepped_region_is_held_to_its_own_class(self) -> None:
        """A thick-oxide row and a core row of one frame, each with a shared
        region that steps between its devices' widths: as placed, marked,
        `check_placed_rows` finds nothing, `unmarked_sharing` reading each
        row by its own class's figures; their marks cleared, it finds each
        row's step in its own words."""
        placed = _Placed(
            self._work("stepped"),
            _block("switches.schi.star", self.pdk),
            self.pdk,
            "stepped.stk",
        )
        self.assertEqual(placed.finish(), [])

        def cleared(declarations: declarations_pb2.Declarations) -> None:
            for row in declarations.frames[0].rows:
                if row.HasField("transistors"):
                    del row.transistors.marks[:]

        found = placed.finish(cleared)
        self.assertEqual(len(found), 2, found)
        self.assertIn("between TD1 and T1", found[0])
        self.assertIn("between MD1 and M1", found[1])


if __name__ == "__main__":
    MAGIC, NETGEN = sys.argv[1:3]
    del sys.argv[1:3]
    unittest.main()
