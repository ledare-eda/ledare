# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's and its variants' descriptions, as ledare_block and
ledare_variant write them, read by ledare/block.py: their processes, their
messages, a variant's values merged over its block's, also of a block
without a layout, and a message of its own each call; and a block without a
spec, which has no requirements."""

from __future__ import annotations

import unittest

from ledare import block, parameters, units
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.quantity.quantity import value_in
from ledare.tests.requirements_files_test.required_pb2 import Required
from ledare.tests.variant_test.sized_pb2 import SizedParameters, SizedRequirements

_PACKAGE = "//ledare/tests/variant_test"
SIZED = block.load(f"{_PACKAGE}:sized")
SIZED_LONG = block.load(f"{_PACKAGE}:sized_long")
REQUIRED_HIGH = block.load(f"{_PACKAGE}:required_high")
UNLAID = block.load(f"{_PACKAGE}:unlaid")
UNSPECIFIED = block.load(f"{_PACKAGE}:unspecified")


class BlockTest(unittest.TestCase):
    def test_processes(self) -> None:
        self.assertEqual(SIZED.processes, ("gf180mcuD",))
        self.assertEqual(SIZED_LONG.processes, ("gf180mcuD",))

    def test_the_messages_of_the_generator_and_the_spec(self) -> None:
        self.assertEqual(
            "ledare.tests.variant_test.SizedParameters", SIZED.parameters_message
        )
        self.assertEqual(
            "ledare.tests.variant_test.SizedRequirements", SIZED.requirements_message
        )
        p = SIZED.parameters("gf180mcuD", SizedParameters)
        self.assertIs(type(p), SizedParameters)
        self.assertEqual(units.length_nm(p.w), 1000)
        self.assertEqual(units.length_nm(p.l), 500)
        r = SIZED.requirements("gf180mcuD", SizedRequirements)
        self.assertIs(type(r), SizedRequirements)
        self.assertEqual(value_in(r.max_area, "m^2"), 30e-12)

    def test_a_message_of_its_own_each_call(self) -> None:
        p = SIZED.parameters("gf180mcuD", SizedParameters)
        p.w.um = 9
        again = SIZED.parameters("gf180mcuD", SizedParameters)
        self.assertIsNot(again, p)
        self.assertEqual(units.length_nm(again.w), 1000)
        r = SIZED.requirements("gf180mcuD", SizedRequirements)
        r.max_area.value = 1
        self.assertEqual(
            value_in(
                SIZED.requirements("gf180mcuD", SizedRequirements).max_area, "m^2"
            ),
            30e-12,
        )

    def test_the_files_that_it_reads(self) -> None:
        # The built binary files, which the block's targets read.
        path = SIZED.parameters_file("gf180mcuD")
        self.assertEqual(path.name, "sized_gf180mcuD_parameters.binpb")
        self.assertEqual(
            parameters.read_binary(path, SizedParameters, str(path)),
            SIZED.parameters("gf180mcuD", SizedParameters),
        )
        self.assertEqual(
            SIZED.requirements_file("gf180mcuD").name,
            "sized_gf180mcuD_requirements.binpb",
        )

    def test_another_process(self) -> None:
        with self.assertRaisesRegex(
            block.ProcessError,
            "^//ledare/tests/variant_test:sized has no parameters on sky130A, "
            "only on gf180mcuD$",
        ):
            SIZED.parameters("sky130A", SizedParameters)


class VariantTest(unittest.TestCase):
    def test_its_values_over_its_blocks(self) -> None:
        # Its length over the block's 0.5 um, and the block's width and
        # fingers, which it doesn't set.
        p = SIZED_LONG.parameters("gf180mcuD", SizedParameters)
        self.assertIs(type(p), SizedParameters)
        self.assertEqual(units.length_nm(p.l), 1000)
        self.assertEqual(units.length_nm(p.w), 1000)
        self.assertEqual(p.fingers, 1)
        self.assertEqual(
            SIZED_LONG.parameters_file("gf180mcuD").name,
            "sized_long_gf180mcuD_parameters.binpb",
        )

    def test_its_blocks_requirements(self) -> None:
        # It states none of its own.
        self.assertEqual(
            SIZED_LONG.requirements("gf180mcuD", SizedRequirements),
            SIZED.requirements("gf180mcuD", SizedRequirements),
        )

    def test_a_variant_of_a_block_without_a_layout(self) -> None:
        # Its own requirements, 1 V and 1.5 V, merged over its block's
        # 0.25 V and 0.5 V.
        self.assertEqual(REQUIRED_HIGH.processes, ("gf180mcuD",))
        self.assertIs(
            type(REQUIRED_HIGH.parameters("gf180mcuD", NoParameters)), NoParameters
        )
        r = REQUIRED_HIGH.requirements("gf180mcuD", Required)
        self.assertEqual(value_in(r.level, "V"), 1.0)
        self.assertEqual(value_in(r.max_level, "V"), 1.5)
        self.assertEqual(
            REQUIRED_HIGH.requirements_file("gf180mcuD").name,
            "required_high_gf180mcuD_requirements.binpb",
        )


class RequirementsTest(unittest.TestCase):
    def test_a_spec_without_requirements(self) -> None:
        self.assertIs(type(UNLAID.parameters("gf180mcuD", NoParameters)), NoParameters)
        self.assertIs(
            type(UNLAID.requirements("gf180mcuD", NoRequirements)), NoRequirements
        )

    def test_a_block_without_a_spec(self) -> None:
        # It has parameters, and no requirements.
        self.assertIs(
            type(UNSPECIFIED.parameters("gf180mcuD", NoParameters)), NoParameters
        )
        self.assertEqual("", UNSPECIFIED.requirements_message)
        with self.assertRaisesRegex(
            block.ProcessError,
            "//ledare/tests/variant_test:unspecified has no requirements on "
            "gf180mcuD, only on none",
        ):
            UNSPECIFIED.requirements_file("gf180mcuD")


if __name__ == "__main__":
    unittest.main()
