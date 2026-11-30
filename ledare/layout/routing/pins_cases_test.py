# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds routing/pins.py's `pinning` on the real decisions reported by the
`StatedBackTest` cases (testdata/pins_cases.txtpb), the five of Stick's four,
the seven of routing/lowering's requests_test.py's six and the two of its
sides_test.py's: the Rust lowering tests in
`ledare/layout/draw/lowering_cases/` (`stick_requests_tests.rs`,
`stated_tests.rs`) and `ledare/layout/routing/lowering/cases/`
(`sides_tests.rs`) assert that each lowering reports those exact `Choices`
and state back those exact statements and gaps without copying `pins.py`."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import statements_messages
from ledare.layout.routing import pins, pins_cases_pb2
from ledare.layout.routing.lowering import messages
from ledare.runfiles import own_path

_EXPECTED_CASES = (
    "frames_top_gf180mcuD",
    "widths_neighbours_gf180mcuD",
    "dummy_switches_stepped_sky130A",
    "widths_square_gf180mcuD",
    "landings_track_500_sky130A",
    "requests_vias_gf180mcuD",
    "requests_stacked_gf180mcuD",
    "requests_stated_room_gf180mcuD",
    "requests_two_choices_gf180mcuD",
    "requests_narrowed_gf180mcuD",
    "requests_frames_gf180mcuD",
    "requests_matched_gf180mcuD",
    "sides_two_shapes",
    "sides_reported_place",
)


def _load_cases() -> pins_cases_pb2.PinsCases:
    files = runfiles.Create()
    assert files is not None
    located = files.Rlocation(
        own_path("ledare/layout/routing/testdata/pins_cases.txtpb")
    )
    assert located is not None
    parsed = pins_cases_pb2.PinsCases()
    text_format.Parse(Path(located).read_text(encoding="utf-8"), parsed)
    return parsed


class PinsCasesTest(unittest.TestCase):
    def test_pinning_matches_the_recorded_stated_back_cases(self) -> None:
        recorded = _load_cases()
        self.assertEqual(tuple(c.name for c in recorded.cases), _EXPECTED_CASES)
        for case in recorded.cases:
            with self.subTest(case=case.name):
                choices = messages._choices_of(case.choices, "choices")
                got = pins.pinning(choices, why=case.why)
                self.assertEqual(
                    [statements_messages.message_of(s) for s in got.rooms],
                    list(case.rooms.statements),
                )
                self.assertEqual(
                    [statements_messages.message_of(s) for s in got.orders],
                    list(case.orders.statements),
                )
                self.assertEqual(
                    [statements_messages.message_of(s) for s in got.sides],
                    list(case.sides.statements),
                )
                self.assertEqual(
                    [statements_messages.message_of(s) for s in got.statements],
                    [
                        *case.rooms.statements,
                        *case.orders.statements,
                        *case.sides.statements,
                    ],
                )
                self.assertEqual(
                    [(frame, list(nms)) for frame, nms in got.gaps.items()],
                    [(g.frame, list(g.nm)) for g in case.gaps],
                )
                self.assertEqual(list(got.frame_gaps), list(case.frame_gaps))


if __name__ == "__main__":
    unittest.main()
