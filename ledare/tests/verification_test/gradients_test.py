# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Hold `gradients.py` equal to `gradients.txtpb` as compiled by `ledare_verification`."""

from __future__ import annotations

import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.spec import process_parity
from ledare.tests.verification_test import gradients


class GradientsParityTest(unittest.TestCase):
    def test_gradients_py_matches_verification_process_data(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        rlocation = os.environ["GRADIENTS_BINPB"]
        resolved = rf.Rlocation(rlocation)
        assert resolved is not None, f"missing runfile {rlocation}"
        message = process_parity.read_process_gradients(Path(resolved))
        process_parity.assert_matches_module(
            message, gradients, source="ledare/tests/verification_test/gradients.txtpb"
        )


if __name__ == "__main__":
    unittest.main()
