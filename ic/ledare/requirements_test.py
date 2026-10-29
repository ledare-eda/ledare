"""Tests for reading and checking a block's requirement files."""

from __future__ import annotations

import json
import re
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ic.ledare import requirements
from ic.ledare.parameters_pb2 import Electromigration, NoParameters, NoRequirements
from ic.ledare.requirements_test_pb2 import (
    Bare,
    Lifetime,
    Nested,
    Requirements,
    Twice,
)
from ic.ledare.spec.spec import Spec


class _RequiringSpec(
    Spec[NoParameters, Requirements],
    no_operating_point="a fixture of requirements, which simulates nothing",
    no_activity="a fixture of requirements, which simulates nothing",
):
    pass


class _NoRequirementsSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of requirements, which simulates nothing",
    no_activity="a fixture of requirements, which simulates nothing",
):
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

    def test_a_number_outside_its_range(self) -> None:
        with self.assertRaisesRegex(
            requirements.RequirementError,
            re.escape("x: factor is 0.5, but must be at least 1"),
        ):
            requirements.parse(_TEXT + "factor: 0.5", _RequiringSpec, "x")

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


class ValuesTest(unittest.TestCase):
    """ledare_block's `requirements`, merged over the file's."""

    def test_values_merge_over_the_files(self) -> None:
        read = requirements.parse(
            _TEXT, _RequiringSpec, "x", {"load": {"farads": 100e-15}, "factor": 3}
        )
        assert isinstance(read, Requirements)
        self.assertEqual(read.load.farads, 100e-15)
        self.assertEqual(read.factor, 3)
        # What they leave alone is the file's.
        self.assertEqual(read.max_area.square_meters, 24.4e-12)

    def test_values_without_a_file(self) -> None:
        values = {"load": {"farads": 1e-15}, "max_area": {"square_meters": 1e-12}}
        read = requirements.read(_RequiringSpec, None, "x", values)
        assert isinstance(read, Requirements)
        self.assertEqual(read.load.farads, 1e-15)

    def test_a_misspelled_field_names_the_source_and_its_path(self) -> None:
        with self.assertRaisesRegex(
            requirements.RequirementError,
            r"^//a:b on sky130A, requirements: stage\.max_dleay: ",
        ):
            requirements.read(
                _RequiringSpec, None, "//a:b on sky130A", {"stage": {"max_dleay": {}}}
            )

    def test_a_value_outside_its_range(self) -> None:
        with self.assertRaisesRegex(
            requirements.RequirementError,
            re.escape("x: factor is 0.5, but must be at least 1"),
        ):
            requirements.parse(_TEXT, _RequiringSpec, "x", {"factor": 0.5})

    def test_a_unit_without_its_value(self) -> None:
        # Over a file, `{"load": {}}` keeps its value, as a dict is merged.
        read = requirements.parse(_TEXT, _RequiringSpec, "x", {"load": {}})
        assert isinstance(read, Requirements)
        self.assertEqual(read.load.farads, 10e-15)
        with self.assertRaisesRegex(
            requirements.RequirementError,
            "x, which has no requirement file: units without a value: load$",
        ):
            requirements.read(
                _RequiringSpec,
                None,
                "x",
                {"load": {}, "max_area": {"square_meters": 1e-12}},
            )


