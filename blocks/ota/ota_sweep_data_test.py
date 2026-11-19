"""That a sweep of the OTA's spec of data checks each variant as the sweep of
its Python spec does (proposals/measurements.md, step 5, MR (d2);
decisions/specs.md, "A sweep runs a spec of data's tests through the
runner's crate in process, ..."): the same block, its sweep's own arguments
(`ota_sweep_arguments`, `ota_low_offset_sweep_arguments`), but its spec
`ledare.spec.data_spec:<ota_data_spec>` and the gradients' module that a
check of data is given, each variant's record, its spec's reports before
and after layout, its layout's checks and their columns, the same bytes.

Each variant is checked in this process, as a sweep's worker checks it
(`sweep.check_variant`), the Python spec's first and the spec of data's
after, sharing their sessions' results (`session_cache.share`), the
extracted netlist's too, which a sweep simulates alone: a result read is
the kernel's bytes, so a report is the same with it. So the spec of data's
check simulates only what the Python's doesn't, the loop's sessions, which
its type plans without the operating point that no reader reads.

And that the comparison bites: a spec of data that holds a limit of its
own, read from the same results, records another report.
"""

from __future__ import annotations

import contextlib
import difflib
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf import text_format

from ledare import arguments
from ledare.sim import session_cache
from ledare.spec import data_run, data_spec, data_spec_pb2, spec_report_pb2
from ledare.sweep import sweep, sweep_pb2

# Each sweep's block and PDK, and its variants: of the OTA on each PDK its
# own parameters and a wider tail, which draws another layout; and of the
# low-offset OTA, whose spec measures its offset's drift with the supply and
# per gradient, its own on sky130A.
_CASES = [
    ("ota", "gf180mcuD", ["", "bias { w { um: 6 } }"]),
    ("ota", "sky130A", [""]),
    ("ota_low_offset", "sky130A", [""]),
]

# Each block's spec of data, as its check is given it.
_DATA_SPECS = {
    "ota": "ota_data_spec",
    "ota_low_offset": "ota_low_offset_data_spec",
}


def _block(name: str, *given: str) -> sweep.Block:
    """The sweep's block `name`, as its target's file of arguments describes
    it, with `given` after them, which take their place."""
    return sweep.block_of(
        arguments.parse(
            sweep.parser(),
            ["unused.txtpb", f"@_main/blocks/ota/{name}_sweep_arguments.args", *given],
        )
    )


