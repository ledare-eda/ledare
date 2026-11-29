# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks of what a drawing chose (choices.proto's `DiagramChoices`) against
the text that its places are in, which the choices' tests share: each
place's span, line and column found from the text alone, apart from the
report's own reading of the expansion's provenance (draw/choices.rs).

`assert_placed` holds every place to a whole piece of the text that makes
its name: a span that isn't empty, at the line and the column that its
start stands at, the column in characters, that is one label, or one call
after its label where it has one, its brackets closed at the span's end,
and that writes a label that the name is built of. `definition`,
`calls` and `occurrence` give a piece's span from the text alone, which a
test pins a place to (`assert_at`): a label's definition, `label :=
call(...)`, and each call of a word, over as many lines as it takes, and a
snippet on a line."""

from __future__ import annotations

import re
import unittest
from collections.abc import Iterator
from dataclasses import dataclass

from ledare.layout.stick.choices_pb2 import DiagramChoices, Place
from ledare.layout.stick.diagram_choices import EXISTING

# A label, a Python identifier, as Stick's front end reads one, Unicode
# letters among them; `str.isidentifier` holds a match to Python's rule.
_LABEL = re.compile(r"[^\W\d]\w*")


@dataclass(frozen=True)
class Span:
    """A piece of a text, in bytes, and where it starts, its line and its
    column, each from 1, the column in characters."""

    start: int
    end: int
    line: int
    column: int


def places(found: DiagramChoices) -> Iterator[Place]:
    """Each name of `found`'s records at its place, but a side's existing
    geometry, which no object holds."""
    for room in found.rooms:
        yield room.choice
        yield from (j.via for j in room.vias)
    for order in found.orders:
        yield from (order.first, order.second)
    for side in found.sides:
        yield side.via
        if side.other.name != EXISTING:
            yield side.other
    for gap in found.gaps:
        yield from (gap.upper, gap.lower)
    for frame_gap in found.frame_gaps:
        yield from (frame_gap.left, frame_gap.right)


def span(text: str, start: int, end: int) -> Span:
    """The piece of `text` from the character `start` to `end`, in bytes,
    and where it starts."""
    before = text[:start]
    return Span(
        len(before.encode()),
        len(text[:end].encode()),
        before.count("\n") + 1,
        start - (before.rfind("\n") + 1) + 1,
    )


def _closed(text: str, at: int) -> int | None:
    """The character just past the bracket that closes the one at `at`,
    strings skipped, a triple-quoted one whole, an escaped quote within
    one; None where none closes it."""
    depth = 0
    while at < len(text):
        for quote in ('"""', "'''", '"', "'"):
            if text.startswith(quote, at):
                at += len(quote)
                while at < len(text) and not text.startswith(quote, at):
                    at += 2 if text[at] == "\\" else 1
                at += len(quote)
                break
        else:
            if text[at] in "([{":
                depth += 1
            elif text[at] in ")]}":
                depth -= 1
                if depth == 0:
                    return at + 1
            at += 1
    return None


def _unit_end(text: str, start: int) -> int | None:
    """The character just past the piece of `text` that starts at `start`
    as a label, `label := call(...)` or `call(...)`: its label, or the
    bracket that closes its call; None where none starts there."""
    found = _LABEL.match(text, start)
    if found is None or not found[0].isidentifier():
        return None
    at = found.end()
    assigned = re.compile(r"\s*:=\s*").match(text, at)
    if assigned is not None:
        called = _LABEL.match(text, assigned.end())
        if called is None or not text.startswith("(", called.end()):
            return None
        return _closed(text, called.end())
    if text.startswith("(", at):
        return _closed(text, at)
    return at


def piece(text: str, start: int) -> Span:
    """The span of the piece of `text` that starts at the character
    `start`: a label, `label := call(...)` or `call(...)`."""
    end = _unit_end(text, start)
    assert end is not None, text[start : start + 40]
    return span(text, start, end)


def calls(text: str, word: str) -> list[Span]:
    """The span of each call of `word` in `text`, `word(...)`, in the
    order written, over as many lines as each takes."""
    return [
        piece(text, m.start())
        for m in re.finditer(rf"(?<![\w.]){re.escape(word)}\(", text)
    ]


def definition(text: str, label: str) -> Span:
    """The span of `label`'s one definition in `text`, `label := call(...)`,
    over as many lines as it takes."""
    found = [m.start() for m in re.finditer(rf"(?<!\w){re.escape(label)}\s*:=", text)]
    assert len(found) == 1, (label, found)
    end = _unit_end(text, found[0])
    assert end is not None, label
    return span(text, found[0], end)


def occurrence(text: str, line: int, snippet: str) -> Span:
    """The span of `snippet`'s first occurrence on `text`'s line `line`."""
    start = sum(len(t) + 1 for t in text.split("\n")[: line - 1])
    at = text.index(snippet, start)
    assert text.count("\n", start, at) == 0, (line, snippet)
    return span(text, at, at + len(snippet))


class ChoicesChecks(unittest.TestCase):
    def assert_placed(self, found: DiagramChoices, text: str) -> None:
        """Every name of `found` placed at a whole piece of `text`, its
        source, that writes a label that the name is built of."""
        data = text.encode()
        for place in places(found):
            self.assertLess(place.start, place.end, place)
            self.assertLessEqual(place.end, len(data), place)
            start = len(data[: place.start].decode())
            end = len(data[: place.end].decode())
            at = span(text, start, end)
            self.assertEqual((place.line, place.column), (at.line, at.column), place)
            self.assertEqual(_unit_end(text, start), end, place)
            parts = set(re.split(r"\W+", place.name))
            labels = {m[0] for m in _LABEL.finditer(text, start, end)}
            self.assertTrue(labels & parts, place)

    def assert_at(self, place: Place, at: Span, name: str | None = None) -> None:
        """`place` at `at`, named `name` where given."""
        self.assertEqual(
            (place.start, place.end, place.line, place.column),
            (at.start, at.end, at.line, at.column),
            place,
        )
        if name is not None:
            self.assertEqual(place.name, name)
