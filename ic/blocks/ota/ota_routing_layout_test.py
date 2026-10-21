"""Complete OTA constructions, retained reflection and native-placement boundary."""

from __future__ import annotations

import unittest
from collections import Counter
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import cast
from unittest.mock import patch

from python.runfiles import runfiles

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_layout import automatic_ota_layout, ota_layout
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.blocks.ota.ota_routing_layout import (
    DEFAULT_GAPS_NM,
    Output,
    build_routing,
    draw_ota,
    ota_branch_layout,
    ota_m4_layout,
    ota_trunk_layout,
    place_ota,
)
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing import (
    Bundle,
    Collector,
    Derived,
    Routing,
    UnspecifiedGeometry,
    lower,
)
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import (
    Netlist,
    bias,
    generator,
    ground,
    inp,
    out,
    supply,
)


@generator(
    params=OtaParams,
    ports=[inp("inp"), out("out"), bias("ibias"), supply("vdd"), ground("vss")],
)
def follower(p: OtaParams, pdk: pdks.Pdk, netlist: Netlist) -> None:
    netlist.add(
        "X1",
        ota(p, pdk),
        inp="inp",
        inn="out",
        out="out",
        ibias="ibias",
        vdd="vdd",
        vss="vss",
    )


def params(name: str) -> OtaParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/ota/params/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), OtaParams)


class OtaRoutingTest(unittest.TestCase):
    def test_default_is_the_qualified_construction(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                cell = ota_layout(p, pdk)
                self.assertLessEqual(
                    Counter(ota_trunk_layout(p, pdk).shapes), Counter(cell.shapes)
                )
                for pin in cell.pins:
                    self.assertEqual(pin.layer, "m3")
                    self.assertEqual(
                        (pin.rect.y0, pin.rect.y1), (cell.bbox.y0, cell.bbox.y1)
                    )
                p.routing_gaps_nm.extend(DEFAULT_GAPS_NM)
                self.assertEqual(cell.proto(), ota_layout(p, pdk).proto())

    def test_parent_can_connect_all_follower_ports(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                target = Layout(follower(params(name), pdk), pdk)
                target.instance("X1", ota_layout)
                for net in ("out", "inp", "ibias", "vdd", "vss"):
                    target.connect(net)
                cell = target.finish()
                self.assertEqual(
                    {pin.net for pin in cell.pins},
                    {"out", "inp", "ibias", "vdd", "vss"},
                )

    def test_gap_overrides_validate_before_emission(self) -> None:
        pdk = pdks.load("gf180mcuD")
        for gaps in ((600, 1000, 1200), (600, -1, 1200, 600)):
            with self.subTest(gaps=gaps):
                p = params(pdk.name)
                p.routing_gaps_nm.extend(gaps)
                target = Layout(ota(p, pdk), pdk)
                with self.assertRaisesRegex(LayoutError, "gap"):
                    draw_ota(p, target)
                self.assertFalse(target.cell.shapes)
        p = params(pdk.name)
        p.routing_gaps_nm.extend(DEFAULT_GAPS_NM)
        with self.assertRaisesRegex(LayoutError, "requires the authored"):
            automatic_ota_layout(p, pdk)

    def test_complete_constructions_and_replay(self) -> None:
        variants: tuple[Output, ...] = ("trunk", "branch", "m4")
        generators = (ota_trunk_layout, ota_branch_layout, ota_m4_layout)
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(name)
            p = params(name)
            reference = None
            for variant, generate in zip(variants, generators, strict=True):
                with self.subTest(pdk=name, output=variant):
                    target = Layout(ota(p, pdk), pdk)
                    with (
                        patch.object(Layout, "rows", side_effect=AssertionError),
                        patch.object(Layout, "plan", side_effect=AssertionError),
                    ):
                        native = place_ota(target)
                        before = tuple(target.cell.shapes)
                        self.assertFalse(target.cell.pins)
                        self.assertFalse(
                            any(s.layer in ("m2", "m3", "m4") for s in before)
                        )
                        program = build_routing(native, output=variant)
                        namespace: dict[str, object] = {}
                        exec(program.python(), namespace)
                        replay = cast(Callable[[], Routing], namespace["build"])()
                        self.assertEqual(replay.graph(), program.graph())
                        drawn = lower(
                            target, replay.graph(), native.pins, native.objects
                        )
                        cell = target.finish()
                        self.assertEqual(cell.proto(), generate(p, pdk).proto())
                    self.assertEqual(tuple(target.cell.shapes[: len(before)]), before)
                    self.assertEqual(
                        native.fingers,
                        {"M1": 6, "M2": 6, "M3": 4, "M4": 4, "M5": 4, "M6": 2},
                    )
                    self.assertEqual(target.plans, ())
                    self.assertEqual(
                        {pin.net for pin in cell.pins},
                        {"inp", "inn", "out", "ibias", "vdd", "vss"},
                    )
                    self.assertEqual(
                        {pin.layer for pin in cell.pins if pin.net == "out"},
                        {"m4" if variant == "m4" else "m3"},
                    )
                    self.assertEqual(
                        sum(isinstance(n, Derived) for n in replay.definitions), 2
                    )
                    self.assertTrue(
                        any(isinstance(n, Bundle) for n in replay.definitions)
                    )
                    self.assertTrue(
                        any(isinstance(n, Collector) for n in replay.definitions)
                    )
                    self.assertEqual(
                        len(replay.graph().orders), 6 if variant == "m4" else 5
                    )
                    self.assertLess(len(drawn.runs), len(replay.graph().segments))
                    self.assertTrue(drawn.access_bounds)
                    # The asymmetric output edit leaves every other net unchanged.
                    other_nets = Counter(s for s in cell.shapes if s.net != "out")
                    if reference is None:
                        reference = other_nets
                    self.assertEqual(other_nets, reference)

    def test_missing_orders_emit_nothing(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                target = Layout(ota(params(name), pdk), pdk)
                native = place_ota(target)
                graph = build_routing(native).graph()
                before = tuple(target.cell.shapes)
                with self.assertRaises(UnspecifiedGeometry):
                    lower(
                        target, replace(graph, orders=()), native.pins, native.objects
                    )
                self.assertEqual(tuple(target.cell.shapes), before)
                self.assertFalse(target.cell.pins)

    def test_rejects_unsupported_columns_and_tail_topology(self) -> None:
        pdk = pdks.load("gf180mcuD")
        for field in ("pair_columns", "load_columns"):
            p = params(pdk.name)
            descriptor = p.DESCRIPTOR
            assert descriptor is not None
            enum = descriptor.fields_by_name[field].enum_type
            assert enum is not None
            setattr(p, field, enum.values_by_name["CLEAR"].number)
            target = Layout(ota(p, pdk), pdk)
            with self.assertRaisesRegex(LayoutError, field + " CLEAR"):
                draw_ota(p, target)
            self.assertFalse(target.cell.shapes)
        p = params(pdk.name)
        p.tail_ratio = 4
        target = Layout(ota(p, pdk), pdk)
        native = place_ota(target)
        with self.assertRaisesRegex(LayoutError, "bias_tail"):
            build_routing(native)


if __name__ == "__main__":
    unittest.main()