class VariantTest(unittest.TestCase):
    """A variant's requirements: its block's, then its file, then its
    values, any of which it may change, tighter or looser."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.base = self.directory / "base.textproto"
        self.base.write_text(_TEXT + "levels { volts: 1 } levels { volts: 2 }")
        self.file = self.directory / "variant.textproto"
        self.out = self.directory / "out.textproto"

    def run_main(self, values: object | None, text: str | None) -> str:
        if text is not None:
            self.file.write_text(text)
        code = requirements.main(
            [
                f"--spec={__name__}:_RequiringSpec",
                "--source=//b:v on sky130A",
                f"--out={self.out}",
                "--variant-of=//a:block",
                f"--base={self.base}",
            ]
            + ([f"--file={self.file}"] if text is not None else [])
            + ([f"--values={json.dumps(values)}"] if values is not None else [])
        )
        self.assertEqual(code, 0)
        return self.out.read_text()

    def test_the_blocks_then_the_file_then_the_values(self) -> None:
        text = self.run_main(
            {"load": {"farads": 30e-15}},
            "load { farads: 20e-15 } factor: 4 levels { volts: 3 }",
        )
        read = text_format.Parse(text, Requirements())
        # The values' load over the file's, the file's factor and levels
        # (in place of the block's, as a sweep's variant replaces them), and
        # the block's area, which neither sets.
        self.assertEqual(read.load.farads, 30e-15)
        self.assertEqual(read.factor, 4)
        self.assertEqual([level.volts for level in read.levels], [3])
        self.assertEqual(read.max_area.square_meters, 24.4e-12)
        self.assertIn(
            "#\n# The requirements of //b:v on sky130A, a variant of //a:block:\n"
            f"# its block's requirements there, with {self.file} merged over "
            'them,\n# and these values over that:\n#   {"load": {"farads": 3e-14}}\n\n',
            text,
        )

    def test_the_blocks_alone(self) -> None:
        text = self.run_main(None, None)
        self.assertEqual(
            text_format.Parse(text, Requirements()),
            requirements.parse(self.base.read_text(), _RequiringSpec, "x"),
        )
        self.assertIn(
            "# The requirements of //b:v on sky130A, a variant of //a:block:\n"
            "# its block's requirements there\n\n",
            text,
        )

    def test_the_result_is_checked(self) -> None:
        # An empty message merges, and keeps the block's value, in a file
        # as in a dict; but a unit that the block doesn't state needs one.
        self.file.write_text("max_area {}")
        read = requirements.read(
            _RequiringSpec, self.file, "x", {"load": {}}, self.base
        )
        assert isinstance(read, Requirements)
        self.assertEqual(read.max_area.square_meters, 24.4e-12)
        self.assertEqual(read.load.farads, 10e-15)
        self.file.write_text("stage { max_delay {} }")
        with self.assertRaisesRegex(
            requirements.RequirementError,
            "^x \\(.*\\): units without a value: stage.max_delay$",
        ):
            requirements.read(_RequiringSpec, self.file, "x", None, self.base)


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

    def test_main_merges_values_over_the_file(self) -> None:
        directory = Path(tempfile.mkdtemp())
        (directory / "in.textproto").write_text(_TEXT)
        out = directory / "out.textproto"
        values = {"load": {"farads": 1e-13}}
        code = requirements.main(
            [
                f"--spec={__name__}:_RequiringSpec",
                f"--file={directory / 'in.textproto'}",
                f"--values={json.dumps(values)}",
                "--source=//a:b on sky130A",
                f"--out={out}",
            ]
        )
        self.assertEqual(code, 0)
        text = out.read_text()
        self.assertIn(
            "(ledare_block's `requirements_files`), with ledare_block's\n"
            "# `requirements` merged over it:\n"
            '#   {"load": {"farads": 1e-13}}\n\n',
            text,
        )
        self.assertEqual(text_format.Parse(text, Requirements()).load.farads, 1e-13)

    def test_main_with_values_and_no_file(self) -> None:
        directory = Path(tempfile.mkdtemp())
        out = directory / "out.textproto"
        values = {"load": {"farads": 1e-13}, "max_area": {"square_meters": 1e-12}}
        code = requirements.main(
            [
                f"--spec={__name__}:_RequiringSpec",
                f"--values={json.dumps(values)}",
                "--source=//a:b on sky130A",
                f"--out={out}",
            ]
        )
        self.assertEqual(code, 0)
        text = out.read_text()
        self.assertIn(
            "# The requirements of //a:b on sky130A, which has no requirement file\n"
            "# (ledare_block's `requirements_files`), and its values are\n"
            "# ledare_block's `requirements`:\n"
            '#   {"load": {"farads": 1e-13}, "max_area": {"square_meters": 1e-12}}\n\n',
            text,
        )
        read = text_format.Parse(text, Requirements())
        self.assertEqual(read.max_area.square_meters, 1e-12)
        # Without the values that the message requires, it fails.
        self.assertEqual(
            requirements.main(
                [
                    f"--spec={__name__}:_RequiringSpec",
                    '--values={"load": {"farads": 1e-13}}',
                    "--source=//a:b on sky130A",
                    f"--out={directory / 'missing.textproto'}",
                ]
            ),
            1,
        )

    def test_without_values_the_file_is_as_before(self) -> None:
        # Blocks without `requirements` keep the bytes of their files.
        read = requirements.parse(_TEXT, _RequiringSpec, "x")
        self.assertEqual(
            requirements.write(read, "requirements/sky130A.textproto", "//a:b"),
            "# proto-file: ic/ledare/requirements_test.proto\n"
            "# proto-message: ledare.requirements_test.Requirements\n"
            "#\n"
            "# The requirements of //a:b, checked from\n"
            "# requirements/sky130A.textproto, whose comments say what each value is\n"
            "# (ledare_block's `requirements_files`).\n\n"
            + text_format.MessageToString(read),
        )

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


def _lifetime(
    celsius: float | None = 125, scales: tuple[float, ...] = (0.9, 1.0, 1.1)
) -> Electromigration:
    """A use's lifetime: its junction temperature, if any, and supplies."""
    found = Electromigration(supply_scales=scales)
    if celsius is not None:
        found.temperature.celsius = celsius
    return found


class LifetimeTest(unittest.TestCase):
    """A use's lifetime, found by its type."""

    def test_found_by_its_type(self) -> None:
        stated = Lifetime(lifetime=_lifetime(), load=1)
        self.assertEqual(
            requirements.lifetime(stated, "//t:t", "gf180mcuD"), _lifetime()
        )

    def test_what_a_use_leaves_out(self) -> None:
        cases = [
            (Bare(load=1), "have no field of type ledare.Electromigration"),
            (Nested(inner=Lifetime(lifetime=_lifetime())), "have no field of type"),
            (
                Twice(hot=_lifetime(), cold=_lifetime()),
                "have 2 fields of type ledare.Electromigration, hot, cold",
            ),
            (Lifetime(load=1), "don't set lifetime"),
            (
                Lifetime(lifetime=_lifetime(celsius=None)),
                "lifetime states no temperature",
            ),
            (
                Lifetime(lifetime=_lifetime(scales=())),
                "lifetime states no supply_scales",
            ),
            (
                Lifetime(lifetime=_lifetime(scales=(1.0, 0.9, 1.0))),
                "lifetime.supply_scales states 1 twice: each supply once",
            ),
            (
                Lifetime(lifetime=_lifetime(scales=(0.9, 0.0))),
                "lifetime.supply_scales states 0, which is no supply",
            ),
            (
                Lifetime(lifetime=_lifetime(scales=(-1.1,))),
                "lifetime.supply_scales states -1.1, which is no supply",
            ),
        ]
        for stated, error in cases:
            with self.subTest(error=error):
                with self.assertRaisesRegex(
                    requirements.RequirementError, f"//t:t on gf180mcuD: .*{error}"
                ):
                    requirements.lifetime(stated, "//t:t", "gf180mcuD")
        # A stated 0 C is a temperature.
        requirements.lifetime(
            Lifetime(lifetime=_lifetime(celsius=0)), "//t:t", "gf180mcuD"
        )


if __name__ == "__main__":
    unittest.main()
