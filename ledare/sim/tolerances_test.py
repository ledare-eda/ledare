# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a check reads of an `Op`'s tolerance, and of a transient's, is what
its command's option says, read strictly, so that another option in the
string fails rather than giving its value (ledare/sim/simulator_test.py held
it until step 8 of proposals/done/measurement_api.md)."""

from __future__ import annotations

import unittest

from ledare.sim.tolerances import (
    DEFAULT_RELTOL_OPTION,
    STATIC_RELTOL,
    STATIC_RELTOL_OPTION,
    TRANSIENT_RELTOL,
    VNTOL,
    reltol,
)


class TolerancesTest(unittest.TestCase):
    def test_the_static_and_transient_tolerances_as_numbers(self) -> None:
        self.assertEqual(STATIC_RELTOL_OPTION, "option reltol=1e-6")
        self.assertEqual(STATIC_RELTOL, 1e-6)
        self.assertEqual(DEFAULT_RELTOL_OPTION, "option reltol=1e-3")
        self.assertEqual(TRANSIENT_RELTOL, 1e-3)
        self.assertEqual(VNTOL, 1e-6)
        for option in ("option reltol=1e-6 abstol=1e-12", "option abstol=1e-12"):
            with self.subTest(option=option):
                with self.assertRaisesRegex(ValueError, "sets reltol alone"):
                    reltol(option)


if __name__ == "__main__":
    unittest.main()
