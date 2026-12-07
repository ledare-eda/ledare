# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of `ledare.spec.dut.block`'s stress-scale helpers
(`stress_scale`, `with_stress`, `with_recorded_stress`)."""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.pdk import estimate_part_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block
from ledare.spec import spec_report_pb2
from ledare.spec.dut import block


def _cards_block(name: str = "inv_extracted") -> Block:
    return Block(
        circuit_pb2.Package(
            top=name,
            modules=[
                circuit_pb2.Module(
                    name=name,
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    cards=circuit_pb2.Cards(),
                )
            ],
        )
    )


def _netlist_block(name: str = "inv") -> Block:
    return Block(
        circuit_pb2.Package(
            top=name,
            modules=[
                circuit_pb2.Module(
                    name=name,
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    netlist=circuit_pb2.Netlist(),
                )
            ],
        )
    )


class StressScaleTest(unittest.TestCase):
    def test_stress_scale_reads_default_declined_and_override(self) -> None:
        self.assertEqual(block.stress_scale(spec_report_pb2.ChosenStress()), 1.0)
        self.assertEqual(
            block.stress_scale(spec_report_pb2.ChosenStress(declined=True)), 0.0
        )
        self.assertEqual(
            block.stress_scale(spec_report_pb2.ChosenStress(own_scale=0.5)), 0.5
        )
        self.assertEqual(
            block.stress_scale(
                spec_report_pb2.ChosenStress(declined=True, own_scale=0.5)
            ),
            0.0,
        )

    def test_with_stress_sets_scale_on_cards_only(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        est = estimate_part_pb2.EstimatePart(name="estimated_diffusion_stress")
        cards = _cards_block()
        self.assertEqual(block.with_stress(cards, pdk, [est]).stress_scale, 1.0)
        self.assertEqual(
            block.with_stress(
                cards, pdk, [est], declined=["estimated_diffusion_stress"]
            ).stress_scale,
            0.0,
        )
        self.assertEqual(
            block.with_stress(
                cards, pdk, [est], overrides={"estimated_diffusion_stress": 0.25}
            ).stress_scale,
            0.25,
        )
        self.assertIsNone(block.with_stress(cards, pdk, []).stress_scale)
        self.assertIsNone(block.with_stress(_netlist_block(), pdk, [est]).stress_scale)
        with self.assertRaisesRegex(ValueError, "2 estimates of a finger's stress"):
            block.with_stress(cards, pdk, [est, est])

    def test_with_recorded_stress_copies_scale_or_refuses_mismatch(self) -> None:
        cards = _cards_block("inv_extracted")
        empty = spec_report_pb2.SpecReport(
            module="inv_extracted", netlist=spec_report_pb2.SpecReport.EXTRACTED
        )
        self.assertIsNone(block.with_recorded_stress(cards, empty).stress_scale)

        recorded = spec_report_pb2.SpecReport(
            module="inv_extracted",
            netlist=spec_report_pb2.SpecReport.EXTRACTED,
            stressed=[spec_report_pb2.ChosenStress(own_scale=0.5)],
        )
        self.assertEqual(block.with_recorded_stress(cards, recorded).stress_scale, 0.5)

        wrong_module = spec_report_pb2.SpecReport(
            module="other_extracted",
            netlist=spec_report_pb2.SpecReport.EXTRACTED,
            stressed=[spec_report_pb2.ChosenStress(declined=True)],
        )
        with self.assertRaisesRegex(ValueError, "other_extracted"):
            block.with_recorded_stress(cards, wrong_module)

        wrong_netlist = spec_report_pb2.SpecReport(
            module="inv_extracted",
            netlist=spec_report_pb2.SpecReport.SCHEMATIC,
            stressed=[spec_report_pb2.ChosenStress(declined=True)],
        )
        with self.assertRaisesRegex(ValueError, "inv_extracted"):
            block.with_recorded_stress(cards, wrong_netlist)


if __name__ == "__main__":
    unittest.main()
