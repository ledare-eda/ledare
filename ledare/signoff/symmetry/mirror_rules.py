# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The symmetry check's parasitic rules of matched groups and how it names
its groups: what its program (mirror.py, through check.py) and its test's
verdict (signoff/reading.py) share, in a library of their own, so that the
test,
and the other tests of a layout's checks, which share its program, load
none of what measures, nor numpy and scipy, which the check's measuring
uses (decisions/signoff.md, "No action's program contains a test's
judging code"; signoff/matching/matching_rules.py holds the matching
check's alike)."""

from __future__ import annotations

import re
from collections.abc import Iterable

from ledare.circuit import circuit_pb2

# The parasitic rules of matched groups, by the name that reports give
# them, their intents' words (ledare/circuit/match_properties.rs), with the
# explicit proto intents that ask for them. A target lists the coupling's
# shortfalls under `symmetry` in its `known_violations`,
# "M1+M2: equal_coupling_per_unit", and the drops', a check of their own,
# under `drops`, by group, "M1+M2".
DROPS = "wiring_drop_match"
COUPLING = "equal_coupling_per_unit"
RULES = {
    DROPS: circuit_pb2.MatchGroup.WIRING_DROP_MATCH,
    COUPLING: circuit_pb2.MatchGroup.EQUAL_COUPLING_PER_UNIT,
}


def group_name(members: Iterable[str]) -> str:
    """A matched group's name, as a reference names a group: its members
    joined by "+", in the order of their names' letters and numbers (M9
    before M10), and of names that number alike (M007, M7) in the order of
    their code points, whatever the order they come in: `M6+M5` is `M5+M6`."""
    return "+".join(sorted(members, key=lambda member: (_natural(member), member)))


def _natural(name: str) -> list[tuple[int, str]]:
    """A key that orders names by their letters and ASCII numbers: M9 before
    M10. Non-ASCII digits and superscripts are ordered as text, and ASCII
    digit runs of any length are compared without calling `int()`."""
    parts: list[tuple[int, str]] = []
    for part in re.split(r"([0-9]+)", name):
        if not part:
            continue
        if part.isascii() and part.isdigit():
            trimmed = part.lstrip("0")
            parts.append((len(trimmed), trimmed))
        else:
            parts.append((-1, part))
    return parts
