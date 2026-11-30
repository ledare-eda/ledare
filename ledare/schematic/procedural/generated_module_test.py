# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The writer of a schematic file's generated module, a script's or a drawn
schematic's: the module of a fixture's descriptor set with children, and
what it refuses (proposals/done/procedural_schematics.md, "The tests and the
fixture block"; proposals/done/schematic_format.md, "The build")."""

from __future__ import annotations

import ast
import keyword
import re
import tempfile
import unittest
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare.descriptor_set import FILE_SET
from ledare.runfiles import own_path
from ledare.schematic.procedural import generated_module
from ledare.schematic.procedural.generated_module import (
    ModuleError,
    module_text,
    python_class,
)

_DESCRIPTORS = own_path("ledare/schematic/procedural/procedural_test_descriptors.binpb")
_SCRIPT_BZL = own_path("ledare/schematic/procedural/script.bzl")
_HOST = own_path("ledare/schematic/procedural/script_declarations")
_SCHI_DECLARATIONS = own_path("ledare/schematic/format/schi_declarations")
_FINISH = own_path("ledare/schematic/procedural/script_circuit")

# A script's text, with what its repr must escape: quotes, a backslash, a
# line break and a character beyond ASCII.
_TEXT = '"""A script\'s docstring, 1 µm."""\n\nports([inp("a\\\\b")])\n'


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _descriptors() -> bytes:
    return _runfile(_DESCRIPTORS).read_bytes()


def _module(**given: Any) -> str:
    arguments: dict[str, Any] = {
        "script": "blocks/cdac/cdac.schi.star",
        "text": _TEXT,
        "parameters": ("blocks.cdac.cdac_pb2", "CdacParameters"),
        "children": {},
        "host": _HOST,
        "finish": _FINISH,
    }
    arguments.update(given)
    return module_text(**arguments)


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
            ModuleError,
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
            ModuleError,
            "blocks.x.Outer.Middle.Inner is a message that blocks.x.Outer.Middle holds",
        ):
            python_class(data, "blocks.x.Outer.Middle.Inner")
        with self.assertRaisesRegex(ModuleError, "that blocks.x.Outer holds"):
            python_class(data, "blocks.x.Outer.Middle")