def _data_block(name: str, spec: str = "") -> sweep.Block:
    """`name`'s sweep of its spec of data, the file `spec`, or its own."""
    found = spec or f"_main/blocks/ota/{_DATA_SPECS[name]}.binpb"
    return _block(
        name, f"--spec={data_spec.MODULE}:{found}", "--process=blocks.process"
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
    # The extracted netlist's sessions shared too, for the spec of data's
    # check to read the Python's.
    patched = mock.patch.object(sweep.session_cache, "alone", contextlib.nullcontext)
    patched.start()
    unittest.addModuleCleanup(patched.stop)


def _difference(python: str, data: str) -> str:
    return "\n".join(
        difflib.unified_diff(
            python.splitlines(), data.splitlines(), "python", "data", lineterm=""
        )
    )


class SweepDataTest(unittest.TestCase):
    def setUp(self) -> None:
        self.output = Path(tempfile.mkdtemp(prefix="ledare-sweep-"))

    def _checked(
        self, block: sweep.Block, plan: sweep_pb2.Sweep, kind: str
    ) -> list[sweep_pb2.VariantReport]:
        found = []
        for variant in plan.variants:
            directory = self.output / kind / plan.pdk / variant.name
            report = sweep.check_variant(block, plan, variant, directory)
            self.assertEqual(report.error, "", f"{kind} {variant.name}")
            found.append(report)
        return found

    def test_each_variant_s_record_is_the_python_spec_s(self) -> None:
        for name, pdk, changes in _CASES:
            with self.subTest(block=name, pdk=pdk):
                plan = _variants(pdk, changes)
                python = self._checked(_block(name), plan, f"{name}_python")
                data = self._checked(_data_block(name), plan, f"{name}_data")
                for expected, found in zip(python, data, strict=True):
                    # A record of each: tests before and after layout.
                    self.assertTrue(expected.schematic.measurements)
                    self.assertTrue(expected.extracted.measurements)
                    self.assertEqual(
                        found.SerializeToString(deterministic=True),
                        expected.SerializeToString(deterministic=True),
                        _difference(
                            text_format.MessageToString(expected),
                            text_format.MessageToString(found),
                        ),
                    )

    def test_what_the_tests_read_of_the_layout(self) -> None:
        def reads(name: str, *tests: str) -> data_run.LayoutReads:
            found = data_spec.found_of(f"_main/blocks/ota/{_DATA_SPECS[name]}.binpb")
            return data_run.layout_reads(found, tests)

        # The area's test, and the offset's Monte Carlo samples, which deal
        # an extracted block's mismatch by its units.
        self.assertEqual(reads("ota"), data_run.LayoutReads(True, False, True))
        self.assertEqual(
            reads("ota", "test_operating_point"),
            data_run.LayoutReads(False, False, False),
        )
        # And the low-offset OTA's offset per gradient, whose cases shift its
        # fingers where they are, before layout too.
        found = reads("ota_low_offset", "test_gradient")
        self.assertEqual(found, data_run.LayoutReads(False, True, False))
        self.assertTrue(found.places(extracted=False))
        self.assertFalse(reads("ota", "test_offset").places(extracted=False))
        self.assertTrue(reads("ota", "test_offset").places(extracted=True))

    def test_a_schematic_only_sweep_of_no_test_of_the_layout_draws_none(
        self,
    ) -> None:
        # M6 of one finger, which the schematic draws and the layout can't
        # split between its two rows' places: the operating point's tests,
        # which read nothing of the layout, recorded by both, as a Python
        # spec's run draws a layout only where a test asks for it.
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
        python = self._checked(_block("ota"), plan, "undrawable_python")[0]
        data = self._checked(_data_block("ota"), plan, "undrawable_data")[0]
        self.assertTrue(data.schematic.measurements)
        self.assertEqual(
            data.SerializeToString(deterministic=True),
            python.SerializeToString(deterministic=True),
            _difference(
                text_format.MessageToString(python), text_format.MessageToString(data)
            ),
        )

    def test_a_spec_of_data_of_another_limit_records_another_report(self) -> None:
        # The base OTA's supply current within 25 % of what its bias sets,
        # not 20 %: the same simulations, its own record of that limit.
        found = data_spec.found_of(f"_main/blocks/ota/{_DATA_SPECS['ota']}.binpb")
        changed = data_spec_pb2.DataSpec()
        changed.CopyFrom(found)
        self.assertEqual(changed.spec.count("0.2,"), 1)
        changed.spec = changed.spec.replace("0.2,", "0.25,")
        path = self.output / "changed.binpb"
        path.write_bytes(changed.SerializeToString(deterministic=True))
        plan = _variants("gf180mcuD", [""])
        plan.tests.append("test_operating_point")
        plan.schematic_only = True
        python = self._checked(_block("ota"), plan, "limit_python")[0]
        data = self._checked(_data_block("ota", str(path)), plan, "limit_data")[0]

        def limits(report: spec_report_pb2.SpecReport) -> set[str]:
            return {
                text_format.MessageToString(found.limit, as_one_line=True)
                for found in report.measurements
                if found.label == "supply_current"
            }

        self.assertNotEqual(limits(data.schematic), limits(python.schematic))
        # The rest of its record is the same.
        for report in (python, data):
            del report.schematic.measurements[:]
            del report.schematic.expectations[:]
        self.assertEqual(
            text_format.MessageToString(data), text_format.MessageToString(python)
        )


if __name__ == "__main__":
    unittest.main()
