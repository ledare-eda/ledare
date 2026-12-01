# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ablations change selected RC quantities without claiming physical provenance."""

from __future__ import annotations

import unittest

from framework_tests.private.block_studies.strongarm.characterize import equal_coupling
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import extracted, parasitics
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.signoff import verification_pb2

_PDK = pdk_lib.load("gf180mcuD")


def _parsed(spice: str) -> external_spice.Spice:
    return external_spice.parse(
        "fixture", spice, external_spice.vocabulary(_PDK.descriptor)
    )


_SPICE = """* ledare: extracted from the GDS with sha256 abc
* ledare: device X0 at 1 2
.subckt fixture outn outp clk vdd vss
C1 outn.n0 clk 1f
C2 clk outn 3f
C3 outp clk 2f
C4 outn vdd 3f
C5 outp vdd 5f
C6 outn vss 1f
C7 outp vss 7f
Ckeep outn outp 8f
Rkeep outn outn.n0 12
.ends fixture
"""


def _fixture() -> Block:
    module = circuit_pb2.Module(
        name="fixture",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[circuit_pb2.Port(name=p) for p in ("outn", "outp", "clk", "vdd", "vss")],
        external_spice=circuit_pb2.ExternalSpice(subckt="fixture", spice=_SPICE),
    )
    return Block(circuit_pb2.Package(top="fixture", modules=[module]))


class DiagnosticTest(unittest.TestCase):
    def test_equalization_preserves_other_elements_distribution_and_original(
        self,
    ) -> None:
        original = _fixture()
        before = original.package.SerializeToString(deterministic=True)
        known = {p.name for p in original.module.ports}
        for references in (("clk",), ("vdd", "vss"), ("clk", "vdd", "vss")):
            changed = equal_coupling(original, known, references, _PDK)
            spice = changed.module.external_spice.spice
            old = parasitics.capacitances(_parsed(_SPICE), known)
            new = parasitics.capacitances(_parsed(spice), known)
            for reference in references:
                a, b = (frozenset((n, reference)) for n in ("outn", "outp"))
                self.assertAlmostEqual(new[a] / 1e-15, new[b] / 1e-15)
                self.assertAlmostEqual(
                    (new[a] + new[b]) / 1e-15, (old[a] + old[b]) / 1e-15
                )
            selected = {frozenset((n, r)) for n in ("outn", "outp") for r in references}
            self.assertEqual(
                {p: c for p, c in old.items() if p not in selected},
                {p: c for p, c in new.items() if p not in selected},
            )
            self.assertIn("Ckeep outn outp 8f\nRkeep outn outn.n0 12", spice)
            if "clk" in references:
                values = {
                    w[0]: float(w[3])
                    for line in spice.splitlines()
                    if (w := line.split()) and w[0] in ("C1", "C2")
                }
                self.assertAlmostEqual(values["C2"] / values["C1"], 3)
            self.assertNotEqual(changed.name, original.name)
            self.assertNotIn("* ledare:", spice)
            self.assertIn("UNVERIFIED DIAGNOSTIC ONLY", spice)
            with self.assertRaisesRegex(extracted.UnverifiedError, "which GDS"):
                extracted.block(
                    original,
                    spice,
                    verification_pb2.LvsReport(
                        cell=original.name,
                        netlists_match=True,
                        properties_match=True,
                        gds_sha256="abc",
                    ),
                    _PDK,
                )
        self.assertEqual(original.package.SerializeToString(deterministic=True), before)

    def test_zero_or_missing_couplings_do_not_silently_equalize(self) -> None:
        with self.assertRaisesRegex(ValueError, "positive coupling"):
            equal_coupling(_fixture(), (), ("absent",), _PDK)


if __name__ == "__main__":
    unittest.main()
