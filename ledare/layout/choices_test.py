# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The records of a lowering's report of its choices (choices.py): a
report's way of each via's cuts, by via (`Choices.ways`)."""

from __future__ import annotations

import unittest

from ledare.layout.choices import Choices, RoomTaken, RoomVia


class ChoicesTest(unittest.TestCase):
    def test_a_reports_ways_are_each_vias_rooms_by_via_sorted(self) -> None:
        # u's room of two vias, u and w, at x; v's at one cut; t's at y, of
        # w too, as a report that a message brings may name a via in two
        # rooms: each via its room's way, w the later's (y, where the first
        # room's would give x), every via of a room (w, where its first via
        # alone would leave it out), sorted by via (t first, where the
        # rooms' order would put u).
        def room(choice: str, vias: tuple[str, ...], way: str) -> RoomTaken:
            return RoomTaken(
                choice,
                tuple(RoomVia(v, "x", frozenset({"via1"})) for v in vias),
                way,
                "auto",
                choice,
                False,
            )

        choices = Choices(
            rooms=(
                room("u", ("u", "w"), "x"),
                room("v", ("v",), "one"),
                room("t", ("t", "w"), "y"),
            )
        )
        ways = choices.ways()
        self.assertEqual(ways, {"t": "y", "u": "x", "v": "one", "w": "y"})
        self.assertEqual(list(ways), ["t", "u", "v", "w"])
        self.assertEqual(Choices().ways(), {})


if __name__ == "__main__":
    unittest.main()
