"""Tests for reading and checking a block's requirement files."""

from __future__ import annotations

import re
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ic.ledare import requirements
from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.requirements_test_pb2 import Requirements
from ic.ledare.spec.spec import Spec


class _RequiringSpec(Spec[NoParameters, Requirements]):
    pass


class _NoRequirementsSpec(Spec[NoParameters, NoRequirements]):
    pass


_TEXT = """
# The load that the tests drive.
load { farads: 10e-15 }
max_area { square_meters: 24.4e-12 }
"""


class ParseTest(unittest.TestCase):
    def test_values_are_the_files(self) -> None:
        read = requirements.parse(_TEXT, _RequiringSpec, "x")
        assert isinstance(read, Requirements)
        # Exactly the numbers written, as a constant in Python has them.
        self.assertEqual(read.load.farads, 10e-15)
        self.assertEqual(read.max_area.square_meters, 24.4e-12)
        self.assertEqual(read.factor, 2)

    def test_unknown_field_names_the_source(self) -> None:
        with self.assertRaisesRegex(
            requirements.RequirementError, r"//a:b on sky130A: .*\blod\b"
        ):
            requirements.parse(
                "lod { farads: 1e-15 }", _RequiringSpec, "//a:b on sky130A"
            )

    def test_missing_required_field(self) -> None:
        with self.assertRaisesRegex(
            requirements.RequirementError, "x: required fields .* not set: max_area$"
        ):
            requirements.parse("load { farads: 1e-15 }", _RequiringSpec, "x")

    def test_a_unit_without_its_value(self) -> None:
        # `load {}` would read as 0 F, and `min_phase_margin {}` as a limit
        # of 0 degrees, which every phase margin passes.
        for text, path in (
            ("load {} max_area { square_meters: 1e-12 }", "load"),
            (_TEXT + "stage { max_delay {} }", "stage.max_delay"),
            (_TEXT + "levels { volts: 1 } levels {}", "levels[1]"),
        ):
            with self.subTest(path):
                with self.assertRaisesRegex(
                    requirements.RequirementError,
                    f"x: units without a value: {re.escape(path)}$",
                ):
                    requirements.parse(text, _RequiringSpec, "x")

    def test_a_value_of_zero_is_a_value(self) -> None:
        read = requirements.parse(
            _TEXT + "stage { max_delay { seconds: 0 } }", _RequiringSpec, "x"
        )
        assert isinstance(read, Requirements)
        self.assertTrue(read.stage.max_delay.HasField("seconds"))

    def test_no_requirements(self) -> None:
        self.assertEqual(
            requirements.parse("", _NoRequirementsSpec, "x"), NoRequirements()
        )
        with self.assertRaisesRegex(requirements.RequirementError, "load"):
            requirements.parse(_TEXT, _NoRequirementsSpec, "x")


class ReadTest(unittest.TestCase):
    def test_without_a_file(self) -> None:
        self.assertEqual(
            requirements.read(_NoRequirementsSpec, None, "x"), NoRequirements()
        )
        with self.assertRaisesRegex(
            requirements.RequirementError,
            "x, which has no requirement file: required fields are not set: "
            "load, max_area$",
        ):
            requirements.read(_RequiringSpec, None, "x")

    def test_from_a_file(self) -> None:
        path = Path(tempfile.mkdtemp(), "sky130A.textproto")
        path.write_text(_TEXT)
        self.assertEqual(
            requirements.read(_RequiringSpec, path, "x"),
            requirements.parse(_TEXT, _RequiringSpec, "x"),
        )


class WriteTest(unittest.TestCase):
    def test_reads_back_as_written(self) -> None:
        read = requirements.parse(_TEXT, _RequiringSpec, "x")
        text = requirements.write(read, "requirements/sky130A.textproto", "//a:b")
        self.assertTrue(
            text.startswith(
                "# proto-file: ic/ledare/requirements_test.proto\n"
                "# proto-message: ledare.requirements_test.Requirements\n"
            )
        )
        self.assertIn("requirements/sky130A.textproto", text)
        self.assertEqual(text_format.Parse(text, Requirements()), read)

    def test_main_fails_on_a_misspelled_field(self) -> None:
        directory = Path(tempfile.mkdtemp())
        (directory / "in.textproto").write_text("lod { farads: 1e-15 }")
        code = requirements.main(
            [
                f"--spec={__name__}:_RequiringSpec",
                f"--file={directory / 'in.textproto'}",
                "--source=//a:b on sky130A",
                f"--out={directory / 'out.textproto'}",
            ]
        )
        self.assertEqual(code, 1)
        self.assertFalse((directory / "out.textproto").exists())

    def test_main_without_a_file(self) -> None:
        """A block without requirement files: its spec must need none."""
        directory = Path(tempfile.mkdtemp())
        for spec_class, code in (("_NoRequirementsSpec", 0), ("_RequiringSpec", 1)):
            out = directory / f"{spec_class}.textproto"
            with self.subTest(spec_class):
                self.assertEqual(
                    requirements.main(
                        [
                            f"--spec={__name__}:{spec_class}",
                            "--source=//a:b on sky130A",
                            f"--out={out}",
                        ]
                    ),
                    code,
                )
                self.assertEqual(out.exists(), code == 0)
        text = (directory / "_NoRequirementsSpec.textproto").read_text()
        self.assertIn("which has no requirement file", text)
        self.assertEqual(text_format.Parse(text, NoRequirements()), NoRequirements())


if __name__ == "__main__":
    unittest.main()
