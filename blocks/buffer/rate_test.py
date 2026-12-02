# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The rate at which the inverter's, the buffer's and its second stage's
activities cycle (their requirements' `rate`) is the SAR ADC's comparator
clock, `comparator_clock_period` in blocks/cdac/requirements/sar_adc.bzl,
which a requirement file can't load: the inverter's requirement files and
the buffer's `_RATE` in BUILD.bazel copy it. This test fails where a copy
disagrees with the clock, so that a change of the clock can't leave them
behind. BUILD gives it the clock on each process from `SAR_ADC`, and it
reads each target's built requirements."""

from __future__ import annotations

import argparse
import math
import sys
import unittest

from blocks.buffer.buffer_pb2 import BufferRequirements
from blocks.inverter.inverter_pb2 import InverterRequirements
from ledare import block
from ledare.quantity.quantity import Quantity, value_in

BUFFER = block.load("//blocks/buffer:buffer")
INVERTER_X3 = block.load("//blocks/buffer:inverter_x3")
INVERTER = block.load("//blocks/inverter:inverter")

# The SAR ADC's comparator clock period on each process, from the test's
# arguments.
_CLOCK: dict[str, Quantity] = {}


class RateTest(unittest.TestCase):
    def test_each_rate_is_the_comparator_clock(self) -> None:
        self.assertEqual(sorted(_CLOCK), sorted(INVERTER.processes))
        for pdk, clock in _CLOCK.items():
            period = value_in(clock, "s")
            for target, requirements in (
                ("//blocks/inverter", INVERTER.requirements(pdk, InverterRequirements)),
                ("//blocks/buffer", BUFFER.requirements(pdk, BufferRequirements)),
                (
                    "//blocks/buffer:inverter_x3",
                    INVERTER_X3.requirements(pdk, InverterRequirements),
                ),
            ):
                with self.subTest(target=target, pdk=pdk):
                    hertz = value_in(requirements.rate, "Hz")
                    self.assertTrue(
                        math.isclose(hertz * period, 1, rel_tol=1e-12),
                        f"{target} on {pdk} cycles at {hertz:g} Hz, not at the SAR "
                        f"ADC's comparator clock, every {period:g} s "
                        "(comparator_clock_period in "
                        "blocks/cdac/requirements/sar_adc.bzl): change the copy",
                    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    # <pdk>=<value>,<unit>
    parser.add_argument("--clock-period", action="append", default=[])
    args, rest = parser.parse_known_args()
    for entry in args.clock_period:
        pdk, _, stated = entry.partition("=")
        value, _, unit = stated.partition(",")
        _CLOCK[pdk] = Quantity(value=float(value), unit=unit)
    unittest.main(argv=[sys.argv[0], *rest])
