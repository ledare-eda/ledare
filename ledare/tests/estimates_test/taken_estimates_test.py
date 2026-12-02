# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What each target's extraction of its exceptions file writes of what it
takes of Ledare's estimates (`name_exceptions_extract`, ledare/ledare.bzl):
per process and kind, the names that it declines and its own figures,
sorted, with no reason, which the simulations and the answers' compiles
read (`TakenEstimates`); per process and reader, the same with why and of a
check's figures the target's figures, which the tests and tables read
(`EstimateReasons`); and, of a target without an exceptions file, an empty
file of each kind, at the same path (proposals/done/symbolic_block_macros.md,
"Exceptions").

Usage: taken_estimates_test.py <rlocation> ..., the files of the
extractions."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import exceptions_pb2

# Each file of the extractions by "<target>/<pdk>/<name>", its name less
# `.binpb`.
FILES: dict[str, Path] = {}

_SUFFIX = "_exceptions_extract"


def _bytes(target: str, pdk: str, name: str) -> bytes:
    return FILES[f"{target}/{pdk}/{name}"].read_bytes()


def taken(target: str, pdk: str, kind: str) -> exceptions_pb2.TakenEstimates:
    """What `target` takes of `kind` on `pdk`, without reasons."""
    return exceptions_pb2.TakenEstimates.FromString(
        _bytes(target, pdk, f"{kind}_estimates")
    )


def reasons(target: str, pdk: str, reader: str) -> exceptions_pb2.EstimateReasons:
    """What `target` takes on `pdk` of what `reader` reads, with why."""
    return exceptions_pb2.EstimateReasons.FromString(
        _bytes(target, pdk, f"estimates_{reader}")
    )


def overrides(found: exceptions_pb2.TakenEstimates) -> list[tuple[str, float]]:
    return [(o.estimate, o.value) for o in found.overridden]


class TakenEstimatesTest(unittest.TestCase):
    def assert_empty(self, target: str, pdk: str, *kinds: str) -> None:
        for kind in kinds:
            self.assertEqual(
                b"", _bytes(target, pdk, f"{kind}_estimates"), f"{target}'s {kind}"
            )

    def test_a_decline_of_a_mismatch(self) -> None:
        found = taken("resistor_declined", "gf180mcuD", "mismatch")
        self.assertEqual(["estimated_resistor_mismatch"], list(found.declined))
        self.assertEqual([], overrides(found))
        self.assertNotIn(
            b"a test", _bytes("resistor_declined", "gf180mcuD", "mismatch_estimates")
        )
        self.assert_empty("resistor_declined", "gf180mcuD", "stress", "planned")
        (declined,) = reasons("resistor_declined", "gf180mcuD", "spec").declined
        self.assertEqual(
            (
                "estimated_resistor_mismatch",
                "a test of a decline, with $ and | and ' in its reason",
            ),
            (declined.estimate, declined.why),
        )

    def test_an_override_of_a_mismatch(self) -> None:
        found = taken("resistor_overridden", "gf180mcuD", "mismatch")
        self.assertEqual([], list(found.declined))
        self.assertEqual([("estimated_resistor_mismatch", 2.5)], overrides(found))
        self.assertNotIn(
            b"a test", _bytes("resistor_overridden", "gf180mcuD", "mismatch_estimates")
        )
        (overridden,) = reasons("resistor_overridden", "gf180mcuD", "spec").overridden
        self.assertEqual(
            "a test of an override, with $ and | and ' in its reason", overridden.why
        )
        # A mismatch's figure reaches its planning, whose reports give it,
        # not its reasons.
        self.assertEqual([], list(overridden.figures))

    def test_no_exceptions_file(self) -> None:
        self.assert_empty("parent", "gf180mcuD", "mismatch", "stress", "planned")
        self.assertNotIn("parent/gf180mcuD/estimates_spec", FILES)

    def test_a_checks_figures_reach_no_simulation(self) -> None:
        self.assert_empty("transistor", "sky130A", "mismatch", "stress", "planned")
        signoff = reasons("transistor", "sky130A", "signoff")
        self.assertEqual(
            ["estimated_well_bias"], [d.estimate for d in signoff.declined]
        )
        (overridden,) = signoff.overridden
        self.assertEqual("estimated_tap_contacts", overridden.estimate)
        self.assertEqual([("", 5.0)], [(f.name, f.value) for f in overridden.figures])
        table = reasons("transistor", "sky130A", "table")
        self.assertEqual(["estimated_well_bias"], [d.estimate for d in table.declined])
        self.assertEqual(
            ["estimated_tap_contacts"], [o.estimate for o in table.overridden]
        )
        spec = reasons("transistor", "sky130A", "spec")
        self.assertEqual(b"", spec.SerializeToString())
        self.assertEqual(
            b"", reasons("transistor", "sky130A", "voltages").SerializeToString()
        )

    def test_a_column_that_the_planning_reads(self) -> None:
        found = taken("transistor_column_declined", "sky130A", "planned")
        self.assertEqual(["estimated_electromigration_at_125c"], list(found.declined))
        self.assertNotIn(
            b"a test",
            _bytes("transistor_column_declined", "sky130A", "planned_estimates"),
        )
        found = taken("transistor_column_overridden", "sky130A", "planned")
        self.assertEqual(
            [("estimated_electromigration_at_125c", 0.5)], overrides(found)
        )
        (overridden,) = reasons(
            "transistor_column_overridden", "sky130A", "electromigration"
        ).overridden
        self.assertEqual([("", 0.5)], [(f.name, f.value) for f in overridden.figures])
        self.assertEqual("a test of a derating of the block's own", overridden.why)
        self.assert_empty(
            "transistor_column_overridden", "sky130A", "mismatch", "stress"
        )


def _files(rlocations: list[str]) -> dict[str, Path]:
    """Each file at `rlocations` by "<target>/<pdk>/<name>"."""
    files = runfiles.Create()
    found: dict[str, Path] = {}
    for rlocation in rlocations:
        located = files.Rlocation(rlocation) if files is not None else None
        if located is None:
            raise FileNotFoundError(f"{rlocation} is not in the runfiles")
        extraction, pdk, name = rlocation.split("/")[-3:]
        if not extraction.endswith(_SUFFIX):
            continue
        target = extraction.removesuffix(_SUFFIX)
        found[f"{target}/{pdk}/{name.removesuffix('.binpb')}"] = Path(located)
    return found


if __name__ == "__main__":
    FILES.update(_files(sys.argv[1:]))
    del sys.argv[1:]
    unittest.main()
