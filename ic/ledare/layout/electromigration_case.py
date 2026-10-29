"""An inverter of Ledare's own for the electromigration check's tests, in
ic/ledare/layout and ic/ledare/sweep: its schematic and its layout
(inverter_case.py), a spec that declares a DC state, its input at half the
supply so that both MOSFETs conduct, a spec that declares an activity, its
input cycling into a load, and one that refuses both, a use's lifetime
(electromigration_case.proto), and a layout whose net's current has no way
out; and a chain of two of them, a block of blocks, with its layout."""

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
from ic.ledare.sim.simulator import Tran
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Activity, Spec

# The period of the inverter's input in its activity, and the load that it
# drives there.
PERIOD_S = 2e-9
LOAD_F = 20e-15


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


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def chain(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two of the inverters, each `p` wide, X1 driving X2 through mid."""
    netlist.add("X1", inverter(p, pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


@layout(schematic=chain)
def chain_layout(p: units_pb2.Length, layout: Layout) -> None:
    """X2 2 um to the right of X1, their pins joined by net with `m4`
    wires across them, each a port's pin."""
    x1 = layout.instance("X1", inverter_layout)
    x2 = layout.instance("X2", inverter_layout)
    x2.place(left=x1.bbox.x1 + 2000, bottom=x1.bbox.y0)
    for net in ("vss", "a", "mid", "y", "vdd"):
        layout.connect(net)


def midway_bench(dut: Block, condition: Condition) -> Block:
    """The inverter's input at half the supply, so that both conduct."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("VA", parts.vsource(condition.vdd / 2), p="a", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def toggling(dut: Block, condition: Condition) -> Activity:
    """The inverter's input cycling, rising a quarter into each period and
    falling three quarters in, in 20 ps, with the output into `LOAD_F`:
    two periods, the second measured."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    edge = 20e-12
    netlist.add(
        "VA",
        parts.vsource(
            0,
            transient=parts.pulse(
                0,
                condition.vdd,
                delay_s=PERIOD_S / 4,
                rise_s=edge,
                fall_s=edge,
                width_s=PERIOD_S / 2 - edge,
                period_s=PERIOD_S,
            ),
        ),
        p="a",
        n=GROUND,
    )
    netlist.add("CL", parts.capacitor(LOAD_F), a="y", b=GROUND)
    return Activity(
        netlist.build("testbench", [ground(GROUND)]),
        Tran(1e-12, 2 * PERIOD_S, max_step_s=5e-12),
        PERIOD_S,
    )


class BiasedSpec(
    Spec[units_pb2.Length, Lifetime],
    no_activity="the inverter held midway, biased at DC",
):
    """The inverter's spec, which declares one DC state, `midway`."""

    @spec_lib.operating_point(typical=True)
    def midway(self, condition: Condition) -> Block:
        return midway_bench(self.dut, condition)


class LogicSpec(
    Spec[units_pb2.Length, Lifetime],
    no_operating_point="CMOS logic: no current at rest but leakage",
):
    """The inverter's spec, which refuses DC states and declares an
    activity, `cycling`."""

    @spec_lib.activity
    def cycling(self, condition: Condition) -> Activity:
        return toggling(self.dut, condition)


class IdleSpec(
    Spec[units_pb2.Length, Lifetime],
    no_operating_point="CMOS logic: no current at rest but leakage",
    no_activity="a fixture whose input nothing drives",
):
    """The inverter's spec, which refuses DC states and activities."""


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
