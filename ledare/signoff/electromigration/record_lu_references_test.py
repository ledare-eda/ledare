"""Holds lu_references.rs, the references that measuring_tests.rs reads, to
what record_lu_references.py writes with Bazel's Python and the lockfile's
NumPy and SciPy, byte for byte, the versions at its head among them, so that
the file can't drift from its writer."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.signoff.electromigration import record_lu_references


class RecordedTest(unittest.TestCase):
    def test_the_file_is_what_its_writer_writes(self) -> None:
        files = runfiles.Create()
        assert files is not None
        path = files.Rlocation("_main/ledare/signoff/electromigration/lu_references.rs")
        assert path is not None
        self.assertEqual(record_lu_references.written(), Path(path).read_text())


if __name__ == "__main__":
    unittest.main()
