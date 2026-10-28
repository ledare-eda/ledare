"""An inverter of Ledare's own for the electromigration check's tests, in
ic/ledare/layout and ic/ledare/sweep: its schematic and its layout
(inverter_case.py), a spec that declares a DC state, its input at half the
supply so that both MOSFETs conduct, a spec that refuses DC states, a
use's lifetime (electromigration_case.proto), and a layout whose net's
current has no way out."""

from __future__ import annotations

from ic.ledare import units, units_pb2
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.electromigration_case_pb2 import Lifetime
from ic.ledare.layout.inverter_case import draw_inverter
from ic.ledare.layout.layout import Layout, layout
from ic.ledare.parameters_pb2 import Electromigration
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    draw_inverter(layout)


def midway_bench(dut: Block, condition: Condition) -> Block:
    """The inverter's input at half the supply, so that both conduct."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("VA", parts.vsource(condition.vdd / 2), p="a", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


class BiasedSpec(Spec[units_pb2.Length, Lifetime]):
    """The inverter's spec, which declares one DC state, `midway`."""

    @spec_lib.operating_point(typical=True)
    def midway(self, condition: Condition) -> Block:
        return midway_bench(self.dut, condition)


class LogicSpec(
    Spec[units_pb2.Length, Lifetime],
    no_operating_point="CMOS logic: no current at rest but leakage",
):
    """The inverter's spec, which refuses DC states."""


def lifetime(
    celsius: float | None = 125, scales: tuple[float, ...] = (0.9, 1.0, 1.1)
) -> Electromigration:
    """A use's lifetime: its junction temperature, if any, and supplies."""
    found = Electromigration(supply_scales=scales)
    if celsius is not None:
        found.temperature.celsius = celsius
    return found


def without_pins(cell: Cell, net: str) -> Cell:
    """A copy of `cell` without `net`'s pins, so that what enters the net's
    metal has no way out."""
    copy = Cell(cell.name)
    for shape in cell.shapes:
        copy.add(shape.layer, shape.rect, shape.net)
    for pin in cell.pins:
        if pin.net != net:
            copy.pin(pin.net, pin.layer, pin.rect)
    copy.dummies = list(cell.dummies)
    return copy
