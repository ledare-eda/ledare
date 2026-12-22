# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The cases' library: each family's names, the PDKs that each case draws
on and no other, and the shards' selection before drawing. It draws
nothing, so it takes no arguments."""

import unittest
from unittest.mock import patch

from ledare.layout.stick.cases.fixture_goldens import (
    FAMILIES,
    GUARDED,
    PDKS,
    Fixture,
    case,
    entries,
    fixtures,
    listed_points,
)
from third_party.python.shard import Shard

# What `stick_check` prints of a diagram that passes and lists a point
# without an image and a free end that no statement places.
_HEADING = (
    "What the symmetry statements list: the points that none gives an image "
    "and the free ends that none places:\n"
)
_NO_IMAGE = (
    'case.stk:14:17: `pair`\'s contacts of "outn" in its left half has no image '
    "under the symmetry statement at line 22 that compares it (in fixture on "
    'gf180mcuD)\n                pair := row("M1 | M2", sd = "up"),\n'
    "                ^^^^^^^^^\n"
)
_UNPLACED = (
    'case.stk:12:52: the free end of a wire on "inp" on `t_in` is placed by no '
    "symmetry statement: the statement at line 22 pairs it with free ends alone "
    "(in fixture on gf180mcuD)\n                t_in := track(...),\n"
    "                                                   ^^^^^\n"
)
_PASSED = "case.stk: 1 of 1 variants pass\n"


class FixtureGoldensTest(unittest.TestCase):
    def test_the_rings_are_their_pictures_cases(self) -> None:
        both, sky, gf = PDKS, ("sky130A",), ("gf180mcuD",)
        self.assertEqual(
            [(f.name, f.pdks) for f in fixtures("rings")],
            [
                ("nmos", both),
                ("pmos", both),
                ("nmos_butted", both),
                ("pmos_butted", both),
                ("nmos_side", both),
                ("pmos_side", both),
                ("nmos_marked", sky),
                ("pmos_marked", sky),
                ("nmos_double", gf),
                ("pmos_double", both),
            ],
        )

    def test_the_widths_are_their_pictures_cases(self) -> None:
        names = ["arrays", "wide", "layers", "stacked", "pads", "stacked_pads"]
        names += ["neighbours", "square", "square_small"]
        found = list(fixtures("widths"))
        self.assertEqual([(f.name, f.pdks) for f in found], [(n, PDKS) for n in names])
        self.assertTrue(all(f.at_fixture_tap_distance for f in found))

    def test_the_capacitors_are_their_pictures_cases(self) -> None:
        self.assertEqual(
            [(f.name, f.pdks) for f in fixtures("capacitors")],
            [("over", PDKS), ("among", PDKS)],
        )
        self.assertEqual(GUARDED.pdks, ("gf180mcuD",))

    def test_the_dummies_are_their_pictures_cases(self) -> None:
        self.assertEqual(
            [(f.name, f.pdks) for f in fixtures("dummies")],
            [(name, PDKS) for name in ("two", "one_finger", "butted")],
        )

    def test_the_dummy_switches_are_their_pictures_cases(self) -> None:
        self.assertEqual(
            [(f.name, f.pdks) for f in fixtures("dummy_switches")],
            [(name, PDKS) for name in ("switch", "stepped", "heads")],
        )

    def test_the_landings_are_their_pictures_cases(self) -> None:
        self.assertEqual(
            [(f.name, f.pdks) for f in fixtures("landings")],
            [
                (name, PDKS)
                for name in (
                    "between",
                    "over",
                    "near",
                    "beyond",
                    "track",
                    "strap_over",
                    "run_on",
                    "diode_tracks",
                    "diode_strap",
                )
            ],
        )

    def test_the_resistors_are_their_pictures_cases(self) -> None:
        self.assertEqual(
            [(f.name, f.pdks) for f in fixtures("resistors")],
            [(name, PDKS) for name in ("pair", "chain", "between")],
        )

    def test_every_family_has_distinct_entries_on_its_cases_pdks(self) -> None:
        for family in FAMILIES:
            with self.subTest(family=family):
                found = list(fixtures(family))
                names = [f.name for f in found]
                self.assertTrue(names)
                self.assertEqual(len(names), len(set(names)))
                with patch.object(Fixture, "entry", autospec=True) as drawn:
                    list(entries(family))
                self.assertEqual(
                    [
                        (call.args[1], call.args[0].name)
                        for call in drawn.call_args_list
                    ],
                    [(pdk, f.name) for pdk in PDKS for f in found if pdk in f.pdks],
                )

    def test_shards_select_before_drawing_and_together_cover_every_entry(self) -> None:
        expected = [
            (pdk, fixture.name) for pdk in PDKS for fixture in fixtures("dummies")
        ]
        found: list[tuple[str, str]] = []
        for index in range(2):
            with patch.object(Fixture, "entry", autospec=True) as drawn:
                list(entries("dummies", shard=Shard(2, index)))
            selected = [(c.args[1], c.args[0].name) for c in drawn.call_args_list]
            self.assertEqual(selected, expected[index::2])
            found.extend(selected)
        self.assertCountEqual(found, expected)

    def test_a_case_is_drawn_on_its_pictures_pdks_alone(self) -> None:
        (two, *_) = fixtures("dummies")
        alone = Fixture(
            two.name, two.diagram, two.schematic, two.parameters, ("sky130A",)
        )
        with self.assertRaisesRegex(ValueError, "two draws on sky130A alone"):
            alone.drawn("gf180mcuD")

    def test_a_typo_in_the_family_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "unknown stick case family"):
            list(fixtures("dummy"))

    def test_case_and_with_diagram_select_and_replace_the_diagram(self) -> None:
        found = case("resistors", "chain")
        self.assertEqual(found.diagram, "resistors_chain.stk")
        other = found.with_diagram("other.stk")
        self.assertEqual(other.name, "chain (other.stk)")
        self.assertEqual(other.diagram, "other.stk")
        self.assertEqual(other.schematic, found.schematic)
        self.assertEqual(other.parameters, found.parameters)
        self.assertEqual(other.pdks, found.pdks)


class ListedPointsTest(unittest.TestCase):
    def test_a_missing_image_stays_beside_the_listed_entries(self) -> None:
        # The unplaced free end, which has an image, is left out; the point
        # without one stays.
        printed = _HEADING + _UNPLACED + _NO_IMAGE + _PASSED
        # As the listing reads, without the newline before the line of the
        # variants that pass.
        self.assertEqual(listed_points(printed), _NO_IMAGE[:-1])

    def test_nothing_listed_is_empty(self) -> None:
        self.assertEqual(listed_points(_PASSED), "")
        self.assertEqual(listed_points(_HEADING + _UNPLACED + _PASSED), "")

    def test_entries_under_another_heading_are_refused(self) -> None:
        # A heading that this doesn't read, as where stick_check's changes,
        # never reads a missing image as none.
        printed = "The points that no statement gives an image:\n" + _NO_IMAGE + _PASSED
        with self.assertRaisesRegex(RuntimeError, "under no listing that this reads"):
            listed_points(printed)


if __name__ == "__main__":
    unittest.main()
