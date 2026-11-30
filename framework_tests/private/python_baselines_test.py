# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A real block's sign-off pools on a process, planned, simulated and read
in process by the Rust programs that their actions run
(ledare/signoff/local_pool.py), of its whole spec of data, as a sweep gives
it to them, each readings file the bytes that the Python wrote of the same
pools, as recorded (python_baselines.txtpb): the nine checks' that read
the electromigration check's pool, the hot carrier check's of its own pool
of channels among them, and the symmetry check's; and no file beyond
them.

    python_baselines_test <block> <pdk> <rlocation of its pool inputs>
        <rlocation of the recording>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from framework_tests.private import python_baselines

# The test's arguments: the block's target, the process, its pool inputs'
# arguments file and the recording, by their paths in the runfiles.
_BLOCK = ""
_PDK = ""
_INPUTS = ""
_RECORDING = ""


class PythonBaselinesTest(unittest.TestCase):
    def test_every_readings_file_is_the_pythons(self) -> None:
        pool = python_baselines.pool_of(
            python_baselines.recorded(_RECORDING), _BLOCK, _PDK
        )
        given = python_baselines.given(_INPUTS)
        self.assertEqual((given.block.target, given.block.pdk.name), (_BLOCK, _PDK))
        with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as root:
            found = python_baselines.written(given, Path(root))
            # Each file hashed from its path, while it is there.
            self.assertEqual(python_baselines.differences(pool, found), [])


if __name__ == "__main__":
    _BLOCK, _PDK, _INPUTS, _RECORDING = sys.argv[1:5]
    del sys.argv[1:5]
    unittest.main()
