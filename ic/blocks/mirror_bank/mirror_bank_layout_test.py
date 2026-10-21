"""Tests the mirror bank drawn as its parameters choose: its dummies, the
rows' own or the schematic's MD, and the turning of its rows, as the
rows engine turns them, each pair facing, or each row's sources towards
its tap row, as README.md's "Dummies" compares them. The parameter files
choose the rows' dummies with each pair facing, which the block's own
tests check; these draw the others too. Each draws and finishes, which
checks from the drawn cell that each row has the dummies that its plan
states, and finds the cell's fingers, which are the schematic's
transistors' and the dummies' that the cell reports."""

from __future__ import annotations

import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_layout import (
    automatic_mirror_bank_layout as mirror_bank_layout,
)
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.ledare import parameters
from ic.ledare.layout import fingers
from ic.ledare.layout.layout import DrawnRows, Layout, Rect, Transistors
from ic.ledare.pdk import pdk as pdk_lib

_PDKS = ("gf180mcuD", "sky130A")

SCHEMATIC = MirrorBankParams.SCHEMATIC
ROWS = MirrorBankParams.ROWS
OPEN = MirrorBankParams.OPEN
PAIRS_FACING = MirrorBankParams.PAIRS_FACING
SOURCES_TO_TAPS = MirrorBankParams.SOURCES_TO_TAPS

# Each row's turning, from the top: its sources and drains up or down.
_FACING = ["down", "up", "down", "up", "down", "up"]
_TO_TAPS = ["up", "down", "up", "down", "up", "down"]


def _params(
    pdk: str, dummies: MirrorBankParams.Dummies, turning: MirrorBankParams.Turning
) -> MirrorBankParams:
    """The parameter file's, with `dummies` and `turning`."""
    path = f"_main/ic/blocks/mirror_bank/params/{pdk}.textproto"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    params = parameters.parse(Path(located).read_text(), MirrorBankParams, path)
    params.dummies = dummies
    params.turning = turning
    return params


def _drawn(
    pdk: str, dummies: MirrorBankParams.Dummies, turning: MirrorBankParams.Turning
) -> tuple[MirrorBankParams, Layout]:
    """The parameters and the finished layout."""
    params = _params(pdk, dummies, turning)
    return params, mirror_bank_layout.draw(params, pdk_lib.load(pdk))


def _turning(layout: Layout) -> list[str | None]:
    drawn = layout._rows
    assert isinstance(drawn, DrawnRows)
    return [r.sd for r in drawn.plan.placement.rows if isinstance(r, Transistors)]


def _height_um(layout: Layout) -> float:
    return round(layout.cell.bbox.height / 1000, 2)


