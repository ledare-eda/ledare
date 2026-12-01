# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Diagnostic changes must preserve other elements and discard provenance."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from framework_tests.private.block_studies.current_dac.characterize import (
    coupling,
    short_vss_returns,
    verify_extraction,
    without_control_bias_caps,
)
from ledare.circuit import circuit_pb2
from ledare.layout import extracted
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.signoff import verification_pb2

_PDK = pdk_lib.load("gf180mcuD")

_FINGERPRINT = "a" * 64
_SPICE = f"""* ledare: extracted from the GDS with sha256 {_FINGERPRINT}
* ledare: device X0 at 100 200
.subckt fixture ibias a an b vss outp
Cremove1 a ibias 1f
Cremove2 ibias.n8 an.t2 2f
Cremove3 b.n1 ibias.t4 0.5f
Ckeep1 a outp 4f
Ckeep2 ibias vss 5f
Ckeep3 ibias.n0 ibias.t1 6f
Ckeep4 a n_ibias 7f
Ckeep5 xa ibias 8f
Rkeep1 ibias.t8 ibias 1.75
Rreturn1 vss.t0 vss.n1 2.75
Rreturn2 vss.n1 vss 3.25
Rkeep2 outp.t0 outp 4
X0 outp.t0 ibias.t8 vss.t0 vss.n1 nfet_03v3 w=2u l=8u
.ends fixture
"""


def _fixture() -> Block:
    module = circuit_pb2.Module(
        name="fixture",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=p) for p in ("ibias", "a", "an", "b", "vss", "outp")
        ],
        external_spice=circuit_pb2.ExternalSpice(subckt="fixture", spice=_SPICE),
    )
    return Block(circuit_pb2.Package(top="fixture", modules=[module]))


def _elements(spice: str) -> list[str]:
    return [line for line in spice.splitlines() if line.startswith(("C", "R", "X"))]


class CharacterizeTest(unittest.TestCase):
    def test_cap_intervention_changes_only_the_named_cross_caps(self) -> None:
        original = _fixture()
        before = original.package.SerializeToString(deterministic=True)
        result = without_control_bias_caps(original, _PDK)
        self.assertEqual(result.changed, 3)
        self.assertAlmostEqual(result.total, 3.5)
        self.assertEqual(result.unit, "fF")
        actual = _elements(result.block.module.external_spice.spice)
        expected = [
            line for line in _elements(_SPICE) if not line.startswith("Cremove")
        ]
        self.assertEqual(actual, expected)
        self.assertEqual(original.package.SerializeToString(deterministic=True), before)

    def test_vss_intervention_includes_the_return_network_only(self) -> None:
        result = short_vss_returns(_fixture(), _PDK)
        self.assertEqual(result.changed, 2)
        self.assertAlmostEqual(result.total, 6)
        self.assertEqual(result.unit, "ohm")
        expected = _elements(_SPICE)
        expected[expected.index("Rreturn1 vss.t0 vss.n1 2.75")] = (
            "Rreturn1 vss.t0 vss.n1 0.001"
        )
        expected[expected.index("Rreturn2 vss.n1 vss 3.25")] = (
            "Rreturn2 vss.n1 vss 0.001"
        )
        self.assertEqual(_elements(result.block.module.external_spice.spice), expected)

    def test_diagnostics_cannot_keep_the_extraction_identity(self) -> None:
        original = _fixture()
        for result in (
            without_control_bias_caps(original, _PDK),
            short_vss_returns(original, _PDK),
        ):
            with self.subTest(module=result.block.name):
                spice = result.block.module.external_spice.spice
                self.assertNotEqual(result.block.name, original.name)
                self.assertEqual(
                    result.block.module.external_spice.subckt, result.block.name
                )
                self.assertIn("UNVERIFIED DIAGNOSTIC ONLY", spice)
                self.assertNotIn("* ledare:", spice)
                self.assertIn(f".subckt {result.block.name} ", spice)
                self.assertIn(f".ends {result.block.name}\n", spice)
                lvs = verification_pb2.LvsReport(
                    cell=original.name,
                    netlists_match=True,
                    properties_match=True,
                    gds_sha256=_FINGERPRINT,
                )
                with self.assertRaisesRegex(extracted.UnverifiedError, "which GDS"):
                    extracted.block(original, spice, lvs, _PDK)

    def test_gds_bytes_must_match_the_reports_fingerprint(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            gds = directory / "layout.gds"
            gds.write_bytes(b"another physical layout")
            lvs = verification_pb2.LvsReport(gds_sha256=_FINGERPRINT)
            with self.assertRaisesRegex(ValueError, "GDS sha256"):
                verify_extraction(
                    _fixture(), directory / "extracted.spice", gds, lvs, _PDK
                )

    def test_coupling_counts_only_wiring_caps_between_the_selected_nets(self) -> None:
        measured = coupling(extracted.parsed(_fixture(), _PDK), ())
        self.assertAlmostEqual(measured["controls->ibias"], 3.5)
        self.assertAlmostEqual(measured["controls->outp"], 4)
        self.assertAlmostEqual(measured["a->n_ibias"], 7)


if __name__ == "__main__":
    unittest.main()
