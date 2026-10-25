"""A block's parameters on a process, as its targets use them: its
parameter file with ledare_block's `parameters` merged over it, as BUILD
passes them, `json.encode` of a dict."""

from __future__ import annotations

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

from ic.ledare import merged_parameters, parameters, units
from ic.ledare.parameters_test_pb2 import Parameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Generator


def _unbuilt(_parameters: Parameters, _pdk: Pdk) -> Block:
    raise AssertionError("the tool doesn't build the schematic")


# The generator that the tool takes the parameters message from.
_GENERATOR = Generator("test", Parameters, _unbuilt)

_FILE = "input { w { um: 2 } fingers: 2 }  # the input pair\n"


class MainTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.file = self.directory / "sky130A.textproto"
        self.file.write_text(_FILE)
        self.out = self.directory / "out.textproto"

    def run_main(self, values: object, file: bool = True) -> tuple[int, str]:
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
            )
        return code, stderr.getvalue()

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


if __name__ == "__main__":
    unittest.main()
