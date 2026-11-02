"""Stable fixture names, frame gap coverage and selection before drawing."""

import unittest
from unittest.mock import patch

from ic.ledare.layout import golden
from ic.ledare.layout.routing.pictures.fixture_goldens import (
    FAMILIES,
    PDKS,
    Fixture,
    entries,
    fixtures,
)


class FixtureGoldensTest(unittest.TestCase):
    def test_frame_names_distinguish_alignments_sizes_symmetry_and_gaps(self) -> None:
        self.assertEqual(
            [fixture.name for fixture in fixtures("frames")],
            [
                "top gaps=auto",
                "bottom gaps=at_least_2500_1000",
                "wide gaps=auto",
                "level gaps=auto",
                "top gaps=2000_2500",
                "bottom gaps=2000_2500",
                "mirrored gaps=auto",
            ],
        )

    def test_every_family_has_distinct_entries_on_both_pdks(self) -> None:
        for family in FAMILIES:
            with self.subTest(family=family):
                names = [fixture.name for fixture in fixtures(family)]
                self.assertTrue(names)
                self.assertEqual(len(names), len(set(names)))
                with patch.object(Fixture, "entry", autospec=True) as drawn:
                    list(entries(family))
                self.assertEqual(
                    [
                        (call.args[1], call.args[0].name)
                        for call in drawn.call_args_list
                    ],
                    [(pdk, name) for pdk in PDKS for name in names],
                )

    def test_shards_select_before_drawing_and_together_cover_every_entry(self) -> None:
        expected = [
            (pdk, fixture.name) for pdk in PDKS for fixture in fixtures("frames")
        ]
        found: list[tuple[str, str]] = []
        for index in range(3):
            with patch.object(Fixture, "entry", autospec=True) as drawn:
                list(entries("frames", shard=golden.Shard(3, index)))
            selected = [(c.args[1], c.args[0].name) for c in drawn.call_args_list]
            self.assertEqual(selected, expected[index::3])
            found.extend(selected)
        self.assertCountEqual(found, expected)

    def test_a_typo_in_the_family_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "unknown picture fixture family"):
            list(fixtures("frame"))


if __name__ == "__main__":
    unittest.main()
