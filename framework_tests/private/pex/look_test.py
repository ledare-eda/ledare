# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look of a netlist whose wiring `pex` reduced says so."""

import pathlib
import sys
import unittest

from ledare.spec.look.dumped import Dumps, located

_WIRING = r"extracted wiring reduced, from \d+ nodes to \d+$"


class LookTest(unittest.TestCase):
    dumps: Dumps
    plan: str

    def test_the_tables_say_it(self) -> None:
        for name in ("calls.arrow", "figures.arrow", "plots.arrow"):
            self.assertRegex(
                self.dumps.table(name).metadata["ledare.look.wiring"], _WIRING
            )

    def test_the_plan_says_it_first(self) -> None:
        listing = pathlib.Path(located(self.plan)).read_text(encoding="utf-8")
        self.assertRegex(listing.splitlines()[0], "^the extracted netlist: " + _WIRING)


if __name__ == "__main__":
    LookTest.dumps = Dumps(*sys.argv[1:4])
    # The listing is beside the script that prints it, of its stem.
    LookTest.plan = sys.argv[4].removesuffix(".sh") + ".txt"
    unittest.main(argv=sys.argv[:1])
