"""Check that the retained study isolates routing and preserves its controls."""

from __future__ import annotations

import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.mirror_bank.column_spacing import LAYOUTS
from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_layout import (
    automatic_mirror_bank_layout as mirror_bank_layout,
)
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.ledare import parameters
from ic.ledare.layout import matching
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.pdk import pdk as pdk_lib


def _params(pdk: str) -> MirrorBankParams:
    files = runfiles.Create()
    location = (
        files.Rlocation(f"_main/ic/blocks/mirror_bank/params/{pdk}.textproto")
        if files
        else None
    )
    if location is None:
        raise FileNotFoundError(pdk)
    return parameters.parse(Path(location).read_text(), MirrorBankParams)


class ColumnSpacingTest(unittest.TestCase):
    def test_baseline_and_existing_clear_control_draw_the_unshielded_cell(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            p, pdk = _params(name), pdk_lib.load(name)
            p.ibias_shield = False
            original = mirror_bank_layout(p, pdk)
            for control in ("baseline", "clear"):
                with self.subTest(pdk=name, control=control):
                    cell = LAYOUTS[control](p, pdk)
                    self.assertEqual(Counter(cell.shapes), Counter(original.shapes))
                    self.assertEqual(cell.pins, original.pins)
                    self.assertEqual(cell.dummies, original.dummies)
                    self.assertEqual(cell.bbox, original.bbox)

    def test_shield_control_draws_the_automatic_reference_cell(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                p, pdk = _params(name), pdk_lib.load(name)
                self.assertTrue(p.ibias_shield)
                original = mirror_bank_layout(p, pdk)
                cell = LAYOUTS["shield"](p, pdk)
                self.assertEqual(Counter(cell.shapes), Counter(original.shapes))
                self.assertEqual(cell.pins, original.pins)
                self.assertEqual(cell.bbox, original.bbox)
                LAYOUTS["baseline"](p, pdk)
                self.assertTrue(p.ibias_shield)

    def test_spacing_is_measured_in_the_actual_columns(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            p, pdk = _params(name), pdk_lib.load(name)
            for pitches in (2, 3, 5, 10):
                with self.subTest(pdk=name, pitches=pitches):
                    drawn = LAYOUTS[f"d{pitches}"].draw(p, pdk)
                    pitch = dimensions(drawn.tech).column_pitch
                    bias = [
                        pin.rect.cx for pin in drawn.cell.pins if pin.net == "ibias"
                    ]
                    outputs = [
                        pin.rect.cx for pin in drawn.cell.pins if pin.net == "outd"
                    ]
                    self.assertEqual(bias, [0])
                    self.assertEqual(
                        sorted(outputs), [-pitches * pitch, pitches * pitch]
                    )
                    self.assertEqual(drawn.cell.bbox, mirror_bank_layout(p, pdk).bbox)

    def test_spacing_preserves_the_gf180_metal_requirement_that_shields_lose(
        self,
    ) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        p = _params(pdk.name)
        for technique, expected in (
            ("baseline", 0.875),
            ("best_order", 0.0),
            ("d10", 0.875),
            ("shield", 4.375),
            ("moved_shield", 4.375),
        ):
            with self.subTest(technique=technique):
                cell = LAYOUTS[technique](p, pdk)
                report = matching.report(cell, mirror_bank(p, pdk).package, pdk.name)
                bank = next(g for g in report.groups if g.name == "M0/M1/M2/M3/M4")
                metal = next(r for r in bank.rules if r.rule == "same metal")
                self.assertAlmostEqual(metal.value, expected)
                self.assertEqual(metal.passed, expected <= 1)

    def test_experiment_restores_the_ordinary_placer(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        p = _params(pdk.name)
        before = mirror_bank_layout.draw(p, pdk).cell
        LAYOUTS["moved_shield"].draw(p, pdk)
        after = mirror_bank_layout.draw(p, pdk).cell
        self.assertEqual(Counter(before.shapes), Counter(after.shapes))


if __name__ == "__main__":
    unittest.main()
