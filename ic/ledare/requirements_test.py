"""Tests for reading and checking a block's requirement files."""

from __future__ import annotations

import contextlib
import io
import json
import re
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message

from ic.ledare import requirements
from ic.ledare.parameters_pb2 import Lifetime, NoParameters, NoRequirements
from ic.ledare.quantity import quantity
from ic.ledare.quantity.quantity import Quantity
from ic.ledare.requirements_test_pb2 import (
    Bare,
    Nested,
    Requirements,
    Twice,
    Use,
)
from ic.ledare.spec.spec import Spec


class _RequiringSpec(
    Spec[NoParameters, Requirements],
    no_operating_point="a fixture of requirements, which simulates nothing",
    no_activity="a fixture of requirements, which simulates nothing",
):
    pass


class _UseSpec(
    Spec[NoParameters, Use],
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
load { value: 10e-15 unit: "F" }
max_area { value: 24.4e-12 unit: "m^2" }
"""


def _farads(read: Message) -> float:
    assert isinstance(read, Requirements)
    return quantity.value_in(read.load, "F")


class ParseTest(unittest.TestCase):
    def test_values_are_the_files(self) -> None:
        read = requirements.parse(_TEXT, _RequiringSpec, "x")
        assert isinstance(read, Requirements)
        # Exactly the numbers written, as a constant in Python has them.
        self.assertEqual(quantity.value_in(read.load, "F"), 10e-15)
        self.assertEqual(quantity.value_in(read.max_area, "m^2"), 24.4e-12)
        self.assertEqual(read.factor, 2)

    def test_a_quantity_in_another_unit_of_its_dimension(self) -> None:
        # A level of volts too, which a field of volts takes.
        read = requirements.parse(
            'load { value: 10 unit: "fF" } max_area { value: 24.4 unit: "um^2" } '
            'levels { value: 0 unit: "dBV" }',
            _RequiringSpec,
            "x",
        )
        assert isinstance(read, Requirements)
        self.assertEqual(read.load.unit, "fF")
        self.assertEqual(quantity.value_in(read.load, "F"), 10e-15)
        self.assertEqual(quantity.value_in(read.max_area, "m^2"), 24.4e-12)
        self.assertEqual(quantity.value_in(read.levels[0], "V"), 1)

    def test_unknown_field_names_the_source(self) -> None:
        with self.assertRaisesRegex(
            requirements.RequirementError, r"//a:b on sky130A: .*\blod\b"
        ):
            requirements.parse(
                'lod { value: 1e-15 unit: "F" }', _RequiringSpec, "//a:b on sky130A"
            )

    def test_missing_required_field(self) -> None:
        with self.assertRaisesRegex(
            requirements.RequirementError, "x: required fields .* not set: max_area$"
        ):
            requirements.parse('load { value: 1e-15 unit: "F" }', _RequiringSpec, "x")

    def test_a_number_outside_its_range(self) -> None:
        with self.assertRaisesRegex(
            requirements.RequirementError,
            re.escape("x: factor is 0.5, but must be at least 1"),
        ):
            requirements.parse(_TEXT + "factor: 0.5", _RequiringSpec, "x")

    def test_a_quantity_without_its_value_or_its_unit(self) -> None:
        # A required quantity's `{}` is set, as the required fields read
        # it, but a quantity without its value and its unit; 0 would pass or
        # fail a limit without a word.
        area = 'max_area { value: 1e-12 unit: "m^2" }'
        for text, error in (
            ("load {} " + area, "load is a quantity without its value and its unit"),
            (
                _TEXT + "stage { max_delay { value: 1e-9 } }",
                "stage.max_delay is a quantity without its unit",
            ),
            (
                _TEXT + 'levels { value: 1 unit: "V" } levels { unit: "V" }',
                "levels[1] is a quantity without its value",
            ),
        ):
            with self.subTest(error):
                with self.assertRaisesRegex(
                    requirements.RequirementError, f"^x: {re.escape(error)}$"
                ):
                    requirements.parse(text, _RequiringSpec, "x")

    def test_a_quantity_of_another_dimension(self) -> None:
        # A load in volts, a delay in hertz and a level in amperes.
        for text, path in (
            ('load { value: 1 unit: "V" } max_area { value: 1 unit: "um^2" }', "load"),
            (_TEXT + 'stage { max_delay { value: 1 unit: "Hz" } }', "stage.max_delay"),
            (
                _TEXT + 'levels { value: 1 unit: "mV" } levels { value: 1 unit: "A" }',
                "levels[1]",
            ),
        ):
            with self.subTest(path):
                with self.assertRaisesRegex(
                    requirements.RequirementError, f"^x: {re.escape(path)}: "
                ):
                    requirements.parse(text, _RequiringSpec, "x")

    def test_a_unit_message_without_its_value(self) -> None:
        # `swing {}` would read as 0 V, as `min_phase_margin {}` as a limit
        # of 0 degrees, which every phase margin passes.
        for text, path in (
            (_TEXT + "stage { swing {} }", "stage.swing"),
            (_TEXT + "swings { volts: 1 } swings {}", "swings[1]"),
        ):
            with self.subTest(path):
                with self.assertRaisesRegex(
                    requirements.RequirementError,
                    f"x: units without a value: {re.escape(path)}$",
                ):
                    requirements.parse(text, _RequiringSpec, "x")

    def test_a_value_of_zero_is_a_value(self) -> None:
        read = requirements.parse(
            _TEXT + 'stage { max_delay { value: 0 unit: "s" } swing { volts: 0 } }',
            _RequiringSpec,
            "x",
        )
        assert isinstance(read, Requirements)
        self.assertTrue(read.stage.max_delay.HasField("value"))
        self.assertEqual(quantity.value_in(read.stage.max_delay, "ns"), 0)
        self.assertTrue(read.stage.swing.HasField("volts"))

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
            _TEXT,
            _RequiringSpec,
            "x",
            {"load": {"value": 100, "unit": "fF"}, "factor": 3},
        )
        assert isinstance(read, Requirements)
        self.assertEqual(_farads(read), 100e-15)
        self.assertEqual(read.factor, 3)
        # What they leave alone is the file's.
        self.assertEqual(quantity.value_in(read.max_area, "m^2"), 24.4e-12)

    def test_values_without_a_file(self) -> None:
        values = {
            "load": {"value": 1e-15, "unit": "F"},
            "max_area": {"value": 1e-12, "unit": "m^2"},
        }
        read = requirements.read(_RequiringSpec, None, "x", values)
        self.assertEqual(_farads(read), 1e-15)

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

    def test_a_quantity_merges_whole(self) -> None:
        # Over a file's 10 fF, `{"value": 100}` isn't 100 fF, nor `{}` the
        # file's: a dict states a quantity's value with its unit.
        for values, error in (
            ({"load": {}}, "load is overridden without its value and its unit"),
            ({"load": {"value": 100}}, "load is overridden without its unit"),
            (
                {"stage": {"max_delay": {"unit": "ns"}}},
                "stage.max_delay is overridden without its value",
            ),
            ({"levels": [{"value": 1, "unit": "A"}]}, "levels[0]: "),
            ({"load": {"value": "1", "unit": "F"}}, "load.value: a number"),
        ):
            with self.subTest(error):
                with self.assertRaisesRegex(
                    requirements.RequirementError,
                    f"^//a:b on sky130A, requirements: .*{re.escape(error)}",
                ):
                    requirements.read(_RequiringSpec, None, "//a:b on sky130A", values)

    def test_main_refuses_a_quantity_without_its_unit(self) -> None:
        # The build's action, which writes nothing.
        directory = Path(tempfile.mkdtemp())
        (directory / "in.txtpb").write_text(_TEXT)
        out = directory / "out.txtpb"
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            code = requirements.main(
                [
                    f"--spec={__name__}:_RequiringSpec",
                    f"--file={directory / 'in.txtpb'}",
                    '--values={"load": {"value": 100}}',
                    "--source=//a:b on sky130A",
                    f"--out={out}",
                ]
            )
        self.assertEqual(code, 1)
        self.assertFalse(out.exists())
        self.assertIn(
            "//a:b on sky130A, requirements: load is overridden without its unit",
            stderr.getvalue(),
        )


class VariantTest(unittest.TestCase):
    """A variant's requirements: its block's, then its file, then its
    values, any of which it may change, tighter or looser."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.base = self.directory / "base.txtpb"
        self.base.write_text(
            _TEXT + 'levels { value: 1 unit: "V" } levels { value: 2 unit: "V" }'
        )
        self.file = self.directory / "variant.txtpb"
        self.out = self.directory / "out.txtpb"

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
            {"load": {"value": 30e-15, "unit": "F"}},
            'load { value: 20 unit: "fF" } factor: 4 levels { value: 3 unit: "V" }',
        )
        read = text_format.Parse(text, Requirements())
        # The values' load over the file's, the file's factor and levels
        # (in place of the block's, as a sweep's variant replaces them), and
        # the block's area, which neither sets.
        self.assertEqual(read.load, Quantity(value=30e-15, unit="F"))
        self.assertEqual(read.factor, 4)
        self.assertEqual([quantity.value_in(v, "V") for v in read.levels], [3])
        self.assertEqual(quantity.value_in(read.max_area, "m^2"), 24.4e-12)
        self.assertIn(
            "#\n# The requirements of //b:v on sky130A, a variant of //a:block:\n"
            f"# its block's requirements there, with {self.file} merged over "
            "them,\n# and these values over that:\n"
            '#   {"load": {"value": 3e-14, "unit": "F"}}\n\n',
            text,
        )

    def test_a_quantity_replaces_the_blocks_whole(self) -> None:
        # The file's load in fF over the block's in F: its unit too.
        text = self.run_main(None, 'load { value: 20 unit: "fF" }')
        read = text_format.Parse(text, Requirements())
        self.assertEqual(read.load, Quantity(value=20, unit="fF"))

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
        # A unit message that the block doesn't state needs its value.
        self.file.write_text("stage { swing {} }")
        with self.assertRaisesRegex(
            requirements.RequirementError,
            "^x \\(.*\\): units without a value: stage.swing$",
        ):
            requirements.read(_RequiringSpec, self.file, "x", None, self.base)

    def test_a_quantity_merges_whole(self) -> None:
        # An empty message merges and keeps the block's, but a quantity is
        # set whole: neither the file nor the values may leave out a half,
        # nor state another dimension.
        for text, values, error in (
            (
                "max_area {}",
                None,
                "x (*): max_area is overridden without its value and its unit",
            ),
            (
                "max_area { value: 30e-12 }",
                None,
                "x (*): max_area is overridden without its unit",
            ),
            (
                'stage { max_delay { unit: "s" } }',
                None,
                "x (*): stage.max_delay is overridden without its value",
            ),
            ('load { value: 1 unit: "pA" }', None, "x (*): load: "),
            (
                "",
                {"load": {}},
                "x, requirements: load is overridden without its value and its unit",
            ),
        ):
            with self.subTest(error):
                self.file.write_text(text)
                pattern = "^" + re.escape(error).replace(re.escape("*"), ".*")
                with self.assertRaisesRegex(requirements.RequirementError, pattern):
                    requirements.read(_RequiringSpec, self.file, "x", values, self.base)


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
        path = Path(tempfile.mkdtemp(), "sky130A.txtpb")
        path.write_text(_TEXT)
        self.assertEqual(
            requirements.read(_RequiringSpec, path, "x"),
            requirements.parse(_TEXT, _RequiringSpec, "x"),
        )


