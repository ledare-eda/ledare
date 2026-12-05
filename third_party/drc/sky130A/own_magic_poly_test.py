# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check Magic-only field-poly and gate rules in all running decks."""

from __future__ import annotations

import dataclasses
import re
import sys
import tempfile
import unittest
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path

import gdstk

from third_party.drc import isolated_klayout, runner
from third_party.drc.resources import Resources, validate
from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_magic_assumptions as assumptions
from third_party.drc.sky130A import fixtures_magic_poly as f
from third_party.drc.sky130A import pdk_resources
from third_party.python import sharded_unittest


class MagicPolyTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        resources = pdk_resources.resources()
        assert resources.package_root is not None
        source = resources.package_root / "sky130A"
        destination = self.directory / "sky130A"
        (destination / "sections").mkdir(parents=True)
        for section in (source / "sections").glob("*.drc"):
            (destination / "sections" / section.name).symlink_to(section)
        original = (source / "own.drc").read_text()
        self.assertIn("magic_takeover", original)
        (destination / "own.drc").write_text(
            re.sub(
                r"magic_takeover[^]]*]", "magic_takeover magic_poly]", original, count=1
            )
        )
        self.resources = dataclasses.replace(resources, package_root=self.directory)
        # poly.4 and the PFDSE criterion divide field poly's gaps to
        # diffusion; this deck runs both, to show which one reports.
        criteria = self.directory / "criteria"
        (criteria / "sky130A").mkdir(parents=True)
        (criteria / "sky130A" / "sections").symlink_to(
            destination / "sections", target_is_directory=True
        )
        (criteria / "sky130A" / "own.drc").write_text(
            re.sub(
                r"magic_takeover[^]]*]",
                "magic_takeover magic_poly magic_assumptions]",
                original,
                count=1,
            )
        )
        self.criteria = dataclasses.replace(resources, package_root=criteria)
        self.serial = 0
        self.pending: list[tuple[Path, str, Resources]] | None = None

    @contextmanager
    def batch(self) -> Iterator[None]:
        """Keep every original GDS and assert each case after one process batch."""
        self.assertIsNone(self.pending, "Nested fixture batches are not independent")
        pending: list[tuple[Path, str, Resources]] = []
        self.pending = pending
        try:
            yield
        finally:
            self.pending = None
        self.assertTrue(pending)
        resources = pending[0][2]
        self.assertTrue(
            all(item[2] == resources for item in pending),
            "Separate reduced-deck resource contexts",
        )
        config = pdk_resources.rule_configuration()
        validate(config)
        self.assertTrue(
            all(deck.WhichOneof("runner") == "klayout_drc" for deck in config.decks)
        )
        jobs = [
            isolated_klayout.Job(
                gds,
                "fixture",
                deck.klayout_drc,
                self.directory / f"run_{gds.stem}" / deck.id,
            )
            for gds, _, _ in pending
            for deck in config.decks
        ]
        results = isolated_klayout.run(resources, jobs, self.directory / "batch")
        for index, (gds, expected, _) in enumerate(pending):
            with self.subTest(case=gds.name, expected=expected):
                failures = {
                    deck.id: {
                        rule.name
                        for rule in results[index * len(config.decks) + offset]
                        if rule.violations
                    }
                    for offset, deck in enumerate(config.decks)
                }
                self.assertEqual(
                    failures.pop("own"), {expected} if expected else set(), failures
                )
                self.assertFalse(any(failures.values()), failures)

    def check(
        self,
        cell: gdstk.Cell,
        expected: str = "",
        rotation: int = 0,
        resources: Resources | None = None,
    ) -> None:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        base.write(gds, cell, rotation, True)
        assert self.pending is not None, "Draw fixtures inside with self.batch()"
        self.pending.append((gds, expected, resources or self.resources))

    def test_poly4(self) -> None:
        """Parallel 70/75 nm gaps and a close corner test projection.

        Rotating the child covers every orientation; the diagonal
        corner is below Euclidean distance but has no parallel edges.
        """
        with self.batch():
            for rotation in (0, 90, 180, 270):
                self.check(f.field_gap("diff", 0.070), "poly.4", rotation)
                self.check(f.field_gap("diff", 0.075), rotation=rotation)
            self.check(f.field_gap("diff", 0.050, corner=True))

    def test_poly4_end_cap(self) -> None:
        """A gate's end cap holds 70/75 nm to diffusion by parallel edges.

        Another diffusion faces the cap's tip or its side, or the gate's
        own diffusion steps beside it, in every orientation. A corner
        50 nm off in each axis has no parallel edges, and core poly is
        held by poly.c1 instead.
        """
        with self.batch():
            for place in ("end", "side", "step"):
                for rotation in (0, 90, 180, 270):
                    with self.subTest(place=place, rotation=rotation):
                        self.check(f.end_cap_gap(place, 0.070), "poly.4", rotation)
                        self.check(f.end_cap_gap(place, 0.075), rotation=rotation)
            self.check(f.end_cap_gap("corner", 0.050))
            self.check(f.end_cap_gap("end", 0.070, core=True))

    def test_poly4_parallel_edges_only(self) -> None:
        """A cap's 45 degree edge 50 nm from diffusion is PFDSE's alone.

        poly.4 reads parallel edges only; projection is a metric, which
        also measures edges at an angle, so the deck keeps the parallel
        pairs. At 65 nm the angled edge meets PFDSE's 0.065 um. The deck
        here runs both poly.4 and PFDSE; x.2, which reports the edge
        outside its exemptions, doesn't run.
        """
        with self.batch():
            for rotation in (0, 90, 180, 270):
                with self.subTest(rotation=rotation):
                    self.check(
                        assumptions.attached_field_poly_gap(0.050, chamfer=True),
                        "assumptions.PFDSE",
                        rotation,
                        self.criteria,
                    )
                    self.check(
                        assumptions.attached_field_poly_gap(0.065, chamfer=True),
                        rotation=rotation,
                        resources=self.criteria,
                    )

    def test_poly5(self) -> None:
        """The 50/55 nm tap gap and a diagonal corner use Euclidean spacing.

        The tap stays implanted and contacted, so only field-poly
        distance changes between the breaking and meeting drawings.
        """
        with self.batch():
            for rotation in (0, 90, 180, 270):
                self.check(f.field_gap("tap", 0.050), "poly.5", rotation)
                self.check(f.field_gap("tap", 0.055), rotation=rotation)
            self.check(f.field_gap("tap", 0.035, corner=True), "poly.5")

    def test_poly_over_tap_is_poly12s(self) -> None:
        """No spacing check reports POLY over TAP; poly.12 governs it.

        5 nm over a P+ tap outside N-well reports poly.12 alone, and 5 nm
        over an N+ tap inside N-well, which poly.12 permits, reports
        nothing: poly.5 and PFTSE measure no overlap. The whole deck reads
        the second as a varactor, which its rules hold.
        """
        with self.batch():
            for rotation in (0, 90, 180, 270):
                with self.subTest(rotation=rotation):
                    self.check(
                        assumptions.attached_field_poly_gap(-0.005, to_tap=True),
                        "poly.12",
                        rotation,
                        self.criteria,
                    )
                    self.check(
                        assumptions.field_poly_gap(-0.005, to_tap=True),
                        rotation=rotation,
                        resources=self.criteria,
                    )

    def test_poly5_gate_and_tap_touching_poly(self) -> None:
        """A gate's end cap holds 50/55 nm to a tap, and touching reports.

        field_poly drops poly on active, so a gate's field poly and poly
        touching a tap are measured whole: a tap 50 nm past a cap's tip,
        35 nm off its corner each way, or touching it, breaks. Core poly
        on active is poly.c1's and PFTSE's instead.
        """
        with self.batch():
            for rotation in (0, 90, 180, 270):
                with self.subTest(rotation=rotation):
                    self.check(
                        assumptions.attached_field_poly_gap(0.050, to_tap=True),
                        "poly.5",
                        rotation,
                    )
                    self.check(
                        assumptions.attached_field_poly_gap(0.055, to_tap=True),
                        rotation=rotation,
                    )
            self.check(
                assumptions.attached_field_poly_gap(0.035, to_tap=True, above=0.035),
                "poly.5",
            )
            self.check(
                assumptions.attached_field_poly_gap(0.000, to_tap=True), "poly.5"
            )
            self.check(assumptions.field_poly_gap(0.000, to_tap=True), "poly.5")
            self.check(
                assumptions.attached_field_poly_gap(0.050, to_tap=True, core=True)
            )

    def test_poly6(self) -> None:
        """A 295/300 nm gate gap is measured to the shared active edge.

        The gate has source and drain diffusion on either side; a
        drawing without tap and four rotations test the butt predicate.
        """
        with self.batch():
            for rotation in (0, 90, 180, 270):
                self.check(f.butting_source_gap(0.295), "poly.6", rotation)
                self.check(f.butting_source_gap(0.300), rotation=rotation)
            self.check(f.gate_extension("diff", 0.300))

    def test_poly7(self) -> None:
        """The 245/250 nm pair checks active extension in both axes.

        A transformed child and the core exemption distinguish periphery
        gate margins from a generic poly/diff spacing check.
        """
        with self.batch():
            for rotation in (0, 90, 180, 270):
                self.check(f.gate_extension("diff", 0.245), "poly.7", rotation)
                self.check(f.gate_extension("diff", 0.250), rotation=rotation)
            self.check(f.gate_extension("diff", 0.245, core=True))
            self.check(f.one_sided_poly_overlap())

    def test_poly8(self) -> None:
        """The 125/130 nm pair checks poly endcap on each rotated end.

        The active extension remains legal, and a core marker exempts
        this periphery-table figure.
        """
        with self.batch():
            for rotation in (0, 90, 180, 270):
                self.check(f.gate_extension("poly", 0.125), "poly.8", rotation)
                self.check(f.gate_extension("poly", 0.130), rotation=rotation)
            self.check(f.gate_extension("poly", 0.125, core=True))

    def test_poly11(self) -> None:
        """A merged L gate exposes one 90 degree turn; a straight gate passes.

        The gate is raw poly AND diff, retaining the implanted device
        context after a child rotation.
        """
        with self.batch():
            self.check(f.gate_bend(True), "poly.11", 90)
            self.check(f.gate_bend(False))
            self.check(f.concave_diff_straight_poly(), "poly.10")

    def test_poly10(self) -> None:
        """An L-shaped gate from concave diffusion has no poly turn.

        The same straight strip across rectangular diffusion passes,
        separating the inner-corner rule from poly.11.
        """
        with self.batch():
            self.check(f.concave_diff_straight_poly(), "poly.10", 90)
            self.check(f.gate_bend(False))

    def test_poly14(self) -> None:
        """A gate crossing the HVI boundary fails; a contained gate passes.

        Both drawings retain the same active and gate geometry, so
        the HVI context alone decides this rule.
        """
        with self.batch():
            self.check(f.hvi_gate(1.15), "poly.14", 90)
            self.check(f.hvi_gate(2.2))

    def test_polyc3(self) -> None:
        """Ordinary core poly uses 170/175 nm spacing and notch limits.

        Both separate rectangles and a bridged notch stay wider than
        the PDK's special 150 nm gap selector; rotation checks axes.
        """
        with self.batch():
            for notch in (False, True):
                self.check(f.core_poly_spacing(0.170, notch=notch), "poly.c3", 90)
                self.check(f.core_poly_spacing(0.175, notch=notch))

    def test_polyc1(self) -> None:
        """A gate-attached strip approaches separate core diffusion.

        The 25/30 nm pair isolates the residual case: field-poly
        poly.4 excludes this strip because it overlaps the first gate.
        """
        with self.batch():
            self.check(f.core_attached_poly_gap(0.025), "poly.c1", 90)
            self.check(f.core_attached_poly_gap(0.030))

    def test_marked_gate_minima(self) -> None:
        """Pruned drawn gates retain the 350/500 nm geometric minima.

        The existing model-bin reader omits their marker; 5 nm past
        each figure fails only this section, while the figure passes.
        """
        with self.batch():
            self.check(base.fet_model_bin(0.345, pruned=True), "poly.1b", 90)
            self.check(base.fet_model_bin(0.350, pruned=True))
            self.check(
                base.fet_model_bin(0.495, kind="nfet_hv", pruned=True), "poly.13"
            )
            self.check(base.fet_model_bin(0.500, kind="nfet_hv", pruned=True))


