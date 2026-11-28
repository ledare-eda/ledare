"""An inverter of Ledare's own for the tests of the checks that read the
electromigration check's pool: its schematic and its layout, drawn from its
stick diagram (ledare/signoff/testdata/inverter.stk), a spec that declares
a DC state, its input at half the supply so that both MOSFETs conduct, a
spec that declares an activity, its input cycling into a load, and one
that refuses both, and a use's lifetime (testing.proto); and a chain of two
of them, a block of blocks, with its cell, the inverter's placed and
joined; the currents through them, a copy of a cell without a net's pins,
two capacitors on one bottom plate, drawn, and estimates of Ledare's own
of gf180mcuD's electromigration limits, a
column above its hottest and the MIM top plate's figures
(`estimated_column`, `estimated_plate`). A library of its own, apart from
testing.py, which holds the electromigration check's verdict (`judge`),
so that a fixtures' generator, an action's program, may draw them
(proposals/layout_in_rust.md, step 16j); testing.py gives them too."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, names
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import Lifetime, NoParameters
from ledare.pdk import estimate_part_pb2, pdk_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ledare.signoff import placed_rows
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.sim.simulator import Tran
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition
from ledare.spec.spec import Activity, Spec

# The tests' PDK.
GF180 = pdk_lib.load("gf180mcuD")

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


# The inverter's layout, drawn from its diagram
# (ledare/signoff/testdata/inverter.stk): MP above MN, each beside the tap
# of its bulk, its gates joined on one wire between the rows and its drains
# on y's column, a's and y's pins columns on m3 up to the top edge, and
# vdd's and vss's from the bottom edge to the top, landed on their rails,
# leaving m3 and m4 open to a parent's wires over it.
inverter_layout = placed_rows.layout(inverter, "inverter.stk")


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def chain(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two of the inverters, each `p` wide, X1 driving X2 through mid."""
    netlist.add("X1", inverter(p, pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


@dataclass(frozen=True)
class Chain:
    """The chain's cell, and its schematic."""

    cell: Cell
    schematic: Block


def drawn_chain(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Chain:
    """The chain's cell: X2 2 um to the right of X1, each the cell that the
    inverter's own layout drew placed, their pins joined by net with `m4`
    wires across them, each with a via down to each of its pins, a port's
    the port's pin: a's, mid's and y's from the top down, whose pins rise
    from the gates and the drains to the top edge, and vss's and vdd's from
    the bottom up, whose pins span the cell, a pitch apart. Shapes written
    into the cell directly, as no diagram of the tests' own places cells."""
    block = chain(p, pdk)
    tech = Tech(pdk)
    stage = inverter_layout(p, pdk)
    first = stage.bbox
    apart = first.x1 + 2000 - first.x0
    placed = {"X1": 0, "X2": apart}
    # The least pitch of columns on m4, as wide as the pads of vias to it.
    wide = tech.width("m4")
    for cut in tech.rules.cuts:
        if cut.above == "m4" or "m4" in cut.below:
            pad = primitives.via_pad(tech, "m4", cut.name, horizontal=False)
            wide = max(wide, pad.width)
    pitch = wide + tech.drawn_space("m4")
    pitch = -(-pitch // (2 * tech.grid)) * 2 * tech.grid
    box = first.union(first.moved(apart, 0))
    top = tech.snap_down(box.y1 - pitch // 2)
    bottom = tech.snap_up(box.y0 + pitch // 2)
    heights = {"a": top, "mid": top - pitch, "y": top - 2 * pitch}
    heights |= {"vss": bottom, "vdd": bottom + pitch}
    ports = {port.name for port in block.module.ports}
    # Each instance's ports by the chain's net that its connection names.
    joined = {
        i.name: {c.net: c.port for c in i.connections}
        for i in block.module.netlist.instances
    }
    half = tech.width("m4") // 2
    shapes: list[Shape] = []
    pins: list[Shape] = []
    for net, y in heights.items():
        found = [
            Shape(pin.layer, pin.rect.moved(dx, 0), net)
            for name, dx in placed.items()
            if net in joined[name]
            for pin in stage.pins
            if pin.net == joined[name][net]
        ]
        for pin in found:
            if not pin.rect.y0 + pitch // 2 <= y <= pin.rect.y1 - pitch // 2:
                raise ValueError(
                    f"{net}'s pin at {pin.rect} doesn't hold a wire at {y} nm"
                )
            shapes += [
                Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
                for s in primitives.via(
                    tech, pin.layer, "m4", tech.snap_down(pin.rect.cx), y, net
                )
            ]
        if net in ports:
            x0, x_1 = box.x0, box.x1
        else:
            x0 = min(pin.rect.x0 for pin in found)
            x_1 = max(pin.rect.x1 for pin in found)
        # A wire through (x0 + half, y) and (x_1 - half, y), at m4's least
        # width rounded up to an even number of grid steps, reaching half
        # of it past its ends.
        even = -(-tech.width("m4") // (2 * tech.grid)) * tech.grid
        wire = Rect(x0 + half - even, y - even, x_1 - half + even, y + even)
        shapes.append(Shape("m4", wire, net, cell_pb2.Shape.GENERATED))
        if net in ports:
            pins.append(Shape("m4", Rect(x0, y - half, x_1, y + half), net))
    cell = Cell(block.module.name)
    for name, dx in placed.items():
        cell.place(name, stage).move(dx, 0)
    for shape in shapes:
        cell.add(shape.layer, shape.rect, shape.net, shape.source)
    for pin in pins:
        cell.pin(pin.net, pin.layer, pin.rect)
    cell.freeze()
    return Chain(cell, block)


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
    Spec[units_pb2.Length, Use],
    no_activity="the inverter held midway, biased at DC",
):
    """The inverter's spec, which declares one DC state, `midway`."""

    @spec_lib.operating_point(typical=True)
    def midway(self, condition: Condition) -> Block:
        return midway_bench(self.dut, condition)


class LogicSpec(
    Spec[units_pb2.Length, Use],
    no_operating_point="CMOS logic: no current at rest but leakage",
):
    """The inverter's spec, which refuses DC states and declares an
    activity, `cycling`."""

    @spec_lib.activity
    def cycling(self, condition: Condition) -> Activity:
        return toggling(self.dut, condition)


class IdleSpec(
    Spec[units_pb2.Length, Use],
    no_operating_point="CMOS logic: no current at rest but leakage",
    no_activity="a fixture whose input nothing drives",
):
    """The inverter's spec, which refuses DC states and activities."""


def lifetime(
    celsius: float | None = 125, scales: tuple[float, ...] = (0.9, 1.0, 1.1)
) -> Lifetime:
    """A use's lifetime: its junction temperature, if any, and supplies."""
    found = Lifetime(supply_scales=scales)
    if celsius is not None:
        found.temperature.value = celsius
        found.temperature.unit = "degC"
    return found


def inverter_spec(
    celsius: float = 125,
    cls: type[Spec[units_pb2.Length, Use]] = BiasedSpec,
    pdk: pdk_lib.Pdk = GF180,
    scales: tuple[float, ...] = (0.9, 1.0, 1.1),
) -> Spec[units_pb2.Length, Use]:
    """The inverter's spec, of `cls`, 2 um wide, at its use's lifetime."""
    p = units.um(2)
    return cls(
        inverter(p, pdk),
        pdk,
        p,
        requirements=Use(lifetime=lifetime(celsius, scales)),
    )


def drawn_inverter() -> tuple[Cell, circuit_pb2.Package]:
    """The inverter's layout, 2 um wide, on gf180mcuD, and its circuit."""
    drawn = inverter_layout.draw(units.um(2), GF180)
    return drawn.cell, drawn.schematic.package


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


def through_inverter(amperes: float) -> dict[str, dict[str, float]]:
    """`amperes` from vdd through MP and MN to vss, into each terminal."""
    return {
        "MP": {"s": amperes, "d": -amperes, "g": 0.0, "b": 0.0},
        "MN": {"d": amperes, "s": -amperes, "g": 0.0, "b": 0.0},
    }


def through_chain(first: float, second: float) -> dict[str, dict[str, float]]:
    """`first` through X1's MOSFETs and `second` through X2's, from vdd to
    vss, named as the chain's flat netlist names them."""
    return {
        names.inside(instance, device): terminals
        for instance, amperes in (("X1", first), ("X2", second))
        for device, terminals in through_inverter(amperes).items()
    }


def _estimate(
    name: str, columns: Sequence[pdk_pb2.CurrentLimits]
) -> estimate_part_pb2.EstimatePart:
    """An estimate of Ledare's own of gf180mcuD's electromigration limits,
    by `columns`."""
    found = estimate_part_pb2.EstimatePart(
        name=name,
        phrase="a test's limits",
        missing="the PDK gives none",
        basis=estimate_part_pb2.OTHER_PDK_FORMULA,
        firmness=estimate_part_pb2.ROUGH,
        source="a formula",
    )
    found.signoff.electromigration.limits.columns.extend(columns)
    return found


def estimated_column(
    celsius: float = 150, share: float = 0.5
) -> estimate_part_pb2.EstimatePart:
    """A column at `celsius`, above gf180mcuD's hottest, 125 °C, of every
    figure of the hottest, `share` of it, "estimated_column", as the pool's
    planning reads one."""
    hottest = max(
        GF180.descriptor.signoff.electromigration.limits.columns,
        key=lambda column: quantity.value_in(column.temperature, "degC"),
    )
    column = pdk_pb2.CurrentLimits(temperature=_celsius(celsius))
    for limit in hottest.limits:
        added = column.limits.add(layer=limit.layer, below=limit.below)
        for figure in ("unidirectional", "bidirectional"):
            if limit.HasField(figure):
                given = getattr(limit, figure)
                getattr(added, figure).CopyFrom(
                    Quantity(
                        value=share * quantity.value_in(given, given.unit),
                        unit=given.unit,
                    )
                )
    return _estimate("estimated_column", [column])


def _celsius(celsius: float) -> Quantity:
    return Quantity(value=celsius, unit="degC")


def estimated_plate() -> estimate_part_pb2.EstimatePart:
    """The MIM top plate's figures, which gf180mcuD names unlimited, at its
    three columns and at 150 °C, "estimated_plate", as a check's figure."""
    return _estimate(
        "estimated_plate",
        [
            pdk_pb2.CurrentLimits(
                temperature=_celsius(celsius),
                limits=[
                    pdk_pb2.CurrentLimit(
                        layer="capm", unidirectional=Quantity(value=ma, unit="mA/um")
                    )
                ],
            )
            for celsius, ma in ((85, 1.0), (110, 0.8), (125, 0.6), (150, 0.4))
        ],
    )


@generator(parameters=NoParameters, ports=[inout("a1"), inout("a2"), inout("b")])
def two_capacitors(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two MIM capacitors 10 um square, from a1 and from a2 to b."""
    mim = pdk.capacitor_class("mim")
    for name, a in (("C1", "a1"), ("C2", "a2")):
        netlist.add(name, mim.capacitor(w=units.um(10), l=units.um(10)), a=a, b="b")


def drawn_capacitors() -> tuple[Cell, circuit_pb2.Package]:
    """`two_capacitors` drawn on gf180mcuD, and its circuit: a bottom plate
    of b on m4, 30 by 14 um, which no pin leads out of, and C1's top plate,
    of a1, and C2's, of a2, each 10 um square over it, on capm, a pin over
    each."""
    block = two_capacitors(NoParameters(), GF180)
    cell = Cell(block.name)
    cell.add("m4", Rect(0, 0, 30000, 14000), "b")
    for net, x in (("a1", 2000), ("a2", 16000)):
        top = Rect(x, 2000, x + 10000, 12000)
        cell.add("capm", top, net)
        cell.pin(net, "capm", top)
    return cell, block.package
