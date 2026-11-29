# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""All Ledare protobuf names must coexist in one descriptor pool, even
when their files do not import each other. The BUILD target lists every
generated module, including test fixtures."""

from __future__ import annotations

import importlib
import sys
import unittest

from google.protobuf import descriptor_pool

MODULES = tuple(sys.argv[1:])
del sys.argv[1:]


class ProtoNamesTest(unittest.TestCase):
    def test_all_ledare_protos_share_one_pool(self) -> None:
        self.assertTrue(MODULES, "the test target must supply Ledare's proto modules")
        pool = descriptor_pool.Default()
        for name in MODULES:
            with self.subTest(module=name):
                # Generated modules register in the default pool on import;
                # an unrelated file with the same symbol fails right here.
                file = importlib.import_module(name).DESCRIPTOR
                self.assertIs(pool.FindFileByName(file.name), file)


if __name__ == "__main__":
    unittest.main()
