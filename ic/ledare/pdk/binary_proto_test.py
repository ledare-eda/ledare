"""Tests of the compile of a PDK's textprotos to the binary protos that
programs load."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.binary_proto import main

_MESSAGE = "ic.ledare.pdk.pdk_pb2.Pdk"
_SOURCE = "ic/ledare/pdk/toy.textproto"


class BinaryProtoTest(unittest.TestCase):
    def compile(
        self, text: str, message: str = _MESSAGE, source: str = _SOURCE
    ) -> tuple[int, bytes | None, str]:
        """The exit status, the output and what was printed of compiling
        `text` as `message`, from `source`."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "toy.textproto"
            out = Path(directory) / "toy.binpb"
            path.write_text(text)
            printed = io.StringIO()
            with contextlib.redirect_stderr(printed):
                status = main(
                    [
                        f"--message={message}",
                        f"--source={source}",
                        str(path),
                        str(out),
                    ]
                )
            written = out.read_bytes() if out.exists() else None
            return status, written, printed.getvalue()

    def test_a_comment_changes_no_byte(self) -> None:
        """An edit that changes no answer, as a comment's, writes the same
        bytes, so that no action that reads them runs again."""
        text = 'name: "toy"\ngrid_nm: 5\n'
        status, written, _ = self.compile(text)
        self.assertEqual(status, 0)
        expected = pdk_pb2.Pdk(name="toy", grid_nm=5)
        self.assertEqual(written, expected.SerializeToString(deterministic=True))
        _, commented, _ = self.compile("# A comment.\n" + text + "# Another.\n")
        self.assertEqual(commented, written)

    def test_a_parse_error_names_the_file_and_the_line(self) -> None:
        """As a human edits it: the textproto's path in the repository,
        not where the action reads it."""
        status, written, printed = self.compile('name: "toy"\n\nnonsense: 1\n')
        self.assertEqual(status, 1)
        self.assertIsNone(written)
        self.assertEqual(
            printed,
            f'{_SOURCE}:3:1: Message type "ledare.Pdk" has no field named '
            '"nonsense".\n',
        )

    def test_a_hazard_in_the_wrong_file_says_where_to_answer_it(self) -> None:
        """One that only checks read in the descriptor, which has no field
        for it, and one that the descriptor holds in the sign-off file."""
        status, _, printed = self.compile("signoff {\n  aging {}\n}\n")
        self.assertEqual(status, 1)
        self.assertEqual(
            printed,
            f'{_SOURCE}:2:3: Message type "ledare.DescriptorSignoff" has no '
            'field named "aging". The descriptor answers only the hazards '
            "that programs which draw or simulate read (`DescriptorSignoff` "
            "in pdk.proto): answer aging in toy_signoff.textproto.\n",
        )
        signoff = "ic/ledare/pdk/toy_signoff.textproto"
        status, written, printed = self.compile(
            'aging { unchecked { reason: "toy\'s" } }\n\n'
            'voltages { unchecked { reason: "toy\'s" } }\n',
            "ic.ledare.pdk.signoff_pb2.Signoff",
            signoff,
        )
        self.assertEqual(status, 1)
        self.assertIsNone(written)
        self.assertEqual(
            printed,
            f"{signoff}:3:1: answers voltages, which programs that draw or "
            "simulate read: answer it in toy.textproto\n",
        )


if __name__ == "__main__":
    unittest.main()
