# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The writer of a block's generator file: the generator of a fixture's
descriptor set with children, and what it refuses
(docs/proposals/symbolic_block_macros.md, "The block's description")."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare.block_pb2 import GeneratorIdentity, SchematicGenerator
from ledare.descriptor_set import FILE_SET
from ledare.runfiles import own_path
from ledare.schematic.procedural import generator_file, generator_identity
from ledare.schematic.procedural.generator_file import (
    GeneratorError,
    generator,
    identity,
    python_class,
)

_DESCRIPTORS = own_path("ledare/schematic/procedural/procedural_test_descriptors.binpb")
_HOST = "_main/ledare/schematic/procedural/script_declarations"
_FINISH = "_main/ledare/schematic/procedural/script_circuit"

# A script's text, with a character beyond ASCII.
_TEXT = '"""A script\'s docstring, 1 µm."""\n\nports([inp("a")])\n'


def _descriptors() -> bytes:
    files = runfiles.Create()
    located = files.Rlocation(_DESCRIPTORS) if files is not None else None
    assert located is not None, _DESCRIPTORS
    return Path(located).read_bytes()


def _generator(**given: Any) -> SchematicGenerator:
    arguments: dict[str, Any] = {
        "package": "//blocks/cdac",
        "script": "blocks/cdac/cdac.schi.star",
        "text": _TEXT,
        "message": "blocks.cdac.CdacParameters",
        "parameters": ("blocks.cdac.cdac_pb2", "CdacParameters"),
        "children": {},
        "host": _HOST,
        "finish": _FINISH,
    }
    arguments.update(given)
    return generator(**arguments)


class PythonClassTest(unittest.TestCase):
    def test_the_message_is_its_files_module(self) -> None:
        self.assertEqual(
            (
                "ledare.schematic.procedural.procedural_test_pb2",
                "ProceduralTestParameters",
            ),
            python_class(
                _descriptors(), "ledare.procedural_test.ProceduralTestParameters"
            ),
        )

    def test_a_message_that_the_set_lacks_is_refused(self) -> None:
        with self.assertRaisesRegex(
            GeneratorError,
            "the descriptor set of the block's protos has no message "
            "ledare.procedural_test.Missing",
        ):
            python_class(_descriptors(), "ledare.procedural_test.Missing")

    def test_a_message_that_another_holds_is_refused(self) -> None:
        files: Any = FILE_SET()
        file = files.file.add(name="blocks/x/x.proto", package="blocks.x")
        outer = file.message_type.add(name="Outer")
        middle = outer.nested_type.add(name="Middle")
        middle.nested_type.add(name="Inner")
        data = files.SerializeToString()
        self.assertEqual(
            ("blocks.x.x_pb2", "Outer"), python_class(data, "blocks.x.Outer")
        )
        with self.assertRaisesRegex(
            GeneratorError,
            "blocks.x.Outer.Middle.Inner is a message that blocks.x.Outer.Middle holds",
        ):
            python_class(data, "blocks.x.Outer.Middle.Inner")
        with self.assertRaisesRegex(GeneratorError, "that blocks.x.Outer holds"):
            python_class(data, "blocks.x.Outer.Middle")


