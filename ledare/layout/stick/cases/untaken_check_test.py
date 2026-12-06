# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The untaken contacts' cases on Stick (fixture_goldens.py's `UNTAKEN`,
untaken.py) on a PDK: two NMOS in series of the narrowest fingers that hold
a contact, whose shared region's contact no wire, rail or strap takes, its
pad of one contact under the least area of the PDK's top strap. `finish`
refuses it, at the row's line, naming the contact, its net, its area and
the least, and how to take it, where DRC alone found it before.

Usage: untaken_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import sys
import unittest

from ledare.layout.stick.cases import fixture_goldens

PDK = MAGIC = NETGEN = ""

# The pad of x's one contact on each PDK at its narrowest fingers, where
# the rows place it, its area, and the least of its layer.
_PAD = {
    "gf180mcuD": "m1 at (-0.13, 1.29)-(0.13, 1.65) um of 0.0936 um^2, under m1's least area, 0.1444 um^2",
    "sky130A": "m1 at (-0.13, 1.005)-(0.13, 1.295) um of 0.0754 um^2, under m1's least area, 0.083 um^2",
}


class UntakenCheckTest(unittest.TestCase):
    def test_an_untaken_contacts_pad_under_its_area_is_refused_at_its_row(self) -> None:
        (case,) = fixture_goldens.UNTAKEN
        with self.assertRaises(Exception) as refused:
            case.drawn(PDK)
        self.assertIn(
            'untaken_series.stk:16: row("MNA MNB", sd="down", name="nmos"): its contact '
            f"nmos.x.sd.3 on x is {_PAD[PDK]}, which DRC finds, as no wire, rail or strap "
            'takes it: take it by a wire, `track(wire("x", contacts(nmos, "x")))`, or join '
            "it to more of x's m1",
            str(refused.exception),
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
