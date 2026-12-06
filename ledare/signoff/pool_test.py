# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of what the checks that read the electromigration check's pool
beside it measure from (pool.py's `Given`), and of the limits that they
find a use's temperature covered by (`planned_limits`)."""

from __future__ import annotations

import argparse
import dataclasses
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import taken_estimates
from ledare.layout.tech import Tech, TechError
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.signoff.pool import Given, planned_limits

# sky130A's column at 125 °C, Ledare's estimate, which the pool's planning
# reads, and its m1's figure there, 0.374 of the 90 °C one, 2.8 mA per um.
_COLUMN = "estimated_electromigration_at_125c"
_M1_AT_90 = 2.8


def _limit(
    tech: Tech, layer: str, celsius: float, figure: str = "unidirectional"
) -> float:
    """`layer`'s `figure` of a current limit at `celsius`, in mA per um of a
    wire's width or per cut: of its one entry, on no conductor below, in
    the column that covers `celsius` (`Tech.limit_column`), as the crate
    `tech` reads it (ledare/layout/model/tech_tests.rs); none of a layer
    that the limits mark unlimited, which the crate refuses."""
    assert layer not in tech.unlimited, f"{layer} is unlimited"
    (limit,) = [
        found
        for found in tech.limit_column(celsius).limits
        if found.layer == layer and not found.below
    ]
    return value_in(getattr(limit, figure), "mA" if tech.is_cut(layer) else "mA/um")


def _runfile(path: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(own_path(f"pdks/sky130A/{path}"))
    assert found is not None
    return found


class GivenTest(unittest.TestCase):
    def test_no_field_has_a_default(self) -> None:
        """What makes both that make a `Given`, a check's command line and a
        sweep, give every field: ty refuses a call that leaves out a field
        without a default."""
        for found in dataclasses.fields(Given):
            with self.subTest(field=found.name):
                self.assertIs(found.default, dataclasses.MISSING)
                self.assertIs(found.default_factory, dataclasses.MISSING)


class PlannedLimitsTest(unittest.TestCase):
    """sky130A's limits as a check's `report` command reads them, from the
    pool's answers file that the answers action wrote of the block's
    extraction's file of what it takes of them, as the pool's planning
    does: Ledare's column at 125 °C, the block's own derating in its place,
    or none, where the block declines it."""

    def _limits(
        self, declined: list[str], overrides: dict[str, float], directory: str
    ) -> argparse.Namespace:
        out = Path(directory) / f"answers{len(list(Path(directory).iterdir()))}"
        taken = Path(directory) / f"taken{len(list(Path(directory).iterdir()))}"
        taken.write_bytes(
            taken_estimates.message(declined, overrides).SerializeToString()
        )
        files = runfiles.Create()
        assert files is not None
        tool = files.Rlocation(os.environ["ANSWERS_TOOL"])
        assert tool is not None, "ANSWERS_TOOL is not in the runfiles"
        subprocess.run(
            [
                tool,
                f"--descriptor={_runfile('sky130A.binpb')}",
                f"--planned={_runfile(f'sky130A_{_COLUMN}_read.binpb')}",
                f"--taken-estimates={taken}",
                f"--out={out}",
            ],
            check=True,
        )
        return argparse.Namespace(pool_answers=str(out))

    def test_the_column_as_the_block_takes_it(self) -> None:
        pdk = pdk_testing.load("sky130A")
        with tempfile.TemporaryDirectory() as directory:
            for overridden, share in (
                ({}, 0.374),
                ({_COLUMN: 0.5}, 0.5),
            ):
                with self.subTest(overridden=overridden):
                    args = self._limits([], overridden, directory)
                    tech = Tech(planned_limits(args, pdk).pdk)
                    self.assertAlmostEqual(_limit(tech, "m1", 125), share * _M1_AT_90)
            args = self._limits([_COLUMN], {}, directory)
            covered = planned_limits(args, pdk)
        self.assertEqual(covered.declined, {_COLUMN: (125.0,)})
        with self.assertRaisesRegex(TechError, "no source covers sky130A at 125 °C"):
            Tech(covered.pdk).limit_column(125)


if __name__ == "__main__":
    unittest.main()
