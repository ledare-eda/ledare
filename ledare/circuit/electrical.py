# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Scopes and local exceptions of explicit mirror electrical intents."""

from __future__ import annotations

from collections.abc import Collection, Mapping

from ledare.circuit import circuit_pb2, symmetry
from ledare.literals import spelled

NetPair = tuple[str, str]


class ExclusionError(ValueError):
    """A named capacitance exclusion cannot identify a selected comparison."""


def exclusion_errors(
    value: circuit_pb2.MirrorParasitics, nets: Collection[str]
) -> list[str]:
    """Checks that do not need a valid structural mirror mapping."""
    errors: list[str] = []
    if value.exclude_capacitances and not value.capacitance:
        errors.append("capacitance exclusions need capacitance enabled")
    for pair in value.exclude_capacitances:
        for net in (pair.a, pair.b):
            if net not in nets:
                errors.append(
                    f"capacitance exclusion refers to unknown net {spelled(net)}"
                )
        if pair.a == pair.b:
            errors.append("capacitance exclusion needs two distinct nets")
    return errors


def exclusions(
    value: circuit_pb2.MirrorParasitics,
    modules: Mapping[str, circuit_pb2.Module],
    name: str,
) -> dict[NetPair, frozenset[str]]:
    """Canonical excluded pairs and all nets on both sides of each comparison.

    Uses the same partial map, with symmetric fallback, as the layout checker.
    The lexicographically first of the two unordered pairs names a comparison.
    """
    errors = exclusion_errors(value, modules[name].netlist.nets)
    if errors:
        raise ExclusionError("; ".join(errors))
    if not value.exclude_capacitances:
        return {}
    partial = symmetry.partial(modules, name)
    fallback = symmetry.mirror(modules, name) if symmetry.pairs(modules[name]) else {}
    found: dict[NetPair, frozenset[str]] = {}
    for pair in value.exclude_capacitances:
        mapping = partial if pair.a in partial and pair.b in partial else fallback
        if pair.a not in mapping or pair.b not in mapping:
            raise ExclusionError(
                f"capacitance exclusion {spelled(pair.a)}, {spelled(pair.b)} has no mirror comparison"
            )
        a, b = sorted((pair.a, pair.b))
        c, d = sorted((mapping[a], mapping[b]))
        if (a, b) == (c, d):
            raise ExclusionError(
                f"capacitance exclusion {spelled(a)}, {spelled(b)} is its own mirror image"
            )
        nets = frozenset((a, b, c, d))
        if value.nets and not nets.intersection(value.nets):
            raise ExclusionError(
                f"capacitance exclusion {spelled(a)}, {spelled(b)} is outside the selected nets"
            )
        found[min((a, b), (c, d))] = nets
    return found


def covers(
    value: circuit_pb2.MirrorParasitics,
    kind: str,
    pair: Collection[str],
    image: Collection[str],
) -> bool:
    """Whether this declaration requires the given C or R comparison."""
    if not getattr(value, kind):
        return False
    if value.nets and not set(value.nets).intersection((*pair, *image)):
        return False
    return kind != "capacitance" or not any(
        frozenset((excluded.a, excluded.b)) in (frozenset(pair), frozenset(image))
        for excluded in value.exclude_capacitances
    )
