# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Hold BEOL batching to isolated runs and preserve hierarchy and attribution."""

from __future__ import annotations

import math
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from unittest import mock

import gdstk

from third_party.drc import report_pb2, runner
from third_party.drc.resources import Resources, rule_configuration
from third_party.drc.sky130A import (
    beol_batch,
    deck_beol_test,
    fixtures,
    own_magic_metal_test,
)
from third_party.drc.sky130A import fixtures_deck_beol as f


class BeolBatchTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)

    def test_metal_cases_keep_their_individual_rotations_and_reflections(self) -> None:
        case = own_magic_metal_test.MagicMetalTest("test_direct_boundaries")
        case.setUp()
        self.addCleanup(case.doCleanups)
        cells = [f.spacing("m1", 0.140) for _ in range(4)]
        rotations = (0, 90, 180, 270)
        for cell, rotation in zip(cells, rotations, strict=True):
            case.check(cell, rotation=rotation)
        # Geometry alone is under test; the target runs the real reduced deck.
        report = report_pb2.Report()
        for name in ("klayout_drc", "own"):
            report.decks.add().configuration.id = name
        with mock.patch.object(runner, "check", return_value=report):
            case.tearDown()
        top = gdstk.read_gds(case.directory / "1.gds").top_level()[0]
        assert isinstance(top, gdstk.Cell)
        self.assertEqual(len(top.references), 4)
        for index, (cell, rotation, reference) in enumerate(
            zip(cells, rotations, top.references, strict=True)
        ):
            expected = gdstk.Reference(
                cell, rotation=math.radians(rotation), x_reflection=True
            )
            wanted = sorted(
                tuple(
                    sorted(
                        (round(float(x), 6), round(float(y), 6)) for x, y in p.points
                    )
                )
                for p in expected.get_polygons()
            )
            found = sorted(
                tuple(
                    sorted(
                        (round(float(x) - 100 * index, 6), round(float(y), 6))
                        for x, y in p.points
                    )
                )
                for p in reference.get_polygons()
            )
            self.assertEqual(found, wanted)

    def test_preserves_nested_shared_children_and_transforms(self) -> None:
        leaf = f.width("m1", 0.135)
        parent = gdstk.Cell("parent").add(
            gdstk.Reference(
                leaf, origin=(3, 2), rotation=math.pi / 2, x_reflection=True
            ),
            gdstk.Reference(leaf, origin=(-3, -2)),
        )
        path = self.directory / "batch.gds"
        batch = beol_batch.write(path, [parent, parent])
        library = gdstk.read_gds(path)
        top = library.top_level()[0]
        assert isinstance(top, gdstk.Cell)
        self.assertFalse(top.polygons)
        self.assertEqual(len(library.cells), 5)
        self.assertEqual(len(batch.owners), 4)
        self.assertEqual(parent.name, "parent")
        self.assertIs(parent.references[0].cell, leaf)
        for index, reference in enumerate(top.references):
            self.assertAlmostEqual(reference.rotation, math.pi / 2)
            self.assertTrue(reference.x_reflection)
            self.assertEqual(len(reference.cell.references), 2)
            self.assertIs(
                reference.cell.references[0].cell, reference.cell.references[1].cell
            )
            original = gdstk.Reference(parent, rotation=math.pi / 2, x_reflection=True)
            wanted = sorted(
                tuple((round(float(x), 6), round(float(y), 6)) for x, y in p.points)
                for p in original.get_polygons()
            )
            observed = sorted(
                tuple(
                    (round(float(x) - 100 * index, 6), round(float(y), 6))
                    for x, y in p.points
                )
                for p in reference.get_polygons()
            )
            self.assertEqual(observed, wanted)

    def test_counts_local_and_top_places_once_per_marker(self) -> None:
        batch = beol_batch.Batch({"deep": 1}, 2)
        report = report_pb2.Report()
        deck = report.decks.add()
        deck.configuration.id = "klayout_drc"
        rule = deck.rules.add(name="m1.1")
        marker = rule.violations.add()
        # Deep coordinates are local, even though they lie in case 0's window.
        marker.places.add(cell="deep", bounds_nm=report_pb2.Rect(x0=0, x1=10))
        marker.places.add(
            cell="fixture", bounds_nm=report_pb2.Rect(x0=100000, x1=100010)
        )
        rule.violations.add().CopyFrom(marker)
        self.assertEqual(batch.counts(report), Counter({(1, "klayout_drc", "m1.1"): 2}))

    def test_spacing_methods_keep_original_untransformed_geometry(self) -> None:
        for name, layer, figure, corner_break, corner_meet in (
            ("test_li_3", "li", 0.170, 0.120, 0.125),
            ("test_m1_2", "m1", 0.140, 0.095, 0.100),
            ("test_m2_2", "m2", 0.140, 0.095, 0.100),
            ("test_m3_2", "m3", 0.300, 0.210, 0.215),
            ("test_m4_2", "m4", 0.300, 0.210, 0.215),
        ):
            with self.subTest(method=name):
                case = deck_beol_test.DeckBeolTest(name)
                case.setUp()
                self.addCleanup(case.doCleanups)
                getattr(case, name)()
                top = gdstk.read_gds(case.directory / "1.gds").top_level()[0]
                assert isinstance(top, gdstk.Cell)
                self.assertFalse(top.polygons)
                self.assertEqual(len(top.references), 6)
                originals = [
                    f.spacing(layer, figure - 0.005),
                    f.spacing(layer, figure),
                    f.notch(layer, figure - 0.005),
                    f.notch(layer, figure),
                    f.corner_spacing(layer, corner_break),
                    f.corner_spacing(layer, corner_meet),
                ]
                for index, (reference, original) in enumerate(
                    zip(top.references, originals, strict=True)
                ):
                    self.assertEqual(reference.rotation, 0)
                    self.assertFalse(reference.x_reflection)
                    # The original flat groups translated only X. In particular
                    # straight gaps stay along X, with 1-by-2 um rectangles.
                    wanted = sorted(
                        tuple(
                            sorted(
                                (round(float(x), 6), round(float(y), 6))
                                for x, y in p.points
                            )
                        )
                        for p in original.polygons
                    )
                    observed = sorted(
                        tuple(
                            sorted(
                                (round(float(x) - 100 * index, 6), round(float(y), 6))
                                for x, y in p.points
                            )
                        )
                        for p in reference.get_polygons()
                    )
                    self.assertEqual(observed, wanted)

    def test_rejects_unattributed_and_cross_case_markers(self) -> None:
        batch = beol_batch.Batch({"first": 0, "second": 1}, 2)
        bad_places = [
            [],
            [report_pb2.Place(cell="unknown")],
            [report_pb2.Place(cell="fixture")],
            [
                report_pb2.Place(
                    cell="fixture", bounds_nm=report_pb2.Rect(x0=50000, x1=50010)
                )
            ],
            [
                report_pb2.Place(
                    cell="fixture", bounds_nm=report_pb2.Rect(x0=0, x1=100000)
                )
            ],
            [report_pb2.Place(cell="first"), report_pb2.Place(cell="second")],
        ]
        for places in bad_places:
            with self.subTest(places=places):
                report = report_pb2.Report()
                report.decks.add().rules.add(
                    name="m1.1"
                ).violations.add().places.extend(places)
                with self.assertRaises(AssertionError):
                    batch.counts(report)

    def test_rejects_active_or_oversized_fixtures(self) -> None:
        active = gdstk.Cell("active").add(gdstk.rectangle((0, 0), (1, 1), layer=65))
        for cells in ([], [active], [f.width("m1", 30)]):
            with self.subTest(cells=cells), self.assertRaises(ValueError):
                beol_batch.write(self.directory / "bad.gds", cells)

    def equivalent(self, cells: list[gdstk.Cell]) -> Counter[tuple[int, str, str]]:
        config = rule_configuration("sky130A")
        resources = Resources.for_pdk("sky130A")
        wanted: Counter[tuple[int, str, str]] = Counter()
        for index, cell in enumerate(cells):
            path = self.directory / f"isolated_{index}.gds"
            fixtures.write(path, cell, 90, True)
            report = runner.check(
                config, path, "fixture", self.directory / f"isolated_{index}", resources
            )
            self.assertEqual(
                {d.configuration.id for d in report.decks}, {"klayout_drc", "own"}
            )
            for deck in report.decks:
                for rule in deck.rules:
                    if rule.violations:
                        wanted[index, deck.configuration.id, rule.name] = len(
                            rule.violations
                        )
        path = self.directory / "batch.gds"
        batch = beol_batch.write(path, cells)
        report = runner.check(
            config, path, "fixture", self.directory / "batch", resources
        )
        self.assertEqual(
            {d.configuration.id for d in report.decks}, {"klayout_drc", "own"}
        )
        self.assertEqual(batch.counts(report), wanted)
        return wanted

    def test_nested_corner_equivalence(self) -> None:
        cells = []
        for first, second in ((0.075, 0.075), (0, 0.080), (0.080, 0)):
            cells.append(
                gdstk.Cell("nested").add(
                    gdstk.Reference(
                        f.li_corner(first, second),
                        origin=(3, 2),
                        rotation=math.pi / 2,
                        x_reflection=True,
                    )
                )
            )
        self.assertEqual(
            self.equivalent(cells), Counter({(0, "klayout_drc", "li.5"): 1})
        )

    def test_huge_metal_equivalence(self) -> None:
        self.assertEqual(
            self.equivalent([f.huge("m1", 0.275), f.huge("m1", 0.280)]),
            Counter({(0, "klayout_drc", "m1.3ab"): 1}),
        )


if __name__ == "__main__":
    unittest.main()
