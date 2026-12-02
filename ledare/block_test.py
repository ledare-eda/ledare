# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""block.py: a block's description read by its label, and its generator,
one object for each identity in the process, a child's too, of the chain
fixture, whose first stage is a variant of its second
(docs/proposals/symbolic_block_macros.md, "The block's description")."""

from __future__ import annotations

import unittest

from ledare import block
from ledare.block_pb2 import SchematicGenerator
from ledare.parameters_pb2 import NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.tests.chain_fixture.chain_fixture_pb2 import (
    ChainParameters,
    StageParameters,
)

_CHAIN = "//ledare/tests/chain_fixture:chain"
_STAGE = "//ledare/tests/chain_fixture:stage"


def _stage_generator(**given: str) -> SchematicGenerator:
    """A generator file's message of the chain fixture's stage, of a
    package of no block's, whose identity no description's shares, as
    `given` changes it."""
    found = SchematicGenerator(
        package="//identities",
        script="ledare/tests/chain_fixture/stage.schi.star",
        text="ports([])\n",
        parameters_module="ledare.tests.chain_fixture.chain_fixture_pb2",
        parameters_class="StageParameters",
        host="_main/ledare/schematic/procedural/script_declarations",
        finish="_main/ledare/schematic/procedural/script_circuit",
    )
    for name, value in given.items():
        setattr(found, name, value)
    return found


class DescriptionPathTest(unittest.TestCase):
    def test_a_label_names_its_description_in_the_runfiles(self) -> None:
        self.assertEqual(
            "_main/blocks/ota/ota_low_offset_description.binpb",
            block.description_path("//blocks/ota:ota_low_offset"),
        )
        self.assertEqual(
            "_main/blocks/ota/ota_description.binpb",
            block.description_path("//blocks/ota"),
        )
        self.assertEqual(
            "other/pkg/name_description.binpb",
            block.description_path("@other//pkg:name"),
        )

    def test_a_label_from_no_root_is_refused(self) -> None:
        for label in (":ota", "ota", "//", "//blocks/ota:"):
            with self.subTest(label=label), self.assertRaises(ValueError):
                block.description_path(label)


class LoadTest(unittest.TestCase):
    def test_a_blocks_description(self) -> None:
        chain = block.load(_CHAIN)
        self.assertEqual(_CHAIN, chain.block)
        self.assertEqual(("gf180mcuD", "sky130A"), chain.processes)
        self.assertEqual(
            "ledare/tests/chain_fixture/chain.schi.star", chain.generator.script
        )
        self.assertIs(ChainParameters, chain.generator.parameters_type)
        parameters = chain.parameters("sky130A", ChainParameters)
        self.assertEqual(2, parameters.first.w.um)
        self.assertEqual(1, parameters.second.w.um)
        self.assertEqual(
            NoRequirements(), chain.requirements("sky130A", NoRequirements)
        )
        self.assertTrue(chain.parameters_file("gf180mcuD").is_file())
        self.assertTrue(chain.requirements_file("gf180mcuD").is_file())

    def test_the_generator_builds_the_blocks_schematic(self) -> None:
        chain = block.load(_CHAIN)
        built = chain.generator(
            chain.parameters("sky130A", ChainParameters), pdk_lib.load("sky130A")
        )
        self.assertEqual(
            {"X1", "X2"}, {instance.name for instance in built.module.netlist.instances}
        )

    def test_a_class_of_another_message_is_refused(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            f"{_CHAIN}'s parameters are a ledare.tests.chain_fixture.ChainParameters, "
            "not a ledare.tests.chain_fixture.StageParameters",
        ):
            block.load(_CHAIN).parameters("sky130A", StageParameters)

    def test_a_process_that_the_block_lacks_is_refused(self) -> None:
        with self.assertRaisesRegex(
            block.ProcessError,
            f"{_CHAIN} has no parameters on ihp-sg13g2, only on gf180mcuD, sky130A",
        ):
            block.load(_CHAIN).parameters("ihp-sg13g2", ChainParameters)

    def test_a_label_without_a_description_says_what_to_depend_on(self) -> None:
        with self.assertRaisesRegex(
            FileNotFoundError, "depend on the description of //nowhere:none"
        ):
            block.load("//nowhere:none")


class IdentityTest(unittest.TestCase):
    def test_a_child_and_a_variant_of_it_share_their_blocks_generator(self) -> None:
        """The chain's first stage is a variant of the stage, its second the
        stage: the variant's generator is its block's, one object, which the
        stage's own description gives too."""
        children = block.load(_CHAIN).generator.children
        self.assertIs(children["first"], children["second"])
        self.assertIs(block.load(_STAGE).generator, children["second"])

    def test_one_identity_is_one_object(self) -> None:
        self.assertIs(
            block.generator(_stage_generator()), block.generator(_stage_generator())
        )

    def test_another_package_is_another_generator(self) -> None:
        """A block of another package on the file, as a framework_tests
        specimen on a block's schematic, has a generator of its own."""
        self.assertIsNot(
            block.generator(_stage_generator()),
            block.generator(_stage_generator(package="//framework_tests/private")),
        )

    def test_another_text_of_one_identity_is_refused(self) -> None:
        block.generator(_stage_generator(package="//texts"))
        with self.assertRaisesRegex(ValueError, "different texts of the file"):
            block.generator(_stage_generator(package="//texts", text="ports([])\n#\n"))

    def test_a_generator_is_named_by_its_file(self) -> None:
        made = block.generator(_stage_generator(package="//named"))
        self.assertEqual("stage", made.name)
        self.assertIsNone(made.module)
        self.assertEqual("ledare/tests/chain_fixture/stage.schi.star", made.reference)


if __name__ == "__main__":
    unittest.main()
