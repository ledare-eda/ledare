# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Hold `blocks/process.py`'s constants equal to `blocks/process.txtpb`."""

from __future__ import annotations

import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks import process
from ledare.spec import process_parity


class ProcessGradientsParityTest(unittest.TestCase):
    def test_process_py_matches_process_txtpb(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        rlocation = os.environ["PROCESS_BINPB"]
        resolved = rf.Rlocation(rlocation)
        assert resolved is not None, f"missing runfile {rlocation}"
        message = process_parity.read_process_gradients(Path(resolved))
        process_parity.assert_matches_module(
            message, process, source="blocks/process.txtpb"
        )


if __name__ == "__main__":
    unittest.main()
