"""The modules of a block's and its variants' parameters libraries, as
ledare_block and ledare_variant write them: their processes, the types of
their messages, a variant's values merged over its block's, also of a
block without a layout, and a message of its own each call; and a block
without a spec, which has no requirements."""

from __future__ import annotations

import unittest

from ic.ledare import parameters, parameters_library, units
from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.variant_test import (
    required_high_parameters,
    sized_long_parameters,
    sized_parameters,
    unlaid_parameters,
    unspecified_parameters,
)
from ic.ledare.variant_test.sized_pb2 import SizedParameters, SizedRequirements


class BlockTest(unittest.TestCase):
    def test_processes(self) -> None:
        self.assertEqual(sized_parameters.PROCESSES, ("gf180mcuD",))
        self.assertEqual(sized_long_parameters.PROCESSES, ("gf180mcuD",))

    def test_the_messages_of_the_generator_and_the_spec(self) -> None:
        p = sized_parameters.parameters("gf180mcuD")
        self.assertIs(type(p), SizedParameters)
        self.assertEqual(units.length_nm(p.w), 1000)
        self.assertEqual(units.length_nm(p.l), 500)
        r = sized_parameters.requirements("gf180mcuD")
        self.assertIs(type(r), SizedRequirements)
        self.assertEqual(r.max_area.square_meters, 30e-12)

    def test_a_message_of_its_own_each_call(self) -> None:
        p = sized_parameters.parameters("gf180mcuD")
        p.w.um = 9
        again = sized_parameters.parameters("gf180mcuD")
        self.assertIsNot(again, p)
        self.assertEqual(units.length_nm(again.w), 1000)
        r = sized_parameters.requirements("gf180mcuD")
        r.max_area.square_meters = 1
        self.assertEqual(
            sized_parameters.requirements("gf180mcuD").max_area.square_meters,
            30e-12,
        )

    def test_the_files_that_it_reads(self) -> None:
        # The built files, which the block's targets read: here the
        # block's own parameter file, which nothing merges over, and its
        # requirements, built from its file.
        path = sized_parameters.parameters_file("gf180mcuD")
        self.assertEqual(
            path.parts[-4:],
            ("ledare", "variant_test", "parameters", "gf180mcuD.textproto"),
        )
        self.assertEqual(
            parameters.parse(path.read_text(), SizedParameters),
            sized_parameters.parameters("gf180mcuD"),
        )
        self.assertEqual(
            sized_parameters.requirements_file("gf180mcuD").name,
            "sized_gf180mcuD_requirements.textproto",
        )

    def test_another_process(self) -> None:
        with self.assertRaisesRegex(
            parameters_library.ProcessError,
            "^//ic/ledare/variant_test:sized has no parameters on sky130A, "
            "only on gf180mcuD$",
        ):
            sized_parameters.parameters("sky130A")


class VariantTest(unittest.TestCase):
    def test_its_values_over_its_blocks(self) -> None:
        # Its length over the block's 0.5 um, and the block's width and
        # fingers, which it doesn't set.
        p = sized_long_parameters.parameters("gf180mcuD")
        self.assertIs(type(p), SizedParameters)
        self.assertEqual(units.length_nm(p.l), 1000)
        self.assertEqual(units.length_nm(p.w), 1000)
        self.assertEqual(p.fingers, 1)
        self.assertEqual(
            sized_long_parameters.parameters_file("gf180mcuD").name,
            "sized_long_gf180mcuD_parameters.textproto",
        )

    def test_its_blocks_requirements(self) -> None:
        # It states none of its own.
        self.assertEqual(
            sized_long_parameters.requirements("gf180mcuD"),
            sized_parameters.requirements("gf180mcuD"),
        )

    def test_a_variant_of_a_block_without_a_layout(self) -> None:
        # Its own requirements, 1 V and 1.5 V, merged over its block's
        # 0.25 V and 0.5 V.
        self.assertEqual(required_high_parameters.PROCESSES, ("gf180mcuD",))
        self.assertIs(
            type(required_high_parameters.parameters("gf180mcuD")), NoParameters
        )
        r = required_high_parameters.requirements("gf180mcuD")
        self.assertEqual(r.level.volts, 1.0)
        self.assertEqual(r.max_level.volts, 1.5)
        self.assertEqual(
            required_high_parameters.requirements_file("gf180mcuD").name,
            "required_high_gf180mcuD_requirements.textproto",
        )


class RequirementsTest(unittest.TestCase):
    def test_a_spec_without_requirements(self) -> None:
        self.assertIs(type(unlaid_parameters.parameters("gf180mcuD")), NoParameters)
        self.assertIs(type(unlaid_parameters.requirements("gf180mcuD")), NoRequirements)

    def test_a_block_without_a_spec(self) -> None:
        # Work in progress: it has parameters, and no requirements.
        self.assertIs(
            type(unspecified_parameters.parameters("gf180mcuD")), NoParameters
        )
        self.assertFalse(hasattr(unspecified_parameters, "requirements"))
        self.assertFalse(hasattr(unspecified_parameters, "requirements_file"))


if __name__ == "__main__":
    unittest.main()
