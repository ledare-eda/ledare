# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Diagnostic changes must preserve other elements and discard provenance,
and a baseline is a sweep's variant's verified files."""

from __future__ import annotations

import hashlib
import os
import shutil
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.current_dac.characterize import (
    VariantFiles,
    _load_pdk,
    _variant,
    coupling,
    short_vss_returns,
    verify_extraction,
    without_control_bias_caps,
)
from blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from ledare.circuit import cards_testing, circuit_pb2
from ledare.layout import extracted
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block
from ledare.signoff import reports_pb2
from ledare.sweep import sweep_pb2

_PDK = pdk_testing.load("gf180mcuD")

_FINGERPRINT = "a" * 64

_CARDS = """Cremove1 a ibias 1f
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
"""


def _fixture() -> Block:
    module = circuit_pb2.Module(
        name="fixture",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=p) for p in ("ibias", "a", "an", "b", "vss", "outp")
        ],
        cards=cards_testing.cards(_CARDS),
    )
    return Block(circuit_pb2.Package(top="fixture", modules=[module]))


def _elements(cards: circuit_pb2.Cards) -> list[str]:
    """Each of `cards`' resistors and capacitors as its name, nets and
    value, and each device as its name, nets and cell."""
    found = []
    for card in cards.cards:
        element = card.WhichOneof("element")
        if element == "device":
            words = [card.name, *card.device.nets, card.device.cell]
        else:
            ideal = getattr(card, element)
            words = [card.name, *ideal.nets, ideal.value]
        found.append(" ".join(words))
    return found


_ELEMENTS = _elements(_fixture().module.cards)


class CharacterizeTest(unittest.TestCase):
    def test_cap_intervention_changes_only_the_named_cross_caps(self) -> None:
        original = _fixture()
        before = original.package.SerializeToString(deterministic=True)
        result = without_control_bias_caps(original)
        self.assertEqual(result.changed, 3)
        self.assertAlmostEqual(result.total, 3.5)
        self.assertEqual(result.unit, "fF")
        actual = _elements(result.block.module.cards)
        expected = [line for line in _ELEMENTS if not line.startswith("Cremove")]
        self.assertEqual(actual, expected)
        self.assertEqual(original.package.SerializeToString(deterministic=True), before)

    def test_vss_intervention_includes_the_return_network_only(self) -> None:
        result = short_vss_returns(_fixture())
        self.assertEqual(result.changed, 2)
        self.assertAlmostEqual(result.total, 6)
        self.assertEqual(result.unit, "ohm")
        expected = list(_ELEMENTS)
        expected[expected.index("Rreturn1 vss.t0 vss.n1 2.75")] = (
            "Rreturn1 vss.t0 vss.n1 0.001"
        )
        expected[expected.index("Rreturn2 vss.n1 vss 3.25")] = (
            "Rreturn2 vss.n1 vss 0.001"
        )
        self.assertEqual(_elements(result.block.module.cards), expected)

    def test_diagnostics_are_renamed_copies_of_the_blocks_ports(self) -> None:
        """A diagnostic copy is named apart from the block that it copies,
        so that it can't stand in for its verified layout, and keeps its
        ports."""
        original = _fixture()
        for result in (
            without_control_bias_caps(original),
            short_vss_returns(original),
        ):
            with self.subTest(module=result.block.name):
                self.assertNotEqual(result.block.name, original.name)
                self.assertTrue(result.block.name.startswith("fixture_diagnostic_"))
                self.assertEqual(result.block.module.ports, original.module.ports)

    def test_gds_bytes_must_match_the_reports_fingerprint(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            gds = directory / "layout.gds"
            gds.write_bytes(b"another physical layout")
            lvs = reports_pb2.LvsReport(gds_sha256=_FINGERPRINT)
            with self.assertRaisesRegex(ValueError, "GDS sha256"):
                verify_extraction(_fixture(), directory / "extraction.binpb", gds, lvs)

    def test_coupling_counts_only_wiring_caps_between_the_selected_nets(self) -> None:
        measured = coupling(_fixture().module.cards, ())
        self.assertAlmostEqual(measured["controls->ibias"], 3.5)
        self.assertAlmostEqual(measured["controls->outp"], 4)
        self.assertAlmostEqual(measured["a->n_ibias"], 7)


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
            _built("PARAMETERS"), _built("GDS"), _built("EXTRACTION")
        )
        self.report = sweep_pb2.SweepReport(
            block="//blocks/current_dac:current_dac", pdk="gf180mcuD"
        )
        variant = self.report.variants.add(name="centroid")
        variant.lvs.ParseFromString(_built("LVS").read_bytes())
        # The digest of its parameters that a `ledare_sweep`'s record holds.
        variant.parameters_sha256 = hashlib.sha256(
            self.files.parameters.read_bytes()
        ).hexdigest()

    def test_a_ledare_sweeps_variant_is_its_files(self) -> None:
        found = _variant(
            self.report, Path("no_such_directory"), "centroid", _PDK, self.files
        )
        self.assertEqual(
            found.parameters,
            CurrentDacParameters.FromString(self.files.parameters.read_bytes()),
        )
        self.assertEqual(found.extracted.name, found.schematic.name + "_extracted")
        self.assertEqual(found.lvs, self.report.variants[0].lvs)

    def test_a_saved_sweeps_directory_is_its_records_parameters_and_folder(
        self,
    ) -> None:
        built = _variant(self.report, Path("."), "centroid", _PDK, self.files)
        self.report.variants[0].parameters = text_format.MessageToString(
            built.parameters
        )
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory, "centroid")
            folder.mkdir()
            shutil.copyfile(self.files.gds, folder / "layout.gds")
            shutil.copyfile(self.files.extraction, folder / "extraction.binpb")
            saved = _variant(self.report, Path(directory), "centroid", _PDK)
        self.assertEqual(saved.schematic.name, built.schematic.name)
        self.assertEqual(saved.extracted.name, built.extracted.name)

    def test_another_variants_parameters_are_refused(self) -> None:
        """Parameters of another variant, of twice the reference current,
        which the bench reads, with the variant's own GDS, extraction and
        LVS report, which bind those but not the parameters: refused by the
        record's digest of the variant's, or, of an in-process sweep's
        report, by the parameters that it embeds."""
        params = CurrentDacParameters.FromString(self.files.parameters.read_bytes())
        params.reference_current.value *= 2
        variant = self.report.variants[0]
        with tempfile.TemporaryDirectory() as directory:
            doubled = Path(directory, "doubled.binpb")
            doubled.write_bytes(params.SerializeToString(deterministic=True))
            other = VariantFiles(doubled, self.files.gds, self.files.extraction)
            with self.assertRaisesRegex(
                ValueError, "isn't that of the variant 'centroid'"
            ):
                _variant(self.report, Path("."), "centroid", _PDK, other)
            built = _variant(self.report, Path("."), "centroid", _PDK, self.files)
            variant.parameters_sha256 = ""
            variant.parameters = text_format.MessageToString(built.parameters)
            with self.assertRaisesRegex(ValueError, "which its report embeds"):
                _variant(self.report, Path("."), "centroid", _PDK, other)
        _variant(self.report, Path("."), "centroid", _PDK, self.files)
        variant.parameters = ""
        with self.assertRaisesRegex(ValueError, "neither the variant 'centroid'"):
            _variant(self.report, Path("."), "centroid", _PDK, self.files)

    def test_files_that_the_record_doesnt_hold_are_refused(self) -> None:
        other = VariantFiles(
            self.files.parameters, self.files.extraction, self.files.extraction
        )
        with self.assertRaisesRegex(extracted.UnverifiedError, "GDS sha256"):
            _variant(self.report, Path("."), "centroid", _PDK, other)
        with self.assertRaisesRegex(ValueError, "records no parameters"):
            _variant(self.report, Path("."), "centroid", _PDK)

    def test_unknown_pdk_manifest_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "no --pdk-manifest given for PDK"):
            _load_pdk("other", ["gf180mcuD=some/path"])
        with self.assertRaisesRegex(ValueError, "expected --pdk-manifest="):
            _load_pdk("gf180mcuD", ["malformed"])


if __name__ == "__main__":
    unittest.main()
