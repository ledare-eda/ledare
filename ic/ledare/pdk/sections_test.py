"""Tests of splitting a model library into its sections' files."""

from __future__ import annotations

import unittest

from ic.ledare.pdk.sections import SectionError, cards, included, section_file, split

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


class SplitTest(unittest.TestCase):
    def test_a_file_without_sections_or_references_is_none(self) -> None:
        self.assertIsNone(split(".include 'a.spice'\n.subckt x a\n.ends\n", "a"))

    def test_each_section_holds_its_lines(self) -> None:
        library = split(_SKY130, "lib.spice")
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
        """ngspice joins a continuation line across comment lines, which
        begin with "*", "$" or "#", to the card before them."""
        for comment in ("* c", "$ c", "# c", "  $ c", ""):
            with self.subTest(comment=comment):
                with self.assertRaisesRegex(SectionError, "continuation"):
                    split(f".lib tt\n{comment}\n+ x\n.endl\n", "lib.spice")
        library = split(".lib tt\n.param x=1\n$ c\n+ y=2\n.endl\n", "lib.spice")
        assert library is not None
        self.assertEqual(library.sections["tt"], ".param x=1\n$ c\n+ y=2\n")

    def test_an_at_line_in_a_library_is_an_error(self) -> None:
        """ngspice stops reading a file at a line that begins with "@", so
        the sections after one, which the split would keep, aren't there."""
        for text in (".lib tt\n@\n.endl\n", ".lib tt\n.endl\n@ end\n.lib ff\n.endl\n"):
            with self.subTest(text=text):
                with self.assertRaisesRegex(SectionError, "stops reading"):
                    split(text, "lib.spice")

    def test_an_indented_lib_line_is_an_error(self) -> None:
        with self.assertRaisesRegex(SectionError, "doesn't know"):
            split("  .lib tt\n.endl\n", "lib.spice")

    def test_a_section_holds_only_what_ledare_knows_to_move(self) -> None:
        for line in (".option scale=1u", ".control", ".end", ".func f(x) x"):
            with self.subTest(line=line):
                with self.assertRaisesRegex(SectionError, "mean the same"):
                    split(f".lib tt\n{line}\n.endl\n", "lib.spice")
        # Outside a section, Ledare takes what the file holds as it is.
        library = split(".option scale=1u\n.lib tt\n.endl\n", "lib.spice")
        assert library is not None
        self.assertEqual(library.sections, {"tt": "\n"})


class CardsTest(unittest.TestCase):
    def test_cards_as_ngspice_reads_them(self) -> None:
        """Comment lines, which begin with "*", "$" or "#" after blanks and
        control characters, and blank lines are none; a continuation joins
        the card before it across them; an end-of-line comment is cut off
        from a ";", a "//", or a "$" after a blank, a tab or a comma, as
        each part of a card loses its own, but not within quotes."""
        self.assertEqual(
            cards(
                "* a comment\n.model m nmos\n\n* between\n+ lmin=1 $ why\n"
                "\t +lmax=2;why\n$ another\n# and another\n"
                "m1 d g s b m w='a$b' // the transistor\n"
                'x1 a b c,$ why\n.param p="x;y"\n'
            ),
            [
                ".model m nmos lmin=1 lmax=2",
                "m1 d g s b m w='a$b'",
                "x1 a b c,",
                '.param p="x;y"',
            ],
        )

    def test_a_card_that_its_comment_empties_is_none(self) -> None:
        self.assertEqual(cards("  $ only a comment\n+ ; and another\n"), [])

    def test_the_file_that_an_include_names(self) -> None:
        for card, name in (
            ('.include "corners/tt.spice"', "corners/tt.spice"),
            (".INC 'a b.spice'", "a b.spice"),
            (".include models.spice", "models.spice"),
        ):
            with self.subTest(card):
                self.assertEqual(included(card, "lib.spice"), name)
        for card in (".include", ".include ''", '.inc "'):
            with (
                self.subTest(card),
                self.assertRaisesRegex(SectionError, "names no file"),
            ):
                included(card, "lib.spice")


if __name__ == "__main__":
    unittest.main()
