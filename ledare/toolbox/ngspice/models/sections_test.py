# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of splitting a model library into its sections' files."""

from __future__ import annotations

import unittest
from collections.abc import Mapping

from ledare.pdk.section_files import section_file
from ledare.toolbox.ngspice.models import model_cards, sections
from ledare.toolbox.ngspice.models.model_cards import CardError
from ledare.toolbox.ngspice.models.sections import Library, SectionError


def split(text: str, name: str, beside: Mapping[str, str] = {}) -> Library | None:
    """`text`, the model file `name`, split, as the copy reads it: beside
    `beside`, the files that it includes."""
    return sections.split(model_cards.read_text(text, name, beside=beside), name)


# As SKY130's library holds its corners: parameters, and the files of each
# corner's models, by paths relative to the library.
_SKY130 = """\
* model library
.lib tt
.param mc_mm_switch=0
* MOSFET
.include "corners/tt.spice"
.endl tt

.LIB FF
.param mc_mm_switch=0
.include "corners/ff.spice"
.ENDL FF
"""

# As GF180MCU's holds them: references to the sections of a library beside
# it that hold the models.
_GF180 = """\
.lib typical
.lib 'models.spice' nfet_t
.param rsh=60
.lib "models.spice" FETS_MM
.endl typical
.lib cap
.subckt cap 1 2 c_length=l c_width=w
c_cap 1 2 c='c_length*c_width'
+ tc1=0
.ends cap
.model d d is=1
.endl cap
"""


# The files that _SKY130's sections include.
_CORNERS = {"corners/tt.spice": ".param tt=1\n", "corners/ff.spice": ".param ff=1\n"}


class SplitTest(unittest.TestCase):
    def test_a_file_without_sections_or_references_is_none(self) -> None:
        self.assertIsNone(
            split(".include 'a.spice'\n.subckt x a\n.ends\n", "a", {"a.spice": ""})
        )

    def test_each_section_holds_its_lines(self) -> None:
        library = split(_SKY130, "lib.spice", _CORNERS)
        assert library is not None
        self.assertEqual(library.text, _SKY130)
        self.assertEqual(
            library.sections,
            {
                "tt": '.param mc_mm_switch=0\n* MOSFET\n.include "corners/tt.spice"\n',
                "ff": '.param mc_mm_switch=0\n.include "corners/ff.spice"\n',
            },
        )
        self.assertEqual(library.references, ())

    def test_a_reference_includes_its_sections_file(self) -> None:
        library = split(_GF180, "lib.spice")
        assert library is not None
        self.assertEqual(
            library.references,
            (("models.spice", "nfet_t"), ("models.spice", "FETS_MM")),
        )
        self.assertEqual(
            library.sections["typical"],
            '.include "models.spice.nfet_t.section"\n.param rsh=60\n'
            '.include "models.spice.fets_mm.section"\n',
        )
        self.assertIn('.include "models.spice.nfet_t.section"\n', library.text)
        self.assertNotIn("'models.spice'", library.text)
        self.assertIn("+ tc1=0\n.ends cap\n.model d d is=1\n", library.sections["cap"])

    def test_a_reference_outside_a_section_is_an_include_too(self) -> None:
        library = split(".param a=1\n.lib '../lib.spice' tt\n", "corner.spice")
        assert library is not None
        self.assertEqual(
            library.text, '.param a=1\n.include "../lib.spice.tt.section"\n'
        )
        self.assertEqual(library.sections, {})

    def test_section_files_are_beside_their_library_in_lower_case(self) -> None:
        self.assertEqual(
            section_file("pdk/libs.tech/ngspice/lib.spice", "TT"),
            "pdk/libs.tech/ngspice/lib.spice.tt.section",
        )

    def test_what_ledare_does_not_know_is_an_error(self) -> None:
        cases = {
            "defined within another": ".lib a\n.lib b\n.endl b\n.endl a\n",
            "outside a section": ".lib a\n.endl\n.endl a\n",
            "without its .endl": ".lib a\n.param x=1\n",
            "two sections named": ".lib a\n.endl\n.lib A\n.endl\n",
            "isn't a relative path": ".lib a\n.lib '/pdk/lib.spice' tt\n.endl\n",
            "neither a section's definition": ".lib 'lib.spice' tt extra\n",
            "closing quote": ".lib 'lib.spice tt\n",
            "continuation": ".lib 'lib.spice'\n+ tt\n",
            "doesn't know": ".libsave 'lib.spice' tt\n",
        }
        for message, text in cases.items():
            with self.subTest(message=message):
                with self.assertRaisesRegex(SectionError, message):
                    split(text, "lib.spice")

    def test_comment_lines_dont_end_a_lib_line(self) -> None:
        """ngspice joins a continuation line across comment lines, of each
        form, and blank lines to the card before them."""
        for comment in ("* c", "$ c", "# c", "  $ c", "// c", "  // c", "", "  "):
            with self.subTest(comment=comment):
                with self.assertRaisesRegex(SectionError, "continuation"):
                    split(f".lib tt\n{comment}\n+ x\n.endl\n", "lib.spice")
        library = split(".lib tt\n.param x=1\n$ c\n+ y=2\n.endl\n", "lib.spice")
        assert library is not None
        self.assertEqual(library.sections["tt"], ".param x=1\n$ c\n+ y=2\n")
        # A line that ends with two backslashes is continued by the next,
        # even a comment line, which ngspice reads otherwise than as it
        # stands, which the reader refuses.
        for text in (".lib tt\n.endl \\\\\n* c\n", ".lib tt\n.param x=1 \\\\\n.endl\n"):
            with self.subTest(text=text):
                with self.assertRaisesRegex(CardError, "otherwise than as it stands"):
                    split(text, "lib.spice")

    def test_what_follows_an_at_line_isnt_the_librarys(self) -> None:
        """ngspice stops reading a file at a line that begins with "@", so
        that a section that it ends has no `.endl`, and the sections after
        one are none of the library's, as of the split."""
        with self.assertRaisesRegex(SectionError, "without its .endl"):
            split(".lib tt\n@\n.endl\n", "lib.spice")
        library = split(".lib tt\n.endl\n@ end\n.lib ff\n.endl\n", "lib.spice")
        assert library is not None
        self.assertEqual(library.sections, {"tt": "\n"})

    def test_an_indented_lib_line_is_a_lib_line(self) -> None:
        """ngspice reads a line from its first character after blanks."""
        library = split("  .lib tt\n.param x=1\n  .endl\n", "lib.spice")
        assert library is not None
        self.assertEqual(library.sections, {"tt": ".param x=1\n"})

    def test_a_section_holds_only_what_ledare_knows_to_move(self) -> None:
        for line in (".option scale=1u", ".func f(x) x"):
            with self.subTest(line=line):
                with self.assertRaisesRegex(SectionError, "mean the same"):
                    split(f".lib tt\n{line}\n.endl\n", "lib.spice")
        # A `.control` section, which the reader refuses, and an `.end`, which
        # ngspice reads as a comment in a file that a deck includes.
        with self.assertRaisesRegex(CardError, "a section of commands"):
            split(".lib tt\n.control\n.endc\n.endl\n", "lib.spice")
        library = split(".lib tt\n.end\n.endl\n", "lib.spice")
        assert library is not None
        self.assertEqual(library.sections, {"tt": ".end\n"})
        # Outside a section, Ledare takes what the file holds as it is.
        library = split(".option scale=1u\n.lib tt\n.endl\n", "lib.spice")
        assert library is not None
        self.assertEqual(library.sections, {"tt": "\n"})


if __name__ == "__main__":
    unittest.main()
