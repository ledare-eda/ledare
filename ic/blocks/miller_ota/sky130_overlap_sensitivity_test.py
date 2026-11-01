"""The sensitivity perturbation cannot silently become a verified extraction."""

from __future__ import annotations

import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from google.protobuf import text_format

from ic.blocks.miller_ota import sky130_overlap_sensitivity as tool
from ic.ledare.layout import extracted_marks
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.sweep import sweep_pb2

_MIM = "XMIM n out sky130_fd_pr__cap_mim_m3_1 w=19.5 l=19.5"


class OverlapSensitivityTest(unittest.TestCase):
    def test_only_plate_parasitics_are_removed(self) -> None:
        retained = [_MIM, "Cother n x 5f", "Csimilar north out 7f", "Rwire n n.r1 4"]
        removed = ["C1 n out 2.5f", "C2 out.r1 n.r2 1e-15", "C3 out n .003p"]
        source = "\n".join(
            ["* ledare: extracted from the GDS with sha256 123", *retained, *removed]
        )
        result, lines, capacitance = tool.without_overlap(source)
        self.assertEqual(lines, removed)
        self.assertAlmostEqual(capacitance / 1e-15, 6.5)
        self.assertIsNone(extracted_marks.extracted_from(result))
        self.assertIn("Unverified sensitivity", result)
        for line in retained:
            self.assertIn(line, result)
        for line in removed:
            self.assertNotIn(line, result)

    def test_rejects_missing_mim_or_overlap_and_unreadable_values(self) -> None:
        for source in (
            _MIM,
            "C1 n out 2f",
            _MIM + "\nC1 n out {unknown}",
            _MIM + "\nC1 n out -2f",
            _MIM + "\nC1 n out 1e999",
            _MIM + "\n" + _MIM + "\nC1 n out 2f",
        ):
            with self.subTest(source=source), self.assertRaises(ValueError):
                tool.without_overlap(source)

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
