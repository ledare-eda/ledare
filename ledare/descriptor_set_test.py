# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the descriptor sets written from Python's descriptors."""

from __future__ import annotations

import unittest

from google.protobuf import message_factory

from ledare import descriptor_set, parameters_pb2, units_pb2


class DescriptorSetTest(unittest.TestCase):
    def test_each_file_once_after_what_it_imports(self) -> None:
        mosfet = parameters_pb2.MosfetSize.DESCRIPTOR
        length = units_pb2.Length.DESCRIPTOR
        assert mosfet is not None and length is not None
        files = descriptor_set.FILE_SET.FromString(
            descriptor_set.descriptor_set(mosfet, length)
        )
        names = [file.name for file in files.file]
        self.assertEqual(len(names), len(set(names)))
        self.assertEqual(names[-1], "ledare/parameters.proto")
        for index, file in enumerate(files.file):
            for imported in file.dependency:
                self.assertIn(imported, names[:index], file.name)
        self.assertIn("ledare/units.proto", names)
        self.assertIn("google/protobuf/descriptor.proto", names)

    def test_a_pool_reads_the_message(self) -> None:
        mosfet = parameters_pb2.MosfetSize.DESCRIPTOR
        assert mosfet is not None
        files = descriptor_set.FILE_SET.FromString(
            descriptor_set.descriptor_set(mosfet)
        )
        # A pool of their own, as ledare/layout/stick/diagram.py reads one.
        classes = message_factory.GetMessages(list(files.file))
        found = classes["ledare.MosfetSize"].DESCRIPTOR
        self.assertIsNot(found, mosfet)
        self.assertEqual(
            [field.name for field in found.fields], ["w", "l", "fingers", "multiplier"]
        )

    def test_the_bytes_are_the_same_in_every_run(self) -> None:
        mosfet = parameters_pb2.MosfetSize.DESCRIPTOR
        assert mosfet is not None
        self.assertEqual(
            descriptor_set.descriptor_set(mosfet), descriptor_set.descriptor_set(mosfet)
        )


if __name__ == "__main__":
    unittest.main()
