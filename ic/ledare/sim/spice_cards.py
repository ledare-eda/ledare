"""The PDKs' model text as ngspice reads it: its cards, each with the
lines of the text that it is made of, and their words.

It reads the PDKs' model files alone, which Ledare's copies split and edit
(ic/ledare/pdk/sections.py, ic/ledare/pdk/stress_models.py,
ic/ledare/pdk/mismatch_models.py) and whose model bins Ledare extracts
(ic/ledare/pdk/model_bins_extraction.py), so that those can't read one text
in two ways. A module of SPICE text, as an extracted layout's, isn't read
here: the netlister parses it by a strict grammar and writes it itself
(ic/ledare/circuit/external_spice.py). It follows ngspice's own reading
(src/frontend/inpcom.c), in batch mode with `ngbehavior=hsa`, as Ledare
runs it, outside `.control` sections, of a file or a part of one that isn't
a deck's first line, its title:

- A text's lines are what is between its "\\n"s, without the blanks and
  tabs that begin them and without any "\\r" (`readline`), or a byte
  order mark after them; a line that is then empty is none, and so is one
  that begins with `.hdl` or `.biaschk`. A line that begins with "@" ends
  the file, which `read` refuses, as the cards after it would be lost, and
  so it refuses `.control` and `.endc`, between which ngspice reads
  commands by other rules. `.end`, but for `.ends`, `.endl` and the like,
  begins a comment line.
- What ngspice gives a meaning to that the reader would take as a
  comment, `read` refuses, line by line: a line whose second character,
  after blanks and tabs, is "#", as ngspice runs one that begins with
  "*#" as a command (inp.c, `inp_spsource`), and turns the first
  character of some others into "*", such as "#", ";" and "$"; a `.title`,
  whose title replaces the deck's first line, by which ngspice reads the
  deck as commands (`*ng_script`) or skips its preprocessing (`* expanded
  deck of`); and a line that begins with `*ng_script`, by which a file's
  first line makes ngspice read it as commands.
- Within a line, `read` refuses a "\\r" before its end, which ngspice drops,
  joining what is around it, and every other ASCII control character but a
  tab: a NUL, at which ngspice's C strings end the line, so that ngspice
  reads less of it than the reader would, and the others, such as a form
  feed or a vertical tab, which its steps take as a blank in some places
  and not in others.
- ngspice reads a line that begins with `.inc` (`.include`, `.inc`,
  `.incpslt` and any other, in any case) as an include, as it reads the
  line, and one that begins with `.lib` as a library's section, once it has
  read the deck, both before it joins continuations and drops comments
  (`inp_read`, `expand_section_references`), so that the included cards
  are cards of the text that the reader doesn't see, which a continuation
  line, or a card that ngspice drops with its continuations, can't hide.
  Where a caller reads text whose every card it must know, `read` refuses
  such a line (`includes`); where it follows the includes, as the copies of
  the models do, it refuses one that isn't `.include`, `.inc` or `.lib`,
  or that the reader would take as a continuation, or a card continued,
  where ngspice reads it as an include where it stands.
- A line that ends with two backslashes, but for blanks, is continued by
  the next that isn't empty, as if that began with "+", unless it begins
  with "*" or "$" (`chk_for_line_continuation`). `read` refuses a text
  whose last line is continued so, as it would continue what follows it.
- An end-of-line comment is cut off with the blanks before it
  (`inp_stripcomments_line`): from a ";" after the line's first
  character, but not right after a quoted string, at a "//", or at a "$"
  after a blank, a tab or a comma, each outside quotes. A line that is
  then empty, or that begins with "#" or "*", is a comment line.
- A line whose first character after blanks, control characters and
  non-ASCII ones, which C's signed `char` takes as blanks, is "*", "#" or
  "$", or that has none, is a comment line too; one whose first is "+"
  continues the card before it, across comment lines and blank ones, its
  "+" a blank (`inp_stitch_continuation_lines`). `read` refuses one with
  more than its "+" that continues no card of the text, as it would
  continue what comes before the text.
- A card that begins with ";", or with one of `=[]?()&%$"!:,`, is then a
  comment, with the continuations that it took (`inp_check_syntax`):
  `Card.dropped`.

A card's words are as ngspice splits them (`inp_remove_ws`): at blanks,
but not within quotes or braces, and a name, its "=" and its value are one
word across the blanks between them (`words`). ngspice reads names
regardless of case, so a word keeps the text's case and an assignment's
name is in lower case. Where an element's card may be read otherwise than
as its name, its positional words and its parameters, `element` refuses
it, for callers that must know what ngspice simulates.

It reads cards and their words, and no more: what ngspice makes of a
card's content after it has read the cards, as of a `.param`'s expression,
a `.model`'s parameters or an `.option`, is its callers' to check, and so is
whether a file that an include names is read as they read it.
"""

