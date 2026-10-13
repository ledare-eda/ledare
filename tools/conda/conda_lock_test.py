"""Checks that the conda environment spec and lockfile follow their schema."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import json_format
from python.runfiles import runfiles

from tools.conda import conda_lock_pb2


def _read(path: str) -> str:
    files = runfiles.Create()
    assert files is not None
    located = files.Rlocation(path)
    assert located is not None
    return Path(located).read_text()


class CondaLockTest(unittest.TestCase):
    def test_env_spec(self) -> None:
        spec = json_format.Parse(
            _read("_main/third_party/eda/eda.env.json"), conda_lock_pb2.EnvSpec()
        )
        self.assertIn("linux-64", spec.platforms)

    def test_lock(self) -> None:
        lock = json_format.Parse(
            _read("_main/third_party/eda/eda.lock.json"), conda_lock_pb2.Lock()
        )
        self.assertEqual(sorted(lock.platforms), sorted(lock.spec.platforms))
        for platform, entry in lock.platforms.items():
            names = [package.name for package in entry.packages]
            self.assertEqual(names, sorted(names), platform)
            for package in entry.packages:
                with self.subTest(package=package.fn):
                    self.assertEqual(len(package.sha256), 64)
                    self.assertTrue(package.url.endswith("/" + package.fn))


if __name__ == "__main__":
    unittest.main()
