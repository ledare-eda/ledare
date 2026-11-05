"""The matching check's rules, each with the lowest level of a matched
group that asks for it, and how the check names its groups and figures:
what its program (matching.py) and its test's verdict
(matching_reading.py) share, in a library of their own, so that the test,
and the other tests of a layout's checks, which share its program
(reading.py), load none of what measures, nor the PDK's sign-off file's
messages, which the check's measuring reads (decisions/verification.md,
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
RULES: dict[str, Level] = {
    "unit devices": "minimal",
    "gate direction": "minimal",
    "distance": "minimal",
    "current direction": "moderate",
    "interdigitation": "moderate",
    "dummies": "moderate",
    "same diffusion lengths": "moderate",
    "same metal": "moderate",
    "common centroid": "precise",
    "dispersion": "precise",
    "compactness": "precise",
    "same well edges": "precise",
    "no unrelated metal": "precise",
    # Moderate's and minimal's too, last, as their intents' numbers are,
    # which order a group's rules (circuit/canonical.py).
    "no MIM above": "moderate",
    "non-minimum size": "moderate",
    "same well": "minimal",
}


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
    estimate of, isn't asked of any level."""
    found = "none"
    if level == "custom":
        return "custom" if all(passed.values()) else "none"
    for candidate in LEVELS:
        if all(
            passed.get(rule, False)
            for rule in level_rules(candidate)
            if rule not in unmeasured
        ):
            found = candidate
        else:
            break
    return found


def group_name(path: str, members: Sequence[str]) -> str:
    """A group's name: its members joined by "/", in the order of their
    names' letters and numbers (M9 before M10), after its instance's path
    and ":" for a group of a placed block."""
    joined = "/".join(sorted(members, key=natural))
    return f"{path}:{joined}" if path else joined


def natural(name: str) -> list[tuple[int, str]]:
    """A key that orders names by their letters and numbers: M9 before
    M10."""
    return [
        (int(part), "") if part.isdigit() else (-1, part)
        for part in re.split(r"(\d+)", name)
        if part
    ]


def normal_name(name: str) -> str:
    """The name of the group that `name` names, its members in any order:
    "M6/M5" is "M5/M6", "X1:M2/M1" is "X1:M1/M2"."""
    path, _, members = name.rpartition(":")
    return group_name(path, members.split("/"))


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
