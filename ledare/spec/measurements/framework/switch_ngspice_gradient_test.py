# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""circuit.proto's switch on the pinned ngspice under a die gradient, whose
operating points are solved to reltol 1e-9: of switch_ngspice_test's cases,
those whose bands a deck takes at that tolerance (spice_writer.rs,
`switch_least_width`), each converges and is the law's within the accuracy
that the decision states, of v(a, b)'s sign and between off's and on's
(ledare/toolbox/ngspice/docs/decisions.md, "A switch is a behavioural current
source of its law, ..."). With SWITCH_LAW_SWEEP=1 (the manual
`switch_ngspice_gradient_sweep_test`), every corner and those of 60,000 drawn
cases."""

from __future__ import annotations

import os
import unittest

from ledare.spec.measurements.framework import switch_law
from ledare.spec.measurements.framework.switch_law import Held

_SWEEP = os.environ.get("SWITCH_LAW_SWEEP") == "1"


class GradientRegressionTest(unittest.TestCase):
    """The regression's cases under a gradient, of what a deck takes at its
    tolerance: the corners at eight of the bands, the common mode, a and b
    at a level and drawn ones; in the sweep, every corner and those of
    60,000 drawn cases."""

    held: list[Held]

    @classmethod
    def setUpClass(cls) -> None:
        kept = switch_law.regression(_SWEEP, switch_law.GRADIENT_RELTOL)
        assert len(kept) > (4000 if not _SWEEP else 40000), len(kept)
        cls.held = [
            switch_law.held(r) for r in switch_law.simulated(kept, gradient=True)
        ]

    def test_every_case_is_the_laws_within_the_stated_accuracy(self) -> None:
        for held in self.held:
            self.assertEqual(held.notes, [], switch_law.described(held))
            self.assertEqual(held.broken, [], switch_law.described(held))
        outside = [h for h in self.held if max(h.ratios()) > 1]
        self.assertEqual(
            len(outside), 0, "\n".join(switch_law.described(h) for h in outside[:10])
        )


if __name__ == "__main__":
    unittest.main()
