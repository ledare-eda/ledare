"""Each section of a PDK's model libraries in a file of its own.

A deck that loads a library's section with `.lib "<file>" <section>` makes
ngspice read the whole library, and every file that any of its sections
includes, before it keeps the one section: SKY130's sky130.lib.spice has
51 sections, each including the models of one corner, so loading its
typical corner read them all. So Ledare's copies of a PDK's models
(models.py) hold each section of every library in a file of its own,
`section_file(library, section)`, beside its library, which a deck
includes; and every `.lib` reference in their files, as GF180MCU's corner
sections make to the sections that hold its devices' models, is an
`.include` of the section's file. A section's file holds the section's
lines as they are, between its `.lib <section>` and its `.endl`, and is in
its library's directory, so that a path relative to the library is
relative to it too: ngspice then reads the same lines as from `.lib`.

What Ledare doesn't know to mean the same in a section's own file is an
error, rather than a section that would simulate otherwise: within a
section, any command but `.param`, `.include`, `.inc`, `.lib`, `.model`,
`.subckt` and `.ends`, which are what the pinned PDKs' sections hold
(element, continuation and comment lines are taken as they are); in a
library, a line that begins with "@", where ngspice stops reading the
file; a section defined within another, a `.endl` outside one, a section
without its `.endl` and two sections of one name; a `.lib` line that is
neither a definition nor a reference to a file by a relative path, as
ngspice spells them, that is indented or that a continuation line extends
(across comment lines, which begin with "*", "$" or "#", as ngspice joins
it); and a `.lib...` or `.endl...` command that isn't `.lib` or `.endl`
(`.libsave`).
"""

from __future__ import annotations

import re
from dataclasses import dataclass

# What a section may hold: the commands of the pinned PDKs' sections. An
# element (a device or a subcircuit's instance), a continuation or a
# comment line means the same in any file.
_COMMANDS = {".param", ".include", ".inc", ".lib", ".model", ".subckt", ".ends"}
# A section's name, as a file's name takes it.
_NAME = re.compile(r"[A-Za-z0-9_.+-]+")
# What begins a comment line, after blanks and control characters (`_lead`).
_COMMENTS = "*$#"


class SectionError(ValueError):
    """A model library that Ledare can't split into its sections' files."""


def section_file(library: str, section: str) -> str:
    """The file that holds `section` of `library`, a path as the descriptor
    or a `.lib` reference names the library, beside it. ngspice matches
    sections' names regardless of case, so the file's name is in lower
    case."""
    return f"{library}.{section.lower()}.section"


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


def _command(line: str) -> str:
    """The command of `line`, in lower case, or "" for any other line."""
    stripped = line.strip()
    return stripped.split(None, 1)[0].lower() if stripped.startswith(".") else ""


def _lead(line: str) -> str:
    """`line` from its first character after blanks and control characters,
    where ngspice tells a comment and a continuation line from a card."""
    return line.lstrip("".join(map(chr, range(33))))


def split(text: str, name: str) -> Library | None:
    """`text`, the model file `name`, split (see `Library`), or None if it
    has no `.lib` line."""
    if not re.search(r"^\s*\.lib", text, re.IGNORECASE | re.MULTILINE):
        return None
    out: list[str] = []
    sections: dict[str, list[str]] = {}
    references: list[tuple[str, str]] = []
    current: list[str] | None = None
    # Whether the last line of SPICE was a .lib or a .endl, which a
    # continuation line would extend.
    directive = False
    for line in text.split("\n"):
        command, lead = _command(line), _lead(line)
        if lead.startswith("@"):
            raise SectionError(
                f"{name}: a line that begins with @, where ngspice stops reading "
                f"the library: {line}"
            )
        if lead.startswith("+") and directive:
            raise SectionError(
                f"{name}: a continuation of a .lib or .endl line: {line}"
            )
        # ngspice joins a continuation line to the last line before it that
        # is neither blank nor a comment.
        if lead and lead[0] not in _COMMENTS:
            directive = command in (".lib", ".endl")
        if command.startswith((".lib", ".endl")) and (
            command not in (".lib", ".endl") or line[0].isspace()
        ):
            # ngspice reads neither an indented .lib nor a .libsave as Ledare would.
            raise SectionError(f"{name}: a command that Ledare doesn't know: {line}")
        if command == ".endl":
            if current is None:
                raise SectionError(f"{name}: a .endl outside a section: {line}")
            current = None
        elif command == ".lib" and len(operands := _operands(line, name)) == 1:
            section = operands[0].lower()
            if current is not None:
                raise SectionError(
                    f"{name}: section {operands[0]} is defined within another"
                )
            if section in sections:
                raise SectionError(f"{name}: two sections named {operands[0]}")
            current = sections[section] = []
        else:
            if command == ".lib":
                library, section = _operands(line, name)
                references.append((library, section))
                ending = "\r" if line.endswith("\r") else ""
                line = f'.include "{section_file(library, section)}"{ending}'
            elif current is not None and command and command not in _COMMANDS:
                raise SectionError(
                    f"{name}: a section holds a line that Ledare doesn't know to "
                    f"mean the same in the section's own file: {line}"
                )
            if current is not None:
                current.append(line)
        out.append(line)
    if current is not None:
        raise SectionError(f"{name}: a section without its .endl")
    return Library(
        "\n".join(out),
        {section: "\n".join(body) + "\n" for section, body in sections.items()},
        tuple(references),
    )


def _uncommented(line: str) -> str:
    """`line` without the end-of-line comment that ngspice cuts off
    (`inp_stripcomments_line` in its inpcom.c): from a ";", a "//", or a
    "$" after a blank, a tab or a comma, outside quotes."""
    quote = ""
    for i, c in enumerate(line):
        if quote:
            if c == quote and line[i - 1] != "\\":
                quote = ""
        elif c in "'\"":
            quote = c
        elif c == ";" or line.startswith("//", i):
            return line[:i]
        elif c == "$" and i and line[i - 1] in " \t,":
            return line[:i]
    return line


def cards(text: str) -> list[str]:
    """`text`'s cards as ngspice reads them, outside its PSpice
    compatibility, in which a "$" is no comment: each line from its first
    character after blanks and control characters (`_lead`) that is
    neither blank nor a comment, which begins with "*", "$" or "#", without
    its end-of-line comment, with each continuation line, which begins with
    "+", joined to the card before it across comment lines, as `split`
    joins them."""
    found: list[str] = []
    for line in text.splitlines():
        lead = _lead(line)
        if not lead or lead[0] in _COMMENTS:
            continue
        card = _uncommented(lead).rstrip()
        if not card:
            continue
        if card.startswith("+"):
            if found:
                found[-1] += " " + card[1:].strip()
            continue
        found.append(card)
    return found


def included(card: str, name: str) -> str:
    """The file that `.include` or `.inc` card `card` of file `name`
    includes, as written, quoted or not. Raises a SectionError where it
    names none."""
    words = card.split(None, 1)
    rest = words[1].strip() if len(words) > 1 else ""
    if rest.startswith(("'", '"')):
        end = rest.find(rest[0], 1)
        rest = rest[1:end] if end > 0 else ""
    elif rest:
        rest = rest.split()[0]
    if not rest:
        raise SectionError(f"{name}: an include that names no file: {card}")
    return rest
