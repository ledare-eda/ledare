"""Replica scaling, circuit connections and resistor routing across sizes."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.resistor_preamp.resistor_preamp import resistor_preamp
from ic.blocks.resistor_preamp.resistor_preamp_layout import resistor_preamp_layout
from ic.blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ic.ledare import parameters, units
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.rows.plan_pb2 import Stack
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import (
    Netlist,
    bias,
    generator,
    ground,
    inp,
    out,
    supply,
)


def _params() -> ResistorPreampParameters:
    files = runfiles.Create()
    path = (
        files.Rlocation("_main/ic/blocks/resistor_preamp/parameters/sky130A.textproto")
        if files
        else None
    )
    if path is None:
        raise FileNotFoundError("resistor preamp parameters are not in runfiles")
    return parameters.parse(Path(path).read_text(), ResistorPreampParameters, path)


@generator(
    parameters=ResistorPreampParameters,
    ports=[
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ],
)
def parent(p: ResistorPreampParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    child = resistor_preamp(p, pdk)
    netlist.add("X", child, **{port: port for port in child.pins})


class ResistorPreampTest(unittest.TestCase):
    def test_replica_preserves_unit_geometry_and_mirror_ratio(self) -> None:
        pdk = pdk_lib.load("sky130A")
        for ratio, fingers in ((2, 8), (3, 12), (4, 8)):
            with self.subTest(ratio=ratio):
                p = _params()
                p.replica_bias = True
                p.tail_ratio = ratio
                p.input.fingers = fingers
                p.input.w.CopyFrom(units.um(8 * fingers))
                block = resistor_preamp(p, pdk)
                devices = {
                    d.name: d.mosfet
                    for d in block.module.netlist.devices
                    if d.HasField("mosfet")
                }
                for main, replica in (("M1", "M6"), ("M2", "M7"), ("M0", "M5")):
                    a, b = devices[main], devices[replica]
                    self.assertEqual(
                        (a.finger_width_nm, a.length_nm),
                        (b.finger_width_nm, b.length_nm),
                    )
                    self.assertEqual(
                        a.fingers * a.multiplier, ratio * b.fingers * b.multiplier
                    )
                self.assertEqual((devices["M5"].d, devices["M5"].g), ("ref", "ibias"))
                for name, gate in (("M6", "inp"), ("M7", "inn")):
                    m = devices[name]
                    self.assertEqual(
                        (m.d, m.g, m.s, m.b), ("ibias", gate, "ref", "vss")
                    )

    def test_fractional_replica_fingers_are_rejected(self) -> None:
        p = _params()
        p.replica_bias = True
        p.tail_ratio = 3
        p.input.fingers = 8
        with self.assertRaisesRegex(ValueError, "fingers divisible"):
            resistor_preamp(p, pdk_lib.load("sky130A"))

    def test_parent_can_connect_the_extended_output_pins(self) -> None:
        pdk = pdk_lib.load("sky130A")
        for reach in (Stack.Port.FULL, Stack.Port.TOP):
            with self.subTest(reach=reach):
                p = _params()
                p.outputs_reach = reach
                enclosing = Layout(parent(p, pdk), pdk)
                child = enclosing.instance("X", resistor_preamp_layout)
                for net, margin in (("outp", 1000), ("outn", 2000)):
                    pin = child.pin(net)
                    self.assertEqual(pin.rect.y1, child.bbox.y1)
                    # connect must fit a via above the original rows pin.
                    enclosing.connect(net, y=pin.rect.y1 - margin)
                for net in ("inp", "inn", "ibias", "vdd", "vss"):
                    enclosing.connect(net)
                enclosing.finish()

    def test_loads_connect_for_both_bias_circuits_and_different_sizes(self) -> None:
        pdk = pdk_lib.load("sky130A")
        for replica, width, length, ratio in (
            (False, 32, 1.5, 2),
            (True, 64, 2, 4),
            (True, 96, 3, 2),
        ):
            with self.subTest(replica=replica, width=width, length=length):
                p = _params()
                p.replica_bias = replica
                p.input.w.CopyFrom(units.um(width))
                p.load_length.CopyFrom(units.um(length))
                p.tail_ratio = ratio
                p.tail_rows = 2 if replica else 1
                p.load_multiplier = 2 if replica else 1
                # draw() finishes the cell, checking opens, shorts, all
                # device terminals and the rows' reported pin reaches.
                drawn = resistor_preamp_layout.draw(p, pdk)
                self.assertTrue(drawn.cell.bbox.width > 0)


if __name__ == "__main__":
    unittest.main()
