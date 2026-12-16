# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The matching check's rules, each with the lowest level of a matched
group that asks for it, and how the check names its groups and figures:
what its program (matching.py) and its test's verdict
(matching_reading.py) share, in a library of their own, so that the test,
and the other tests of a layout's checks, which share its program
(signoff/reading.py), load none of what measures, nor the PDK's sign-off
file's
messages, which the check's measuring reads (decisions/signoff.md,
"No action's program contains a test's judging code")."""

from __future__ import annotations

import math
import re
from collections.abc import Collection, Mapping, Sequence
from typing import Literal

Level = Literal["minimal", "moderate", "precise"]
LEVELS: tuple[Level, ...] = ("minimal", "moderate", "precise")


# The rules, in the order they are reported, each with the lowest level
# that asks for it.
# How a level names the rules that a group is without: "minimal without
# same well" (circuit/intents.py's `geometric_grade`).
WITHOUT = " without "

# Each rule is its intent's word (ledare/circuit/match_properties.rs).
RULES: dict[str, Level] = {
    "unit_devices": "minimal",
    "gate_direction": "minimal",
    "proximity": "minimal",
    "current_direction": "moderate",
    "interdigitation": "moderate",
    "end_dummies": "moderate",
    "equal_diffusion_lengths": "moderate",
    "equal_metal_coverage": "moderate",
    "common_centroid": "precise",
    "equal_second_moments": "precise",
    "compact_placement": "precise",
    "equal_well_edges": "precise",
    "no_unrelated_conductors": "precise",
    # Moderate's and minimal's too, last, as their intents' numbers are,
    # which order a group's rules (circuit/canonical.py).
    "no_mim_above": "moderate",
    "non_minimum_size": "moderate",
    "same_well": "minimal",
    "equal_wiring": "moderate",
    "same_contact_positions": "minimal",
}

# The rules that read otherwise in prose than with spaces for their
# underscores (`label`).
_READABLE = {"no_mim_above": "no MIM above", "non_minimum_size": "non-minimum size"}


def label(rule: str) -> str:
    """A rule in prose, as a level's label names it: "same well" of
    `same_well`, but "no MIM above" and "non-minimum size"
    (ledare/circuit/match_properties.rs's labels)."""
    return _READABLE.get(rule, rule.replace("_", " "))


def level_rules(level: Level) -> list[str]:
    """The rules of `level`: its own and those of the levels below it."""
    top = LEVELS.index(level)
    return [rule for rule, lowest in RULES.items() if LEVELS.index(lowest) <= top]


def meets(
    passed: Mapping[str, bool], level: str, unmeasured: Collection[str] = ()
) -> str:
    """The highest level up to `level` whose rules all pass, `passed` by
    rule, or "none"; a rule of `unmeasured`, which the PDK states no figure
    of and Ledare estimates none of, or which the target declines Ledare's
    estimate of, isn't asked of any level. A group that is a preset less
    some of its rules ("minimal without same well", circuit/intents.py's
    `geometric_grade`) is held to each level up to its preset less those,
    and meets one named so ("minimal without same well"), or the level
    alone where it asks for every rule of it, a level that it leaves every
    rule of meeting nothing; a custom group meets
    "custom" where all its rules pass."""
    base, without, _ = level.partition(WITHOUT)
    if base not in LEVELS:
        return "custom" if all(passed.values()) else "none"
    preset: Level = LEVELS[LEVELS.index(base)]
    # The rules that the group leaves out of its preset, which its report
    # doesn't measure; of a preset's own group, none: a rule of it that the
    # report lacks falls short.
    left = (
        [
            rule
            for rule in level_rules(preset)
            if rule not in passed and rule not in unmeasured
        ]
        if without
        else []
    )
    found = "none"
    for candidate in LEVELS[: LEVELS.index(preset) + 1]:
        rules = [r for r in level_rules(candidate) if r not in unmeasured]
        if rules and all(rule in left for rule in rules):
            # A level whose every measured rule the group leaves out asks
            # for nothing of it, so meeting it says nothing: a moderate
            # group without minimal's rules meets no level until moderate's
            # pass. A level whose rules are all unmeasured is met, as
            # before, as nothing of it was left out.
            continue
        if not all(passed.get(rule, False) for rule in rules if rule not in left):
            break
        lacks = [rule for rule in rules if rule in left]
        found = (
            f"{candidate}{WITHOUT}{in_words([label(r) for r in lacks])}"
            if lacks
            else candidate
        )
    return found


def group_name(path: str, members: Sequence[str]) -> str:
    """A group's name, as a reference names a group: its members joined by
    "+", in the order of their names' letters and numbers (M9 before M10),
    and of names that number alike (M007, M7) in the order of their code
    points, so that every order of the same members has one name, after its
    instance's path and "/" for a group of a placed block."""
    joined = "+".join(sorted(members, key=lambda member: (natural(member), member)))
    return f"{path}/{joined}" if path else joined


def natural(name: str) -> list[tuple[int, str]]:
    """A key that orders names by their non-digit runs and ASCII digit runs
    (M9 before M10), comparing digit runs by numeric value with no digit cap."""
    parts: list[tuple[int, str]] = []
    for part in re.split(r"([0-9]+)", name):
        if not part:
            continue
        if part[0].isascii() and part[0].isdigit():
            trimmed = part.lstrip("0")
            parts.append((len(trimmed), trimmed))
        else:
            parts.append((-1, part))
    return parts


def normal_name(name: str) -> str:
    """The name of the group that `name` names, its members in any order:
    "M6+M5" is "M5+M6", "X1/M2+M1" is "X1/M1+M2"."""
    path, _, members = name.rpartition("/")
    return group_name(path, members.split("+"))


def three_digits(value: float) -> str:
    """`value` to three significant digits, without an exponent or
    trailing zeros: 4.6412 -> "4.64", 0.5 -> "0.5", 160.2 -> "160"."""
    if value == 0 or not math.isfinite(value):
        return f"{value:g}"
    digits = max(0, 2 - math.floor(math.log10(abs(value))))
    text = f"{value:.{digits}f}"
    return text.rstrip("0").rstrip(".") if "." in text else text


def in_words(items: Sequence[str]) -> str:
    """`items` as a list in words: "a", "a and b", "a, b and c"."""
    items = list(items)
    if len(items) <= 1:
        return "".join(items)
    return ", ".join(items[:-1]) + " and " + items[-1]
