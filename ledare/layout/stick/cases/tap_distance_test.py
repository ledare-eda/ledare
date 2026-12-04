# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A case drawn on a PDK at another tap distance than its descriptor gives
(ledare/layout/rows/taps/tap_distance_testing.py), which three of the crossings
and every width draw on (`Fixture.at_fixture_tap_distance`), takes the
copy's figure through `DiagramLayout` as it stands, as the build's actions
never draw it: the copy's descriptor is the variant's (`variant_files`),
which Stick's programs read, and its `Pdk` the layout's, whose rows hold
the distance. So the dummies' `two` is refused at 500 nm, which its row's
far end doesn't meet, and draws at the tests' own 15 um on sky130A, as at
the descriptor's figure, which its one row meets either way. Each by the
drawing program, as the build's actions draw (`Fixture.drawn`), its refusal
the rows' placement in the process, which the drawer runs before it."""

from __future__ import annotations

import dataclasses
import sys
import unittest

from ledare.layout.rows.taps.tap_distance_testing import at_tap_distance, fixture_pdk
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.pdk import testing as pdk_testing


class TapDistanceTest(unittest.TestCase):
    def test_a_case_takes_the_copys_tap_distance(self) -> None:
        (two, *_) = fixture_goldens.fixtures("dummies")
        plain = pdk_testing.load("sky130A")
        near = at_tap_distance(plain, 500)
        with self.assertRaisesRegex(
            diagram.DiagramError, r"tap rows that reach it.*sky130A allows 0.5 um"
        ) as refused:
            two.layout().drawn(two.parameters, near)
        self.assertEqual(refused.exception.stage, "placement")
        at = dataclasses.replace(two, at_fixture_tap_distance=True)
        self.assertIs(at.pdk("sky130A"), fixture_pdk("sky130A"))
        self.assertNotEqual(at.pdk("sky130A").descriptor, plain.descriptor)
        self.assertEqual(
            at.drawn("sky130A").cell.fingerprint(),
            two.drawn("sky130A").cell.fingerprint(),
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
