# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""block.py: a block's description read by its label, and its generator,
one object for each identity in the process, a child's too, of the chain
fixture, whose first stage is a variant of its second
(docs/proposals/done/symbolic_block_macros.md, "The block's description")."""

from __future__ import annotations

import threading
import unittest
from typing import Any

from ledare import block
from ledare.block_pb2 import SchematicGenerator
from ledare.parameters_pb2 import NoRequirements
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.script import ScriptGenerator
from ledare.schematic.schematic import Generator
from ledare.tests.chain_fixture.chain_fixture_pb2 import (
    ChainParameters,
    StageParameters,
)

_CHAIN = "//ledare/tests/chain_fixture:chain"
_STAGE = "//ledare/tests/chain_fixture:stage"


def _record(**given: str) -> SchematicGenerator.Generator:
    """A generator's record of the chain fixture's stage, of a package of no
    block's, whose identity no description's shares, as `given` changes
    it."""
    found = SchematicGenerator.Generator(
        package="//identities",
        script="ledare/tests/chain_fixture/stage.schi.star",
        text="ports([])\n",
        parameters_message="ledare.tests.chain_fixture.StageParameters",
        parameters_proto="ledare/tests/chain_fixture/chain_fixture.proto",
        host="_main/ledare/schematic/procedural/script_declarations",
        finish="_main/ledare/schematic/procedural/script_circuit",
    )
    for name, value in given.items():
        setattr(found, name, value)
    return found


def _stage_generator(**given: str) -> SchematicGenerator:
    """A generator file of the stage alone (`_record`)."""
    return SchematicGenerator(generators=[_record(**given)])


def _chain_of(depth: int, package: str) -> SchematicGenerator:
    """A generator file of a chain `depth` stages deep, each placing the
    next, in one flat table, as the writer writes it."""
    table = SchematicGenerator()
    for level in range(depth):
        record = table.generators.add()
        record.CopyFrom(_record(package=package, script=f"x/stage_{level}.schi.star"))
        if level + 1 < depth:
            record.children.add(field="below", generator=level + 1)
    return table


def _shared_of(depth: int, package: str) -> SchematicGenerator:
    """A generator file of a hierarchy `depth` levels deep, each level
    placing the one below it in two fields, 2 ** (depth - 1) places of the
    deepest, in one flat table of a record per level."""
    table = SchematicGenerator()
    for level in range(depth):
        record = table.generators.add()
        record.CopyFrom(_record(package=package, script=f"x/level_{level}.schi.star"))
        if level + 1 < depth:
            record.children.add(field="left", generator=level + 1)
            record.children.add(field="right", generator=level + 1)
    return table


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
        self.assertEqual(
            "ledare+/pkg/name_description.binpb",
            block.description_path("@@ledare+//pkg:name"),
        )

    def test_a_labels_root_is_its_writers_repository(self) -> None:
        """`//` is the repository of the code that writes the label: a test
        of Ledare's, run from a project that uses Ledare, finds its blocks'
        under Ledare's canonical name, not the project's."""
        self.assertEqual(
            "ledare+/blocks/ota/ota_description.binpb",
            block.description_path("//blocks/ota", "ledare+"),
        )
        self.assertEqual(
            "other/pkg/name_description.binpb",
            block.description_path("@other//pkg:name", "ledare+"),
        )

    def test_an_explicit_main_repository_is_the_main_one_from_anywhere(self) -> None:
        """`@@//` is the main repository's from any repository's code, as
        Bazel resolves it, never the caller's: a description of one name in
        the caller's repository doesn't win."""
        for label in ("@@//blocks/ota:ota", "@@//blocks/ota"):
            for repository in ("", "ledare+"):
                with self.subTest(label=label, repository=repository):
                    self.assertEqual(
                        "_main/blocks/ota/ota_description.binpb",
                        block.description_path(label, repository),
                    )

    def test_the_empty_apparent_name_is_the_main_repositorys_own(self) -> None:
        """`@//` is the main repository from its own code, and from another
        repository's is refused, as Bazel sees no repository of the empty
        name there."""
        self.assertEqual(
            "_main/blocks/ota/ota_description.binpb",
            block.description_path("@//blocks/ota:ota", ""),
        )
        with self.assertRaisesRegex(ValueError, "@@//blocks/ota:ota"):
            block.description_path("@//blocks/ota:ota", "ledare+")
        self.assertEqual(
            "ledare+/pkg/name_description.binpb",
            block.description_path("@@ledare+//pkg:name", "other+"),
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
            chain.parameters("sky130A", ChainParameters), pdk_testing.load("sky130A")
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

    def test_a_deep_chain_is_read_at_its_depth(self) -> None:
        """A chain deeper than protobuf's nesting allows a message of
        messages, read from its flat table, each stage's child the next's
        generator, the deepest a leaf."""
        made: Generator[Any] = block.generator(_chain_of(200, "//deep"))
        depth = 1
        while isinstance(made, ScriptGenerator) and made.children:
            made = made.children["below"]
            depth += 1
        self.assertEqual(200, depth)
        assert isinstance(made, ScriptGenerator)
        self.assertEqual("x/stage_199.schi.star", made.script)

    def test_a_deep_shared_hierarchy_is_read_at_its_size(self) -> None:
        """A hierarchy 60 levels deep, each level placing the one below in
        two fields, 2 ** 59 places of the deepest, is 60 records and 60
        generators, the two fields of a level one object; no identity holds
        its children's whole, which would grow with the places."""
        made: Generator[Any] = block.generator(_shared_of(60, "//shared"))
        depth = 1
        while isinstance(made, ScriptGenerator) and made.children:
            self.assertIs(made.children["left"], made.children["right"])
            made = made.children["left"]
            depth += 1
        self.assertEqual(60, depth)

    def test_a_table_out_of_order_is_refused(self) -> None:
        table = _chain_of(2, "//disordered")
        table.generators[0].children[0].generator = 0
        with self.assertRaisesRegex(ValueError, "isn't after it in its table"):
            block.generator(table)

    def test_a_field_named_twice_is_refused(self) -> None:
        table = _chain_of(3, "//twice")
        table.generators[0].children.add(field="below", generator=2)
        with self.assertRaisesRegex(ValueError, "names its child below twice"):
            block.generator(table)

    def test_a_record_held_twice_is_refused(self) -> None:
        """Two records of one content and one children's are one generator,
        which the writer writes once, as a table of one place is."""
        table = _chain_of(2, "//held_twice")
        table.generators.add().CopyFrom(table.generators[1])
        table.generators[0].children.add(field="other", generator=2)
        with self.assertRaisesRegex(ValueError, "records 1 and 2 are one generator"):
            block.generator(table)

    def test_a_record_that_the_first_doesnt_reach_is_refused(self) -> None:
        table = _chain_of(2, "//unreached")
        table.generators.add().CopyFrom(_record(package="//unreached", script="x/y"))
        with self.assertRaisesRegex(ValueError, "record 2, of x/y, is no generator"):
            block.generator(table)
        del table.generators[0].children[:]
        with self.assertRaisesRegex(ValueError, "record 1, of x/stage_1.schi.star"):
            block.generator(table)

    def test_a_class_of_another_message_is_refused(self) -> None:
        with self.assertRaisesRegex(
            ValueError,
            "parameters are a other.pkg.StageParameters, but "
            "ledare.tests.chain_fixture.chain_fixture_pb2.StageParameters is a "
            "ledare.tests.chain_fixture.StageParameters",
        ):
            block.generator(
                _stage_generator(
                    package="//message",
                    parameters_message="other.pkg.StageParameters",
                )
            )

    def test_a_non_proto_path_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "not a .proto file path"):
            block.generator(
                _stage_generator(
                    package="//nonproto",
                    parameters_proto="ledare/tests/chain_fixture/chain_fixture.txt",
                )
            )

    def test_hyphens_in_proto_path_become_underscores(self) -> None:
        self.assertEqual(
            ("external_types.v1_pb2", "Params"),
            block._parameters_binding(
                _record(
                    parameters_proto="external-types.v1.proto",
                    parameters_message="external.v1.Params",
                )
            ),
        )
        self.assertEqual(
            ("blocks.my_block.my_block_pb2", "MyBlockParameters"),
            block._parameters_binding(
                _record(
                    parameters_proto="blocks/my-block/my-block.proto",
                    parameters_message="blocks.my_block.MyBlockParameters",
                )
            ),
        )

    def test_another_proto_of_one_identity_is_refused(self) -> None:
        """The identity names the parameters by their message, as the
        build's does; a second record of it that names another proto of the
        message, which one build can't write, is refused."""
        block.generator(_stage_generator(package="//classes"))
        with self.assertRaisesRegex(
            ValueError, "different protos of ledare.tests.chain_fixture"
        ):
            block.generator(
                _stage_generator(
                    package="//classes", parameters_proto="elsewhere.proto"
                )
            )

    def test_two_threads_that_load_one_identity_get_one_object(self) -> None:
        """The cache's read and its write are one step: threads that load a
        new identity at once, each its own copy of the file, get the one
        object that the first to publish made, its children's alike."""
        threads = 8
        start = threading.Barrier(threads)
        found: list[object] = [None] * threads

        def load(index: int) -> None:
            table = _chain_of(20, "//threads")
            start.wait()
            found[index] = block.generator(table)

        running = [
            threading.Thread(target=load, args=(index,)) for index in range(threads)
        ]
        for thread in running:
            thread.start()
        for thread in running:
            thread.join()
        self.assertEqual(1, len({id(made) for made in found}))
        first = found[0]
        assert isinstance(first, ScriptGenerator)
        self.assertIs(first, block.generator(_chain_of(20, "//threads")))

    def test_a_generator_is_named_by_its_file(self) -> None:
        made = block.generator(_stage_generator(package="//named"))
        self.assertEqual("stage", made.name)
        self.assertIsNone(made.module)
        self.assertEqual("ledare/tests/chain_fixture/stage.schi.star", made.reference)


if __name__ == "__main__":
    unittest.main()