from __future__ import annotations

import re
from dataclasses import dataclass

# What ngspice's `readline` drops at a line's start.
_BLANKS = " \t"
# What its isspace takes as a blank within a line, once "\r" and "\n" are
# gone. `read` refuses the vertical tab and the form feed, as every ASCII
# control character but the tab.
_SPACE = " \t\v\f"
# The lines that include a file or a library's section, as the reader
# follows them (ic/ledare/pdk/sections.py).
_INCLUDE = re.compile(r"\.(include|inc|lib)(\s|$)")
# The ASCII control characters that `read` refuses: all but a tab, a
# newline and a carriage return, which it takes as ngspice does.
_CONTROL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")
# The first characters of a card that ngspice then takes as a comment.
_DROPPED = frozenset('=[]?()&%$"!:,\f;')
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
    """SPICE text that ngspice may read otherwise than the reader would."""


@dataclass(frozen=True)
class Card:
    """A card as ngspice reads it.

    `text` is its line and its continuation lines, each from its first
    character after blanks and tabs, with each continuation's "+" a
    blank, without end-of-line comments, the blanks before them and the
    blanks that end a line. `spans` are, of its line and of each of its
    continuation lines, in order, the line's index, in the text's lines at
    each "\\n", and the columns, from and to, of what the card takes of
    it. `commented` is whether ngspice cut an end-of-line comment off one
    of them, and `dropped` whether it then takes the card for a comment,
    with its continuations."""

    text: str
    spans: tuple[tuple[int, int, int], ...]
    commented: bool
    dropped: bool

    @property
    def lines(self) -> tuple[int, ...]:
        """The indices of its line and of its continuation lines."""
        return tuple(index for index, _, _ in self.spans)

    @property
    def continued(self) -> bool:
        """Whether the card is of more than one line."""
        return len(self.spans) > 1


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
    """A card read as an element's or a command's: its positional words,
    the first its name or its command, the last, of an element, its
    subcircuit or its model, and then its parameters, by their names in
    lower case, in order."""

    card: Card
    words: tuple[Word, ...]
    positional: tuple[Word, ...]
    parameters: dict[str, Word]

    @property
    def cell(self) -> Word:
        """The last positional word: an X element's subcircuit, an M
        element's model."""
        return self.positional[-1]


def _skipped(c: str) -> bool:
    """Whether ngspice's stitching skips `c` before a line's first
    character: a blank or a control character, or a byte of a non-ASCII
    one, which C's signed `char` takes as below " "."""
    return ord(c) <= 32 or ord(c) >= 128


def _continues(line: str) -> tuple[str, bool]:
    """`line` with the two backslashes that end it, but for blanks, as
    blanks, and whether there were (`chk_for_line_continuation`)."""
    if line[0] in "*$":
        return line, False
    end = len(line.rstrip(_SPACE))
    if end >= 2 and line[end - 2 : end] == "\\\\":
        return f"{line[: end - 2]}  {line[end:]}", True
    return line, False


