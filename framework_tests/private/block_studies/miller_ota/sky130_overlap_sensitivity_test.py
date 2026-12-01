# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The sensitivity perturbation cannot silently become a verified extraction."""

from __future__ import annotations

import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from google.protobuf import text_format

from framework_tests.private.block_studies.miller_ota import (
    sky130_overlap_sensitivity as tool,
)
from ledare.circuit import external_spice
from ledare.layout import extracted_marks
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.sweep import sweep_pb2

_MIM = "XMIM n out sky130_fd_pr__cap_mim_m3_1 w=19.5 l=19.5"


def _parsed(*lines: str) -> external_spice.Spice:
    """`lines`, an extracted netlist's on sky130A, as the grammar parses
    them: a mark's before the subcircuit, its cards in it."""
    marks = [line for line in lines if line.startswith("*")]
    cards = [line for line in lines if not line.startswith("*")]
    text = "\n".join([*marks, ".subckt ota n out", *cards, ".ends", ""])
    pdk = pdk_lib.load("sky130A")
    return external_spice.parse("ota", text, external_spice.vocabulary(pdk.descriptor))


class OverlapSensitivityTest(unittest.TestCase):
    def test_only_plate_parasitics_are_removed(self) -> None:
        retained = [_MIM, "Cother n x 5f", "Csimilar north out 7f", "Rwire n n.r1 4"]
        removed = ["C1 n out 2.5f", "C2 out.r1 n.r2 1e-15", "C3 out n 0.003p"]
        source = _parsed(
            "* ledare: extracted from the GDS with sha256 123", *retained, *removed
        )
        parsed, lines, capacitance = tool.without_overlap(source)
        result = parsed.text()
        self.assertEqual(lines, removed)
        self.assertAlmostEqual(capacitance / 1e-15, 6.5)
        self.assertIsNone(extracted_marks.extracted_from(result))
        self.assertIn("Unverified sensitivity", result)
        for line in retained:
            self.assertIn(line, result)
        for line in removed:
            self.assertNotIn(line, result)

    def test_rejects_missing_mim_or_overlap_and_unreadable_values(self) -> None:
        """Without a MIM or without a coupling of its plates, or with two
        MIMs, as the tool does; and a value outside the grammar, as it
        parses it, or of no capacitance."""
        for lines in (
            [_MIM],
            ["C1 n out 2f"],
            [_MIM, "C1 n out {unknown}"],
            [_MIM, "C1 n out -2f"],
            [_MIM, "C1 n out 1e999"],
            [_MIM, "C1 n out 0f"],
            [_MIM, _MIM.replace("XMIM", "XMIM2"), "C1 n out 2f"],
        ):
            with self.subTest(lines=lines), self.assertRaises(ValueError):
                tool.without_overlap(_parsed(*lines))

    def test_takes_as_many_mims_as_cc_has_units(self) -> None:
        """Two units in parallel, as sky130A's CC is, where two are
        expected; one where two are, refused."""
        two = [_MIM, _MIM.replace("XMIM", "XMIM2"), "C1 n out 2f"]
        _, lines, _ = tool.without_overlap(_parsed(*two), units=2)
        self.assertEqual(lines, ["C1 n out 2f"])
        with self.assertRaises(ValueError):
            tool.without_overlap(_parsed(_MIM, "C1 n out 2f"), units=2)

    def test_changed_gds_is_rejected_before_loading_the_netlist(self) -> None:
        pdk = pdk_lib.Pdk(pdk_pb2.Pdk(name="sky130A"))
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            directory = root / "chosen"
            directory.mkdir()
            gds = directory / "layout.gds"
            gds.write_bytes(b"verified layout")
            report = sweep_pb2.SweepReport(pdk="sky130A")
            variant = report.variants.add(name="chosen")
            variant.drc.SetInParent()
            variant.lvs.netlists_match = variant.lvs.properties_match = True
            variant.lvs.gds_sha256 = hashlib.sha256(gds.read_bytes()).hexdigest()
            path = root / "report.txtpb"
            path.write_text(text_format.MessageToString(report))
            gds.write_bytes(b"another layout")
            with (
                patch.object(tool.extracted, "block") as make_block,
                self.assertRaisesRegex(ValueError, "GDS does not match"),
            ):
                tool.verified_source(path, "chosen", pdk)
            make_block.assert_not_called()


if __name__ == "__main__":
    unittest.main()
