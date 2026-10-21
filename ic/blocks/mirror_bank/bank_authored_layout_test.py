"""The complete bank uses public native placement and explicit constructions."""

from __future__ import annotations

import unittest
from collections import Counter
from unittest.mock import patch

from ic.blocks.mirror_bank.layout_cases import CASES, params
from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_layout import (
    automatic_mirror_bank_layout,
    draw_bank,
    mirror_bank_layout,
)
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.ledare.layout import fingers, matching
from ic.ledare.layout.layout import DrawnRows, Layout, LayoutError
from ic.ledare.layout.routing import Derived
from ic.ledare.pdk import pdk as pdks


class BankAuthoredLayoutTest(unittest.TestCase):
    def test_default_uses_native_placement_without_automatic_routing(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            p, pdk = params(name), pdks.load(name)
            with (
                self.subTest(pdk=name),
                patch.object(
                    Layout,
                    "rows",
                    side_effect=AssertionError("automatic routing called"),
                ),
                patch.object(
                    Layout,
                    "plan",
                    side_effect=AssertionError("automatic planning called"),
                ),
            ):
                drawn = mirror_bank_layout.draw(p, pdk)
                self.assertIsNotNone(drawn.native_rows)
                self.assertFalse(drawn.plans)
                self.assertEqual(drawn.drawn, dict(M0=4, M1=4, M2=4, M3=8, M4=16))
                found = fingers.fingers(drawn.cell, drawn.schematic.package)
                self.assertEqual(len(found), 48)
                self.assertEqual(sum(f.dummy for f in found), 12)
                self.assertEqual(
                    {pin.net for pin in drawn.cell.pins},
                    {"ibias", "vss", "outa", "outb", "outc", "outd"},
                )

    def test_parameter_variants_finish_with_every_finger(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(name)
            for variant, changes in CASES:
                with self.subTest(pdk=name, variant=variant):
                    drawn = mirror_bank_layout.draw(params(name, changes), pdk)
                    self.assertEqual(
                        len(fingers.fingers(drawn.cell, drawn.schematic.package)), 48
                    )

    def test_nominal_native_rows_preserve_reference_placement(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                p, pdk = params(name), pdks.load(name)
                reference = automatic_mirror_bank_layout.draw(p, pdk)
                self.assertIsInstance(reference._rows, DrawnRows)
                assert isinstance(reference._rows, DrawnRows)
                authored = mirror_bank_layout.draw(p, pdk)
                native = authored.native_rows
                assert native is not None
                self.assertEqual(
                    [r.active for r in native.rows],
                    [r.active for r in reference._rows.rows],
                )
                self.assertEqual(authored.cell.dummies, reference.cell.dummies)

    def test_crossing_and_environment_relationships_survive_edits(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            for flipped, swapped in ((False, False), (True, False), (False, True)):
                with self.subTest(pdk=name, flipped=flipped, swapped=swapped):
                    p, pdk = params(name), pdks.load(name)
                    target = Layout(mirror_bank(p, pdk), pdk)
                    result = draw_bank(
                        p, target, reverse_tracks=flipped, swap_outputs=swapped
                    )
                    target.finish()
                    relations = [
                        n for n in result.routing.definitions if isinstance(n, Derived)
                    ]
                    self.assertEqual(len(relations), 6)
                    self.assertEqual(
                        Counter(n.transform for n in relations),
                        Counter(mirror_x=2, half_turn=2, mirror_y=2),
                    )

                    def dimensions(net: str) -> Counter[tuple[str, int, int]]:
                        return Counter(
                            (s.layer, s.rect.width, s.rect.height)
                            for _, s in result.drawn.shapes
                            if s.net == net
                        )

                    self.assertEqual(dimensions("outa"), dimensions("outb"))
                    if not flipped:
                        report = matching.report(
                            target.cell, target.schematic.package, name
                        )
                        pair = next(g for g in report.groups if g.name == "M1/M2")
                        self.assertTrue(all(r.passed for r in pair.rules), pair)

    def test_unsupported_topologies_fail_with_a_named_error(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            for changes in (
                dict(dummies=MirrorBankParams.SCHEMATIC),
                dict(turning=MirrorBankParams.SOURCES_TO_TAPS),
            ):
                with self.subTest(pdk=name, changes=changes):
                    p = params(name)
                    for field, value in changes.items():
                        setattr(p, field, value)
                    with self.assertRaisesRegex(LayoutError, "authored bank requires"):
                        mirror_bank_layout(p, pdks.load(name))

    def test_additional_contacts_are_rejected_before_placement(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                p, pdk = params(name), pdks.load(name)
                p.unit.fingers = 4
                target = Layout(mirror_bank(p, pdk), pdk)
                with self.assertRaisesRegex(LayoutError, "four reference fingers"):
                    draw_bank(p, target)
                self.assertIsNone(target.native_rows)
                self.assertFalse(target.cell.shapes)

    def test_shields_are_an_explicit_routing_choice(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                p, pdk = params(name), pdks.load(name)
                block = mirror_bank(p, pdk)
                shielded = mirror_bank_layout.draw(p, pdk)
                p.ibias_shield = False
                unshielded = mirror_bank_layout.draw(p, pdk)
                self.assertEqual(block.package, unshielded.schematic.package)
                self.assertEqual(shielded.native_rows, unshielded.native_rows)
                self.assertLess(unshielded.cell.bbox.width, shielded.cell.bbox.width)


if __name__ == "__main__":
    unittest.main()
