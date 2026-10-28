"""The rows engine's plans repaired by hand, on six resized layouts of the
Miller OTA (ic/blocks/miller_ota), checked through DRC and LVS.

These are examples for a designer of the plan API, not choices of the
block's: the plan is this test's own, the composition of independent
frames that the block's layout drew on gf180mcuD until it drew from
routing pictures (composition.md, step 7), over the block's schematic and
sizes. It goes with the rows engine's routing (composition.md, step 9).
"""

import os
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from pathlib import Path

from ic.blocks.miller_ota import miller_ota_parameters
from ic.blocks.miller_ota.miller_ota import miller_ota
from ic.blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ic.ledare.layout import block_golden
from ic.ledare.layout import rows_check_test as checks
from ic.ledare.layout.layout import (
    Beside,
    Layout,
    LayoutError,
    Plan,
    Stack,
    access,
    beside,
    capacitor,
    group,
    passive_stack,
    resistor,
    route,
    row,
    stack,
    tap,
)
from ic.ledare.layout.rows.plan import from_proto, to_proto
from ic.ledare.pdk import pdk as pdk_lib


def _composed_plan(layout: Layout) -> Plan[Beside]:
    """The core, the second stage (two rows of M7 between vdd taps, one of
    M6) and the compensation, each a stack of the rows engine's, aligned
    at their tops, the stages at least 5 um apart, their supply, bias,
    signal and ground joined by accesses and corridors, the input pair and
    the mirror each in a group whose columns are clear, and the inputs' and
    ibias's ports reaching the top edge."""
    core = stack(
        "core",
        rows=(
            tap("vdd", name="top"),
            row("M5 M8 | M8 M5", name="tail"),
            group(
                name="pair",
                columns="clear",
                rows=(row("M1 M2 | M1 M2", sd="down", name="input"),),
            ),
            tap("vdd", name="well"),
            tap("vss", name="substrate"),
            group(
                name="mirror",
                columns="clear",
                rows=(row("M3 M4 | M3 M4", name="load"),),
            ),
            tap("vss", name="ground"),
        ),
    )
    second = stack(
        "second",
        rows=(
            tap("vdd", name="well"),
            row("M7", name="source_0"),
            row("M7", name="source_1"),
            tap("vdd", name="well_bottom"),
            tap("vss", name="substrate"),
            row("M6", name="driver_0"),
            tap("vss", name="ground"),
        ),
    )
    rz = resistor("RZ", flipped=True)
    cc = capacitor("CC", contacts="left")
    compensation = passive_stack("compensation", cc, rz).join(
        cc.terminal("a"), rz.terminal("b")
    )
    accesses, routes = [], []
    for name, net, owner_a, anchor_a, owner_b, anchor_b in (
        ("supply", "vdd", core, core.tap("top"), second, second.tap("well")),
        (
            "bias",
            "ibias",
            core,
            core.row("tail").terminal("M5", "g"),
            second,
            second.row("source_0").terminal("M7", "g"),
        ),
        (
            "signal",
            "y",
            core,
            core.row("load").terminal("M4", "d"),
            second,
            second.row("driver_0").terminal("M6", "g"),
        ),
        ("ground", "vss", core, core.tap("ground"), second, second.tap("ground")),
        (
            "compensation_signal",
            "y",
            second,
            second.row("driver_0").terminal("M6", "g"),
            compensation,
            rz.terminal("a"),
        ),
        (
            "compensation_output",
            "out",
            second,
            second.row("driver_0").terminal("M6", "d"),
            compensation,
            cc.terminal("b"),
        ),
        (
            "compensation_ground",
            "vss",
            second,
            second.tap("ground"),
            compensation,
            rz.terminal("body"),
        ),
    ):
        a = access(name, within=owner_a, net=net, anchor=anchor_a, exit="right")
        b = access(name, within=owner_b, net=net, anchor=anchor_b, exit="left")
        accesses.extend((a, b))
        routes.append(route(name, net=net, endpoints=(a, b)))
    stages = beside("stages", core, second, align="top", min_gap=5000)
    placement = beside("amplifier", stages, compensation, align="top")
    plan = layout.plan(
        Plan(placement=placement, accesses=tuple(accesses), routes=tuple(routes))
    )
    for name, ports in (("core", ("inp", "inn", "ibias")), ("second", ("ibias",))):
        owner = plan.placement.children[0]
        assert isinstance(owner, Beside)
        old = owner.stack(name)
        edited = old
        for net in ports:
            edited = edited.port(net, reach="top")
        plan = plan.with_placement(
            plan.placement.with_child(owner, owner.with_child(old, edited))
        )
    return plan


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
        base = miller_ota_parameters.parameters("gf180mcuD")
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
                plan = _composed_plan(original)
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
