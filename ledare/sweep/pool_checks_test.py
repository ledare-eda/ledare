# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The listing of the checks that a sweep runs beside the electromigration
check (`pool_checks_listing` in ledare/ledare.bzl), which sweep_test runs
from, held to the build: a block's real sweep arguments, read by the
sweep's own command line (`parser`, `block_of`), give it the listing's
checks, and no other, in its order; and a check's program, given the
answers file of the set that the listing names it, writes the report that
the sweep's in-process fill gives, of a block whose report rests on an
estimate of that set.

    pool_checks_test <rlocation of a block's sweep arguments>
"""

from __future__ import annotations

import argparse
import importlib
import sys
import unittest
from collections.abc import Sequence

from ledare import arguments, units
from ledare.pdk import answers_files
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.signoff import local_pool, programs
from ledare.signoff.diode_bias import protected
from ledare.signoff.electromigration.testing import BiasedSpec, lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.pool import Given, planned_limits
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.sweep import pool_checks_listing, sweep

# The file of a block's sweep's arguments, by its path in the runfiles.
_ARGUMENTS = ""

_LISTED = tuple(sweep.PoolCheck.parse(a) for a in pool_checks_listing.POOL_CHECKS)


def differences(
    found: Sequence[sweep.PoolCheck], listed: Sequence[sweep.PoolCheck]
) -> list[str]:
    """What differs between `found`, the checks that a sweep's arguments
    give it, and `listed`, the listing's: each that one has and the other
    lacks, or the same in another order; empty for none."""
    problems = [f"the sweep lacks {c.check}" for c in listed if c not in found]
    problems += [f"the listing lacks {c.check}" for c in found if c not in listed]
    if not problems and list(found) != list(listed):
        problems.append("the sweep has the listing's checks in another order")
    return problems


class ArgumentsTest(unittest.TestCase):
    def test_a_blocks_sweep_runs_the_listings_checks(self) -> None:
        """The checks that a block's sweep arguments give the sweep, as its
        command line reads them, are the listing's, in its order."""
        args = arguments.parse(sweep.parser(), ["sweep.txtpb", f"@{_ARGUMENTS}"])
        found = sweep.block_of(args).pool_checks
        self.assertEqual(differences(found, _LISTED), [])
        self.assertIn("diode_bias", [c.check for c in found])

    def test_a_stale_list_differs(self) -> None:
        """The comparison fails a list that lacks a check, as sweep_test's
        own did before it read the listing, one that has a check more, one
        whose check differs, and the same checks in another order."""
        stale = [c for c in _LISTED if c.check != "diode_bias"]
        self.assertEqual(differences(_LISTED, stale), ["the listing lacks diode_bias"])
        self.assertEqual(differences(stale, _LISTED), ["the sweep lacks diode_bias"])
        changed = [
            sweep.PoolCheck(c.check, c.program, not c.cells)
            if c.check == "narrow_poly"
            else c
            for c in _LISTED
        ]
        self.assertTrue(differences(_LISTED, changed))
        self.assertEqual(
            differences(_LISTED, _LISTED[::-1]),
            ["the sweep has the listing's checks in another order"],
        )


# Of the checks that read no cells, those whose reports of the protected
# inverter on gf180mcuD rest on an estimate of their set's, the junctions'
# forward bias, which the wrong set's file leaves out.
_ESTIMATED = ("diode_bias", "voltages")


class AnswersTest(unittest.TestCase):
    def test_each_check_reads_the_set_that_the_listing_names(self) -> None:
        """Each of `_ESTIMATED`'s programs, given the answers file of the set
        that the listing names it, writes the report that its function
        gives with the answers filled in its process, as a sweep's: the
        same, and resting on Ledare's estimate."""
        pdk = pdk_lib.load("gf180mcuD")
        p = units.um(2)
        spec = BiasedSpec(
            protected.protected_inverter(p, pdk),
            pdk,
            p,
            requirements=Use(lifetime=lifetime(125, scales=(1.0,))),
        )
        pool = answers_files.path("gf180mcuD", "pool")
        limited = planned_limits(argparse.Namespace(pool_answers=str(pool)), pdk)
        checks = {c.check: c for c in _LISTED}
        # Their readings, simulated in process, as a sweep's, by the Rust
        # programs that a block's actions run (local_pool.py).
        simulated = local_pool.readings_of(spec, "//t:protected", list(_ESTIMATED))
        for name in _ESTIMATED:
            with self.subTest(check=name):
                check = checks[name]
                self.assertFalse(check.cells)
                own = pool_checks_listing.ANSWERS[name]
                self.assertTrue(own)
                readings = Readings(PoolReadings.FromString(simulated[name]))
                # The program as its action runs it, given the PDK's
                # files and the set's answers file.
                files = {
                    "circuit": spec.dut.package.SerializeToString(),
                    "descriptor": pdk.descriptor.SerializeToString(),
                    "readings": simulated[name],
                }
                signoff = []
                if name == "diode_bias":
                    signoff = ["--signoff={signoff}"]
                    files["signoff"] = signoff_lib.file_of(pdk).SerializeToString()
                found = programs.run(
                    importlib.import_module(check.program).PROGRAM,
                    [
                        "report",
                        "--circuit={circuit}",
                        "--pdk=gf180mcuD",
                        "--descriptor={descriptor}",
                        *signoff,
                        "--block=//t:protected",
                        "--readings={readings}",
                        f"--pool-answers={pool}",
                        f"--answers={answers_files.path('gf180mcuD', own)}",
                        "--report={report}",
                    ],
                    files,
                    ["report"],
                )
                filled = check.measure(
                    Given(
                        target="//t:protected",
                        pdk=limited.pdk,
                        package=spec.dut.package,
                        cell=None,
                        readings=readings,
                        answers=None,
                    )
                )
                written = type(filled).FromString(found["report"])
                self.assertEqual(written, filled)
                self.assertIn(
                    "estimated_forward_bias",
                    [e.estimate for e in getattr(written, "estimated")],
                )


if __name__ == "__main__":
    _ARGUMENTS = sys.argv.pop(1)
    unittest.main()
