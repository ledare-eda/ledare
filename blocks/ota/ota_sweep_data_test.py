# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The OTA's sweep of its spec of data (decisions/specs.md, "A sweep runs a
spec of data's tests through the runner's crate in process, ..."): what
its tests read of the layout, which a variant's run draws only where they
read it, so that a schematic-only sweep of a variant whose layout can't be
drawn checks the tests that read none of it; and that the sweep reads the
spec that its arguments name, whose limit of its own, read from the same
results, records another report.
"""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare import arguments
from ledare.runfiles import own_path
from ledare.sim import session_cache
from ledare.spec import data_run, data_spec, data_spec_pb2, spec_report_pb2
from ledare.sweep import sweep, sweep_pb2

# Each block's spec of data, by its path in the runfiles.
_DATA_SPECS = {
    "ota": own_path("blocks/ota/ota_verification_data_spec.binpb"),
    "ota_low_offset": own_path(
        "blocks/ota/ota_low_offset_verification_data_spec.binpb"
    ),
}


def _block(name: str, *given: str) -> sweep.Block:
    """The sweep's block `name`, as its target's file of arguments describes
    it, with `given` after them, which take their place."""
    return sweep.block_of(
        arguments.parse(
            sweep.parser(),
            [
                "unused.txtpb",
                "@" + own_path(f"blocks/ota/{name}_sweep_arguments.args"),
                *given,
            ],
        )
    )


def _variants(pdk: str, changes: list[str]) -> sweep_pb2.Sweep:
    plan = sweep_pb2.Sweep(pdk=pdk)
    for index, change in enumerate(changes):
        plan.variants.add(name=f"variant_{index}", parameters=change)
    return plan


def setUpModule() -> None:
    # One directory of sessions' results for every test, as a run's.
    directory = Path(tempfile.mkdtemp(prefix="ledare-sessions-"))
    session_cache.share(directory)
    unittest.addModuleCleanup(session_cache.share, None)


class SweepDataTest(unittest.TestCase):
    def setUp(self) -> None:
        self.output = Path(tempfile.mkdtemp(prefix="ledare-sweep-"))

    def _checked(
        self, block: sweep.Block, plan: sweep_pb2.Sweep, kind: str
    ) -> sweep_pb2.VariantReport:
        (variant,) = plan.variants
        directory = self.output / kind / plan.pdk / variant.name
        report = sweep.check_variant(block, plan, variant, directory)
        self.assertEqual(report.error, "", kind)
        return report

    def test_what_the_tests_read_of_the_layout(self) -> None:
        def reads(name: str, *tests: str) -> data_run.LayoutReads:
            found = data_spec.found_of(_DATA_SPECS[name])
            return data_run.layout_reads(found, tests)

        # The area's test, and the offset's Monte Carlo samples, which deal
        # an extracted block's mismatch by its units.
        self.assertEqual(reads("ota"), data_run.LayoutReads(True, False, True, False))
        self.assertEqual(
            reads("ota", "test_operating_point"),
            data_run.LayoutReads(False, False, False, False),
        )
        # And the low-offset OTA's offset per gradient, whose cases shift its
        # fingers where they are, before layout too.
        found = reads("ota_low_offset", "test_gradient")
        self.assertEqual(found, data_run.LayoutReads(False, True, False, False))
        self.assertTrue(found.places(extracted=False))
        self.assertFalse(reads("ota", "test_offset").places(extracted=False))
        self.assertTrue(reads("ota", "test_offset").places(extracted=True))

    def test_a_schematic_only_sweep_of_no_test_of_the_layout_draws_none(
        self,
    ) -> None:
        # M6 of one finger, which the schematic draws and the layout can't
        # split between its two rows' places: the operating point's tests,
        # which read nothing of the layout, recorded, as a Python spec's run
        # drew a layout only where a test asked for it.
        plan = _variants("gf180mcuD", ["bias { fingers: 1 multiplier: 1 }"])
        plan.tests.append("test_operating_point")
        drawn = sweep_pb2.Sweep()
        drawn.CopyFrom(plan)
        (variant,) = drawn.variants
        through_layout = sweep.check_variant(
            _block("ota"), drawn, variant, self.output / "undrawable_layout"
        )
        self.assertNotEqual(through_layout.error, "")
        plan.schematic_only = True
        found = self._checked(_block("ota"), plan, "undrawable")
        self.assertTrue(found.schematic.measurements)
        self.assertFalse(found.HasField("extracted"))

    def test_a_spec_of_data_of_another_limit_records_another_report(self) -> None:
        # The base OTA's supply current within 25 % of what its bias sets,
        # not 20 %: the same simulations, its own record of that limit.
        found = data_spec.found_of(_DATA_SPECS["ota"])
        changed = data_spec_pb2.DataSpec()
        changed.CopyFrom(found)
        self.assertEqual(changed.spec.count("0.2,"), 1)
        changed.spec = changed.spec.replace("0.2,", "0.25,")
        path = self.output / "changed.binpb"
        path.write_bytes(changed.SerializeToString(deterministic=True))
        plan = _variants("gf180mcuD", [""])
        plan.tests.append("test_operating_point")
        plan.schematic_only = True
        own = self._checked(_block("ota"), plan, "limit_own")
        other = self._checked(
            _block("ota", f"--spec={data_spec.MODULE}:{path}"), plan, "limit_other"
        )

        def limits(report: spec_report_pb2.SpecReport) -> set[str]:
            return {
                text_format.MessageToString(found.limit, as_one_line=True)
                for found in report.measurements
                if found.label == "supply_current"
            }

        self.assertNotEqual(limits(other.schematic), limits(own.schematic))
        # The rest of its record is the same.
        for report in (own, other):
            del report.schematic.measurements[:]
            del report.schematic.expectations[:]
        self.assertEqual(
            text_format.MessageToString(other), text_format.MessageToString(own)
        )


if __name__ == "__main__":
    unittest.main()
