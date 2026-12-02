# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A variant's parameters and requirements, as its description gives
them: per process, its block's built files first, then its values, the
overlay that `ledare_values` wrote of its file and its dict."""

from __future__ import annotations

import unittest
from pathlib import Path

from ledare import block as block_lib
from ledare import units
from ledare.quantity.quantity import value_in
from ledare.tests.variant_test import sized_pb2
from ledare.tests.variant_test.sized_pb2 import SizedParameters, SizedRequirements

SIZED_WIDE = block_lib.load("//ledare/tests/variant_test/elsewhere:sized_wide")

_PACKAGE = Path("ledare/tests/variant_test/elsewhere")


class MergeOrderTest(unittest.TestCase):
    def test_parameters(self) -> None:
        p = SIZED_WIDE.parameters("gf180mcuD", SizedParameters)
        # The dict's width over the file's 2 um, the file's fingers over the
        # block's one, and the block's length, which neither sets.
        self.assertEqual(units.length_nm(p.w), 3000)
        self.assertEqual(p.fingers, 2)
        self.assertEqual(units.length_nm(p.l), 500)

    def test_requirements(self) -> None:
        r = SIZED_WIDE.requirements("gf180mcuD", SizedRequirements)
        # The dict's largest area over the file's 60 um^2 and the block's
        # 30 um^2: looser, as a wider transistor takes more; and the file's
        # smallest, which the block doesn't state.
        self.assertEqual(value_in(r.max_area, "m^2"), 50e-12)
        self.assertEqual(value_in(r.min_area, "m^2"), 1e-12)

    def test_compiled_binpb_targets(self) -> None:
        # Its own partial `.txtpb` files compile via `binary_proto
        # --allow_partial` even when omitting `LEGACY_REQUIRED` fields (`l`,
        # `max_gate_coupling`).
        own_p = sized_pb2.SizedParameters.FromString(
            (
                _PACKAGE / "values_sized_wide_parameters_gf180mcuD_file.binpb"
            ).read_bytes()
        )
        self.assertFalse(own_p.HasField("l"))
        self.assertEqual(own_p.w.um, 2.0)
        self.assertEqual(own_p.fingers, 2)

        # The overlays: the dict over the file, and nothing else, which the
        # variant's Stage 1 passes through.
        for name in (
            "values_sized_wide_parameters_gf180mcuD.binpb",
            "sized_wide_gf180mcuD_parameters_file.binpb",
        ):
            raw_p = sized_pb2.SizedParameters.FromString((_PACKAGE / name).read_bytes())
            self.assertFalse(raw_p.HasField("l"))
            self.assertEqual(raw_p.w.um, 3.0)
            self.assertEqual(raw_p.fingers, 2)

        for name in (
            "values_sized_wide_requirements_gf180mcuD.binpb",
            "sized_wide_gf180mcuD_requirements_file.binpb",
        ):
            raw_r = sized_pb2.SizedRequirements.FromString(
                (_PACKAGE / name).read_bytes()
            )
            self.assertFalse(raw_r.HasField("max_gate_coupling"))
            self.assertAlmostEqual(raw_r.max_area.value, 50e-12)
            self.assertAlmostEqual(raw_r.min_area.value, 1e-12)

        merged_r = sized_pb2.SizedRequirements.FromString(
            (_PACKAGE / "sized_wide_gf180mcuD_requirements.binpb").read_bytes()
        )
        self.assertEqual(
            merged_r, SIZED_WIDE.requirements("gf180mcuD", SizedRequirements)
        )


if __name__ == "__main__":
    unittest.main()
