"""Tests of the compile of a PDK's textprotos to the binary protos that
programs load."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from ic.ledare.pdk import estimates_pb2, pdk_pb2
from ic.ledare.pdk.binary_proto import main

_MESSAGE = "ic.ledare.pdk.pdk_pb2.Pdk"
_SOURCE = "ic/ledare/pdk/toy.txtpb"


class BinaryProtoTest(unittest.TestCase):
    def compile(
        self, text: str, message: str = _MESSAGE, source: str = _SOURCE
    ) -> tuple[int, bytes | None, str]:
        """The exit status, the output and what was printed of compiling
        `text` as `message`, from `source`."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "toy.txtpb"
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
            "in pdk.proto): answer aging in toy_signoff.txtpb.\n",
        )
        signoff = "ic/ledare/pdk/toy_signoff.txtpb"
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
            "simulate read: answer it in toy.txtpb\n",
        )


class SplitTest(unittest.TestCase):
    """A PDK's estimates, a binary each (`--split`)."""

    def compile(
        self, text: str, parts: list[str]
    ) -> tuple[int, dict[str, bytes], bool, str]:
        """The exit status, the parts written, whether the file was marked
        checked and what was printed of compiling `text` into `parts`."""
        source = "ic/ledare/pdk/toy_estimates.txtpb"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "toy_estimates.txtpb"
            checked = Path(directory) / "toy.checked"
            path.write_text(text)
            outs = {name: Path(directory) / f"toy_{name}.binpb" for name in parts}
            printed = io.StringIO()
            with contextlib.redirect_stderr(printed):
                status = main(
                    [
                        "--message=ic.ledare.pdk.estimates_pb2.Estimates",
                        f"--source={source}",
                        "--split=estimates.name",
                        "--parts-from=ESTIMATES for toy",
                        *(f"--part={name}={out}" for name, out in outs.items()),
                        str(path),
                        str(checked),
                    ]
                )
            written = {n: o.read_bytes() for n, o in outs.items() if o.exists()}
            return status, written, checked.exists(), printed.getvalue()

    def test_each_estimate_is_a_binary_of_its_own(self) -> None:
        text = 'estimates { name: "estimated_a" phrase: "a" }\n'
        status, written, checked, _ = self.compile(text, ["estimated_a"])
        self.assertEqual(status, 0)
        self.assertTrue(checked)
        expected = estimates_pb2.PdkEstimate(name="estimated_a", phrase="a")
        self.assertEqual(
            written, {"estimated_a": expected.SerializeToString(deterministic=True)}
        )
        # A comment changes no byte.
        _, commented, _, _ = self.compile("# A comment.\n" + text, ["estimated_a"])
        self.assertEqual(commented, written)
        # A file of none, as sky130A's, is checked too.
        status, written, checked, _ = self.compile("# None.\n", [])
        self.assertEqual((status, written, checked), (0, {}, True))

    def test_the_files_names_are_the_parts(self) -> None:
        """None more, none less, each once, each where it is."""
        text = (
            'estimates { name: "estimated_a" }\n\nestimates { name: "estimated_b" }\n'
        )
        status, written, checked, printed = self.compile(text, ["estimated_a"])
        self.assertEqual((status, written, checked), (1, {}, False))
        self.assertEqual(
            printed,
            "ic/ledare/pdk/toy_estimates.txtpb:3:1: estimated_b, which ESTIMATES "
            "for toy doesn't name\n",
        )
        _, _, _, printed = self.compile(text, ["estimated_a", "estimated_b", "c"])
        self.assertEqual(
            printed,
            "ic/ledare/pdk/toy_estimates.txtpb: has no c, which ESTIMATES for toy "
            "names\n",
        )
        _, _, _, printed = self.compile(
            text.replace("estimated_b", "estimated_a"), ["estimated_a"]
        )
        self.assertEqual(
            printed,
            "ic/ledare/pdk/toy_estimates.txtpb:3:1: estimated_a, a second time\n",
        )


if __name__ == "__main__":
    unittest.main()