class GeneratorTest(unittest.TestCase):
    def test_a_leafs_generator(self) -> None:
        self.assertEqual(
            SchematicGenerator(
                generators=[
                    SchematicGenerator.Generator(
                        package="//blocks/cdac",
                        script="blocks/cdac/cdac.schi.star",
                        text=_TEXT,
                        parameters_message="blocks.cdac.CdacParameters",
                        parameters_module="blocks.cdac.cdac_pb2",
                        parameters_class="CdacParameters",
                        host=_HOST,
                        finish=_FINISH,
                    )
                ]
            ),
            _generator(),
        )

    def test_a_parents_table_holds_its_childrens_by_field(self) -> None:
        dac = _generator()
        comparator = _generator(
            package="//blocks/strongarm",
            script="blocks/strongarm/strongarm.schi",
            parameters=("blocks.strongarm.strongarm_pb2", "StrongArmParameters"),
        )
        parent = _generator(
            package="//blocks/dac_comparator",
            script="blocks/dac_comparator/dac_comparator.schi.star",
            children={"dac": dac, "comparator": comparator},
        )
        (own, *others) = parent.generators
        self.assertEqual("blocks/dac_comparator/dac_comparator.schi.star", own.script)
        found = {
            child.field: parent.generators[child.generator] for child in own.children
        }
        self.assertEqual(["comparator", "dac"], [c.field for c in own.children])
        self.assertEqual(comparator.generators[0], found["comparator"])
        self.assertEqual(dac.generators[0], found["dac"])
        self.assertEqual(2, len(others))

    def test_a_generator_that_two_places_share_is_one_record(self) -> None:
        """Two fields of one generator, and a grandchild that two children
        place, each hold one record, which every place names."""
        leaf = _generator(script="blocks/x/leaf.schi.star")
        left = _generator(script="blocks/x/left.schi.star", children={"leaf": leaf})
        right = _generator(script="blocks/x/right.schi.star", children={"leaf": leaf})
        parent = _generator(
            script="blocks/x/parent.schi.star",
            children={"a": left, "b": left, "c": right},
        )
        scripts = [record.script for record in parent.generators]
        self.assertEqual(4, len(scripts))
        self.assertEqual(1, scripts.count("blocks/x/leaf.schi.star"))
        own = parent.generators[0]
        a, b, c = (child.generator for child in own.children)
        self.assertEqual(a, b)
        leaves = {parent.generators[index].children[0].generator for index in (a, c)}
        self.assertEqual(1, len(leaves))

    def test_every_records_children_come_after_it(self) -> None:
        leaf = _generator(script="blocks/x/leaf.schi.star")
        left = _generator(script="blocks/x/left.schi.star", children={"leaf": leaf})
        parent = _generator(
            script="blocks/x/parent.schi.star",
            children={"a": leaf, "b": left},
        )
        for index, record in enumerate(parent.generators):
            for child in record.children:
                self.assertGreater(child.generator, index, record.script)

    def test_a_deep_chain_is_one_flat_table(self) -> None:
        """A chain deeper than protobuf's nesting allows a message of
        messages, each block placing the one below it, written as the build
        writes them, each from its child's file, reads back at its depth."""
        depth = 150
        below = _generator(script="blocks/x/stage_0.schi.star")
        for level in range(1, depth):
            data = below.SerializeToString(deterministic=True)
            below = _generator(
                script=f"blocks/x/stage_{level}.schi.star",
                children={"below": SchematicGenerator.FromString(data)},
            )
        read = SchematicGenerator.FromString(
            below.SerializeToString(deterministic=True)
        )
        self.assertEqual(depth, len(read.generators))
        index = 0
        for level in reversed(range(depth)):
            record = read.generators[index]
            self.assertEqual(f"blocks/x/stage_{level}.schi.star", record.script)
            index = record.children[0].generator if record.children else -1
        self.assertEqual(-1, index)

    def test_a_childs_table_out_of_order_is_refused(self) -> None:
        child = _generator(
            script="blocks/x/child.schi.star", children={"leaf": _generator()}
        )
        child.generators[0].children[0].generator = 0
        with self.assertRaisesRegex(GeneratorError, "isn't after it in its table"):
            _generator(children={"child": child})

    def test_a_file_of_no_schematics_kind_is_refused(self) -> None:
        for script in (
            "blocks/x/x.py",
            "blocks/x/x.stk",
            "blocks/x/x.star",
            "blocks/x/x.stk.star",
        ):
            with (
                self.subTest(script=script),
                self.assertRaisesRegex(GeneratorError, "is no schematic file"),
            ):
                _generator(script=script)


def _shared(depth: int, **given: Any) -> SchematicGenerator:
    """A hierarchy `depth` levels deep, each level placing the one below it
    in two fields, 2 ** (depth - 1) places of the deepest, written as the
    build writes it, each level from its child's file; `given` changes
    every level's arguments."""
    below = _generator(script="blocks/x/level_0.schi.star", **given)
    for level in range(1, depth):
        data = below.SerializeToString(deterministic=True)
        child = SchematicGenerator.FromString(data)
        below = _generator(
            script=f"blocks/x/level_{level}.schi.star",
            children={"left": child, "right": child},
            **given,
        )
    return below