def _uncommented(line: str) -> tuple[str, bool]:
    """`line` as `inp_stripcomments_line` leaves it, and whether it cut an
    end-of-line comment off it: without that comment, the blanks before it
    and the blanks that end the line, or, where it is a comment from its
    first character, or begins with "#" or "*", beginning with "*"."""
    if line[0] == "*":
        return line, False
    if line[0] == "#":
        return f"*{line[1:]}", False
    # As ngspice's loop: `at` is the index after the current character.
    at, n, cut = 0, len(line), False
    while at < n:
        c = line[at]
        at += 1
        if c in "\"'":
            while at < n and (line[at] != c or line[at - 1] == "\\"):
                at += 1
            if at < n:
                at += 1
            continue
        if at < n and line[at] == ";":
            cut = True
            break
        if c == "$":
            if at >= 2 and line[at - 2] in " ,\t":
                at -= 1
                cut = True
                break
        elif c == "/" and at < n and line[at] == "/":
            at -= 1
            cut = True
            break
    end = len(line[:at].rstrip(_BLANKS))
    if end == 0:
        return f"*{line[1:]}", False
    return line[:end], cut


def read(text: str, includes: bool = True) -> list[Card]:
    """The cards of `text`, as ngspice reads them (see the module's
    docstring). Raises CardError where ngspice would read past the text or
    by other rules, for a "\\r" within a line, for any other ASCII control
    character but a tab, for a line whose second character is "#", and for
    a title or a script's first line; and for a line that ngspice reads as
    an include or a library's section, line by line, before it joins
    continuations or drops comments: without `includes`, every one, and
    with them, one that isn't `.include`, `.inc` or `.lib` or a card of its
    own."""
    # Each line that ngspice keeps: its index, the column in it of the
    # first character of the text that ngspice keeps, that text, and
    # whether it begins with a "+" that a line before it continuing to it
    # gave it, which isn't in the line.
    kept: list[tuple[int, int, str, bool]] = []
    continuing = False
    # The lines that ngspice reads as includes or libraries' sections.
    included: set[int] = set()
    raw = text.split("\n")
    for index, whole in enumerate(raw):
        control = _CONTROL.search(whole)
        if control is not None:
            raise CardError(
                f"line {index + 1} holds the control character {control.group()!r}, "
                "which ngspice's reading ends a line at, or takes as a blank in some "
                f"places and not in others: {whole!r}"
            )
        if "\r" in whole.rstrip("\r"):
            raise CardError(
                f"line {index + 1} holds a carriage return, which ngspice drops, "
                f"joining what is around it: {whole!r}"
            )
        whole = whole.rstrip("\r")
        line = whole.lstrip(_BLANKS)
        start = len(whole) - len(line)
        if line.startswith("\ufeff"):
            line, start = line[1:], start + 1
        lowered = line.lower()
        if line[1:2] == "#":
            raise CardError(
                f"line {index + 1} has a # second, so that ngspice runs it as a "
                "command, where its first character is *, or one that it turns into "
                f"*, as #, ; or $: {line}"
            )
        if lowered.startswith((".title", "*ng_script")):
            raise CardError(
                f"line {index + 1} gives the deck a title, or begins a file as a "
                "script, by which ngspice reads the deck as commands or skips its "
                f"preprocessing: {line}"
            )
        if lowered.startswith((".inc", ".lib")):
            if not includes:
                raise CardError(
                    f"line {index + 1} includes a file, or a library's section, which "
                    "ngspice reads before it joins continuations or drops comments, "
                    f"whose cards the reader doesn't see: {line}"
                )
            if not _INCLUDE.match(lowered):
                raise CardError(
                    f"line {index + 1} includes a file, or a library's section, as "
                    f"`.include`, `.inc` and `.lib` don't spell it: {line}"
                )
            included.add(index)
        if not line or lowered.startswith((".hdl", ".biaschk")):
            continue
        if line[0] == "@":
            raise CardError(
                f"line {index + 1} begins with @, where ngspice stops reading: {line}"
            )
        if lowered.startswith((".control", ".endc")):
            raise CardError(
                f"line {index + 1} begins a .control section, which ngspice reads "
                f"by other rules: {line}"
            )
        if lowered.startswith(".end") and (len(line) == 4 or line[4] in _SPACE):
            line = f"*{line[1:]}"
        virtual = continuing
        if continuing:
            line = f"+{line}"
        line, continuing = _continues(line)
        kept.append((index, start, line, virtual))
    if continuing:
        raise CardError(
            "the text's last line ends with two backslashes, which would continue "
            f"what follows it: {raw[kept[-1][0]]}"
        )
    found: list[Card] = []
    for index, start, line, virtual in kept:
        line, cut = _uncommented(line)
        first = next((i for i, c in enumerate(line) if not _skipped(c)), len(line))
        lead = line[first:]
        if not lead or lead[0] in "*#$":
            continue
        # The column in the line of the text's first character.
        offset = start - virtual
        if lead[0] == "+":
            if not found:
                if lead[1:].strip(_SPACE):
                    raise CardError(
                        f"line {index + 1} continues no card of the text, so it "
                        f"would continue what comes before it: {line}"
                    )
                continue
            card = found[-1]
            span = (index, max(start, offset + first), offset + len(line))
            found[-1] = Card(
                f"{card.text} {lead[1:]}",
                (*card.spans, span),
                card.commented or cut,
                card.dropped,
            )
            continue
        span = (index, start, start + len(line))
        found.append(Card(line, (span,), cut, line[0] in _DROPPED))
    # ngspice expands an include as it reads the line, before it joins
    # continuations or drops comments: so that the reader sees it where
    # ngspice inserts the cards, each is a card of its own.
    alone = {card.lines[0] for card in found if not card.continued}
    stray = sorted(included - alone)
    if stray:
        raise CardError(
            f"line {stray[0] + 1} includes a file, or a library's section, but is a "
            "continuation line, which two backslashes before it make it, or is "
            f"continued: {raw[stray[0]]}"
        )
    return found


