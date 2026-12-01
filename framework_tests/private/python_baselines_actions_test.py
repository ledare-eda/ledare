# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A real block's sign-off pools on a process as its Bazel actions read
them: every file of its readings targets,
`:<block>_<pdk>_electromigration_readings` and
`:<block>_<pdk>_symmetry_readings` (through their aliases
`..._baseline`), each the bytes that the Python wrote of the same pools,
as recorded on x86 (python_baselines.txtpb), and no file beyond them.
On other CPUs the in-process test compares these files to live outputs. Those
actions run the Python programs until steps 7f and 7g swap them for the
Rust ones, which the same recording then holds, so that a rule that drops
one of their arguments fails here, where python_baselines_test, which runs
the programs in process, doesn't see it.

    python_baselines_actions_test <block> <pdk> <rlocation of the recording>
        <rlocation of each readings file>...
"""

from __future__ import annotations

import platform
import sys
import unittest

from framework_tests.private import python_baselines

# The test's arguments: the block's target, the process, the recording and
# each file of the readings targets, by their paths in the runfiles.
_BLOCK = ""
_PDK = ""
_RECORDING = ""
_FILES: list[str] = []


class ActionsTest(unittest.TestCase):
    def test_every_readings_file_is_the_recorded(self) -> None:
        pool = python_baselines.pool_of(
            python_baselines.recorded(_RECORDING), _BLOCK, _PDK
        )
        found = python_baselines.of_actions(
            _BLOCK, _PDK, [python_baselines.located(path) for path in _FILES]
        )
        self.assertCountEqual([name for name, _ in found], python_baselines.required())
        # The in-process test compares these files to live outputs on every
        # CPU; the historical byte hashes were recorded on x86.
        if platform.machine().lower() in ("x86_64", "amd64"):
            self.assertEqual(python_baselines.differences(pool, found), [])


if __name__ == "__main__":
    _BLOCK, _PDK, _RECORDING, *_FILES = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
