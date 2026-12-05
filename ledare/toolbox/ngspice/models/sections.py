# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each section of a PDK's model libraries in a file of its own.

A deck that loads a library's section with `.lib "<file>" <section>` makes
ngspice read the whole library, and every file that any of its sections
includes, before it keeps the one section: SKY130's sky130.lib.spice has
51 sections, each including the models of one corner, so loading its
typical corner read them all. So Ledare's copies of a PDK's models
(models.py) hold each section of every library in a file of its own,
`section_file(library, section)` (section_files.py), beside its library, which a deck
includes; and every `.lib` reference in their files, as GF180MCU's corner
sections make to the sections that hold its devices' models, is an
`.include` of the section's file. A section's file holds the section's
lines as they are, between its `.lib <section>` and its `.endl`, and is in
its library's directory, so that a path relative to the library is
relative to it too: ngspice then reads the same cards as from `.lib`, the
includes' too, as it reads a section's lines, and an include's, as it reads
any included file's (model_cards.py).

It reads the library's cards as ngspice reads them (model_cards.py), not
its lines: a `.lib` card with one word after it defines a section, which
the next `.endl` card ends, and one with two refers to a section of a
library. What Ledare doesn't know to mean the same in a section's own file
is an error, rather than a section that would simulate otherwise: within a
section, a card of any command but `.param`, `.lib`, `.model`, `.subckt`
and `.ends`, which are what the pinned PDKs' sections hold (an element, a
comment or what an include reads mean the same in any file); a section
defined within another, a `.endl` outside one, a section without its
`.endl` and two sections of one name; a `.lib` card that is neither a
definition nor a reference to a file by a relative path, as ngspice spells
them, or that isn't one line of its own, without an end-of-line comment,
as the split rewrites a reference's line whole; and a `.lib...` or
`.endl...` command that isn't `.lib` or `.endl` (`.libsave`).
"""

from __future__ import annotations

import re
from dataclasses import dataclass

from ledare.pdk.section_files import section_file
from ledare.toolbox.ngspice.models import model_cards

# What a section may hold: the commands of the pinned PDKs' sections. An
# element (a device or a subcircuit's instance), a comment, and what an
# include reads, mean the same in any file.
_COMMANDS = {".param", ".lib", ".model", ".subckt", ".ends"}
# A section's name, as a file's name takes it.
_NAME = re.compile(r"[A-Za-z0-9_.+-]+")


class SectionError(ValueError):
    """A model library that Ledare can't split into its sections' files."""


@dataclass(frozen=True)
class Library:
    """A model file split: its text with each `.lib` reference written as
    an `.include` of the section's file, the text of each section that it
    defines, by its name in lower case, and the sections that it refers
    to, as (the file as written, relative to this one's directory, the
    section)."""

    text: str
    sections: dict[str, str]
    references: tuple[tuple[str, str], ...]


def _operands(line: str, name: str) -> list[str]:
    """The operands of `.lib` line `line`, its file and section or its
    section alone, each quoted or not, as ngspice reads them."""
    rest = line.strip()[len(".lib") :]
    operands: list[str] = []
    while rest := rest.lstrip():
        if rest[0] in "'\"":
            end = rest.find(rest[0], 1)
            if end < 0:
                raise SectionError(
                    f"{name}: a .lib line without its closing quote: {line}"
                )
            operands.append(rest[1:end])
            rest = rest[end + 1 :]
        else:
            token = re.match(r"[^\s'\"]+", rest)
            assert token is not None
            operands.append(token.group())
            rest = rest[token.end() :]
    if not 1 <= len(operands) <= 2 or not _NAME.fullmatch(operands[-1]):
        raise SectionError(
            f"{name}: a .lib line that is neither a section's definition nor a "
            f"reference to one: {line}"
        )
    if len(operands) == 2 and re.match(r"[/~$\\]|[A-Za-z]:", operands[0]):
        raise SectionError(
            f"{name}: a .lib reference to a library that isn't a relative path, "
            f"whose sections' files Ledare can't name: {line}"
        )
    return operands


def _directive(
    card: model_cards.Card, reading: model_cards.Reading, lines: list[str], name: str
) -> str:
    """The text of `card`, a `.lib` or `.endl` card of the library `name`,
    whose lines are `lines`, as it stands: one line of the library, which
    ngspice reads whole, without an end-of-line comment."""
    line = card.lines[0]
    if card.continued or not reading.own(line):
        raise SectionError(
            f"{name}: a continuation of a .lib or .endl line, or one of another "
            f"file: {card.text}"
        )
    assert line.span is not None and line.written is not None
    if lines[line.number - 1][line.span[1] :].strip(" \t\r"):
        raise SectionError(
            f"{name}: a .lib or .endl line with an end-of-line comment: "
            f"{lines[line.number - 1]}"
        )
    return line.written


def split(reading: model_cards.Reading, name: str) -> Library | None:
    """The model file `name`, whose cards are `reading`'s, split (see
    `Library`), or None if it has no `.lib` card."""
    lines = reading.text.split("\n")
    out = list(lines)
    sections: dict[str, tuple[int, int]] = {}
    references: list[tuple[str, str]] = []
    # The section that the cards are in, by its name and its first line's
    # index.
    current: tuple[str, int] | None = None
    for card in reading.cards:
        command = card.command
        if command.startswith((".lib", ".endl")) and command not in (".lib", ".endl"):
            raise SectionError(
                f"{name}: a command that Ledare doesn't know: {card.text}"
            )
        if command == ".endl":
            _directive(card, reading, lines, name)
            if current is None:
                raise SectionError(f"{name}: a .endl outside a section: {card.text}")
            section, start = current
            sections[section] = (start, card.lines[0].number - 1)
            current = None
        elif command == ".lib":
            written = _directive(card, reading, lines, name)
            operands = _operands(written, name)
            index = card.lines[0].number - 1
            if len(operands) == 1:
                section = operands[0].lower()
                if current is not None:
                    raise SectionError(
                        f"{name}: section {operands[0]} is defined within another"
                    )
                if section in sections:
                    raise SectionError(f"{name}: two sections named {operands[0]}")
                current = (section, index + 1)
                sections[section] = (index + 1, index + 1)
            else:
                library, section = operands
                references.append((library, section))
                ending = "\r" if lines[index].endswith("\r") else ""
                out[index] = f'.include "{section_file(library, section)}"{ending}'
        elif (
            current is not None and command.startswith(".") and command not in _COMMANDS
        ):
            raise SectionError(
                f"{name}: a section holds a card that Ledare doesn't know to mean "
                f"the same in the section's own file: {card.text}"
            )
    if current is not None:
        raise SectionError(f"{name}: a section without its .endl")
    if not sections and not references:
        return None
    return Library(
        "\n".join(out),
        {
            section: "\n".join(out[start:end]) + "\n"
            for section, (start, end) in sections.items()
        },
        tuple(references),
    )
