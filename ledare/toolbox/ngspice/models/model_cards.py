# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The PDKs' model text as ngspice's own reader reads it: its cards, each
with the lines of its files that it is made of, and a card's words.

Ledare's copies of a PDK's models split and edit its model files
(sections.py, stress_models.py, mismatch_models.py), and the model bins'
extraction reads the copies (model_bins_extraction.py), through `read`: it
runs the card reader, @ngspice//:cards (third_party/ngspice/cards.c), which is
ngspice's own reading of a deck, built from the simulator's source, on a
deck that includes the files, and reads its cards (cards.proto). The reader
reads them as ngspice reads a file that a deck includes: each include where
its line stands, end-of-line comments stripped, continuation lines joined,
in lower case but for `.lib` and `.inc...` lines, and `.lib` references
left as cards, which a deck expands as it loads the sections. Of each card,
it gives the lines that it was made of, each with its file and its number,
and what ngspice kept of it, which `read` finds in the file: from the
line's first character after blanks and tabs (and a byte order mark), case
aside, so that an edit lands on the line where ngspice reads it (`Line`).

`read` refuses what Ledare doesn't expect of a PDK's model text, as a
refusal of a card rather than a model of ngspice's reading:

- a card whose second character is "#", as ngspice runs one that begins
  with "*#" as a command (inp.c, `inp_spsource`), which every comment
  that ngspice turns into one becomes ("##", ";#", "$#"), and a card of
  any other kind would where a later step comments it out by its first
  character;
- `.control` and `.endc`, between which ngspice reads commands, a line
  that begins with `*ng_script`, by which a file's first line has ngspice
  read the file as commands, and `.macro` and `.eom`, which a later step
  makes `.subckt` and `.ends` of;
- a card that begins with "+", which continues no card of its file, so
  that what it continues would be what comes before the file in a deck;
- of a card that isn't a comment, a line of a file other than its first
  line's, as a continuation that a file includes; a line that isn't in its
  file as ngspice read it, case aside, up to an end-of-line comment, as
  where two backslashes continue a line, a carriage return within one
  joins what is around it, or `.incpslt` reads a file in another
  compatibility; and a line that holds an ASCII control character but a
  tab, or a carriage return before its end.

A comment isn't held to its lines: ngspice ignores it, as it ignores a
`.title` or an `.end` in a file that a deck includes. Where a caller must
know every card of a part of a file, as the copy's edits must, it refuses
there the comments that ngspice puts around an include's cards, which the
reader marks (`Card.include`), and a card of another file, as one that a
continuation across an include makes.

A card's words (`words`, `element`) are Ledare's reading, not ngspice's:
ngspice splits a card into its words in a later step (`inp_remove_ws`),
which the reader stops before. `element` reads a card that names a device
and gives its parameters, refusing every form whose words could be read
otherwise, and commit df0219ff0's read-back holds what ngspice simulated of the stress
copy's edit of such a card (ledare/sim/readback.py).
"""

from __future__ import annotations

import functools
import os
import re
import subprocess
import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from third_party.ngspice import cards_pb2

_READER = "ngspice/cards"
# What `read` refuses of a card's text, which a reading of some kinds of
# card asks the reader for too.
_REFUSED = (".control", ".endc", ".macro", ".eom", "*ng_script", "*#", "+")
# The ASCII control characters that `read` refuses in a card's line: all but
# a tab, a newline and a carriage return, which ngspice drops.
_CONTROL = re.compile(rb"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")
_BOM = b"\xef\xbb\xbf"
_SPACE = " \t\v\f"
# A parameter's name.
_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
# A positional word, or a parameter's bare value, that ngspice reads as it
# stands: no quote, brace, parenthesis, comma, "=", "$", backslash or
# colon.
_PLAIN = re.compile(r"[^\s'\"{}()=,$\\:]+")
# A parameter's quoted or braced value, one expression without quotes or
# braces inside it.
_EXPRESSION = re.compile(r"'[^'{}\"\\]*'|\{[^'{}\"\\]*\}")


class CardError(ValueError):
    """Model text that ngspice can't read, or that it reads in a way that
    Ledare doesn't expect."""


