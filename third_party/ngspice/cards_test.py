# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests the card reader, @ngspice//:cards (cards.c), and keep_lines.patch,
on decks of their own: each card's lines, files and numbers, where ngspice
gets four of them wrong without the patch; what it makes of include forms,
comments that it runs or ignores, control characters and continuations; its
options; that its output is protobuf's own encoding of cards.proto; and that
its binary holds one inp_read, so that libngspice's own inpcom object isn't
linked beside the one that it includes."""

from __future__ import annotations

import struct
import subprocess
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from third_party.ngspice import cards_pb2
from third_party.ngspice.include_forms import INCLUDES, SCALED, library

_READER = "ngspice/cards"


def _reader() -> Path:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(_READER)
    assert path is not None
    return Path(path)


def _run(
    files: Mapping[str, bytes | str],
    included: Sequence[str],
    options: Sequence[str] = (),
) -> tuple[subprocess.CompletedProcess[bytes], bytes, str]:
    """The reader's run on a deck that includes `included` of `files`, which
    are written into a directory of their own, `{root}` in `options`, what
    it wrote, and the directory."""
    # ngspice preserves the opening include's spelling and source path, but
    # lowercases the generated end comment. Exercise this on every host.
    with tempfile.TemporaryDirectory(prefix="cards-UPPER-") as directory:
        root = Path(directory)
        for name, text in files.items():
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_bytes(
                text if isinstance(text, bytes) else text.encode()
            )
        deck = root / "deck.spice"
        deck.write_text("* t\n" + "".join(f'.include "{root / n}"\n' for n in included))
        output = root / "cards.binpb"
        ran = subprocess.run(
            [
                _reader(),
                "--ngbehavior=hsa",
                *(option.format(root=root) for option in options),
                deck,
                output,
            ],
            cwd=root,
            capture_output=True,
            check=False,
        )
        written = output.read_bytes() if output.exists() else b""
        return ran, written, f"{root}/"


def _cards(
    files: Mapping[str, bytes | str],
    included: Sequence[str] = ("f.spice",),
    options: Sequence[str] = (),
) -> list[tuple[str, list[tuple[str, int, str]]]]:
    """Each card, but the deck's own, as (its text, its lines, each (its
    file, its number, its text)), of the reader's run (`_run`)."""
    ran, written, root = _run(files, included, options)
    assert ran.returncode == 0, ran.stderr.decode()
    found = []
    for card in cards_pb2.Cards.FromString(written).cards:
        # The files, as the reader names them, without the directory.
        lines = [
            (line.file.decode().removeprefix(root), line.number, line.text.decode())
            for line in card.lines
        ]
        if lines[0][0] != "deck.spice":
            found.append((card.text.decode(), lines))
    return found


def _texts(files: Mapping[str, bytes | str], **options: Sequence[str]) -> list[str]:
    return [text for text, _ in _cards(files, **options)]


class LinesTest(unittest.TestCase):
    def test_a_card_keeps_the_lines_that_ngspice_joins(self) -> None:
        """Across comments and blank lines, of each form, which it drops,
        without their end-of-line comments, in lower case, from the "+". The
        last continuation line of a file stays a comment too, which ngspice
        makes of a line that it joined."""
        text = "M0 d g s b NMOD w=w ; a comment\n* c\n\n$ c\n+ ad=0 $ c\n// c\n+ as=0\n"
        self.assertEqual(
            _cards({"f.spice": text}),
            [
                (
                    "m0 d g s b nmod w=w  ad=0  as=0",
                    [
                        ("f.spice", 1, "m0 d g s b nmod w=w"),
                        ("f.spice", 5, "+ ad=0"),
                        ("f.spice", 7, "+ as=0"),
                    ],
                ),
                ("* as=0", [("f.spice", 7, "* as=0")]),
            ],
        )

    def test_the_four_numbers_that_ngspice_gets_wrong(self) -> None:
        """The last card of an included file, the lines after a `.hdl` or
        `.biaschk` line, and the comment that marks an include keep their own
        files and numbers (keep_lines.patch); a library's would too, which a
        reading at depth 0 alone loads."""
        files = {
            "f.spice": "r1 a b 1\n.hdl x\nr2 a b 2\n.biaschk y\n\nr3 a b 3\n"
            '.include "g.spice"\nr4 a b 4\n',
            "g.spice": "\n\nr5 a b 5\n",
        }
        self.assertEqual(
            [(lines[0][0], lines[0][1], text) for text, lines in _cards(files)],
            [
                ("f.spice", 1, "r1 a b 1"),
                ("f.spice", 3, "r2 a b 2"),
                ("f.spice", 6, "r3 a b 3"),
                ("f.spice", 7, '*include "g.spice'),
                ("./g.spice", 3, "r5 a b 5"),
                ("f.spice", 7, '*end of: "g.spice'),
                ("f.spice", 8, "r4 a b 4"),
            ],
        )

    def test_a_continuation_of_another_file(self) -> None:
        """An included file's "+" line continues the card before the include,
        and a "+" after an include the included file's last card, across the
        comments that mark the include, which ngspice drops."""
        files = {
            "f.spice": '.param a=1\n.include "g.spice"\n+ c=3\n',
            "g.spice": "+ b=2\n.param d=4\n",
        }
        self.assertEqual(
            [(text, [(f, n) for f, n, _ in lines]) for text, lines in _cards(files)],
            [
                (".param a=1  b=2", [("f.spice", 1), ("./g.spice", 1)]),
                (".param d=4  c=3", [("./g.spice", 2), ("f.spice", 3)]),
                ("* c=3", [("f.spice", 3)]),
            ],
        )


