"""The sign-off checks that read placed blocks' geometry, on `turned_checks`'
cell as its layout action drew it, whose children are turned a quarter.

- A lone cell of a module that declares pairs, turned a quarter, stands by
  its box's middle on the frame's axis, not by its own x = 0, as an unturned
  one does: `matched`, turned 90 as XM.
- The matching test reads the turned child's group where the parent places
  it: its gates run along x in the parent's report, along y in the child's
  own.
- On gf180mcuD, which answers them by its rules: the source taps' check
  measures M5, whose source is off its body, against its nearest tap, the
  turned matched pair's, at its row's top, the tap where XM's placement
  puts it; and the guard rings' check reads the turned child right above
  M6's ring, which leaves the ring's top no room for another row of
  contacts: moved away, it does.

    turned_checks_test <pdk>|<cells>|<circuit>|<report>|<child report> ...
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, Instance, from_library
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import measuring
from ledare.signoff.matching import matching_report_pb2
from ledare.signoff.source_taps import source_taps


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@dataclass(frozen=True)
class _Drawn:
    """A PDK's cell as drawn, its circuit, and the matching reports of it
    and of its matched child."""

    pdk: str
    library: cell_pb2.Library
    package: circuit_pb2.Package
    report: matching_report_pb2.MatchingReport
    child_report: matching_report_pb2.MatchingReport

    def cell(self) -> Cell:
        """The cell, read again, so that a test may move its instances."""
        return from_library(self.library)


def _drawn() -> Iterator[_Drawn]:
    for argument in sys.argv[1:]:
        pdk, cells, circuit, report, child = argument.split("|")
        yield _Drawn(
            pdk,
            cell_pb2.Library.FromString(_runfile(cells).read_bytes()),
            circuit_pb2.Package.FromString(_runfile(circuit).read_bytes()),
            matching_report_pb2.MatchingReport.FromString(
                _runfile(report).read_bytes()
            ),
            matching_report_pb2.MatchingReport.FromString(_runfile(child).read_bytes()),
        )


def _instance(cell: Cell, name: str) -> Instance:
    (found,) = [i for i in cell.instances if i.name == name]
    return found


def _taps(instance: Instance) -> list[Rect]:
    """The child's taps where its instance stands."""
    return [
        instance.transform.rect(s.rect)
        for s in instance.cell.shapes
        if s.layer == "tap"
    ]


def _gate_direction(report: matching_report_pb2.MatchingReport) -> str:
    (group,) = [g for g in report.groups if g.name.endswith("M1/M2")]
    (rule,) = [r for r in group.rules if r.rule == "gate direction"]
    assert rule.passed, rule
    return rule.detail