@dataclass(frozen=True)
class Line:
    """A line of a file that a card is made of: its file, its number from
    1, and what ngspice kept of it (`kept`); and, where `kept` stands in
    the file's line (`whole`), from `start`, case aside, the columns of it
    there (`span`), and the line's text there (`written`)."""

    file: Path
    number: int
    kept: bytes
    # The file's line, where ngspice kept it as it stands, else None.
    whole: bytes | None
    start: int

    @property
    def text(self) -> str:
        """What ngspice kept of the line."""
        return _decoded(self.kept)

    @property
    def span(self) -> tuple[int, int] | None:
        """The columns, from and to, of what ngspice kept of the line in the
        file's line, decoded as Ledare decodes model text, or None where
        ngspice read the line otherwise than as it stands, as it reads an
        include's line or turns a comment's first character into "*"."""
        if self.whole is None:
            return None
        end = self.start + len(self.kept)
        return len(_decoded(self.whole[: self.start])), len(_decoded(self.whole[:end]))

    @property
    def written(self) -> str | None:
        """The text of the file's line that ngspice kept, in its own case,
        or None where ngspice read the line otherwise than as it stands."""
        if self.whole is None:
            return None
        return _decoded(self.whole[self.start : self.start + len(self.kept)])


@dataclass(frozen=True)
class Card:
    """A card as ngspice reads it: its text, its line and its continuation
    lines joined, each "+" a blank, without end-of-line comments, in lower
    case but for `.lib` and `.inc...` lines; and those lines, in order."""

    text: str
    lines: tuple[Line, ...]
    # Whether it is one of the two comments that ngspice puts around an
    # include's cards, of the include's own line.
    include: bool = False

    @property
    def comment(self) -> bool:
        """Whether ngspice ignores the card: its own comments, and what it
        makes comments of."""
        return self.text.startswith("*")

    @property
    def file(self) -> Path:
        """The file of the card's first line."""
        return self.lines[0].file

    @property
    def continued(self) -> bool:
        """Whether the card is made of more than one line."""
        return len(self.lines) > 1

    @property
    def command(self) -> str:
        """The card's first word in lower case, or "" for a comment."""
        words = self.text.split(None, 1)
        return words[0].lower() if words and not self.comment else ""

    def where(self) -> str:
        """The card's file and line, for an error."""
        return f"{self.file}:{self.lines[0].number}"


@dataclass(frozen=True)
class Word:
    """A word of a card's text, from `start` to `end`: a positional word,
    whose `name` is "" and `value` the word, or an assignment, `name=value`,
    across any blanks around its "=", its name in lower case."""

    text: str
    name: str
    value: str
    start: int
    end: int


@dataclass(frozen=True)
class Element:
    """A card's text read as an element's or a command's: its positional
    words, the first its name or its command, the last, of an element, its
    subcircuit or its model, and then its parameters, by their names in
    lower case, in order."""

    text: str
    words: tuple[Word, ...]
    positional: tuple[Word, ...]
    parameters: dict[str, Word]

    @property
    def cell(self) -> Word:
        """The last positional word: an X element's subcircuit, an M
        element's model."""
        return self.positional[-1]


@functools.cache
def _reader() -> str:
    files = runfiles.Create()
    path = files.Rlocation(_READER) if files is not None else None
    if path is None or not Path(path).exists():
        raise CardError(
            f"the card reader ({_READER}) is not in the runfiles; depend on "
            "//ledare/toolbox/ngspice/models:model_cards"
        )
    return path


def ngbehavior(spiceinit: Sequence[str]) -> str | None:
    """The compatibility that `spiceinit`, a descriptor's ngspice setup,
    selects (`set ngbehavior=...`), if any: its last."""
    found = None
    for line in spiceinit:
        if match := re.match(r"\s*set\s+ngbehavior\s*=\s*(\S+)", line):
            found = match.group(1)
    return found


