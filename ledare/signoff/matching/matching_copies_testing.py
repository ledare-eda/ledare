"""The two copies of the matching rules that read a group's places alone,
held equal while both are: the crate's, which measures a group of
transistors (matching_measures.rs), and matching_measures.py's, which the
passives' groups read until their rules are the crate's too, which deletes
the Python's and this (proposals/layout_in_rust.md, step 15h). A test module
that calls `hold_equal` as it starts measures every group of transistors of
its fixtures by both: each place rule that the crate measured, its result
and its quantities, must be the Python copy's."""

from __future__ import annotations

import unittest
from collections.abc import Callable, Mapping, Sequence
from typing import Any
from unittest import mock

from ledare.circuit import circuit_pb2
from ledare.signoff.matching import matching_measures as measures
from ledare.signoff.matching import matching_report_pb2

Result = tuple[matching_report_pb2.MatchingRule, measures.Parts | None]


def python_places(
    measured: measures.Measured,
    path: str,
    module: circuit_pb2.Module,
    names: Sequence[str],
    rules: Sequence[str],
    related: frozenset[str],
) -> dict[str, Result]:
    """The place rules among `rules` of the group of transistors `names`,
    by the Python copies, each with its own quantities where it has some."""
    devices = measures.mosfets(module)
    members = [
        measures.Member(
            name,
            [f for f in measured.fingers if (f.path, f.device) == (path, name)],
            frozenset(
                measured.net(path, net)
                for net in (
                    devices[name].d,
                    devices[name].g,
                    devices[name].s,
                    devices[name].b,
                )
            ),
        )
        for name in names
    ]
    alone: dict[str, Callable[[], matching_report_pb2.MatchingRule]] = {
        "gate direction": lambda: measures.gate_direction(
            [(m.name, [f.direction for f in m.fingers]) for m in members]
        ),
        "distance": lambda: measures.distance(members),
        measures.SAME_WELL: lambda: measures.same_well(
            [(m.name, [(f.well, f.region) for f in m.fingers]) for m in members]
        ),
        "interdigitation": lambda: measures.interdigitation(members),
        "common centroid": lambda: measures.common_centroid(members),
        "dispersion": lambda: measures.dispersion(members),
    }
    found: dict[str, Result] = {}
    for rule in rules:
        if rule in alone:
            found[rule] = (alone[rule](), None)
        elif rule == "same metal":
            found[rule] = measures.same_metal(
                members, measures.metal_over(members, measured)
            )
        elif rule == measures.NO_MIM:
            found[rule] = measures.no_mim(
                members, measures.metal_over(members, measured)
            )
        elif rule == "compactness":
            allowed = frozenset(names) | related
            found[rule] = measures.compactness(path, members, allowed, measured)
        elif rule == measures.NO_UNRELATED:
            found[rule] = measures.unrelated_conductors(
                members, measures.conductors_at(members, measured)
            )
    return found


def same(
    out: Mapping[str, matching_report_pb2.MatchingRule],
    parts: Mapping[str, measures.Parts],
    python: Mapping[str, Result],
) -> None:
    """Raises where a rule of `python`, the Python copies', isn't the
    crate's of `out` and `parts`: its message's bytes, and its quantities'
    names, order, types and values."""
    for rule, (expected, own) in python.items():
        crate = out[rule].SerializeToString(deterministic=True)
        if crate != expected.SerializeToString(deterministic=True):
            raise AssertionError(
                f"{rule}: the crate's\n{out[rule]}\nthe Python's\n{expected}"
            )
        want = own if own is not None else {"value": expected.value}
        typed = [(name, type(value), value) for name, value in parts[rule].items()]
        if typed != [(name, type(value), value) for name, value in want.items()]:
            raise AssertionError(
                f"{rule}: the crate's {parts[rule]!r}, the Python's {want!r}"
            )


def hold_equal() -> None:
    """Measures every group of transistors by both copies from now until
    the test module's cleanup: `matching_measures.measure`, wrapped."""
    crate = measures.measure

    def both(
        measured: measures.Measured,
        path: str,
        module: circuit_pb2.Module,
        names: Sequence[str],
        rules: Sequence[str],
        related: frozenset[str],
        sizes: measures.Sizes | None = None,
    ) -> tuple[dict[str, matching_report_pb2.MatchingRule], dict[str, measures.Parts]]:
        out, parts = crate(measured, path, module, names, rules, related, sizes)
        same(out, parts, python_places(measured, path, module, names, rules, related))
        return out, parts

    patched = mock.patch.object(measures, "measure", both)
    patched.start()
    unittest.addModuleCleanup(patched.stop)
    # Every cell keeps the Python's lists, which its copies read, as a cell
    # with a group of passives does.
    reading = measures.Measured.__init__

    def keeping(self: measures.Measured, *args: Any, **kwargs: Any) -> None:
        reading(self, *args, **{**kwargs, "places": True})

    kept = mock.patch.object(measures.Measured, "__init__", keeping)
    kept.start()
    unittest.addModuleCleanup(kept.stop)
