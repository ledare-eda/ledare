# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Ablations change selected RC quantities without claiming physical
provenance, and a baseline is a sweep's variant's verified files."""

from __future__ import annotations

import hashlib
import os
import shutil
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.strongarm.characterize import (
    VariantFiles,
    _load_pdk,
    equal_coupling,
    verified,
)
from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import extracted, parasitics
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block
from ledare.signoff import reports_pb2
from ledare.sweep import sweep_pb2

_PDK = pdk_testing.load("gf180mcuD")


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
                    reports_pb2.LvsReport(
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


def _built(variable: str) -> Path:
    """The block's own output that the test's `variable` names by its path
    in the runfiles."""
    files = runfiles.Create()
    found = files.Rlocation(os.environ[variable]) if files is not None else None
    if found is None:
        raise FileNotFoundError(os.environ[variable])
    return Path(found)


class BaselineTest(unittest.TestCase):
    """A baseline's parameters, GDS and extraction, of a `ledare_sweep`'s
    variant's files or of a directory that an in-process sweep saved, held
    to its record's passing LVS report: here the block's own on gf180mcuD,
    which a variant at its parameters would build alike."""

    def setUp(self) -> None:
        self.files = VariantFiles(
            _built("PARAMETERS"), _built("GDS"), _built("EXTRACTED")
        )
        self.variant = sweep_pb2.VariantReport(name="picture")
        self.variant.lvs.ParseFromString(_built("LVS").read_bytes())
        # The digest of its parameters that a `ledare_sweep`'s record holds.
        self.variant.parameters_sha256 = hashlib.sha256(
            self.files.parameters.read_bytes()
        ).hexdigest()

    def test_a_ledare_sweeps_variant_is_its_files(self) -> None:
        params, schematic, dut = verified(
            self.variant, Path("no_such_directory"), self.files, _PDK
        )
        self.assertEqual(
            params, StrongArmParameters.FromString(self.files.parameters.read_bytes())
        )
        self.assertEqual(dut.name, schematic.name + "_extracted")

    def test_a_saved_sweeps_directory_is_its_records_parameters_and_folder(
        self,
    ) -> None:
        params, schematic, _ = verified(
            self.variant, Path("no_such_directory"), self.files, _PDK
        )
        self.variant.parameters = text_format.MessageToString(params)
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory, "picture")
            folder.mkdir()
            shutil.copyfile(self.files.gds, folder / "layout.gds")
            shutil.copyfile(self.files.extracted, folder / "extracted.spice")
            _, saved, dut = verified(self.variant, Path(directory), None, _PDK)
        self.assertEqual(saved.name, schematic.name)
        self.assertEqual(dut.name, schematic.name + "_extracted")

    def test_another_variants_parameters_are_refused(self) -> None:
        """The four-track variant's parameters with the default layout's
        GDS, extraction and LVS report, which those bind, but not the
        parameters: refused by the record's digest of the variant's, or, of
        an in-process sweep's record, by the parameters that it embeds."""
        other = VariantFiles(
            _built("OTHER_PARAMETERS"), self.files.gds, self.files.extracted
        )
        with self.assertRaisesRegex(ValueError, "isn't that of the variant 'picture'"):
            verified(self.variant, Path("."), other, _PDK)
        params, _, _ = verified(self.variant, Path("."), self.files, _PDK)
        self.variant.parameters_sha256 = ""
        self.variant.parameters = text_format.MessageToString(params)
        with self.assertRaisesRegex(ValueError, "which its record embeds"):
            verified(self.variant, Path("."), other, _PDK)
        verified(self.variant, Path("."), self.files, _PDK)
        self.variant.parameters = ""
        with self.assertRaisesRegex(ValueError, "neither the variant 'picture'"):
            verified(self.variant, Path("."), self.files, _PDK)

    def test_files_that_the_record_doesnt_hold_are_refused(self) -> None:
        other = VariantFiles(
            self.files.parameters, self.files.extracted, self.files.extracted
        )
        with self.assertRaisesRegex(extracted.UnverifiedError, "GDS sha256"):
            verified(self.variant, Path("."), other, _PDK)
        with self.assertRaisesRegex(ValueError, "records no parameters"):
            verified(self.variant, Path("."), None, _PDK)

    def test_unknown_pdk_manifest_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "no --pdk-manifest given for PDK"):
            _load_pdk("other", ["gf180mcuD=some/path"])
        with self.assertRaisesRegex(ValueError, "expected --pdk-manifest="):
            _load_pdk("gf180mcuD", ["malformed"])


if __name__ == "__main__":
    unittest.main()
