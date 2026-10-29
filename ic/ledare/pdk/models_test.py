"""Tests of Ledare's copies of a PDK's models."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ic.ledare.pdk.models import ModelsError, copy
from ic.ledare.pdk.sections import section_file

_LIBRARY = """\
.lib tt
.param corner=1
.include "corners/tt.spice"
.lib 'devices.spice' nfet
.endl tt
"""

_DEVICES = """\
.lib nfet
.subckt nfet d g s b
.ends nfet
.endl nfet
"""


class CopyTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name) / "root"
        self.output = Path(directory.name) / "out"
        self.spice = self.root / "pdk" / "libs.tech" / "ngspice"
        (self.spice / "corners").mkdir(parents=True)
        (self.root / "PDK_ROOT").write_text("")
        (self.spice / "lib.spice").write_text(_LIBRARY)
        (self.spice / "devices.spice").write_text(_DEVICES)
        (self.spice / "corners" / "tt.spice").write_bytes(b"* tt\n\xff\n")

    def test_each_section_is_a_file_beside_its_library(self) -> None:
        copy(
            self.root,
            "pdk",
            self.output,
            named=[("pdk/libs.tech/ngspice/lib.spice", "TT")],
        )
        spice = self.output / "pdk" / "libs.tech" / "ngspice"
        self.assertEqual(
            (
                self.output / section_file("pdk/libs.tech/ngspice/lib.spice", "tt")
            ).read_text(),
            '.param corner=1\n.include "corners/tt.spice"\n'
            '.include "devices.spice.nfet.section"\n',
        )
        self.assertEqual(
            (spice / "devices.spice.nfet.section").read_text(),
            ".subckt nfet d g s b\n.ends nfet\n",
        )
        # The library keeps its sections, its references written as includes.
        self.assertIn(
            '.include "devices.spice.nfet.section"\n', (spice / "lib.spice").read_text()
        )
        # Another file is copied as it is.
        self.assertEqual((spice / "corners" / "tt.spice").read_bytes(), b"* tt\n\xff\n")
        self.assertTrue((self.output / "PDK_ROOT").is_file())

    def test_a_reference_to_a_section_that_isnt_defined_is_an_error(self) -> None:
        (self.spice / "devices.spice").write_text(_DEVICES.replace("nfet", "pfet"))
        with self.assertRaisesRegex(
            ModelsError, "refers to section nfet of pdk/libs.tech/ngspice/devices.spice"
        ):
            copy(self.root, "pdk", self.output)

    def test_what_the_descriptor_names_must_be_in_the_copy(self) -> None:
        library = "pdk/libs.tech/ngspice/lib.spice"
        with self.assertRaisesRegex(ModelsError, "names section ff of"):
            copy(self.root, "pdk", self.output, named=[(library, "ff")])
        with self.assertRaisesRegex(
            ModelsError, "names section tt of pdk/absent.spice"
        ):
            copy(self.root, "pdk", self.output, named=[("pdk/absent.spice", "tt")])
        with self.assertRaisesRegex(ModelsError, "includes pdk/design.spice"):
            copy(self.root, "pdk", self.output, includes=["pdk/design.spice"])

    def test_a_sections_file_may_not_be_a_file_of_the_pdks(self) -> None:
        (self.spice / "lib.spice.tt.section").write_text("* the PDK's\n")
        with self.assertRaisesRegex(ModelsError, "a file of the PDK's"):
            copy(self.root, "pdk", self.output)

    def test_two_sections_files_may_not_be_one(self) -> None:
        (self.spice / "lib.spice").write_text(".lib a.b\n.param x=1\n.endl\n")
        (self.spice / "lib.spice.a").write_text(".lib b\n.param x=2\n.endl\n")
        with self.assertRaisesRegex(
            ModelsError,
            "section b of pdk/libs.tech/ngspice/lib.spice.a would be "
            "pdk/libs.tech/ngspice/lib.spice.a.b.section, which is section a.b "
            "of pdk/libs.tech/ngspice/lib.spice",
        ):
            copy(self.root, "pdk", self.output)


if __name__ == "__main__":
    unittest.main()
