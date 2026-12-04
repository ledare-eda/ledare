# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the test-only PDK that holds no figure for a matched device's cuts
(matched_cuts_testing.py)."""

from __future__ import annotations

import unittest

from ledare.layout.rows.matched_cuts_testing import unheld
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing


class UnheldTest(unittest.TestCase):
    def test_it_answers_the_matched_cuts_as_unchecked_alone(self) -> None:
        """On each PDK, the copy's descriptor is the PDK's but for the
        matched cuts, which it answers as unchecked, drawn as any other's,
        where the PDK's own answers them by its figures; and its name the
        PDK's."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_testing.load(name)
                copy = unheld(pdk)
                self.assertEqual(copy.name, name)
                own_answer = pdk.descriptor.signoff.matched_cuts
                self.assertEqual(own_answer.WhichOneof("answer"), "limits")
                answer = copy.descriptor.signoff.matched_cuts
                self.assertEqual(answer.WhichOneof("answer"), "unchecked")
                self.assertEqual(
                    answer,
                    pdk_pb2.MatchedCuts(
                        unchecked=pdk_pb2.Unchecked(reason="drawn as any other's")
                    ),
                )
                rest = pdk_pb2.Pdk()
                rest.CopyFrom(copy.descriptor)
                rest.signoff.ClearField("matched_cuts")
                own = pdk_pb2.Pdk()
                own.CopyFrom(pdk.descriptor)
                own.signoff.ClearField("matched_cuts")
                self.assertEqual(rest, own)


if __name__ == "__main__":
    unittest.main()
