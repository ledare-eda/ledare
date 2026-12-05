# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests model_cards.py: the PDKs' model text as the card reader reads it,
what Ledare finds of each card's lines in their files, what it refuses as
cards, and a card's words."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ledare.toolbox.ngspice.models import model_cards
from ledare.toolbox.ngspice.models.model_cards import (
    CardError,
    element,
    read_text,
    words,
)


class ReadTest(unittest.TestCase):
    def test_each_cards_lines_in_its_file(self) -> None:
        """A card's lines, as ngspice kept them, found in the file, in their
        own case, from the line's first character after blanks and a byte
        order mark, up to an end-of-line comment."""
        text = "  \ufeffM0 d g s b NMOD ; a comment\n* c\n\n\t+ W=1u $ c\n"
        reading = read_text(text)
        (card, comment) = reading.cards
        self.assertEqual(card.text, "m0 d g s b nmod  w=1u")
        self.assertEqual(
            [(line.number, line.text, line.span, line.written) for line in card.lines],
            [
                (1, "m0 d g s b nmod", (3, 18), "M0 d g s b NMOD"),
                (4, "+ w=1u", (1, 7), "+ W=1u"),
            ],
        )
        self.assertTrue(all(reading.own(line) for line in card.lines))
        self.assertEqual((card.command, card.continued), ("m0", True))
        # The last continuation line of a file stays a comment, as ngspice
        # leaves it.
        self.assertTrue(comment.comment)
        self.assertEqual(comment.command, "")
        # Blanks after a byte order mark are the line's, as ngspice keeps
        # them.
        (card,) = read_text("\ufeff  r1 a b 1\n").cards
        self.assertEqual((card.text, card.lines[0].span), ("  r1 a b 1", (1, 11)))

    def test_comments_arent_held_to_their_lines(self) -> None:
        """ngspice ignores them: those that it turns into comments, and the
        `.title` and the `.end` of a file that a deck includes, whose lines
        it reads otherwise than as they stand (`Line.span`)."""
        reading = read_text(
            "#c\n;c\n.title t\n.end\n(c\n" + '.include "other.spice"\n',
            beside={"other.spice": "* other\n"},
        )
        self.assertTrue(all(card.comment for card in reading.cards))
        own = [card for card in reading.cards if reading.own(card.lines[0])]
        self.assertEqual([card.lines[0].span for card in own], [None] * 7)
        # The two comments around the include's cards, which the reader marks.
        self.assertEqual(
            [card.text for card in own if card.include],
            ['*include "other.spice', '*end of: "other.spice'],
        )

    def test_what_it_refuses(self) -> None:
        for text, message in (
            ("r1 a b 1\n*# alter r1 2\n", "second character is #"),
            ("r1 a b 1\n## alter r1 2\n", "second character is #"),
            ("r1 a b 1\n;# alter r1 2\n", "second character is #"),
            ("x# a b s\n", "second character is #"),
            (".control\nop\n.endc\n", "a section of commands"),
            ("*ng_script\nr1 a b 1\n", "a section of commands"),
            (".macro m a\n.eom\n", "a macro"),
            ("+ x=1\nr1 a b 1\n", "a continuation of no card of its file"),
            ("r1 a b \\\\\n1\n", "otherwise than as it stands"),
            ("r1 a\rb 1\n", "otherwise than as it stands"),
            ("r1 a b 1\x00\n", "control character"),
            ("r1 a\x0bb 1\n", "control character"),
            ('r1 a b 1\n.include "plus.spice"\n', "a line of another file"),
        ):
            with self.subTest(text=text):
                with self.assertRaisesRegex(CardError, message):
                    read_text(text, beside={"plus.spice": "+ x=1\n"})

    def test_what_ngspice_cant_read(self) -> None:
        with self.assertRaisesRegex(CardError, "Could not find include file"):
            read_text('.include "absent.spice"\n')

    def test_kinds_and_files(self) -> None:
        """A reading of some kinds of card gives those alone, with those
        that `read` refuses, and one of a file's own cards those that hold a
        line of it, not its includes'."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "a.spice").write_text(
                '.model m nmos\n.include "b.spice"\nr1 a b 1\n'
            )
            (root / "b.spice").write_text(".model n nmos\n")
            self.assertEqual(
                [
                    c.text
                    for c in model_cards.read(
                        [root / "a.spice"], "hsa", kinds=[".MODEL"]
                    )
                ],
                [".model m nmos", ".model n nmos"],
            )
            (root / "b.spice").write_text(".model n nmos\n*# echo x\n")
            with self.assertRaisesRegex(CardError, "second character"):
                model_cards.read([root / "a.spice"], "hsa", kinds=[".model"])
            (root / "b.spice").write_text(".model n nmos\n")
            reading = model_cards.read_file(root / "a.spice", "hsa")
            self.assertEqual(
                [card.text for card in reading.cards],
                [".model m nmos", '*include "b.spice', '*end of: "b.spice', "r1 a b 1"],
            )

    def test_the_compatibility_of_a_setup(self) -> None:
        self.assertEqual(
            model_cards.ngbehavior(["set ngbehavior=hs", "  set ngbehavior = hsa"]),
            "hsa",
        )
        self.assertIsNone(model_cards.ngbehavior(["set wnflag=1"]))


class WordsTest(unittest.TestCase):
    def test_words(self) -> None:
        """Words are split at blanks, but not within quotes or braces; an
        assignment is one word across the blanks around its "=", its name
        in lower case."""
        found = words("X0 d g s b Cell W = 1u L= {a + b} DELVTO ='x y' m =2")
        self.assertEqual(
            [(w.name, w.value) for w in found],
            [
                ("", "X0"),
                ("", "d"),
                ("", "g"),
                ("", "s"),
                ("", "b"),
                ("", "Cell"),
                ("w", "1u"),
                ("l", "{a + b}"),
                ("delvto", "'x y'"),
                ("m", "2"),
            ],
        )
        self.assertEqual(found[6].text, "W = 1u")
        with self.assertRaisesRegex(CardError, "without its closing"):
            words("x0 a w='1")

    def test_an_element(self) -> None:
        found = element("X0 d g s b nfet W = 1u delvto='a*b' ledare_stress=1")
        self.assertEqual([w.value for w in found.positional][1:5], list("dgsb"))
        self.assertEqual(found.cell.value, "nfet")
        self.assertEqual(
            {k: w.value for k, w in found.parameters.items()},
            {"w": "1u", "delvto": "'a*b'", "ledare_stress": "1"},
        )

    def test_an_element_that_ngspice_may_read_otherwise_is_refused(self) -> None:
        for text, message in (
            ("* x0 d g s b nfet", "for a comment"),
            ("x0 (d g s b) nfet", "read otherwise"),
            ("x0 d g s b nfet params: w=1", "read otherwise"),
            ("x0 d g s b nfet w=1, l=1", "value ngspice may read otherwise"),
            ("x0 d g s b nfet w=1 W=2", "given twice, w"),
            ("x0 d g s b nfet w=1 b2", "after a parameter"),
            ('x0 d g s b nfet w="1"', "double quote"),
            ("x0 d g s b nfet w=a=b", "value ngspice may read otherwise"),
            ("x0 d g s b nfet w='a'b", "value ngspice may read otherwise"),
            ("x0 d g s b nfet 1w=1", "without a name"),
            ("x0 d g s b nfet w=1", "non-ASCII"),
        ):
            with self.subTest(text=text):
                with self.assertRaisesRegex(CardError, message):
                    element(text)


if __name__ == "__main__":
    unittest.main()
