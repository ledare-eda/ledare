# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the part of a compiled estimate that a program reads."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare.pdk import estimates_pb2
from ledare.pdk.estimate_part import main, part

_ESTIMATE = text_format.Parse(
    """
    name: "estimated_resistor_mismatch"
    phrase: "resistor mismatch"
    citations: "a file, line 28"
    derivation: "as it says"
    mismatch {
      cell: "res"
      parameter: "r_rsh0"
      coefficient { value: 3.47 unit: "%*um" }
    }
    """,
    estimates_pb2.PdkEstimate(),
)


class PartTest(unittest.TestCase):
    def test_it_keeps_what_a_program_reads(self) -> None:
        found = part(_ESTIMATE, ["name", "phrase", "mismatch"], [])
        self.assertEqual(
            found,
            text_format.Parse(
                """
                name: "estimated_resistor_mismatch"
                phrase: "resistor mismatch"
                mismatch {
                  cell: "res"
                  parameter: "r_rsh0"
                  coefficient { value: 3.47 unit: "%*um" }
                }
                """,
                estimates_pb2.PdkEstimate(),
            ),
        )
        form = part(_ESTIMATE, ["name", "mismatch"], ["mismatch.coefficient"])
        self.assertFalse(form.mismatch.HasField("coefficient"))
        self.assertEqual(form.mismatch.parameter, "r_rsh0")

    def test_an_edit_of_the_rest_writes_the_same_bytes(self) -> None:
        """So that no action that reads the part runs again."""
        with tempfile.TemporaryDirectory() as directory:
            written = []
            for derivation in ("as it says", "as it says now"):
                edited = estimates_pb2.PdkEstimate()
                edited.CopyFrom(_ESTIMATE)
                edited.derivation = derivation
                source = Path(directory) / "estimate.binpb"
                out = Path(directory) / "part.binpb"
                source.write_bytes(edited.SerializeToString(deterministic=True))
                status = main(["--keep=name", "--keep=mismatch", str(source), str(out)])
                self.assertEqual(status, 0)
                written.append(out.read_bytes())
            self.assertEqual(written[0], written[1])

    def test_a_field_that_it_lacks_is_an_error(self) -> None:
        """So that a rename of a field fails here, not as a part without it."""
        with self.assertRaisesRegex(ValueError, "no field figure"):
            part(_ESTIMATE, ["figure"], [])
        with self.assertRaisesRegex(ValueError, "no field mismatch.value"):
            part(_ESTIMATE, ["mismatch"], ["mismatch.value"])
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "estimate.binpb"
            source.write_bytes(_ESTIMATE.SerializeToString())
            printed = io.StringIO()
            with contextlib.redirect_stderr(printed):
                status = main(["--keep=figure", str(source), str(source) + ".out"])
            self.assertEqual(status, 1)
            self.assertIn("PdkEstimate has no field figure", printed.getvalue())


if __name__ == "__main__":
    unittest.main()