def code(text: str) -> list[tuple[int, int] | None]:
    """Of each of `text`'s lines at each "\\n", the columns, from and to,
    of what ngspice reads of it as a part of a card (`Card.spans`), or
    None where it reads none: of a blank line, a comment line, or a line
    of a card that it takes for a comment."""
    found: list[tuple[int, int] | None] = [None] * len(text.split("\n"))
    for card in read(text):
        if not card.dropped:
            for index, begin, end in card.spans:
                found[index] = (begin, end)
    return found


def words(card: Card | str) -> list[Word]:
    """The words of `card`, or of a card's text, as ngspice splits them
    (see the module's docstring). Raises CardError for a quote or a brace
    without its closing one."""
    text = card.text if isinstance(card, Card) else card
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


def element(card: Card) -> Element:
    """`card` read as an element's, or as a command's with positional words
    and parameters, as `.subckt` and `.param`, for a caller that must know
    what ngspice simulates. Raises CardError where ngspice may read it
    otherwise: a card that ngspice takes as a comment; one with a control
    character, a non-ASCII one, a double quote or a backslash; a
    positional word that isn't plain, as ngspice removes parentheses
    around an element's nodes and takes `params:` otherwise; a positional
    word after a parameter; a parameter whose name isn't one, whose value
    isn't plain or one quoted or braced expression, or that it gives
    twice."""
    text = card.text
    if card.dropped:
        raise CardError(f"ngspice takes the card for a comment: {text}")
    if re.search(r"[^\t\x20-\x7e]|[\"\\]", text):
        raise CardError(
            "a card with a control character, a non-ASCII one, a double quote or "
            f"a backslash: {text}"
        )
    found = words(card)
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
    return Element(card, tuple(found), tuple(positional), parameters)