class TurnedChecksTest(unittest.TestCase):
    drawn: dict[str, _Drawn]

    @classmethod
    def setUpClass(cls) -> None:
        cls.drawn = {d.pdk: d for d in _drawn()}

    def test_both_processes(self) -> None:
        self.assertEqual(sorted(self.drawn), ["gf180mcuD", "sky130A"])

    def test_a_lone_cell_turned_a_quarter_stands_by_its_boxs_middle(self) -> None:
        for pdk, d in self.drawn.items():
            with self.subTest(pdk=pdk):
                xm = _instance(d.cell(), "XM")
                self.assertEqual(xm.transform.rotation, 90)
                box = xm.bbox
                grid = pdk_lib.load(pdk).descriptor.grid_nm
                self.assertLessEqual(abs(box.x0 + box.x1), grid)
                # Its own x = 0, where it stands unturned, is off the axis.
                self.assertNotEqual(xm.transform.x, 0)

    def test_the_matching_reads_the_turned_groups_gates_across(self) -> None:
        for pdk, d in self.drawn.items():
            with self.subTest(pdk=pdk):
                self.assertEqual(_gate_direction(d.child_report), "every gate along y")
                self.assertEqual(_gate_direction(d.report), "every gate along x")

    def test_m5s_nearest_tap_is_the_turned_childs(self) -> None:
        d = self.drawn["gf180mcuD"]
        cell = d.cell()
        tech = Tech(pdk_lib.load("gf180mcuD"))
        found = [
            s for s in source_taps.sources(cell, d.package, tech) if s.device == "M5"
        ]
        self.assertTrue(found)
        worst = max(found, key=lambda s: s.ratio)
        assert worst.tap is not None
        # The tap of XM, turned 90: the child's tap row, across its top,
        # stands upright at its left after the turn, above M5's row.
        self.assertIn(worst.tap, _taps(_instance(cell, "XM")))
        self.assertEqual(worst.side, "top")
        # As far from it as the fixture stands M5, further than a tap row
        # stacked beside its row would stand: a finding, which its BUILD
        # declines.
        self.assertEqual(worst.least, 390)
        self.assertGreater(worst.ratio, 1)

    def test_the_guard_ring_reads_the_turned_child_above_it(self) -> None:
        d = self.drawn["gf180mcuD"]
        pdk = pdk_lib.load("gf180mcuD")

        def items(cell: Cell) -> set[str]:
            # The guard rings as the sign-off program reports them, by
            # gf180mcuD's own answer, which runs them.
            found = measuring.measure(cell.library(pdk.name), d.package, pdk)
            self.assertIn("guard_rings", found.checked)
            self.assertNotIn("guard_rings", [e.hazard for e in found.errors])
            return {f.item for f in found.findings if f.hazard == "guard_rings"}

        here = items(d.cell())
        self.assertEqual(
            here,
            {
                f"ring_top: {side} {what}"
                for side, what in (
                    ("top", "width"),
                    ("bottom", "width"),
                    ("left", "width"),
                    ("right", "width"),
                    ("left", "room"),
                    ("right", "room"),
                )
            },
        )

        # XT, the turned child right above the ring, raised, turned as
        # placed, to the lowest place where the ring's top has room for
        # another row of contacts; there, its rotation lost, its
        # translation kept, it reaches lower, as it stands 305 nm further
        # below its origin unturned than turned, and fills the room again:
        # the check reads XT's shapes where its whole placement puts them.
        def placed(transform: Transform) -> set[str]:
            cell = d.cell()
            _instance(cell, "XT").transform = transform
            return items(cell)

        t = _instance(d.cell(), "XT").transform
        raised = next(
            (
                dy
                for dy in range(0, 5_000, 50)
                if "ring_top: top room"
                in placed(Transform(t.x, t.y + dy, t.rotation, t.mirror))
            ),
            None,
        )
        assert raised is not None, "no room above the ring within 5 um"
        self.assertGreater(raised, 0)
        lost = placed(Transform(t.x, t.y + raised, 0, t.mirror))
        self.assertNotIn("ring_top: top room", lost)

    def test_the_tap_distance_reads_the_turned_childs_tap(self) -> None:
        """The tap distance's nearest device, M5, the parent's own, between
        the turned matched pair and the turned `drawn_opened`: its distance
        to its taps, the children's as placed, moves where the pair's
        rotation is lost, its translation kept, as its tap then lies across
        its top, not upright at its left."""
        for pdk, d in self.drawn.items():
            with self.subTest(pdk=pdk):
                rules = pdk_lib.load(pdk)

                def m5(cell: Cell) -> float:
                    # The tap distance as the sign-off program reports it.
                    found = measuring.measure(cell.library(pdk), d.package, rules)
                    self.assertNotIn("tap_distance", [e.hazard for e in found.errors])
                    (finding,) = [
                        f
                        for f in found.findings
                        if f.hazard == "tap_distance" and f.item == "M5"
                    ]
                    return finding.value

                here = m5(d.cell())
                lost = d.cell()
                xm = _instance(lost, "XM")
                t = xm.transform
                xm.transform = Transform(t.x, t.y, 0, t.mirror)
                self.assertNotAlmostEqual(m5(lost), here, places=3)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
