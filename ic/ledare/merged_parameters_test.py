"""A block's parameters on a process, as its targets use them: its
parameter file with ledare_block's `parameters` merged over it, as BUILD
passes them, `json.encode` of a dict, and a parent's children's filled in
from their built parameters."""

from __future__ import annotations

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

from google.protobuf.message import Message

from ic.ledare import merged_parameters, parameters, units
from ic.ledare.parameters_test_pb2 import Parameters, Pin, Size
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Generator


def _unbuilt(_parameters: Message, _pdk: Pdk) -> Block:
    raise AssertionError("the tool doesn't build the schematic")


# The generator that the tool takes the parameters message from.
_GENERATOR = Generator("test", Parameters, _unbuilt)

# A child's generator, whose parameters a field of the parent's are, and
# one of another type.
_SIZE = Generator("size", Size, _unbuilt)
_PIN = Generator("pin", Pin, _unbuilt)

_FILE = "input { w { um: 2 } fingers: 2 }  # the input pair\n"


class _ToolTest(unittest.TestCase):
    """Runs the tool on a parameter file in a directory of its own."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.file = self.directory / "sky130A.textproto"
        self.file.write_text(_FILE)
        self.out = self.directory / "out.textproto"

    def run_main(
        self, values: object, file: bool = True, children: tuple[str, ...] = ()
    ) -> tuple[int, str]:
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            code = merged_parameters.main(
                [
                    f"--generator={__name__}:_GENERATOR",
                    f"--values={json.dumps(values)}",
                    "--source=//a:b on sky130A",
                    f"--out={self.out}",
                ]
                + ([f"--file={self.file}"] if file else [])
                + [f"--child={child}" for child in children]
            )
        return code, stderr.getvalue()

    def child(self, field: str, text: str, generator: str = "_SIZE") -> str:
        """A `--child` argument: `field`, filled in from a child whose
        parameter file has `text`."""
        path = self.directory / f"{field}.textproto"
        path.write_text(text)
        return f"{field}|//c:{field}|{__name__}:{generator}|{path}"


class MainTest(_ToolTest):
    def test_the_values_merge_over_the_file(self) -> None:
        values = {"input": {"w": {"um": 3.6}}, "input_pair": "QUAD"}
        self.assertEqual(self.run_main(values), (0, ""))
        text = self.out.read_text()
        # Where it came from.
        self.assertTrue(
            text.startswith(
                "# proto-file: ic/ledare/parameters_test.proto\n"
                "# proto-message: ledare.parameters_test.Parameters\n"
                "#\n"
                f"# The parameters of //a:b on sky130A: {self.file},\n"
                "# with these values merged over it:\n"
                '#   {"input": {"w": {"um": 3.6}}, "input_pair": "QUAD"}\n\n'
            )
        )
        merged = parameters.parse(text, Parameters)
        self.assertEqual(units.length_nm(merged.input.w), 3600)
        self.assertEqual(merged.input.fingers, 2)
        self.assertEqual(merged.input_pair, Parameters.QUAD)
        # The message's text is the one that the values give.
        expected = parameters.parse(_FILE, Parameters, "f", values)
        self.assertTrue(text.endswith("\n\n" + str(expected)))

    def test_without_a_file_the_values_are_the_parameters(self) -> None:
        self.assertEqual(
            self.run_main({"input": {"w": {"um": 1}}}, file=False), (0, "")
        )
        text = self.out.read_text()
        self.assertIn(
            "# The parameters of //a:b on sky130A, which has no parameter file:\n"
            "# these values:\n",
            text,
        )
        self.assertEqual(
            units.length_nm(parameters.parse(text, Parameters).input.w), 1000
        )

    def test_a_misspelled_field_fails_naming_the_target_the_process_and_the_path(
        self,
    ) -> None:
        code, error = self.run_main({"input": {"w": {"umm": 3.6}}})
        self.assertEqual(code, 1)
        self.assertTrue(
            error.startswith(
                "//a:b on sky130A, parameters: input.w.umm: ledare.Length has no field"
            ),
            error,
        )
        self.assertFalse(self.out.exists())

    def test_an_ill_typed_value_fails(self) -> None:
        code, error = self.run_main({"input": {"fingers": "2"}})
        self.assertEqual(code, 1)
        self.assertIn("//a:b on sky130A, parameters: input.fingers: an integer", error)
        self.assertFalse(self.out.exists())

    def test_the_result_must_have_its_required_fields(self) -> None:
        code, error = self.run_main({"tail": {"fingers": 2}}, file=False)
        self.assertEqual(code, 1)
        self.assertIn("//a:b on sky130A: required fields are not set: input", error)


class ChildrenTest(_ToolTest):
    def test_the_children_fill_in_their_fields(self) -> None:
        self.file.write_text("input_pair: QUAD\n")
        children = (
            self.child("input", "w { um: 3 } fingers: 4"),
            self.child("tail", "w { um: 1 }"),
        )
        self.assertEqual(self.run_main({"ratio": 2}, children=children), (0, ""))
        text = self.out.read_text()
        self.assertIn(
            f"# The parameters of //a:b on sky130A: {self.file},\n"
            "# with these values merged over it:\n"
            '#   {"ratio": 2}\n'
            "# and its children's filled in from their targets:\n"
            "#   input: //c:input\n"
            "#   tail: //c:tail\n\n",
            text,
        )
        merged = parameters.parse(text, Parameters)
        self.assertEqual(units.length_nm(merged.input.w), 3000)
        self.assertEqual(merged.input.fingers, 4)
        self.assertEqual(units.length_nm(merged.tail.w), 1000)
        self.assertEqual(merged.input_pair, Parameters.QUAD)
        self.assertEqual(merged.ratio, 2)

    def test_a_parent_whose_children_are_all_its_parameters(self) -> None:
        # The required input is the child's, and checked once it is in.
        children = (self.child("input", "w { um: 3 }"),)
        self.assertEqual(self.run_main({}, file=False, children=children), (0, ""))
        text = self.out.read_text()
        self.assertIn(
            "# The parameters of //a:b on sky130A, which has no parameter file,\n"
            "# with its children's filled in from their targets:\n"
            "#   input: //c:input\n\n",
            text,
        )
        self.assertTrue(text.endswith("\n\ninput {\n  w {\n    um: 3.0\n  }\n}\n"))

    def test_a_parent_that_sets_a_childs_field_fails(self) -> None:
        # In its file, and in its values.
        for values, field in (({}, "input"), ({"tail": {"fingers": 2}}, "tail")):
            with self.subTest(field=field):
                code, error = self.run_main(
                    values, children=(self.child(field, "w { um: 3 }"),)
                )
                self.assertEqual(code, 1)
                self.assertEqual(
                    error,
                    f"//a:b on sky130A, children: {field}: the field is //c:{field}'s "
                    "parameters, which the build fills in from its target, so the "
                    "parent's parameter file and `parameters` can't set it\n",
                )
                self.assertFalse(self.out.exists())

    def test_a_child_fills_in_one_message(self) -> None:
        for field, why in (
            ("pins", "not a repeated field or a map"),
            ("gains", "not a repeated field or a map"),
            ("ratio", "not a scalar"),
            ("tails", "ledare.parameters_test.Parameters has no field 'tails'"),
        ):
            with self.subTest(field=field):
                code, error = self.run_main(
                    {}, children=(self.child(field, "w { um: 3 }"),)
                )
                self.assertEqual(code, 1)
                self.assertTrue(
                    error.startswith(f"//a:b on sky130A, children: {field}: "), error
                )
                self.assertIn(why, error)

    def test_a_child_of_another_type_fails(self) -> None:
        code, error = self.run_main(
            {}, file=False, children=(self.child("input", 'port: "a"', "_PIN"),)
        )
        self.assertEqual(code, 1)
        self.assertEqual(
            error,
            "//a:b on sky130A, children: input: a ledare.parameters_test.Size, but "
            f"//c:input's generator, {__name__}:_PIN, takes "
            "ledare.parameters_test.Pin\n",
        )

    def test_a_childs_parameters_must_be_complete(self) -> None:
        code, error = self.run_main(
            {}, file=False, children=(self.child("input", "fingers: 2"),)
        )
        self.assertEqual(code, 1)
        self.assertIn("input.textproto: required fields are not set: w", error)


if __name__ == "__main__":
    unittest.main()
