# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A parent's statements of a placed block's matched group by its members'
paths, on `over_precise_waived`'s and `over_precise_def`'s cells and
matching reports as their actions wrote them, on both PDKs: the waiver
that the block states of X1's group, `allow_unrelated_conductors([part("X1/M1"),
part("X1/M2")], ...)`, which its cell records by the members' paths and the
matching test names at the block's own drawing, with the share of its own
column of n; and the same waiver that its subcell `core` states, which the
flatten keeps in core's scope and the matching test names at core's
drawing, its column core's. Neither covers what the other drawings draw
over the group.

    over_precise_test <pdk>|<waived cells>|<waived report>|<def cells>|<def report> ...
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.signoff.matching import matching_report_pb2

_MEMBERS = ("X1/M1", "X1/M2")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@dataclass(frozen=True)
class _Drawn:
    """A PDK's cells of the block that waives X1's group and of the block
    whose subcell does, and their matching reports."""

    pdk: str
    waived: Cell
    waived_report: matching_report_pb2.MatchingReport
    by_def: Cell
    by_def_report: matching_report_pb2.MatchingReport


def _drawn() -> Iterator[_Drawn]:
    def cell(path: str) -> Cell:
        return from_library(cell_pb2.Library.FromString(_runfile(path).read_bytes()))

    def report(path: str) -> matching_report_pb2.MatchingReport:
        return matching_report_pb2.MatchingReport.FromString(
            _runfile(path).read_bytes()
        )

    for argument in sys.argv[1:]:
        pdk, waived, waived_report, by_def, by_def_report = argument.split("|")
        yield _Drawn(
            pdk,
            cell(waived),
            report(waived_report),
            cell(by_def),
            report(by_def_report),
        )


def _group(
    report: matching_report_pb2.MatchingReport,
) -> matching_report_pb2.MatchingGroup:
    (group,) = [g for g in report.groups if g.name == "X1/M1+M2"]
    return group


def _crossings(group: matching_report_pb2.MatchingGroup) -> dict[str, float]:
    (rule,) = [r for r in group.rules if r.rule == "no_unrelated_conductors"]
    return {c.drawing: c.percent for c in rule.crossings}


class WaiverTest(unittest.TestCase):
    def test_the_blocks_waiver_by_path_is_its_own_drawings(self) -> None:
        """The block's cell records its waiver by the members' paths, and
        the matching test names it at the block's own drawing, which draws
        n's column over M1's gate, X1's own drawing crossing nothing."""
        for drawn in _drawn():
            with self.subTest(pdk=drawn.pdk):
                self.assertEqual(
                    [
                        (s.members, s.why)
                        for s in drawn.waived.allow_unrelated_conductors
                    ],
                    [(_MEMBERS, "the parent's column of n crosses the pair")],
                )
                group = _group(drawn.waived_report)
                self.assertEqual(
                    [(w.drawing, w.why) for w in group.waivers],
                    [("", "the parent's column of n crosses the pair")],
                )
                crossings = _crossings(group)
                self.assertEqual(list(crossings), [""])
                self.assertGreater(crossings[""], 1.0)

    def test_a_subcells_waiver_by_path_is_kept_in_its_scope(self) -> None:
        """The block whose subcell `core` places X1 and waives its group
        records no waiver of its own: the flatten keeps core's in core's
        scope, by the members' paths in the block's cell, as a subcell is
        transparent, and the matching test names it at core's drawing,
        which draws n's column."""
        for drawn in _drawn():
            with self.subTest(pdk=drawn.pdk):
                self.assertEqual(list(drawn.by_def.allow_unrelated_conductors), [])
                self.assertEqual(
                    [
                        (scope.path, s.members, s.why)
                        for scope in drawn.by_def.subcells
                        for s in scope.allow_unrelated_conductors
                    ],
                    [("core", _MEMBERS, "the subcell's column of n crosses the pair")],
                )
                group = _group(drawn.by_def_report)
                self.assertEqual(
                    [(w.drawing, w.why) for w in group.waivers],
                    [("core", "the subcell's column of n crosses the pair")],
                )
                crossings = _crossings(group)
                self.assertEqual(list(crossings), ["core"])
                self.assertGreater(crossings["core"], 1.0)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
