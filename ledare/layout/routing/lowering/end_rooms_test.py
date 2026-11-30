# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests G13's reading of a statement of `no_end_pads` at the routing's vias
(relaxed_rules.py's `covers`): it covers the cuts that the vias it names
drew, by the cell's named cuts, and a statement of no vias covers every
cut. The lowering's cases of the rooms of the end pads that it keeps at
its vias' cuts where G13 would draw them (decisions/routing.md, "The
lowering keeps the room of the end pad ...") are the drawing's lowering
cases' (draw/lowering_cases/end_rooms_tests.rs; proposals/done/layout_in_rust.md,
step 17), and the rooms' shapes are the crate `via_rows`' (`end_room`,
via_rows_tests.rs)."""

from __future__ import annotations

import unittest

from ledare.layout import relaxed_rules
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.statements import NoEndPads


class EndRoomsTest(unittest.TestCase):
    def test_a_statement_at_vias_covers_the_cuts_that_they_drew(self) -> None:
        # G13 reads which via drew a cut from the cell's named cuts.
        line = Shape("m2", Rect(0, 0, 2000, 280), "link")
        cut = Shape("via1", Rect(0, 10, 260, 270), "link")
        other = Shape("via1", Rect(1700, 10, 1960, 270), "link")
        vias = {(cut.layer, cut.rect): "va", (other.layer, other.rect): "vb"}
        stated = NoEndPads(("link",), (), "the test's via", ("va",))
        self.assertTrue(relaxed_rules.covers(stated, line, cut, vias))
        self.assertFalse(relaxed_rules.covers(stated, line, other, vias))
        whole = NoEndPads(("link",), (), "every via", ())
        self.assertTrue(relaxed_rules.covers(whole, line, other, vias))


if __name__ == "__main__":
    unittest.main()