def read(
    paths: Sequence[Path],
    behaviour: str | None,
    own: bool = False,
    kinds: Sequence[str] = (),
) -> list[Card]:
    """The cards of a deck that includes `paths` in order, as ngspice reads
    it in the compatibility `behaviour` (`ngbehavior`), but for the deck's
    own: with `own`, only the cards that hold a line of one of `paths`, and
    with `kinds`, only those whose text begins with one of them, case aside,
    and with what `read` refuses (see the module's docstring). Raises
    CardError where ngspice can't read them or `read` refuses one."""
    named = [str(Path(path).absolute()) for path in paths]
    for name in named:
        if '"' in name or "\n" in name:
            raise CardError(f"a model file's path that a deck can't name: {name!r}")
    kinds = [*kinds, *_REFUSED] if kinds else []
    with tempfile.TemporaryDirectory() as directory:
        deck = Path(directory) / "deck.spice"
        deck.write_text("* ledare\n" + "".join(f'.include "{n}"\n' for n in named))
        output = Path(directory) / "cards.binpb"
        ran = subprocess.run(
            [
                _reader(),
                *([f"--ngbehavior={behaviour}"] if behaviour else []),
                *(f"--file={name}" for name in (named if own else [])),
                *(f"--kind={kind}" for kind in kinds),
                str(deck),
                str(output),
            ],
            cwd=directory,
            capture_output=True,
            check=False,
        )
        if ran.returncode != 0:
            printed = ran.stderr.decode("utf-8", errors="replace").strip()
            raise CardError(f"ngspice can't read {', '.join(named)}: {printed[-2000:]}")
        parsed = cards_pb2.Cards.FromString(output.read_bytes())
        own_deck = _normal(str(deck))
    texts = _Texts()
    found: list[Card] = []
    for card in parsed.cards:
        lines = tuple(texts.line(line) for line in card.lines)
        if lines[0].file == own_deck:
            continue
        found.append(_checked(Card(_decoded(card.text), lines, card.include)))
    return found


@dataclass(frozen=True)
class Reading:
    """The cards of the file `path` that hold a line of it (`read_file`),
    and the file's text, as Ledare decodes model text."""

    path: Path
    text: str
    cards: list[Card]

    def own(self, line: Line) -> bool:
        """Whether `line` is of the file."""
        return line.file == self.path


def read_file(path: Path, behaviour: str | None) -> Reading:
    """The cards of the file `path` (`read`, `own`)."""
    named = _normal(str(Path(path).absolute()))
    text = _decoded(named.read_bytes())
    return Reading(named, text, read([named], behaviour, own=True))


def _normal(path: str) -> Path:
    return Path(os.path.normpath(path))


def _decoded(text: bytes) -> str:
    return text.decode("utf-8", errors="surrogateescape")


class _Texts:
    """The lines of the files that a reading's cards are made of, each file
    read once."""

    def __init__(self) -> None:
        # Each file, by its name as the reader gives it, and its lines.
        self._files: dict[bytes, tuple[Path, list[bytes]]] = {}

    def line(self, line: cards_pb2.Line) -> Line:
        """`line` of a card, found in its file (see `Line`)."""
        if line.file not in self._files:
            file = _normal(_decoded(line.file))
            try:
                self._files[line.file] = (file, file.read_bytes().split(b"\n"))
            except OSError:
                self._files[line.file] = (file, [])
        file, lines = self._files[line.file]
        kept = line.text
        if not 1 <= line.number <= len(lines):
            return Line(file, line.number, kept, None, 0)
        whole = lines[line.number - 1]
        start = len(whole) - len(whole.lstrip(b" \t"))
        if whole.startswith(_BOM, start):
            start += len(_BOM)
        if whole[start : start + len(kept)].lower() != kept.lower():
            return Line(file, line.number, kept, None, 0)
        return Line(file, line.number, kept, whole, start)


def _checked(card: Card) -> Card:
    """`card`, unless `read` refuses it (see the module's docstring)."""
    text, lowered = card.text, card.text.lower()
    if text[1:2] == "#":
        raise CardError(
            f"{card.where()}: a card whose second character is #, which ngspice "
            f"runs as a command where its first is *: {text}"
        )
    if lowered.startswith(_REFUSED[:5]):
        raise CardError(
            f"{card.where()}: a command, a section of commands or a macro, which "
            f"ngspice reads otherwise than as a model's card: {text}"
        )
    if text.startswith("+"):
        raise CardError(
            f"{card.where()}: a continuation of no card of its file, which would "
            f"continue what comes before the file in a deck: {text}"
        )
    if card.comment:
        return card
    first = card.file
    for line in card.lines:
        # A reading's lines of one file share its path.
        if line.file is not first and line.file != first:
            raise CardError(
                f"{card.where()}: a card that a line of another file continues, "
                f"{line.file}:{line.number}: {text}"
            )
        if line.whole is None:
            raise CardError(
                f"{line.file}:{line.number}: a line of a card that ngspice reads "
                f"otherwise than as it stands, as {line.text!r}"
            )
        whole = line.whole
        assert whole is not None
        control = _CONTROL.search(whole)
        held = control.group() if control is not None else b"\r"
        if control is not None or b"\r" in whole.rstrip(b"\r"):
            raise CardError(
                f"{line.file}:{line.number}: a line of a card that holds the "
                f"control character {held!r}, at which ngspice ends a line, which "
                "it drops, or which its steps take as a blank in some places and "
                "not in others"
            )
    return card


