"""Comments and field order preserve binary bytes; parse errors name the source."""

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from google.protobuf import message_factory, struct_pb2, text_format

from tools.proto import binary_proto


class BinaryProtoTest(unittest.TestCase):
    def test_compilation(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "input.txtpb"
            out = Path(directory) / "output.binpb"
            args = [
                "--message=google.protobuf.struct_pb2.Struct",
                "--source=example/input.txtpb",
                str(source),
                str(out),
            ]
            first = 'fields { key: "a" value { number_value: 1 } }\n'
            second = 'fields { key: "b" value { string_value: "two" } }\n'
            source.write_text(first + second)
            self.assertEqual(binary_proto.main(args), 0)
            original = out.read_bytes()
            struct = message_factory.GetMessageClass(
                struct_pb2.DESCRIPTOR.message_types_by_name["Struct"]
            )
            self.assertEqual(
                struct.FromString(original), text_format.Parse(first + second, struct())
            )
            source.write_text(
                "# proto-file: google/protobuf/struct.proto\n" + second + first
            )
            self.assertEqual(binary_proto.main(args), 0)
            self.assertEqual(out.read_bytes(), original)
            source.write_text(first.replace("1", "3") + second)
            self.assertEqual(binary_proto.main(args), 0)
            self.assertNotEqual(out.read_bytes(), original)

    def test_parse_error(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "input.txtpb"
            source.write_text("# A comment\nunknown: 1\n")
            out = Path(directory) / "output.binpb"
            errors = io.StringIO()
            with contextlib.redirect_stderr(errors):
                result = binary_proto.main(
                    [
                        "--message=google.protobuf.struct_pb2.Struct",
                        "--source=example/input.txtpb",
                        str(source),
                        str(out),
                    ]
                )
            self.assertEqual(result, 1)
            self.assertIn("example/input.txtpb:2:1:", errors.getvalue())
            self.assertIn('no field named "unknown"', errors.getvalue())
            self.assertFalse(out.exists())


if __name__ == "__main__":
    unittest.main()
