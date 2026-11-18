"""Tests of the compile of a PDK's textprotos to the binary protos that
programs load."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from ledare.pdk import estimates_pb2, pdk_pb2
from ledare.pdk.binary_proto import main

_MESSAGE = "ledare.pdk.pdk_pb2.Pdk"
_SOURCE = "ledare/pdk/toy.txtpb"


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
        signoff = "ledare/pdk/toy_signoff.txtpb"
        status, written, printed = self.compile(
            'aging { unchecked { reason: "toy\'s" } }\n\n'
            'voltages { unchecked { reason: "toy\'s" } }\n',
            "ledare.pdk.signoff_pb2.Signoff",
            signoff,
        )
        self.assertEqual(status, 1)
        self.assertIsNone(written)
        self.assertEqual(
            printed,
            f"{signoff}:3:1: answers voltages, which programs that draw or "
            "simulate read: answer it in toy.txtpb\n",
        )

    def test_a_figure_is_a_whole_quantity_of_its_fields_dimension(self) -> None:
        """A figure without its value or its unit, or in a unit of another
        dimension than its field's, fails the compile, naming the file and
        the field's path, before any program reads it; one in another unit
        of its dimension compiles as it is stated."""
        supply = 'device_classes {\n  name: "core"\n  nominal_supply { %s }\n}\n'
        status, written, printed = self.compile(supply % 'value: 1800 unit: "mV"')
        self.assertEqual((status, printed), (0, ""))
        expected = pdk_pb2.Pdk()
        core = expected.device_classes.add(name="core")
        core.nominal_supply.value, core.nominal_supply.unit = 1800, "mV"
        self.assertEqual(written, expected.SerializeToString(deterministic=True))
        for stated, wrong in (
            ("value: 1.8", "is a quantity without its unit"),
            ('unit: "V"', "is a quantity without its value"),
            ('value: 1.8 unit: "A"', '"A" is no unit of dimension "V"'),
        ):
            with self.subTest(stated):
                status, written, printed = self.compile(supply % stated)
                self.assertEqual(status, 1)
                self.assertIsNone(written)
                self.assertTrue(
                    printed.startswith(f"{_SOURCE}: device_classes[0].nominal_supply"),
                    printed,
                )
                self.assertIn(wrong, printed)

    def test_a_sign_off_files_figures_are_checked_too(self) -> None:
        signoff = "ledare/pdk/toy_signoff.txtpb"
        status, written, printed = self.compile(
            "resistor_currents {\n  limits {\n    resistors {\n"
            '      device_class: "poly"\n'
            '      at_most { value: 1 unit: "mA" }\n'
            "    }\n  }\n}\n",
            "ledare.pdk.signoff_pb2.Signoff",
            signoff,
        )
        self.assertEqual(status, 1)
        self.assertIsNone(written)
        self.assertTrue(
            printed.startswith(
                f"{signoff}: resistor_currents.limits.resistors[0].at_most: "
            ),
            printed,
        )
        self.assertIn('"mA" is no unit of dimension "A/m"', printed)

    def test_an_answer_without_a_figure_it_requires_fails(self) -> None:
        """The high-voltage wells' limits without the voltage that they
        name fail the compile, rather than the check once it measures."""
        signoff = "ledare/pdk/toy_signoff.txtpb"
        rule = 'high_voltage_wells {\n  limits { well: "nwell" %s}\n}\n'
        status, written, printed = self.compile(
            rule % "", "ledare.pdk.signoff_pb2.Signoff", signoff
        )
        self.assertEqual(status, 1)
        self.assertIsNone(written)
        self.assertEqual(
            printed, f"{signoff}: high_voltage_wells.limits.above is required\n"
        )
        status, _, printed = self.compile(
            rule % 'above { value: 1.8 unit: "V" } ',
            "ledare.pdk.signoff_pb2.Signoff",
            signoff,
        )
        self.assertEqual((status, printed), (0, ""))


class SplitTest(unittest.TestCase):
    """A PDK's estimates, a binary each (`--split`)."""

    def compile(
        self, text: str, parts: list[str]
    ) -> tuple[int, dict[str, bytes], bool, str]:
        """The exit status, the parts written, whether the file was marked
        checked and what was printed of compiling `text` into `parts`."""
        source = "ledare/pdk/toy_estimates.txtpb"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "toy_estimates.txtpb"
            checked = Path(directory) / "toy.checked"
            path.write_text(text)
            outs = {name: Path(directory) / f"toy_{name}.binpb" for name in parts}
            printed = io.StringIO()
            with contextlib.redirect_stderr(printed):
                status = main(
                    [
                        "--message=ledare.pdk.estimates_pb2.Estimates",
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
            "ledare/pdk/toy_estimates.txtpb:3:1: estimated_b, which ESTIMATES "
            "for toy doesn't name\n",
        )
        _, _, _, printed = self.compile(text, ["estimated_a", "estimated_b", "c"])
        self.assertEqual(
            printed,
            "ledare/pdk/toy_estimates.txtpb: has no c, which ESTIMATES for toy names\n",
        )
        _, _, _, printed = self.compile(
            text.replace("estimated_b", "estimated_a"), ["estimated_a"]
        )
        self.assertEqual(
            printed,
            "ledare/pdk/toy_estimates.txtpb:3:1: estimated_a, a second time\n",
        )

    def test_an_estimates_figures_are_checked_before_it_is_split(self) -> None:
        """No part is written of a file whose figure isn't a whole quantity
        of its field's dimension."""
        text = (
            'estimates {\n  name: "estimated_a"\n'
            '  mismatch { cell: "r" coefficient { value: 1.0 unit: "V" } }\n}\n'
        )
        status, written, checked, printed = self.compile(text, ["estimated_a"])
        self.assertEqual((status, written, checked), (1, {}, False))
        self.assertTrue(
            printed.startswith(
                "ledare/pdk/toy_estimates.txtpb: estimates[0].mismatch.coefficient: "
            ),
            printed,
        )
        self.assertIn('is no unit of dimension "%*um"', printed)


if __name__ == "__main__":
    unittest.main()