def measure_blocks(root: Path) -> int:
    """Measure every pending section on built SKY130 block GDS files."""
    case = MagicPolyTest("test_poly4")
    case.setUp()
    try:
        deck_path = case.directory / "sky130A/own.drc"
        deck_path.write_text(
            deck_path.read_text().replace(
                "magic_takeover magic_poly]",
                "magic_takeover magic_capm magic_rpm magic_metal magic_licon magic_poly magic_res_high]",
            )
        )
        deck = next(
            d.klayout_drc
            for d in pdk_resources.rule_configuration().decks
            if d.id == "own"
        )
        names = {
            "capm.3",
            "capm.4",
            "capm.8",
            "rpm.7",
            "rpm.8",
            "rpm.9",
            "m1.3b",
            "m2.3b",
            "m3.3d",
            "m4.5b",
            "licon.5a",
            "licon.5b",
            "licon.5c",
            "licon.6",
            "licon.7",
            "licon.8",
            "licon.8a",
            "licon.10",
            "licon.11",
            "licon.11a",
            "licon.11b",
            "licon.11c",
            "licon.11d",
            "licon.c3",
            "licon.c4",
            "poly.4",
            "poly.1b",
            "poly.13",
            "poly.5",
            "poly.6",
            "poly.7",
            "poly.8",
            "poly.10",
            "poly.11",
            "poly.14",
            "poly.c3",
            "poly.c1",
            "res_high.slot",
        }
        paths = sorted(root.rglob("*_sky130A.gds"))
        if not paths:
            print("No built SKY130 block GDS files", file=sys.stderr)
            return 2
        total = 0
        for index, gds in enumerate(paths):
            tops = gdstk.read_gds(str(gds)).top_level()
            if len(tops) != 1:
                raise ValueError(f"{gds}: expected one top, got {len(tops)}")
            rules = runner._klayout(
                case.resources,
                deck,
                gds,
                tops[0].name,
                case.directory / "blocks" / str(index),
            )
            counts = {
                rule.name: len(rule.violations)
                for rule in rules
                if rule.name in names and rule.violations
            }
            total += sum(counts.values())
            print(f"{gds.name}: {counts or 0}")
        print(f"{len(paths)} block GDS files; {total} new-rule violations")
        return int(total != 0)
    finally:
        case.doCleanups()


if __name__ == "__main__":
    if len(sys.argv) == 2 and sys.argv[1].startswith("--measure-blocks="):
        raise SystemExit(measure_blocks(Path(sys.argv[1].split("=", 1)[1])))
    sharded_unittest.main(by_test=True)
