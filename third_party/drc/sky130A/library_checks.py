# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Strict primitive-library guards, independent of the reviewed findings list."""

from __future__ import annotations

from collections.abc import Sequence

from third_party.drc import report_pb2

PR_OUTPUTS = frozenset(
    {
        "cap2m.7",
        "cap2m.8",
        "m1.3b",
        "m2.3b",
        "m3.3d",
        "m4.5b",
        "poly.4",
        "poly.1b",
        "poly.13",
        "poly.5",
        "poly.6",
        "poly.7",
        "poly.8",
        "poly.11",
        "poly.10",
        "poly.14",
        "poly.c3",
        "poly.c1",
    }
)
PR_NPN = "sky130_fd_pr__rf_npn_11v0_W1p00L1p00"
PR_POLY_MARKER = (
    "polygon: (2.56,2.56;2.56,7.185;7.19,7.185;7.19,2.56/4.5,4.125;"
    "5.255,4.125;5.625,4.495;5.625,5.255;5.255,5.625;4.5,5.625;"
    "4.125,5.25;4.125,4.5)"
)


def shard_tops(tops: Sequence[str], count: int, index: int) -> list[str]:
    """Deal the complete, sorted and already-guarded inventory round-robin."""
    if count <= 0 or not 0 <= index < count:
        raise ValueError(f"Invalid library shard {index} of {count}")
    return list(tops[index::count])


def check_primitive_inventory(tops: Sequence[str], decks: Sequence[str]) -> None:
    """The NPN and own deck remain required, before partitioning the tops."""
    if PR_NPN not in tops:
        raise AssertionError(f"primitive-library poly guard needs {PR_NPN}")
    if "own" not in decks:
        raise AssertionError("primitive-library guards need the own deck")


def check_primitive_rules(cell: str, rules: Sequence[report_pb2.Rule]) -> None:
    """Require zero findings under these outputs, except the exact NPN marker.

    Keep this guard separate from the editable findings list: adding a finding
    there must not silently relax the former CAP2M, metal and poly assertions.
    Each caller checks one independent top under the complete own deck.
    """
    missing = PR_OUTPUTS - {rule.name for rule in rules}
    if missing:
        raise AssertionError(f"{cell}: missing primitive-library outputs: {missing}")
    actual = {
        rule.name: sorted(
            place.value for error in rule.violations for place in error.places
        )
        for rule in rules
        if rule.name in PR_OUTPUTS and rule.violations
    }
    expected = {"poly.11": [PR_POLY_MARKER]} if cell == PR_NPN else {}
    if actual != expected:
        raise AssertionError(
            f"{cell}: primitive-library findings {actual}, expected {expected}"
        )