class WriteTest(unittest.TestCase):
    def test_reads_back_as_written(self) -> None:
        read = requirements.parse(_TEXT, _RequiringSpec, "x")
        text = requirements.write(read, "requirements/sky130A.txtpb", "//a:b")
        self.assertTrue(
            text.startswith(
                "# proto-file: ic/ledare/requirements_test.proto\n"
                "# proto-message: ledare.requirements_test.Requirements\n"
            )
        )
        self.assertIn("requirements/sky130A.txtpb", text)
        self.assertEqual(text_format.Parse(text, Requirements()), read)

    def test_main_fails_on_a_misspelled_field(self) -> None:
        directory = Path(tempfile.mkdtemp())
        (directory / "in.txtpb").write_text('lod { value: 1e-15 unit: "F" }')
        code = requirements.main(
            [
                f"--spec={__name__}:_RequiringSpec",
                f"--file={directory / 'in.txtpb'}",
                "--source=//a:b on sky130A",
                f"--out={directory / 'out.txtpb'}",
            ]
        )
        self.assertEqual(code, 1)
        self.assertFalse((directory / "out.txtpb").exists())

    def test_main_merges_values_over_the_file(self) -> None:
        directory = Path(tempfile.mkdtemp())
        (directory / "in.txtpb").write_text(_TEXT)
        out = directory / "out.txtpb"
        values = {"load": {"value": 1e-13, "unit": "F"}}
        code = requirements.main(
            [
                f"--spec={__name__}:_RequiringSpec",
                f"--file={directory / 'in.txtpb'}",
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
            '#   {"load": {"value": 1e-13, "unit": "F"}}\n\n',
            text,
        )
        self.assertEqual(_farads(text_format.Parse(text, Requirements())), 1e-13)

    def test_main_with_values_and_no_file(self) -> None:
        directory = Path(tempfile.mkdtemp())
        out = directory / "out.txtpb"
        values = {
            "load": {"value": 1e-13, "unit": "F"},
            "max_area": {"value": 1e-12, "unit": "m^2"},
        }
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
            '#   {"load": {"value": 1e-13, "unit": "F"}, "max_area": {"value": 1e-12, '
            '"unit": "m^2"}}\n\n',
            text,
        )
        read = text_format.Parse(text, Requirements())
        self.assertEqual(quantity.value_in(read.max_area, "m^2"), 1e-12)
        # Without the values that the message requires, it fails.
        self.assertEqual(
            requirements.main(
                [
                    f"--spec={__name__}:_RequiringSpec",
                    '--values={"load": {"value": 1e-13, "unit": "F"}}',
                    "--source=//a:b on sky130A",
                    f"--out={directory / 'missing.txtpb'}",
                ]
            ),
            1,
        )

    def test_without_values_the_file_is_as_before(self) -> None:
        # Blocks without `requirements` keep the bytes of their files.
        read = requirements.parse(_TEXT, _RequiringSpec, "x")
        self.assertEqual(
            requirements.write(read, "requirements/sky130A.txtpb", "//a:b"),
            "# proto-file: ic/ledare/requirements_test.proto\n"
            "# proto-message: ledare.requirements_test.Requirements\n"
            "#\n"
            "# The requirements of //a:b, checked from\n"
            "# requirements/sky130A.txtpb, whose comments say what each value is\n"
            "# (ledare_block's `requirements_files`).\n\n"
            + text_format.MessageToString(read),
        )

    def test_main_without_a_file(self) -> None:
        """A block without requirement files: its spec must need none."""
        directory = Path(tempfile.mkdtemp())
        for spec_class, code in (("_NoRequirementsSpec", 0), ("_RequiringSpec", 1)):
            out = directory / f"{spec_class}.txtpb"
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
        text = (directory / "_NoRequirementsSpec.txtpb").read_text()
        self.assertIn("which has no requirement file", text)
        self.assertEqual(text_format.Parse(text, NoRequirements()), NoRequirements())


