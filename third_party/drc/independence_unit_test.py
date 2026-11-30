# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The independence check examines names and bytes, without loading tools."""

from __future__ import annotations

import unittest

from third_party.drc.independence_test import check_bytes


class IndependenceTest(unittest.TestCase):
    def test_names_and_contents_are_case_insensitive(self) -> None:
        word = "Le" + "DaRe"
        for name, content in (
            (word + ".py", b"ordinary text"),
            ("file.txtpb", word.encode("ascii")),
            ("file.binpb", b"\xff\x00" + word.encode("ascii") + b"\x80"),
        ):
            with self.assertRaises(AssertionError):
                check_bytes(name, content)
        check_bytes("third_party/drc/README.md", b"Magic and KLayout")
        check_bytes("third_party/drc/file.binpb", b"\xff\x00\x80")


if __name__ == "__main__":
    unittest.main()
