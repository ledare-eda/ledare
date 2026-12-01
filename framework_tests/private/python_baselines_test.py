# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A real block's sign-off pools on a process, planned, simulated and read
in process by the Rust programs that their actions run
(ledare/signoff/local_pool.py), of its whole spec of data, as a sweep gives
it to them, each readings file held to the live Bazel action output on every CPU
and, on x86, the bytes that the Python wrote of the same pools, as
recorded (python_baselines.txtpb): the nine checks' that read
the electromigration check's pool, the hot carrier check's of its own pool
of channels among them, and the symmetry check's; and no file beyond
them.

    python_baselines_test <block> <pdk> <rlocation of its pool inputs>
        <rlocation of the recording> <rlocation of each action readings file>...
"""

from __future__ import annotations

import hashlib
import os
import platform
import sys
import tempfile
import unittest
from pathlib import Path

from framework_tests.private import python_baselines

# The test's arguments: the block's target, the process, its pool inputs'
# arguments file, recording and action outputs, by their paths in the runfiles.
_BLOCK = ""
_PDK = ""
_INPUTS = ""
_RECORDING = ""
_FILES: list[str] = []


class PythonBaselinesTest(unittest.TestCase):
    def test_every_readings_file_is_the_pythons(self) -> None:
        pool = python_baselines.pool_of(
            python_baselines.recorded(_RECORDING), _BLOCK, _PDK
        )
        given = python_baselines.given(_INPUTS)
        self.assertEqual((given.block.target, given.block.pdk.name), (_BLOCK, _PDK))
        with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as root:
            found = python_baselines.written(given, Path(root))
            # Compare the live paths on every CPU. Historical hashes were
            # recorded on x86, whose simulation's last digits need not match
            # ARM64 (as recordings_held.py also accounts for).
            actions = python_baselines.of_actions(
                _BLOCK, _PDK, [python_baselines.located(path) for path in _FILES]
            )
            self.assertCountEqual(
                [name for name, _ in actions], python_baselines.required()
            )
            self.assertCountEqual(
                [name for name, _ in found], python_baselines.required()
            )
            action_paths = dict(actions)
            for name, path in found:
                with path.open("rb") as fresh, action_paths[name].open("rb") as built:
                    self.assertEqual(
                        hashlib.file_digest(fresh, "sha256").digest(),
                        hashlib.file_digest(built, "sha256").digest(),
                        name,
                    )
            if platform.machine().lower() in ("x86_64", "amd64"):
                self.assertEqual(python_baselines.differences(pool, found), [])


if __name__ == "__main__":
    _BLOCK, _PDK, _INPUTS, _RECORDING, *_FILES = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
