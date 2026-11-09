"""Tests spice_cards.py, the reader of the PDKs' model text as ngspice
reads it, by each of its rules; ic/ledare/pdk/spice_cards_ngspice_test.py
holds them to ngspice itself."""

from __future__ import annotations

import unittest

from ic.ledare.sim.spice_cards import CardError, code, element, read, words


def _texts(text: str) -> list[str]:
    return [card.text for card in read(text) if not card.dropped]


class ReadTest(unittest.TestCase):
    def test_cards_as_ngspice_reads_them(self) -> None:
        """Comment lines and blank lines are none; a continuation joins the
        card before it across them; an end-of-line comment is cut off, but
        not within quotes."""
        self.assertEqual(
            _texts(
                "* a comment\n.model m nmos\n\n* between\n+ lmin=1 $ why\n"
                "\t +lmax=2;why\n$ another\n# and another\n"
                "m1 d g s b m w='a$b' // the transistor\n"
                'x1 a b c,$ why\n.param p="x;y"\n'
            ),
            [
                ".model m nmos  lmin=1 lmax=2",
                "m1 d g s b m w='a$b'",
                "x1 a b c,",
                '.param p="x;y"',
            ],
        )

    def test_comment_lines_of_each_form(self) -> None:
        """A line is a comment line that begins with "*", "#" or "$", after
        blanks and non-ASCII characters, that is a comment from its start
        ("//"), or that is blank, also of blanks alone; a continuation joins
        the card before it across each."""
        for comment in (
            "* c",
            "  * c",
            "# c",
            "$ c",
            "\t$ c",
            "// c",
            "  // c",
            "",
            "   ",
            " ; c",
            ".end",
            ".END x",
        ):
            with self.subTest(comment=comment):
                (card,) = read(f"x0 a b c\n{comment}\n+ w=1\n")
                self.assertEqual(card.text, "x0 a b c  w=1")
                self.assertEqual(card.lines, (0, 2))
        self.assertEqual(_texts(".ends x\n.endl\n"), [".ends x", ".endl"])

    def test_a_line_that_begins_with_a_semicolon_is_a_card_that_goes(self) -> None:
        """ngspice takes a line that begins with ";", after blanks, as a
        card, which takes the continuation lines after it, and then as a
        comment, with them; and so one that begins with one of
        `=[]?()&%$"!:,`."""
        for first in (";", "  ;", "\t;", ";;", "(", "!"):
            with self.subTest(first=first):
                cards = read(f"x0 a b c\n{first} c\n+ w=1\n")
                self.assertEqual([c.dropped for c in cards], [False, True])
                self.assertEqual(cards[0].text, "x0 a b c")
                self.assertEqual(cards[1].lines, (1, 2))

    def test_end_of_line_comments(self) -> None:
        """An end-of-line comment is cut off with the blanks before it: from
        a ";" after the line's first character but not right after a
        quoted string, at "//", or at a "$" after a blank, a tab or a
        comma, each outside quotes; and the blanks that end a line."""
        for line, card, cut in (
            ("x0 a w=1 ; c", "x0 a w=1", True),
            ("x0 a w=1;c", "x0 a w=1", True),
            ("x0 a w='1';c", "x0 a w='1';c", False),
            ("x0 a w='1' ;c", "x0 a w='1'", True),
            ("x0 a w=1 // c", "x0 a w=1", True),
            ("x0 a w=1//c", "x0 a w=1", True),
            ("x0 a w=1 $ c", "x0 a w=1", True),
            ("x0 a w=1,$c", "x0 a w=1,", True),
            ("x0 a w=1$c", "x0 a w=1$c", False),
            ("x0 a w='1 ; 2 // 3 $ 4'", "x0 a w='1 ; 2 // 3 $ 4'", False),
            ('x0 a w="1;2"', 'x0 a w="1;2"', False),
            ("x0 a w=1 \t ", "x0 a w=1", False),
        ):
            with self.subTest(line=line):
                (found,) = read(line)
                self.assertEqual((found.text, found.commented), (card, cut))

    def test_two_backslashes_continue_a_line(self) -> None:
        """A line that ends with two backslashes, but for blanks, is
        continued by the next that isn't blank, even a comment line, unless
        it begins with "*" or "$"; at the text's end, it would continue what
        follows it."""
        (card,) = read("x0 a b \\\\  \n\n* w=1\n")
        self.assertEqual(card.text, "x0 a b * w=1")
        self.assertEqual(card.lines, (0, 2))
        self.assertEqual(_texts("* x \\\\\nr1 a b 1\n"), ["r1 a b 1"])
        with self.assertRaisesRegex(CardError, "continue what follows"):
            read("x0 a b \\\\\n")

    def test_what_it_refuses(self) -> None:
        for text, message in (
            ("r1 a b 1\n@ the end\nr2 a b 1\n", "stops reading"),
            (".control\nop\n.endc\n", ".control section"),
            ("  + w=1\nr1 a b 1\n", "continues no card"),
            ("r1 a b\r1\n", "carriage return"),
        ):
            with self.subTest(text=text):
                with self.assertRaisesRegex(CardError, message):
                    read(text)
        # Every ASCII control character but a tab, a newline and a carriage
        # return, anywhere: a NUL, at which ngspice's C strings end a line,
        # and the others, also in a comment.
        for point in [*range(9), *range(11, 13), *range(14, 32), 127]:
            for text in (f"x0 a b{chr(point)} c\n", f"* a{chr(point)}\n"):
                with self.subTest(point=point, text=text):
                    with self.assertRaisesRegex(CardError, "control character"):
                        read(text)

    def test_what_it_refuses_where_it_reads_every_card(self) -> None:
        """Without `includes`, a line that ngspice reads as an include or a
        library's section, before it joins continuations or drops comments,
        however it spells it, also where two backslashes before it would
        make it a continuation, or a card that ngspice drops would take
        it. A continuation line that ngspice joins to a card is none."""
        for line in (
            '.include "a.spice"',
            "  .INC a.spice",
            "\t.incpslt a.spice",
            ".lib 'a.spice' tt",
            ".LIBSAVE a.spice tt",
            ".lib tt",
        ):
            for before in ("", ";c \\\\\n", "x0 a b \\\\\n", ";c\n"):
                with self.subTest(line=line, before=before):
                    text = f"{before}{line}\nr1 a b 1\n"
                    with self.assertRaisesRegex(CardError, "includes a file"):
                        read(text, includes=False)
        self.assertEqual(
            [c.text for c in read("r1 a b 1\n+ .include a\n", includes=False)],
            ["r1 a b 1  .include a"],
        )

    def test_what_it_refuses_where_it_follows_the_includes(self) -> None:
        """With `includes`, as the copies of the models follow them, an
        include or a library's section must be `.include`, `.inc` or
        `.lib`, and a card of its own where ngspice reads it as one: not a
        continuation, which two backslashes before it would make it, also
        in a card that ngspice drops, nor continued."""
        for line in ('.include "a.spice"', "  .INC a.spice", ".lib 'a.spice' tt"):
            self.assertEqual(len(read(f"* c\n{line}\nr1 a b 1\n")), 2)
            for text in (
                f";c \\\\\n{line}\n",
                f"x0 a b \\\\\n{line}\n",
                f"{line} \\\\\nr1 a b 1\n",
                f"{line}\n* c\n+ x\n",
            ):
                with self.subTest(text=text):
                    with self.assertRaisesRegex(CardError, "is a continuation line"):
                        read(text)
        for line in ("\t.incpslt a.spice", ".LIBSAVE a.spice tt", ".includes a"):
            with self.subTest(line=line):
                with self.assertRaisesRegex(CardError, "don't spell it"):
                    read(f"{line}\n")

    def test_what_ngspice_gives_a_meaning_to_in_a_comment(self) -> None:
        """A line whose second character is "#", which ngspice runs as a
        command where it begins with "*#", or with a first character that
        it turns into "*"; a title, which replaces the deck's first line
        and can make ngspice read the deck as commands; and a script's
        first line. Where the "#" isn't second, the line is a comment."""
        for line in (
            "*# alter @m.x0.m0[delvto] = 0",
            "## alter @m.x0.m0[delvto] = 0",
            "  *#alter x",
            "\ufeff*# alter x",
            ";# alter x",
            "$# alter x",
            "(# alter x",
            "+# alter x",
            "x# a b 1",
        ):
            with self.subTest(line=line):
                with self.assertRaisesRegex(CardError, "as a command"):
                    read(f"r1 a b 1\n{line}\n")
        for line in (
            ".title *ng_script",
            "  .TITLE t",
            "*ng_script",
            "*NG_SCRIPT_with_params",
        ):
            with self.subTest(line=line):
                with self.assertRaisesRegex(CardError, "title"):
                    read(f"r1 a b 1\n{line}\n")
        self.assertEqual(_texts("* # alter x\n*x#\n#c\nr1 a b 1\n"), ["r1 a b 1"])
        # An orphan continuation of nothing, or of a comment, is none.
        self.assertEqual(_texts("+\n+ ; c\nr1 a b 1\r\n"), ["r1 a b 1"])

    def test_spans(self) -> None:
        """Each card's lines, with the columns of what it takes of each,
        and of each line what ngspice reads of it."""
        text = "  x0 a b ; c\n* c\n\t+ w=1 // c\n;x\n+ l=1\n"
        (card, dropped) = read(text)
        self.assertEqual(card.spans, ((0, 2, 8), (2, 1, 6)))
        self.assertTrue(dropped.dropped)
        self.assertEqual(code(text), [(2, 8), None, (1, 6), None, None, None])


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
        (card,) = read("X0 d g s b nfet W = 1u delvto='a*b' ledare_stress=1\n")
        found = element(card)
        self.assertEqual([w.value for w in found.positional][1:5], list("dgsb"))
        self.assertEqual(found.cell.value, "nfet")
        self.assertEqual(
            {k: w.value for k, w in found.parameters.items()},
            {"w": "1u", "delvto": "'a*b'", "ledare_stress": "1"},
        )

    def test_an_element_that_ngspice_may_read_otherwise_is_refused(self) -> None:
        for line, message in (
            ("; x0 d g s b nfet", "for a comment"),
            ("x0 (d g s b) nfet", "read otherwise"),
            ("x0 d g s b nfet params: w=1", "read otherwise"),
            ("x0 d g s b nfet w=1, l=1", "value ngspice may read otherwise"),
            ("x0 d g s b nfet w=1 W=2", "given twice, w"),
            ("x0 d g s b nfet w=1 b2", "after a parameter"),
            ('x0 d g s b nfet w="1"', "double quote"),
            ("x0 d g s b nfet w=a=b", "value ngspice may read otherwise"),
            ("x0 d g s b nfet w='a'b", "value ngspice may read otherwise"),
            ("x0 d g s b nfet 1w=1", "without a name"),
            ("x0 d g s b nfet\u00a0w=1", "non-ASCII"),
        ):
            with self.subTest(line=line):
                (card,) = read(line)
                with self.assertRaisesRegex(CardError, message):
                    element(card)


if __name__ == "__main__":
    unittest.main()
