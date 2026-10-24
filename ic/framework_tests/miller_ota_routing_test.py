"""The rows engine's plans repaired by hand, on six resized layouts of the
Miller OTA (ic/blocks/miller_ota), checked through DRC and LVS.

These are examples for a designer of the plan API, not automatic choices in
the block's generator. The block's production layout and its fixed-size
qualification stay unchanged.
"""

import os
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from pathlib import Path

from ic.blocks.miller_ota.miller_ota import miller_ota
from ic.blocks.miller_ota.miller_ota_layout import _composed_plan
from ic.blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ic.ledare import parameters
from ic.ledare.layout import block_golden
from ic.ledare.layout import rows_check_test as checks
from ic.ledare.layout.layout import Beside, Layout, LayoutError, Plan, Stack
from ic.ledare.layout.rows.plan import from_proto, to_proto
from ic.ledare.pdk import pdk as pdk_lib


def _repair(plan: Plan[Beside], choice: str) -> Plan[Beside]:
    """Each named choice uses existing logical references, without coordinates."""
    if choice == "ground_before_signal":
        gap = next(c for c in plan.corridors if c.within.name == "stages")
        return plan.with_corridor(
            gap,
            replace(
                gap,
                lanes=tuple(
                    gap.lane(n) for n in ("supply", "bias", "ground", "signal")
                ),
            ),
        )
    if choice in ("ground_at_substrate", "signal_at_input"):
        name = "ground" if choice == "ground_at_substrate" else "signal"
        a = next(a for a in plan.accesses if a.within.name == "core" and a.name == name)
        assert isinstance(a.within, Stack)
        anchor = (
            a.within.tap("substrate")
            if name == "ground"
            else a.within.row("input").terminal("M2", "d")
        )
        return plan.with_access(a, replace(a, anchor=anchor))
    assert choice == "resistor_unflipped", choice
    bank = plan.placement.passives("compensation")
    rz = bank.device("RZ")
    return plan.with_placement(
        plan.placement.with_child(
            bank, bank.with_device(rz, replace(rz, flipped=False))
        )
    )


class RoutingRepairTest(unittest.TestCase):
    def test_resizing_has_explicit_physical_repairs(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        path = checks._runfile(
            "_main/ic/blocks/miller_ota/parameters/gf180mcuD.textproto"
        )
        base = parameters.parse(path.read_text(), MillerOtaParameters)
        variants = dict(block_golden.variants(base, pdk.descriptor.grid_nm))
        cases = {
            "input fingers*2": ("ground_before_signal", "route signal"),
            "input width*2/3": ("ground_at_substrate", "route ground"),
            "load fingers*2": ("ground_at_substrate", "route ground"),
            "bias fingers*2": ("signal_at_input", "route signal"),
            "bias width*2/3": ("resistor_unflipped", "route compensation_signal"),
            "driver width*3/2": ("ground_at_substrate", "route signal"),
        }
        with (
            tempfile.TemporaryDirectory() as directory,
            ThreadPoolExecutor(max_workers=4) as pool,
        ):
            work = Path(directory)
            outputs = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR", directory))

            def check(name: str, choice: str, conflict: str) -> checks._Result:
                params = variants[name]()
                assert isinstance(params, MillerOtaParameters)
                schematic = miller_ota(params, pdk)
                original = Layout(schematic, pdk)
                plan = _composed_plan(params, original)
                with self.assertRaisesRegex(LayoutError, conflict):
                    original.rows(plan)
                    original.finish()
                # Storage must preserve the authored edit, including terminal
                # identity, lane order and passive orientation.
                edited = from_proto(to_proto(_repair(plan, choice)))

                def build() -> checks._Case:
                    repaired = Layout(schematic, pdk)
                    repaired.rows(edited)
                    return checks._Case(
                        schematic, repaired.finish(), compared=False, extracted=True
                    )

                label = name.replace(" ", "_").replace("*", "x").replace("/", "_")
                return checks._check(pdk, label, build, work / label, outputs)

            futures = {
                name: pool.submit(check, name, choice, conflict)
                for name, (choice, conflict) in cases.items()
            }
            for name, future in futures.items():
                with self.subTest(name=name):
                    result = future.result()
                    self.assertFalse(result.error, result.error)
                    assert result.drc is not None and result.lvs is not None
                    self.assertEqual(result.drc.violations, 0, str(result.drc))
                    self.assertTrue(
                        result.lvs.netlists_match and result.lvs.properties_match,
                        str(result.lvs),
                    )
                    self.assertFalse(result.unnamed, result.unnamed)


if __name__ == "__main__":
    checks.MAGIC, checks.NETGEN, checks.STRMRUN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
