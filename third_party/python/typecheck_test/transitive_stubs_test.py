# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check imported protobuf types reached through ordinary Python libraries."""

import unittest
from typing import assert_type

from third_party.python.typecheck_test.direct import message
from third_party.python.typecheck_test.indirect import envelope


class TransitiveStubsTest(unittest.TestCase):
    def test_typed_fields(self) -> None:
        direct = message()
        indirect = envelope().message
        # Missing transitive stubs must not silently degrade these fields to Unknown.
        assert_type(direct.text, str)
        assert_type(indirect.text, str)
        self.assertEqual(direct.text, indirect.text)


if __name__ == "__main__":
    unittest.main()