class IncludeMarksTest(unittest.TestCase):
    def test_the_comments_around_an_include_are_marked(self) -> None:
        """Of the include's own line, in a file that a deck includes, and in
        one that that file includes, which ngspice's include of the file
        would otherwise reset."""
        ran, written, root = _run(
            {
                "f.spice": '* f\n.include "g.spice"\n',
                "g.spice": '* g\n.include "h.spice"\n',
                "h.spice": "r1 a b 1\n",
            },
            ["f.spice"],
        )
        self.assertEqual(ran.returncode, 0, ran.stderr)
        marked = [
            (card.text.decode(), card.lines[0].file.decode().removeprefix(root))
            for card in cards_pb2.Cards.FromString(written).cards
            if card.include
        ]
        self.assertEqual(
            marked,
            [
                (f'*include "{root}f.spice', "deck.spice"),
                ('*include "g.spice', "f.spice"),
                ('*include "h.spice', "./g.spice"),
                ('*end of: "h.spice', "./g.spice"),
                ('*end of: "g.spice', "f.spice"),
                (f'*end of: "{root.lower()}f.spice', "deck.spice"),
            ],
        )


class ReadingTest(unittest.TestCase):
    def test_no_rewrite_and_no_card_dropped(self) -> None:
        """The reader stops before inp_readall's rewrites: no `params:`, no
        braces, no `.func`, and a subcircuit and a model that no circuit uses
        are kept."""
        text = ".subckt NF d g s b W=1u L=1u\nm0 d g s b nmod w=w l=l\n.ends NF\n"
        text += ".model nmod nmos level=54\n.param p = agauss(0, 1, 1)\nr1 a b {p}\n"
        self.assertEqual(
            _texts({"f.spice": text}),
            [
                ".subckt nf d g s b w=1u l=1u",
                "m0 d g s b nmod w=w l=l",
                ".ends nf",
                ".model nmod nmos level=54",
                ".param p = agauss(0, 1, 1)",
                "r1 a b {p}",
            ],
        )

    def test_libraries_stay_cards(self) -> None:
        """A `.lib` reference, a section's definition and its `.endl` are
        cards, which ngspice expands only in a deck's own reading, in their
        own case."""
        self.assertEqual(
            _texts({"f.spice": ".LIB tt\n.lib 'x.spice' FF\n.ENDL tt\n"}),
            [".LIB tt", ".lib 'x.spice' FF", ".endl tt"],
        )

    def test_comments_that_ngspice_runs_or_makes(self) -> None:
        """Each comment that ngspice runs as a command begins with "*#"; a
        `.title` and an `.end` in an included file are comments, and so is a
        card that begins with ";" or one of =[]?()&%$"!:, with its
        continuations."""
        text = "*# alter r1 2\n## echo x\n;# echo y\n$# echo z\n  *#echo w\n"
        text += ".title *ng_script\n.end\n;c\n+ x=1\n(x\n"
        self.assertEqual(
            _texts({"f.spice": text}),
            [
                "*# alter r1 2",
                "*# echo x",
                "*# echo y",
                "*# echo z",
                "*#echo w",
                "*title *ng_script",
                "*end",
                "*c  x=1",
                "*x",
            ],
        )

    def test_commands(self) -> None:
        """A `.control` section's cards are read as commands, an end-of-line
        "$" a comment only before a blank."""
        text = "r1 a b 1 $c\n.control\necho $x ; c\nset a = 1 $ c\n.endc\n"
        self.assertEqual(
            _texts({"f.spice": text}),
            ["r1 a b 1", ".control", "echo $x", "set a = 1", ".endc"],
        )

    def test_control_characters(self) -> None:
        """A carriage return is dropped wherever it is, a NUL ends its line,
        and other control characters stay in the text."""
        text = b"r1 a b 1\r\nr2 a\rb 2\nr3 a b\x003\nr4 a\x0bb 4\n"
        self.assertEqual(
            _texts({"f.spice": text}),
            ["r1 a b 1", "r2 ab 2", "r3 a b", "r4 a\x0bb 4"],
        )

    def test_two_backslashes(self) -> None:
        """A line that ends with two backslashes is continued by the next,
        to which ngspice adds a "+"."""
        self.assertEqual(
            _cards({"f.spice": "r1 a b \\\\\n1\n"}),
            [
                ("r1 a b 1", [("f.spice", 1, "r1 a b"), ("f.spice", 2, "+1")]),
                ("*1", [("f.spice", 2, "*1")]),
            ],
        )

    def test_an_at_line_ends_the_file(self) -> None:
        self.assertEqual(_texts({"f.spice": "r1 a b 1\n@\nr2 a b 2\n"}), ["r1 a b 1"])

    def test_what_ngspice_cant_read_ends_the_reader(self) -> None:
        """With ngspice's message and a nonzero status, and no output."""
        for files, message in (
            ({"f.spice": '.include "missing.spice"\n'}, b"Could not find include file"),
            ({"f.spice": b"r1 a b \xff\n"}, b"UTF-8 syntax error"),
        ):
            with self.subTest(message=message):
                ran, written, _ = _run(files, ["f.spice"])
                self.assertNotEqual(ran.returncode, 0)
                self.assertIn(message, ran.stderr)
                self.assertEqual(written, b"")