class DummiesTest(unittest.TestCase):
    maxDiff = None

    def test_bias_shield_is_a_layout_choice_in_the_same_area(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                pdk = pdk_lib.load(pdk_name)
                params = _params(pdk_name, ROWS, PAIRS_FACING)
                params.ibias_shield = False
                source = mirror_bank(params, pdk)
                baseline = mirror_bank_layout.draw(params, pdk)
                params.ibias_shield = True
                shielded = mirror_bank_layout.draw(params, pdk)
                self.assertEqual(mirror_bank(params, pdk).package, source.package)
                self.assertEqual(shielded.cell.bbox, baseline.cell.bbox)
                self.assertEqual(shielded.drawn, baseline.drawn)
                self.assertIsNotNone(shielded._rows)
                self.assertIsNotNone(baseline._rows)
                assert isinstance(shielded._rows, DrawnRows)
                assert isinstance(baseline._rows, DrawnRows)
                self.assertFalse(baseline._rows.plan.placement.shields)
                self.assertEqual(
                    [(s.net, s.by) for s in shielded._rows.plan.placement.shields],
                    [("ibias", "vss")],
                )

    def test_the_schematics_dummy_or_the_rows_own(self) -> None:
        """MD, a finger at each end of each of the six rows, or the rows'
        own, which the schematic doesn't have and the cell reports: 12
        fingers of the unit's size with every terminal on vss. The cell's
        fingers are the units' 36 and the dummies' 12 either way."""
        for pdk in _PDKS:
            with self.subTest(pdk, dummies="SCHEMATIC"):
                params, layout = _drawn(pdk, SCHEMATIC, OPEN)
                self.assertEqual(layout.drawn["MD"], 12)
                self.assertEqual(layout.cell.dummies, [])
                package = mirror_bank(params, pdk_lib.load(pdk)).package
                self.assertEqual(len(fingers.fingers(layout.cell, package)), 48)
            with self.subTest(pdk, dummies="ROWS"):
                params, layout = _drawn(pdk, ROWS, OPEN)
                self.assertNotIn("MD", layout.drawn)
                reported = [d.mosfet for d in layout.cell.dummies]
                self.assertEqual(sum(m.fingers for m in reported), 12)
                block = mirror_bank(params, pdk_lib.load(pdk))
                unit = next(
                    d.mosfet for d in block.module.netlist.devices if d.name == "M0"
                )
                for m in reported:
                    self.assertEqual((m.d, m.g, m.s, m.b), ("vss",) * 4)
                    self.assertEqual(
                        (m.finger_width_nm, m.length_nm),
                        (unit.finger_width_nm, unit.length_nm),
                    )
                found = fingers.fingers(layout.cell, block.package)
                self.assertEqual(len(found), 48)
                self.assertEqual(sum(f.dummy for f in found), 12)


class TurningTest(unittest.TestCase):
    maxDiff = None

    def test_the_rows_turned_as_the_parameters_say(self) -> None:
        """Turned by the engine, the rows face each other in pairs with MD,
        whose gates on vss then reach the tap rows' rails, as PAIRS_FACING
        states; with the rows' dummies, which are tied where they are and
        steer nothing, the outer pairs' sources go to the tap rows and the
        middle pair, the reference's, face each other, for a lower cell;
        SOURCES_TO_TAPS turns every row's sources towards its tap row, for
        the lowest. The cells' heights, in um, on gf180mcuD and sky130A."""
        cases = {
            (SCHEMATIC, OPEN): (_FACING, 31.41, 26.84),
            (SCHEMATIC, PAIRS_FACING): (_FACING, 31.41, 26.84),
            (ROWS, OPEN): (["up", "down", "down", "up", "up", "down"], 30.19, 25.93),
            (ROWS, PAIRS_FACING): (_FACING, 31.41, 26.84),
            (ROWS, SOURCES_TO_TAPS): (_TO_TAPS, 28.97, 25.0),
        }
        for (dummies, turning), (sd, *heights) in cases.items():
            for pdk, height in zip(_PDKS, heights, strict=True):
                with self.subTest(
                    pdk,
                    dummies=MirrorBankParams.Dummies.Name(dummies),
                    turning=MirrorBankParams.Turning.Name(turning),
                ):
                    _, layout = _drawn(pdk, dummies, turning)
                    self.assertEqual(_turning(layout), sd)
                    self.assertEqual(_height_um(layout), height)

    def test_pairs_facing_draw_mds_layout_but_for_the_dummies_ties(self) -> None:
        """The rows' dummies with each pair of rows facing draw what MD drew,
        turned by the engine, but for the dummies' ties on vss: every other
        net's shapes, the pins and the cell's extent are MD's."""
        for pdk in _PDKS:
            with self.subTest(pdk):
                _, md = _drawn(pdk, SCHEMATIC, OPEN)
                _, rows = _drawn(pdk, ROWS, PAIRS_FACING)

                def others(layout: Layout) -> Counter[tuple[str, str, Rect]]:
                    return Counter(
                        (s.layer, s.net, s.rect)
                        for s in layout.cell.shapes
                        if s.net != "vss"
                    )

                self.assertEqual(others(rows), others(md))
                self.assertEqual(
                    Counter((p.net, p.layer, p.rect) for p in rows.cell.pins),
                    Counter((p.net, p.layer, p.rect) for p in md.cell.pins),
                )
                self.assertEqual(rows.cell.bbox, md.cell.bbox)


if __name__ == "__main__":
    unittest.main()
