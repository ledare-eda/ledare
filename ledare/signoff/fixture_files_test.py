"""Tests what the fixtures' files refuse (fixture_files.py): a circuit's
report of a case that gives bins of its own, which the program's report of
the circuit alone wouldn't hold (!1303's review), and a file that names no
case or no part."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.pdk import model_bins_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import fixture_files
from ledare.signoff.fixture_files import Fixture


def _binned(name: str) -> Fixture:
    """A circuit alone, of no module, by bins of its own, none."""
    return Fixture(
        None, circuit_pb2.Package(), pdk_lib.load(name), bins=model_bins_pb2.ModelBins()
    )


class RefusedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_a_circuit_s_report_of_bins_of_its_own(self) -> None:
        written = self.directory / "binned_gf180mcuD.circuit_report.binpb"
        with self.assertRaisesRegex(ValueError, "models' bins"):
            fixture_files.write([str(written)], {"binned": _binned})
        self.assertFalse(written.exists())
        circuit = self.directory / "binned_gf180mcuD.circuit.binpb"
        fixture_files.write([str(circuit)], {"binned": _binned})
        self.assertEqual(circuit.read_bytes(), b"")

    def test_a_file_of_no_case_or_no_part(self) -> None:
        for name, words in (
            ("other_gf180mcuD.circuit.binpb", "names no case"),
            ("binned_gf180mcuD.drawing.binpb", "no fixture's file is a drawing"),
            ("binned_gf180mcuD.txtpb", "isn't <stem>.<part>.binpb"),
        ):
            with self.subTest(name):
                with self.assertRaisesRegex(ValueError, words):
                    fixture_files.write(
                        [str(self.directory / name)], {"binned": _binned}
                    )


if __name__ == "__main__":
    unittest.main()
