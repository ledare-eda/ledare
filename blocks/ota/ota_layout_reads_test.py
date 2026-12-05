# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""What the OTA's spec of data's tests read of the layout, as the runner
finds it (ledare/spec/data_run.py's `layout_reads`): the area's test, the
offset's Monte Carlo samples, which deal an extracted block's mismatch by
its units, and the low-offset OTA's offset per gradient, whose cases shift
its fingers where they are: what a tool that measures in its process draws a
layout for (a spec check before layout reads none of the layout).
"""

from __future__ import annotations

import unittest

from ledare.runfiles import own_path
from ledare.spec import data_run, data_spec

# Each block's spec of data, by its path in the runfiles.
_DATA_SPECS = {
    "ota": own_path("blocks/ota/ota_verification_data_spec.binpb"),
    "ota_low_offset": own_path(
        "blocks/ota/ota_low_offset_verification_data_spec.binpb"
    ),
}


def _reads(name: str, *tests: str) -> data_run.LayoutReads:
    found = data_spec.found_of(_DATA_SPECS[name])
    return data_run.layout_reads(found, tests)


class LayoutReadsTest(unittest.TestCase):
    def test_what_the_tests_read_of_the_layout(self) -> None:
        # The area's test, and the offset's Monte Carlo samples, which deal
        # an extracted block's mismatch by its units.
        self.assertEqual(_reads("ota"), data_run.LayoutReads(True, False, True, False))
        self.assertEqual(
            _reads("ota", "test_operating_point"),
            data_run.LayoutReads(False, False, False, False),
        )
        # And the low-offset OTA's offset per gradient, whose cases shift its
        # fingers where they are, of a block under test of either netlist.
        found = _reads("ota_low_offset", "test_gradient")
        self.assertEqual(found, data_run.LayoutReads(False, True, False, False))
        self.assertTrue(found.places(extracted=False))
        self.assertFalse(_reads("ota", "test_offset").places(extracted=False))
        self.assertTrue(_reads("ota", "test_offset").places(extracted=True))


if __name__ == "__main__":
    unittest.main()
