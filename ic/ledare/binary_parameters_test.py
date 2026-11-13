"""A block's parameters on a process in binary: the message of its built
textproto, which decodes to what the textproto says, with what the text
leaves unset unset, and the same bytes for texts that differ only in their
comments and layout."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message

from ic.ledare import binary_parameters
from ic.ledare.parameters_test_pb2 import Parameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Generator


def _unbuilt(_parameters: Message, _pdk: Pdk) -> Block:
    raise AssertionError("the tool doesn't build the schematic")


# The generator that the tool takes the parameters message from.
_GENERATOR = Generator("test", Parameters, _unbuilt)

# As merged_parameters writes a block's: a header, then the message, with
# nested messages, an enum, repeated fields and a map.
_TEXT = """\
# proto-file: ic/ledare/parameters_test.proto
# proto-message: ledare.parameters_test.Parameters
#
# The parameters of //a:b on sky130A: a/sky130A.txtpb

input {
  w {
    um: 2
  }
  fingers: 2
}
input_pair: QUAD
pins {
  port: "out"
}
weights: 1
weights: 4
gains {
  key: "dc"
  value: 40
}
"""


class EncodedTest(unittest.TestCase):
    def test_decodes_to_the_texts_message(self) -> None:
        decoded = Parameters.FromString(
            binary_parameters.encoded(Parameters, _TEXT, "a.txtpb")
        )
        self.assertEqual(text_format.Parse(_TEXT, Parameters()), decoded)
        # What the text leaves unset stays unset, defaults and all: a
        # reader by the descriptors tells a default from a value.
        self.assertFalse(decoded.HasField("tail"))
        self.assertFalse(decoded.HasField("ratio"))
        self.assertEqual(1, decoded.ratio)

    def test_the_same_bytes_whatever_the_comments(self) -> None:
        other = (
            "input { w { um: 2 } fingers: 2 }  # the pair\n"
            'input_pair: QUAD pins { port: "out" } weights: [1, 4]\n'
            'gains { key: "dc" value: 40 }\n'
        )
        self.assertEqual(
            binary_parameters.encoded(Parameters, _TEXT, "a.txtpb"),
            binary_parameters.encoded(Parameters, other, "b.txtpb"),
        )


class MainTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.file = self.directory / "b_sky130A_parameters.txtpb"
        self.out = self.directory / "b_sky130A_parameters.binpb"

    def run_main(self, text: str) -> tuple[int, str]:
        self.file.write_text(text)
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            code = binary_parameters.main(
                [
                    f"--generator={__name__}:_GENERATOR",
                    f"--parameters-file={self.file}",
                    f"--out={self.out}",
                ]
            )
        return code, stderr.getvalue()

    def test_writes_the_binary(self) -> None:
        self.assertEqual((0, ""), self.run_main(_TEXT))
        self.assertEqual(
            text_format.Parse(_TEXT, Parameters()),
            Parameters.FromString(self.out.read_bytes()),
        )

    def test_a_file_without_a_required_field_fails_naming_it(self) -> None:
        code, stderr = self.run_main("input_pair: QUAD\n")
        self.assertEqual(1, code)
        self.assertIn(str(self.file), stderr)
        self.assertIn("input", stderr)
        self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