class IdentityTest(unittest.TestCase):
    def test_a_records_identity_is_its_package_script_message_and_children(
        self,
    ) -> None:
        leaf = _generator(script="blocks/x/leaf.schi.star")
        parent = _generator(children={"a": leaf})
        self.assertEqual(
            GeneratorIdentity(
                generators=[
                    GeneratorIdentity.Generator(
                        package="//blocks/cdac",
                        script="blocks/cdac/cdac.schi.star",
                        parameters_message="blocks.cdac.CdacParameters",
                        children=[SchematicGenerator.Child(field="a", generator=1)],
                    ),
                    GeneratorIdentity.Generator(
                        package="//blocks/cdac",
                        script="blocks/x/leaf.schi.star",
                        parameters_message="blocks.cdac.CdacParameters",
                    ),
                ]
            ),
            identity(parent),
        )

    def test_a_deep_shared_hierarchy_has_an_identity_of_its_generators(
        self,
    ) -> None:
        """40 levels, each placing the one below in two fields, 2 ** 39
        places of the deepest: the identity is a record per level, each
        level's children one record, and its size grows with the levels
        alone, as an identity that held each child's whole would double at
        each."""
        found = identity(_shared(40))
        self.assertEqual(40, len(found.generators))
        for index, record in enumerate(found.generators[:-1]):
            self.assertEqual(
                [("left", index + 1), ("right", index + 1)],
                [(child.field, child.generator) for child in record.children],
            )
        size = len(found.SerializeToString(deterministic=True))
        half = len(identity(_shared(20)).SerializeToString(deterministic=True))
        self.assertLess(size, 3 * half)
        self.assertLess(size, 4000)

    def test_no_text_host_or_finish_changes_it(self) -> None:
        """An edit of a schematic's text, which the generator file holds,
        changes no byte of its identity, which a program that compares
        generators takes, so that it doesn't rerun; nor do the programs'
        paths."""
        first = _shared(5)
        second = _shared(5, text="ports([])\n", host="_main/x/host", finish="")
        self.assertNotEqual(first, second)
        self.assertEqual(
            identity(first).SerializeToString(deterministic=True),
            identity(second).SerializeToString(deterministic=True),
        )

    def test_a_package_script_or_message_changes_it(self) -> None:
        base = identity(_shared(3))
        for given in (
            {"package": "//blocks/other"},
            {"message": "blocks.cdac.Other"},
        ):
            with self.subTest(given=given):
                self.assertNotEqual(base, identity(_shared(3, **given)))
        self.assertNotEqual(
            base, identity(_generator(children={"a": _shared(2), "b": _shared(2)}))
        )

    def test_records_of_one_identity_are_one(self) -> None:
        """Two children of one identity whose records differ, by their
        texts, are one record of the identity, which the loader would refuse
        to load."""
        parent = _generator(
            children={
                "a": _generator(script="blocks/x/leaf.schi.star"),
                "b": _generator(script="blocks/x/leaf.schi.star", text="ports([])\n"),
            }
        )
        self.assertEqual(3, len(parent.generators))
        found = identity(parent)
        self.assertEqual(2, len(found.generators))
        self.assertEqual(
            [("a", 1), ("b", 1)],
            [(child.field, child.generator) for child in found.generators[0].children],
        )

    def test_the_order_of_a_records_children_doesnt_change_it(self) -> None:
        """The loader keys a generator by its children sorted by field, so
        its identity is the same bytes whatever order a table gives them in,
        as the build's tables, which sort them, do."""
        parent = _generator(
            children={
                "a": _generator(script="blocks/x/a.schi.star"),
                "b": _generator(script="blocks/x/b.schi.star"),
            }
        )
        reversed_parent = SchematicGenerator()
        reversed_parent.CopyFrom(parent)
        children = [
            SchematicGenerator.Child(field=child.field, generator=child.generator)
            for child in reversed_parent.generators[0].children
        ]
        del reversed_parent.generators[0].children[:]
        reversed_parent.generators[0].children.extend(reversed(children))
        self.assertNotEqual(
            [child.field for child in parent.generators[0].children],
            [child.field for child in reversed_parent.generators[0].children],
        )
        self.assertEqual(
            identity(parent).SerializeToString(deterministic=True),
            identity(reversed_parent).SerializeToString(deterministic=True),
        )

    def test_its_program_writes_it(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            written = directory / "x_generator.binpb"
            output = directory / "x_generator_identity.binpb"
            shared = _shared(12)
            written.write_bytes(shared.SerializeToString(deterministic=True))
            code = generator_identity.main(
                [f"--generator={written}", f"--output={output}"]
            )
            self.assertEqual(0, code)
            self.assertEqual(
                identity(shared).SerializeToString(deterministic=True),
                output.read_bytes(),
            )

    def test_a_table_out_of_order_is_refused(self) -> None:
        table = _shared(3)
        table.generators[0].children[0].generator = 0
        with self.assertRaisesRegex(GeneratorError, "isn't after it in its table"):
            identity(table)


class MainTest(unittest.TestCase):
    def _write(self, directory: Path, *more: str) -> tuple[int, Path]:
        script = directory / "procedural.schi.star"
        script.write_text(_TEXT, encoding="utf-8")
        descriptors = directory / "descriptors.binpb"
        descriptors.write_bytes(_descriptors())
        output = directory / "procedural_generator.binpb"
        code = generator_file.main(
            [
                f"--script={script}",
                "--name=ledare/schematic/procedural/procedural.schi.star",
                "--package=//ledare/schematic/procedural",
                f"--descriptors={descriptors}",
                *more,
                f"--host={_HOST}",
                f"--finish={_FINISH}",
                f"--output={output}",
            ]
        )
        return code, output

    def test_it_writes_the_generator_with_its_childrens(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            child = _generator()
            written = directory / "child_generator.binpb"
            written.write_bytes(child.SerializeToString(deterministic=True))
            code, output = self._write(
                directory,
                "--message=ledare.procedural_test.ProceduralTestParameters",
                f"--child=right={written}",
                f"--child=left={written}",
            )
            self.assertEqual(0, code)
            self.assertEqual(
                generator(
                    package="//ledare/schematic/procedural",
                    script="ledare/schematic/procedural/procedural.schi.star",
                    text=_TEXT,
                    message="ledare.procedural_test.ProceduralTestParameters",
                    parameters=(
                        "ledare.schematic.procedural.procedural_test_pb2",
                        "ProceduralTestParameters",
                    ),
                    children={"left": child, "right": child},
                    host=_HOST,
                    finish=_FINISH,
                ).SerializeToString(deterministic=True),
                output.read_bytes(),
            )

    def test_it_fails_on_a_message_that_the_set_lacks(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            code, output = self._write(
                Path(temporary), "--message=ledare.procedural_test.Missing"
            )
            self.assertEqual(1, code)
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