class ModuleTextTest(unittest.TestCase):
    def test_a_leafs_module(self) -> None:
        self.assertEqual(
            '"""The schematic blocks/cdac/cdac.schi.star, a script, as a generator, for\n'
            "the Python that imports one: the layout, bench and tests of each block\n"
            "that names it. ledare/schematic/procedural/generated_module.py writes it\n"
            'in the build: edit the script."""\n'
            "\n"
            "from blocks.cdac.cdac_pb2 import CdacParameters\n"
            "from ledare.schematic.procedural.script import ScriptGenerator\n"
            "\n"
            "cdac: ScriptGenerator[CdacParameters] = ScriptGenerator(\n"
            '    "cdac",\n'
            "    CdacParameters,\n"
            '    module="blocks.cdac.cdac",\n'
            '    script="blocks/cdac/cdac.schi.star",\n'
            f"    text={_TEXT!r},\n"
            "    children={},\n"
            f'    host="{_HOST}",\n'
            f'    finish="{_FINISH}",\n'
            ")\n",
            _module(),
        )

    def test_a_drawn_schematics_module(self) -> None:
        """A `.schi` file's is a script's, with its front end's program."""
        text = _module(
            script="blocks/ota/ota.schi",
            parameters=("blocks.ota.ota_pb2", "OtaParameters"),
            host=_SCHI_DECLARATIONS,
        )
        self.assertTrue(
            text.startswith(
                '"""The schematic blocks/ota/ota.schi, a drawn schematic, as a generator,\n'
                "for the Python that imports one: the layout, bench and tests of each block\n"
                "that names it. ledare/schematic/procedural/generated_module.py writes it\n"
                'in the build: edit the file."""\n'
            ),
            text,
        )
        self.assertIn(
            "ota: ScriptGenerator[OtaParameters] = ScriptGenerator(\n"
            '    "ota",\n'
            "    OtaParameters,\n"
            '    module="blocks.ota.ota",\n'
            '    script="blocks/ota/ota.schi",\n',
            text,
        )
        self.assertIn(f'    host="{_SCHI_DECLARATIONS}",\n', text)
        compile(text, "ota.py", "exec")

    def test_the_text_is_the_scripts_whole(self) -> None:
        tree = ast.parse(_module())
        assigned = tree.body[-1]
        assert isinstance(assigned, ast.AnnAssign)
        assert isinstance(assigned.value, ast.Call)
        text = {keyword.arg: keyword.value for keyword in assigned.value.keywords}[
            "text"
        ]
        self.assertEqual(_TEXT, ast.literal_eval(text))

    def test_a_parents_module_imports_its_childrens_generators(self) -> None:
        text = _module(
            script="blocks/dac_comparator/dac_comparator.schi.star",
            parameters=(
                "blocks.dac_comparator.dac_comparator_pb2",
                "DacComparatorParameters",
            ),
            children={
                "dac": "blocks.cdac.cdac:cdac",
                "comparator": "blocks.strongarm.strongarm:strongarm",
            },
        )
        self.assertIn(
            "from blocks.dac_comparator.dac_comparator_pb2 import "
            "DacComparatorParameters\n"
            "from blocks.strongarm.strongarm import strongarm as _comparator\n"
            "from blocks.cdac.cdac import cdac as _dac\n"
            "from ledare.schematic.procedural.script import ScriptGenerator\n",
            text,
        )
        self.assertIn(
            "dac_comparator: ScriptGenerator[DacComparatorParameters] = "
            "ScriptGenerator(\n"
            '    "dac_comparator",\n',
            text,
        )
        self.assertIn('    module="blocks.dac_comparator.dac_comparator",\n', text)
        self.assertIn('    children={"comparator": _comparator, "dac": _dac},\n', text)
        compile(text, "dac_comparator.py", "exec")

    def test_a_script_whose_name_is_no_modules_is_refused(self) -> None:
        for script in (
            "blocks/x/3a.schi.star",
            "blocks/x/c-dac.schi.star",
            "blocks/x/3a.schi",
            "blocks/x/x.py",
            "blocks/x/x.stk",
            # A script's name says its dialect: a bare `.star`, or a
            # procedural layout's.
            "blocks/x/x.star",
            "blocks/x/x.stk.star",
        ):
            with (
                self.subTest(script=script),
                self.assertRaisesRegex(
                    ModuleError, "is no schematic file whose name names a module"
                ),
            ):
                _module(script=script)

    def test_a_keyword_names_no_module(self) -> None:
        for stem in ("class", "None", "await", "import", "lambda"):
            with (
                self.subTest(stem=stem),
                self.assertRaisesRegex(ModuleError, f"{stem} is a keyword of Python's"),
            ):
                _module(script=f"blocks/x/{stem}.schi.star")

    def test_a_soft_keyword_names_a_module(self) -> None:
        for stem in ("match", "case", "type"):
            with self.subTest(stem=stem):
                text = _module(script=f"blocks/x/{stem}.schi.star")
                compile(text, f"{stem}.py", "exec")
                compile(f"from blocks.x.{stem} import {stem}", "importer.py", "exec")

    def test_a_name_that_the_module_imports_is_refused(self) -> None:
        for stem in ("ScriptGenerator", "CdacParameters"):
            with (
                self.subTest(stem=stem),
                self.assertRaisesRegex(
                    ModuleError, f"{stem} is a name that the module imports"
                ),
            ):
                _module(script=f"blocks/cdac/{stem}.schi.star")

    def test_the_builds_keywords_are_pythons(self) -> None:
        """script.bzl refuses a script named as a keyword when the BUILD
        file loads, from a list of its own, which is Python's."""
        text = _runfile(_SCRIPT_BZL).read_text(encoding="utf-8")
        found = re.search(r"^_PYTHON_KEYWORDS = (\[.*?\])$", text, re.M | re.S)
        assert found is not None, "script.bzl has no _PYTHON_KEYWORDS"
        self.assertEqual(keyword.kwlist, ast.literal_eval(found.group(1)))

    def test_a_childs_generator_is_module_and_function(self) -> None:
        with self.assertRaisesRegex(ModuleError, "not module:function"):
            _module(children={"dac": "blocks.cdac.cdac"})


class MainTest(unittest.TestCase):
    def test_it_writes_the_module(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            script = directory / "procedural.schi.star"
            script.write_text(_TEXT, encoding="utf-8")
            descriptors = directory / "descriptors.binpb"
            descriptors.write_bytes(_descriptors())
            output = directory / "procedural.py"
            code = generated_module.main(
                [
                    f"--script={script}",
                    "--name=ledare/schematic/procedural/procedural.schi.star",
                    f"--descriptors={descriptors}",
                    "--message=ledare.procedural_test.ProceduralTestParameters",
                    "--child=right=x.right:right",
                    "--child=left=x.left:left",
                    f"--host={_HOST}",
                    f"--finish={_FINISH}",
                    f"--output={output}",
                ]
            )
            self.assertEqual(0, code)
            self.assertEqual(
                module_text(
                    script="ledare/schematic/procedural/procedural.schi.star",
                    text=_TEXT,
                    parameters=(
                        "ledare.schematic.procedural.procedural_test_pb2",
                        "ProceduralTestParameters",
                    ),
                    children={"left": "x.left:left", "right": "x.right:right"},
                    host=_HOST,
                    finish=_FINISH,
                ),
                output.read_text(encoding="utf-8"),
            )

    def test_it_fails_on_a_message_that_the_set_lacks(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            script = directory / "procedural.schi.star"
            script.write_text(_TEXT, encoding="utf-8")
            descriptors = directory / "descriptors.binpb"
            descriptors.write_bytes(_descriptors())
            output = directory / "procedural.py"
            code = generated_module.main(
                [
                    f"--script={script}",
                    "--name=ledare/schematic/procedural/procedural.schi.star",
                    f"--descriptors={descriptors}",
                    "--message=ledare.procedural_test.Missing",
                    f"--host={_HOST}",
                    f"--finish={_FINISH}",
                    f"--output={output}",
                ]
            )
            self.assertEqual(1, code)
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
