# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off program's refusal of a matched resistor whose strip the
matched cuts don't find, at the program's boundary: the fixture `chain_strip`
(matched_cuts_fixtures.py), R1's head on a moved to another net, which
contradicts the rows' record of R1's strip, measured by a catalogue whose
matched cuts hold no figure, so that the check that reads them fails the
program rather than writing the report's error. The program
writes the error's class and words, which `programs.run` raises again for
its Python callers (measuring.py): a ValueError, as the Python's StripError
was one, in the words that the fixture's report holds."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff import report_pb2
from ledare.toolbox.signoff.program import measuring

FIXTURE = "chain_strip_gf180mcuD"


def _bytes(name: str) -> bytes:
    """The fixture file `name` of the package's fixtures."""
    rlocation = own_path(f"ledare/signoff/matched_cuts/fixtures/{name}")
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located).read_bytes()


class StripErrorTest(unittest.TestCase):
    def test_an_unfound_strip_crosses_as_a_value_error(self) -> None:
        library = cell_pb2.Library.FromString(_bytes(f"{FIXTURE}.cells.binpb"))
        package = circuit_pb2.Package.FromString(_bytes(f"{FIXTURE}.circuit.binpb"))
        report = report_pb2.SignoffReport.FromString(_bytes(f"{FIXTURE}.report.binpb"))
        (words,) = [e.reason for e in report.errors if e.hazard == "matched_cuts"]
        self.assertTrue(
            words.startswith(f"{library.top}: its matched resistors' strips"), words
        )
        pdk = pdk_testing.load("gf180mcuD")
        answers = signoff_lib.answers(pdk)
        answers.matched_cuts.Clear()
        answers.matched_cuts.limits.SetInParent()
        with self.assertRaises(ValueError) as raised:
            measuring.measure(library, package, pdk, answers)
        self.assertIs(type(raised.exception), ValueError)
        self.assertEqual(str(raised.exception), words)


if __name__ == "__main__":
    unittest.main()
