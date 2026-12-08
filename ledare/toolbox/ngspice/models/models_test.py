# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of Ledare's copies of a PDK's models."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ledare.pdk.section_files import section_file
from ledare.toolbox.ngspice.models.models import ModelsError, copy
from ledare.toolbox.ngspice.models.sections import SectionError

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
        # Not UTF-8 in a comment, which ngspice reads only there.
        (self.spice / "corners" / "tt.spice").write_bytes(b"* tt \xff\n")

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
        self.assertEqual((spice / "corners" / "tt.spice").read_bytes(), b"* tt \xff\n")
        self.assertTrue((self.output / "PDK_ROOT").is_file())

    def test_a_library_directive_that_ledare_doesnt_know_is_an_error(self) -> None:
        """Of every file, a library or not: `.libsave`, by which ngspice loads
        a library's section, as `.lib` does, which the copy wouldn't make an
        include of."""
        (self.spice / "a.spice").write_text(
            '.libsave "b.spice" tt\n.model nf.1 nmos level=54 lmin=1e-6 lmax=2e-6\n'
        )
        (self.spice / "b.spice").write_text(
            ".lib tt\n.model nf.2 nmos level=54 lmin=2e-6 lmax=3e-6\n.endl tt\n"
        )
        with self.assertRaisesRegex(SectionError, "doesn't know: .libsave"):
            copy(self.root, "pdk", self.output)

    def test_an_option_but_those_that_it_knows_is_an_error(self) -> None:
        """An option that can change what ngspice stores of a transient
        stored from a later time, in any spelling by which ngspice reads its
        name, an option in a form that Ledare doesn't read, and a
        measurement are errors, as is an option of a value but a number, after
        which ngspice can read another; the pinned PDKs' scale, as they write
        it, wnflag and tnom are copied."""
        for card, refusal in (
            (".option interp=1", "sets interp"),
            (".OPTIONS NoStepSizeLimit=1", "sets nostepsizelimit"),
            (".option scale=1u autostop=1", "sets autostop"),
            (".option trtol=7", "sets trtol"),
            (".option interp", "isn't a card of options"),
            (".option scale=1u autostop", "isn't a card of options"),
            (".option nostep\\sizelimit=1", "isn't a card of options"),
            (".option scale=1u>nostepsizelimit", "isn't a card of options"),
            (".option scale=1u&interp", "isn't a card of options"),
            (".option scale=1uinterp", "isn't a card of options"),
            (".option scale=1u,tnom=25", "isn't a card of options"),
            (".opt scale=1u", "isn't a card of options"),
            (".option tnom=\u0662\u0665", "isn't a card of options"),
            (".option tnom=2e3m", "isn't a card of options"),
            (".meas tran t trig v(a) val=1 rise=1 targ v(a) val=2 rise=1", "measures"),
        ):
            with self.subTest(card=card):
                (self.spice / "a.spice").write_text(f"{card}\n")
                with self.assertRaisesRegex(ModelsError, f"a.spice: .*{refusal}"):
                    copy(self.root, "pdk", self.output)
        (self.spice / "a.spice").write_text(
            ".option scale=1.0u\n.option scale = 1.0u\n"
            ".option scale=1u wnflag=1 tnom=27\n.options tnom=-2.5e1 wnflag=0\n"
        )
        copy(self.root, "pdk", self.output)

    def test_the_copy_doesnt_depend_on_the_files_order(self) -> None:
        """Each file is read as the PDK has the files that it includes: here
        one that includes a library whose section's reference the copy
        rewrites, which comes before it, into a section's file of a library
        that comes after both."""
        (self.spice / "a.spice").write_text('.lib "c.spice" tt\n')
        (self.spice / "b.spice").write_text('.include "a.spice"\n')
        (self.spice / "c.spice").write_text(".lib tt\n.param a=1\n.endl tt\n")
        copy(self.root, "pdk", self.output)
        spice = self.output / "pdk" / "libs.tech" / "ngspice"
        self.assertEqual(
            (spice / "a.spice").read_text(), '.include "c.spice.tt.section"\n'
        )
        self.assertEqual((spice / "b.spice").read_text(), '.include "a.spice"\n')
        self.assertEqual((spice / "c.spice.tt.section").read_text(), ".param a=1\n")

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

    def test_a_reserved_subcircuit_prefix_is_an_error(self) -> None:
        """A `.subckt` definition in any model file whose name starts with
        `ledare_cards__` (case-insensitively), including a mixed-case model-only
        helper outside the descriptor's cells, is refused so it cannot collide
        with multi-placed Cards clones emitted by the deck compiler."""
        for rel, card, subckt in (
            (
                "corners/tt.spice",
                ".SUBCKT LEDARE_CARDS__inverter__dut a y\n.ends\n",
                "LEDARE_CARDS__inverter__dut",
            ),
            (
                "devices.spice",
                ".lib nfet\n.subckt ledare_cards__helper d g\n.ends\n.endl nfet\n",
                "ledare_cards__helper",
            ),
        ):
            with self.subTest(rel=rel, subckt=subckt):
                (self.spice / rel).write_text(card)
                with self.assertRaisesRegex(
                    ModelsError,
                    rf"{rel}: subcircuit {subckt.lower()} uses the reserved prefix 'ledare_cards__'",
                ):
                    copy(self.root, "pdk", self.output)
            # Restore baseline file for the next case.
            (self.spice / "corners" / "tt.spice").write_bytes(b"* tt \xff\n")
            (self.spice / "devices.spice").write_text(_DEVICES)

        # A reserved helper outside the copied model globs reached only via an
        # absolute `.include` (at top level or inside a `.lib` section) is also
        # refused.
        outside = self.root / "outside_helper.spice"
        outside.write_text(
            ".SUBCKT LEDARE_CARDS__inverter__dut a y\nR0 a y 2k\n.ends\n"
        )
        for rel, card in (
            ("corners/tt.spice", f'.include "{outside}"\n'),
            (
                "lib.spice",
                f'.lib tt\n.include "{outside}"\n.endl tt\n',
            ),
        ):
            with self.subTest(outside_via=rel):
                (self.spice / rel).write_text(card)
                with self.assertRaisesRegex(
                    ModelsError,
                    r"outside_helper\.spice: subcircuit ledare_cards__inverter__dut "
                    r"uses the reserved prefix 'ledare_cards__'",
                ):
                    copy(self.root, "pdk", self.output)
            (self.spice / "corners" / "tt.spice").write_bytes(b"* tt \xff\n")
            (self.spice / "lib.spice").write_text(_LIBRARY)

        # An external included helper whose card is a `.lib` reference to a
        # library outside the copied models is refused (so it cannot load a
        # reserved subcircuit uninspected at simulation time).
        external_lib = self.root / "external.lib"
        external_lib.write_text(
            ".lib tt\n.SUBCKT LEDARE_CARDS__inverter__dut a y\nR0 a y 2k\n.ends\n.endl tt\n"
        )
        outside.write_text(f'.lib "{external_lib}" tt\n')
        for rel, card in (
            ("corners/tt.spice", f'.include "{outside}"\n'),
            (
                "lib.spice",
                f'.lib tt\n.include "{outside}"\n.endl tt\n',
            ),
        ):
            with self.subTest(outside_lib_via=rel):
                (self.spice / rel).write_text(card)
                with self.assertRaisesRegex(
                    ModelsError,
                    r"outside_helper\.spice: .*library directive in an included file "
                    r"outside the copied models",
                ):
                    copy(self.root, "pdk", self.output)
            (self.spice / "corners" / "tt.spice").write_bytes(b"* tt \xff\n")
            (self.spice / "lib.spice").write_text(_LIBRARY)

        # Subcircuits not starting with `ledare_cards__` are still accepted.
        (self.spice / "corners" / "tt.spice").write_text(
            ".subckt ledare_other a y\n.ends\n.subckt ledare_cards_other a y\n.ends\n"
        )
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