class IncludeFormsTest(unittest.TestCase):
    def test_every_form_includes_the_file(self) -> None:
        """In each of include_forms.py's forms, the section holds
        scaled.spice's `.option`, line 1, a card of its own, as ngspice reads
        the include where it stands (cards_ngspice_test.py holds this to what
        it simulates)."""
        for label, lines in INCLUDES.items():
            with self.subTest(form=label):
                cards = _cards(
                    {"lib.spice": library(lines), "scaled.spice": SCALED},
                    ["lib.spice"],
                )
                self.assertIn(
                    (".option scale=2", [("./scaled.spice", 1, ".option scale=2")]),
                    cards,
                )
                texts = [text for text, _ in cards]
                self.assertLess(
                    texts.index(".param marker=1"), texts.index(".option scale=2")
                )
                self.assertLess(
                    texts.index(".option scale=2"), texts.index(".endl sec")
                )


class OptionsTest(unittest.TestCase):
    _FILES = {
        "f.spice": '.model m nmos\n.include "g.spice"\nr1 a b 1\n+ x=1\n',
        "g.spice": ".model n nmos\nr2 a b 2\n",
    }

    def test_files(self) -> None:
        """--file chooses the cards that hold a line of the file, as the deck
        names it, with the comments that ngspice puts around an include."""
        ran, written, _ = _run(self._FILES, ["f.spice"], ["--file={root}/never.spice"])
        self.assertEqual((ran.returncode, written), (0, b""))
        self.assertEqual(
            _texts(self._FILES, options=["--file={root}/f.spice"]),
            [
                ".model m nmos",
                '*include "g.spice',
                '*end of: "g.spice',
                "r1 a b 1  x=1",
                "* x=1",
            ],
        )

    def test_kinds(self) -> None:
        """--kind chooses the cards whose text begins with a prefix, case
        aside."""
        self.assertEqual(
            _texts(self._FILES, options=["--kind=.MODEL"]),
            [".model m nmos", ".model n nmos"],
        )


class EncodingTest(unittest.TestCase):
    def test_protobufs_own_encoding(self) -> None:
        """What the reader writes is what protobuf writes of what it reads,
        to the byte, of bytes that aren't UTF-8 too, in a comment."""
        files = {
            "f.spice": b"* \xff\nr1 a b 1\n+ x=1\n.subckt s a\n.ends\n"
            + b"* x\n" * 200,
        }
        ran, written, _ = _run(files, ["f.spice"])
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertEqual(
            cards_pb2.Cards.FromString(written).SerializeToString(), written
        )


def _definitions(path: Path, name: bytes) -> int:
    """How many functions named `name` the ELF file `path` defines, as its
    symbol table lists them."""
    data = path.read_bytes()
    shoff = struct.unpack_from("<Q", data, 0x28)[0]
    shentsize, shnum = struct.unpack_from("<HH", data, 0x3A)
    sections = [
        struct.unpack_from("<IIQQQQIIQQ", data, shoff + i * shentsize)
        for i in range(shnum)
    ]
    count = 0
    for _, kind, _, _, offset, size, link, _, _, _ in sections:
        if kind != 2:  # SHT_SYMTAB
            continue
        strings = sections[link][4]
        for at in range(offset, offset + size, 24):
            named, info, _, section, _, _ = struct.unpack_from("<IBBHQQ", data, at)
            if info & 0xF == 2 and section != 0:  # a function, defined
                end = data.index(b"\0", strings + named)
                count += data[strings + named : end] == name
    return count


class LinkTest(unittest.TestCase):
    def test_one_inp_read(self) -> None:
        """The reader's own, which it includes: libngspice's inpcom object,
        whose inp_read is static too, isn't linked beside it."""
        reader = _reader()
        if reader.read_bytes()[:5] != b"\x7fELF\x02":
            self.skipTest("not a 64-bit ELF file")
        self.assertEqual(_definitions(reader, b"inp_read"), 1)
        self.assertEqual(_definitions(reader, b"inp_readall"), 1)


if __name__ == "__main__":
    unittest.main()