def words(text: str) -> list[Word]:
    """The words of a card's `text`, as Ledare reads them: at blanks, but
    not within quotes or braces, and a name, its "=" and its value one word
    across the blanks between them. A word keeps the text's case and an
    assignment's name is in lower case. Raises CardError for a quote or a
    brace without its closing one."""
    spans: list[tuple[int, int]] = []
    at, n = 0, len(text)
    while at < n:
        if text[at] in _SPACE:
            at += 1
            continue
        start, depth, quote = at, 0, ""
        while at < n:
            c = text[at]
            if quote:
                if c == quote:
                    quote = ""
            elif c in "'\"":
                quote = c
            elif c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth < 0:
                    raise CardError(f"a }} without its {{: {text}")
            elif c in _SPACE and not depth:
                break
            at += 1
        if quote or depth:
            raise CardError(
                f"a {'quote' if quote else 'brace'} without its closing one: {text}"
            )
        # A name, its "=" and its value are one word across blanks.
        if spans and ("=" in (text[start], text[spans[-1][1] - 1])):
            spans[-1] = (spans[-1][0], at)
        else:
            spans.append((start, at))
    found = []
    for start, end in spans:
        word = text[start:end]
        equals = _assignment(word)
        if equals is None:
            found.append(Word(word, "", word, start, end))
        else:
            name, value = word[:equals].rstrip(_SPACE), word[equals + 1 :]
            found.append(Word(word, name.lower(), value.lstrip(_SPACE), start, end))
    return found


def _assignment(word: str) -> int | None:
    """The index of the first "=" of `word` outside quotes and braces, if
    it has one and a name before it."""
    depth, quote = 0, ""
    for at, c in enumerate(word):
        if quote:
            if c == quote:
                quote = ""
        elif c in "'\"":
            quote = c
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
        elif c == "=" and not depth:
            return at if at else None
    return None


def element(text: str) -> Element:
    """A card's `text` read as an element's, or as a command's with
    positional words and parameters, as `.subckt` and `.param`, for a
    caller that must know what ngspice simulates. Raises CardError where
    ngspice may read it otherwise: a comment; a control character, a
    non-ASCII one, a double quote or a backslash; a positional word that
    isn't plain, as ngspice removes parentheses around an element's nodes
    and takes `params:` otherwise; a positional word after a parameter; a
    parameter whose name isn't one, whose value isn't plain or one quoted
    or braced expression, or that it gives twice."""
    if text.startswith("*"):
        raise CardError(f"ngspice takes the card for a comment: {text}")
    if re.search(r"[^\t\x20-\x7e]|[\"\\]", text):
        raise CardError(
            "a card with a control character, a non-ASCII one, a double quote or "
            f"a backslash: {text}"
        )
    found = words(text)
    positional: list[Word] = []
    parameters: dict[str, Word] = {}
    for word in found:
        if not word.name:
            if parameters:
                raise CardError(f"a positional word after a parameter: {text}")
            if not _PLAIN.fullmatch(word.value):
                raise CardError(f"a word that ngspice may read otherwise: {text}")
            positional.append(word)
            continue
        if not _NAME.fullmatch(word.text[: len(word.name)]):
            raise CardError(f"a parameter without a name: {text}")
        if not (_PLAIN.fullmatch(word.value) or _EXPRESSION.fullmatch(word.value)):
            raise CardError(
                f"a parameter whose value ngspice may read otherwise: {text}"
            )
        if word.name in parameters:
            raise CardError(f"a parameter given twice, {word.name}: {text}")
        parameters[word.name] = word
    if not positional:
        raise CardError(f"a card without its name: {text}")
    return Element(text, tuple(found), tuple(positional), parameters)


def read_text(
    text: str,
    name: str = "model.spice",
    behaviour: str | None = "hsa",
    beside: Mapping[str, str] = {},
) -> Reading:
    """The cards of `text`, as `read_file` reads a file `name` that holds
    it, in a directory of its own with `beside`, files by their names
    relative to it, which it may include: for tests."""
    with tempfile.TemporaryDirectory() as directory:
        for other, held in {**beside, name: text}.items():
            path = Path(directory) / other
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(held.encode("utf-8", errors="surrogateescape"))
        return read_file(Path(directory) / name, behaviour)
