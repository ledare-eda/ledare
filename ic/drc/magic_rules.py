"""Inventories the declarations of the pinned Magic technology file.

Magic lists only violated rules. Its technology declarations supply the
passing rules; this is not evidence that a declaration can detect errors.
"""

from __future__ import annotations

import re
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path


def section(tech: Path, name: str, style: str = "") -> Iterator[str]:
    """Logical lines in a section, with the requested style's variants."""
    for _, line in section_with_lines(tech, name, style):
        yield line


def section_with_lines(
    tech: Path, name: str, style: str = ""
) -> Iterator[tuple[int, str]]:
    """Active logical lines with the starting physical tech-file line."""
    inside = False
    active = True
    base, _, variant = style.partition("(")
    variant = "(" + variant if variant else ""
    pending = ""
    first = 0
    for number, raw in enumerate(tech.read_text().splitlines(), 1):
        if not pending:
            first = number
        pending += raw
        if pending.endswith("\\"):
            pending = pending[:-1] + " "
            continue
        raw, pending = pending, ""
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if not inside:
            inside = line == name
            continue
        if line == "end":
            return
        words = line.split()
        if words[0] == "style" and style:
            if words[1] != base:
                raise ValueError(f"unsupported Magic style {style!r} in {tech}")
        elif words[0] == "variants" and style:
            active = words[1] == "*" or variant in words[1].split(",")
        elif active:
            yield first, line
    if not inside:
        raise ValueError(f"no {name} section in {tech}")


@dataclass(frozen=True)
class DrcDeclaration:
    line: int
    text: str
    message: str


def drc_declarations(tech: Path, style: str) -> list[DrcDeclaration]:
    """Every active explicit rule in a Magic DRC style, including repeats."""
    controls = {"scalefactor", "cifstyle", "exact_overlap"}
    commands = {
        "width",
        "spacing",
        "surround",
        "extend",
        "edge4way",
        "area",
        "angles",
        "overhang",
        "widespacing",
        "rect_only",
        "cifwidth",
        "cifspacing",
        "cifmaxwidth",
    }
    found: list[DrcDeclaration] = []
    for number, line in section_with_lines(tech, "drc", style):
        before, quote, message = line.partition('"')
        command = before.split()[0]
        if command in controls:
            continue
        if command not in commands or not quote:
            raise ValueError(f"unrecognized Magic rule at {number}: {line}")
        found.append(DrcDeclaration(number, line, message.split('"', 1)[0]))
    return found


def drc_rules(tech: Path, style: str, grid_um: float | None = None) -> list[str]:
    """Descriptions, including Magic's five built-in hierarchy checks.

    The pinned SKY130 declarations use nm and nm squared. Distances in
    their messages use Magic's default micron units. Refuse new syntax
    rather than silently omitting a rule after a PDK update.
    """
    found = {
        "This layer can't abut or partially overlap between array elements",
        "Can't overlap those layers",
        "This layer can't abut or partially overlap between subcells",
        "See error definition in the subcell",
        "This position does not align with the manufacturing grid",
    }
    controls = {"scalefactor", "cifstyle", "exact_overlap"}
    commands = {
        "width",
        "spacing",
        "surround",
        "extend",
        "edge4way",
        "area",
        "angles",
        "overhang",
        "widespacing",
        "rect_only",
        "cifwidth",
        "cifspacing",
        "cifmaxwidth",
    }
    for line in section(tech, "drc", style):
        before, quote, message = line.partition('"')
        command = before.split()[0]
        if command in controls:
            continue
        if command not in commands or not quote:
            raise ValueError(f"unrecognized Magic rule: {line}")
        # Magic also accepts an unterminated quote up to the line's end.
        message = message.split('"', 1)[0]
        numbers = [int(w) for w in before.split()[1:] if re.fullmatch(r"\d+", w)]
        if (
            "%d" in message
            and command == "spacing"
            and "touching_illegal" in before
            and grid_um is not None
        ):
            # DRCtech.c's multiplane spacing check also inserts a one-unit
            # overlap cookie. Its %d expands to the internal grid, not the
            # declared spacing. The running tool supplies that grid.
            found.add(message.replace("%d", f"{round(grid_um, 9):g}um"))
        if "%d" in message:
            distance = numbers[1] if command == "widespacing" else numbers[0]
            message = message.replace("%d", f"{distance / 1000:g}um")
        if "%a" in message:
            message = message.replace("%a", f"{numbers[0] / 1_000_000:g}um^2")
        if "%" in message:
            raise ValueError(f"unrecognized Magic substitution: {line}")
        found.add(message)
    return sorted(found)


def antenna_rules(tech: Path, style: str) -> list[str]:
    """The checked conductor/contact planes above the transistor plane."""
    planes: dict[str, str] = {}
    for line in section(tech, "planes"):
        aliases = line.split()[0].split(",")
        planes.update(dict.fromkeys(aliases, aliases[0]))
    types: dict[str, str] = {}
    type_ids: dict[str, str] = {}
    for line in section(tech, "types"):
        plane, names = line.split()[:2]
        types.update(dict.fromkeys(names.split(","), planes[plane.lstrip("-")]))
        type_ids.update(dict.fromkeys(names.split(","), names.split(",")[0]))
    aliases = dict(line.split()[:2] for line in section(tech, "aliases"))

    def expand(names: str) -> set[str]:
        found: set[str] = set()
        for name in names.split(","):
            if name in types:
                found.add(name)
            elif name in aliases:
                found.update(expand(aliases[name]))
            else:
                raise ValueError(f"unknown Magic antenna type: {name}")
        return found

    contacts = {
        type_ids[line.split()[0]]
        for line in section(tech, "contact")
        if line.split()[0] != "stackable"
    }
    order: dict[str, int] = {}
    rules: set[str] = set()
    lines = list(section(tech, "extract", style))
    for line in lines:
        words = line.split()
        if words[0] == "planeorder":
            order[planes[words[1]]] = int(words[2])
    for line in lines:
        words = line.split()
        if words[0] != "antenna":
            continue
        for tile in expand(words[1]):
            plane = types[tile]
            # Gates and poly occupy active. The check starts above it.
            if order[plane] <= order["active"]:
                continue
            suffix = " contact" if type_ids[tile] in contacts else ""
            rules.add(f"Antenna violation detected at plane {plane}{suffix}")
    if not rules:
        raise ValueError(f"no antenna rules in {tech}")
    return sorted(rules)