def _lifetime(
    celsius: float | None = 125, scales: tuple[float, ...] = (0.9, 1.0, 1.1)
) -> Lifetime:
    """A use's lifetime: its junction temperature, if any, and supplies."""
    found = Lifetime(supply_scales=scales)
    if celsius is not None:
        found.temperature.CopyFrom(Quantity(value=celsius, unit="degC"))
    return found


class LifetimeTest(unittest.TestCase):
    """A use's lifetime, found by its type."""

    def test_found_by_its_type(self) -> None:
        stated = Use(lifetime=_lifetime(), load=1)
        self.assertEqual(
            requirements.lifetime(stated, "//t:t", "gf180mcuD"), _lifetime()
        )

    def test_what_a_use_leaves_out(self) -> None:
        cases = [
            (Bare(load=1), "have no field of type ledare.Lifetime"),
            (Nested(inner=Use(lifetime=_lifetime())), "have no field of type"),
            (
                Twice(hot=_lifetime(), cold=_lifetime()),
                "have 2 fields of type ledare.Lifetime, hot, cold",
            ),
            (Use(load=1), "don't set lifetime"),
            (
                Use(lifetime=_lifetime(celsius=None)),
                "lifetime states no temperature",
            ),
            (
                Use(
                    lifetime=Lifetime(
                        temperature=Quantity(value=125), supply_scales=[1]
                    )
                ),
                "lifetime.temperature: a quantity without its unit",
            ),
            (
                Use(
                    lifetime=Lifetime(
                        temperature=Quantity(value=125, unit="K"), supply_scales=[1]
                    )
                ),
                'lifetime.temperature: "K" doesn\'t convert to "degC"',
            ),
            (
                Use(lifetime=_lifetime(scales=())),
                "lifetime states no supply_scales",
            ),
            (
                Use(lifetime=_lifetime(scales=(1.0, 0.9, 1.0))),
                "lifetime.supply_scales states 1 twice: each supply once",
            ),
            (
                Use(lifetime=_lifetime(scales=(0.9, 0.0))),
                "lifetime.supply_scales states 0, which is no supply",
            ),
            (
                Use(lifetime=_lifetime(scales=(-1.1,))),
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
        requirements.lifetime(Use(lifetime=_lifetime(celsius=0)), "//t:t", "gf180mcuD")

    def test_read_from_a_file(self) -> None:
        # As a block's file states it, which the loader holds to °C.
        text = 'lifetime { temperature { value: 90 unit: "degC" } supply_scales: 1 }'
        use = requirements.lifetime(
            requirements.parse(text, _UseSpec, "x"), "//t:t", "sky130A"
        )
        self.assertEqual(quantity.value_in(use.temperature, "degC"), 90)
        with self.assertRaisesRegex(
            requirements.RequirementError, "^x: lifetime.temperature: "
        ):
            requirements.parse(text.replace("degC", "K"), _UseSpec, "x")


if __name__ == "__main__":
    unittest.main()
