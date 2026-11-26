"""The fixtures of the conformance suite's checks that read simulations
(conformance_test.py), whose layouts, a layout a hazard, are
hazard_fixtures.py's. The voltage check, which reads no layout, has a
fixture of its own (`voltage_fixture`): devices and their DC states'
voltages, and their activities' periods, beyond each figure that the check
holds, the descriptor's and Ledare's estimates of what it leaves out; and so
has the resistor current check (`resistor_fixture`), a resistor of each
class and its DC states' currents beyond each figure; the high-voltage
wells' check (`high_voltage_well`), a well that a tap ties to a net, drawn
without the marker, and a DC state that puts the net above the rule's
voltage; and the electromigration check (`electromigration_fixture`), an
inverter of Ledare's own drawn on the PDK and a DC state whose current from
vdd to vss, at every column of the limits, the PDK's and Ledare's estimates'
of those that it leaves out, puts a wire or a cut over its limit, and each
layer whose figure an estimate gives there; and the poly checks
(`poly_fixture`), a run of poly at its least width, the one link between two
pieces of a net's metal, and a DC state whose current through it is over the
PDK's figure per um, and which is narrower than Ledare's estimate of the
width below which a run is narrow. The diode bias check, which reads no
layout, has an inverter whose input two diodes protect
(`protected_inverter`), a chain of two, whose diodes are in its children
(`protected_chain`), an input of diodes alone (`protected_input`), and an
NMOS whose gate a P+ diode protects (`protected_nmos`), each junction's
figure held by diodes alone.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass
from typing import assert_never

import numpy as np

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.layout.cell import Cell
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.tech import Tech
from ledare.pdk import high_voltage_well_rule_pb2, pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import value_in
from ledare.schematic.parts import Part
from ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ledare.schematic.testing import fragment
from ledare.signoff import diagrams
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Currents, Entering
from ledare.signoff.electromigration.testing import inverter_layout, through_inverter
from ledare.signoff.hazard_fixtures import strapped
from ledare.signoff.readings import Voltages, VoltageWaveforms
from ledare.signoff.resistor_currents import resistor_currents
from ledare.signoff.symmetry import operating_point
from ledare.signoff.voltages import voltages


@dataclass(frozen=True)
class VoltageFixture:
    """The voltage check's fixture on a PDK (`voltage_fixture`): a block of
    devices, the DC states of their terminals' voltages and the periods of
    their activities, as the electromigration check's pool gives them, and
    the use's highest supply."""

    block: Block
    states: Mapping[At, Voltages]
    periods: Mapping[At, VoltageWaveforms]
    supply_v: float


# How far beyond a figure the voltage fixture puts its quantity: a tenth of
# it and 10 mV more, so that a figure of 0 is exceeded too.
_BEYOND = 1.1
_BEYOND_V = 0.01

# The times of the fixture's activities' periods, in seconds: a quantity
# beyond its figure at the middle one alone, as an excursion is.
_TIMES = np.array([0.0, 1e-9, 2e-9])


def _beyond(
    device: circuit_pb2.Device, quantity: str, volts: float
) -> dict[str, float]:
    """`device`'s terminals' voltages that put `quantity` at `volts`, the
    others at 0."""
    kind = circuit_devices.which(device)
    match kind:
        case "pdk_diode":
            return {"a": volts, "c": 0.0}
        case "mosfet":
            pass
        case (
            "pdk_resistor"
            | "pdk_capacitor"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            return {"a": volts, "b": 0.0, "body": 0.0}
        case _:
            assert_never(kind)
    nmos = device.mosfet.polarity == circuit_pb2.NMOS
    raised = {
        "V_GS": "g",
        "V_GD": "g",
        "V_GB": "g",
        "V_DS": "d",
        "forward V_SB": "b" if nmos else "s",
        "forward V_DB": "b" if nmos else "d",
        "reverse V_SB": "s" if nmos else "b",
        "reverse V_DB": "d" if nmos else "b",
    }[quantity]
    terminals = {"d": 0.0, "g": 0.0, "s": 0.0, "b": 0.0}
    terminals[raised] = volts
    return terminals


def voltage_fixture(pdk: Pdk, held: pdk_pb2.VoltageFigures) -> VoltageFixture:
    """A device of the least size of each class of the PDK, an NMOS and a
    PMOS of each device class, a resistor, a capacitor and a diode of each
    of theirs; for each figure that the check holds a quantity of one of them
    to (`voltages.figures`), `held`, the descriptor's figures with what it
    leaves out filled from Ledare's estimates as the check's program fills
    them (ledare/pdk/check_estimates.py), a DC state that
    puts that quantity beyond it, `_BEYOND`, the other terminals at 0, and
    an activity's period that puts it beyond it at one time, within it
    before and after; and a supply beyond the least figure of the
    descriptor's that it bounds of any class, as the check holds the use's
    highest supply to the PDK's figures alone. Drawn from the figures, as
    the other fixtures from the PDK's rules, so that it serves every PDK
    whose descriptor answers the hazard by them, and Ledare's check finds
    each of them exceeded."""
    netlist = Netlist()
    for k, device_class in enumerate(pdk.descriptor.device_classes):
        cls = pdk.device_class(device_class.name)
        size = {"w": cls.min_width_nm, "l": cls.min_length_nm}
        netlist.add(
            f"MN{k}", cls.nmos(**size), d=f"dn{k}", g=f"gn{k}", s=f"sn{k}", b=f"bn{k}"
        )
        netlist.add(
            f"MP{k}", cls.pmos(**size), d=f"dp{k}", g=f"gp{k}", s=f"sp{k}", b=f"bp{k}"
        )
    for k, resistor_class in enumerate(pdk.descriptor.resistor_classes):
        resistor = pdk.resistor_class(resistor_class.name).resistor(
            l=resistor_class.min_length_nm
        )
        netlist.add(f"R{k}", resistor, a=f"ra{k}", b=f"rb{k}", body=f"rbody{k}")
    for k, capacitor_class in enumerate(pdk.descriptor.capacitor_classes):
        capacitor = pdk.capacitor_class(capacitor_class.name).capacitor(
            w=capacitor_class.min_width_nm, l=capacitor_class.min_length_nm
        )
        netlist.add(f"C{k}", capacitor, a=f"ca{k}", b=f"cb{k}")
    for k, diode_class in enumerate(pdk.descriptor.diode_classes):
        diode = pdk.diode_class(diode_class.name).diode(
            w=diode_class.min_width_nm, l=diode_class.min_length_nm
        )
        netlist.add(f"D{k}", diode, a=f"da{k}", c=f"dc{k}")
    # Every terminal on a port of its own, which a DC state may hold at any
    # voltage, so that no gate floats.
    block = fragment(netlist, "voltages", inp)
    devices = operating_point.flat_devices(block)
    limits = pdk.descriptor.signoff.voltages.limits
    rest = {name: _beyond(device, "V_GS", 0.0) for name, _, device in devices}
    states: dict[At, Voltages] = {}
    periods: dict[At, VoltageWaveforms] = {}
    for name, _, device in devices:
        for quantity, figure in voltages.figures(held, device).items():
            if figure.HasField("at_most"):
                volts = _BEYOND * value_in(figure.at_most, "V") + _BEYOND_V
                at = At(f"{name}: {quantity}", pdk.name)
                states[at] = {**rest, name: _beyond(device, quantity, volts)}
                periods[at] = VoltageWaveforms(
                    _TIMES,
                    {
                        other: {
                            terminal: np.array([0.0, v, 0.0])
                            for terminal, v in terminals.items()
                        }
                        for other, terminals in states[at].items()
                    },
                )
    bounded = [
        finding.limit_v
        for finding in voltages.supply_findings(limits, [d for _, _, d in devices], 0.0)
        if not finding.unchecked
    ]
    return VoltageFixture(
        block, states, periods, _BEYOND * max(bounded, default=0.0) + _BEYOND_V
    )


# How far beyond a resistor's figure the resistor fixture puts its current,
# beside `_BEYOND`, so that a figure of 0 is exceeded too: 10 uA per um.
_BEYOND_MA_PER_UM = 0.01


@dataclass(frozen=True)
class ResistorFixture:
    """The resistor current check's fixture on a PDK (`resistor_fixture`): a
    block of resistors, and the DC states of their terminals' currents, as
    the electromigration check's pool gives them."""

    block: Block
    states: Mapping[At, Currents]


def resistor_fixture(
    pdk: Pdk, limits: signoff_pb2.ResistorCurrentFigures, hazard: str
) -> ResistorFixture:
    """A resistor of the least length of each resistor class of the PDK,
    each on ports of its own, and for each that `limits`, the PDK's answer
    to `hazard`, give a figure of,
    a DC state that puts its current beyond it, `_BEYOND`, every other's at
    0. Drawn from the figures, as the other fixtures from the PDK's rules, so
    that it serves every PDK whose answer gives them, and Ledare's check
    finds each of them exceeded."""
    netlist = Netlist()
    for k, resistor_class in enumerate(pdk.descriptor.resistor_classes):
        resistor = pdk.resistor_class(resistor_class.name).resistor(
            l=resistor_class.min_length_nm
        )
        netlist.add(f"R{k}", resistor, a=f"ra{k}", b=f"rb{k}", body=f"rbody{k}")
    block = fragment(netlist, "resistor_currents", inp)
    devices = resistor_currents.resistors(operating_point.flat_devices(block))
    rest = {flat: {"a": 0.0, "b": 0.0, "body": 0.0} for flat, _, _ in devices}
    states: dict[At, Currents] = {}
    for flat, item, device in devices:
        held = resistor_currents.figure(
            limits, device.pdk_resistor.device_class, hazard
        )
        if held.WhichOneof("figure") != "at_most":
            continue
        width = resistor_currents.width_um(device.pdk_resistor)
        ma_per_um = _BEYOND * value_in(held.at_most, "mA/um") + _BEYOND_MA_PER_UM
        amperes = ma_per_um * width * 1e-3
        states[At(item, pdk.name)] = {
            **rest,
            flat: {"a": amperes, "b": -amperes, "body": 0.0},
        }
    return ResistorFixture(block, states)


@dataclass(frozen=True)
class HighVoltageWellFixture:
    """The high-voltage wells' check's fixture on a PDK
    (`high_voltage_well`): a drawn cell and its circuit, and the DC state of
    the voltage of the net that its well is on."""

    cell: Cell
    package: circuit_pb2.Package
    states: Mapping[At, Mapping[str, float]]


def high_voltage_well(
    pdk: Pdk, rule: high_voltage_well_rule_pb2.HighVoltageWellRule
) -> HighVoltageWellFixture:
    """A PMOS of the least size of the PDK's core devices over its well's
    tap, its source, drain and body `w`, which the tap ties the well to,
    joined to the tap's rail on m1, and its gate the module's one port, `g`,
    drawn with the rows from the PDK's rules and without the marker
    (`high_voltage_well_layout`); and a DC state that puts `w` beyond
    `rule`'s voltage, `_BEYOND`, so that Ledare's check finds the well
    uncovered above it."""
    layout = high_voltage_well_layout(pdk)
    cell = layout.finish()
    volts = _BEYOND * value_in(rule.above, "V") + _BEYOND_V
    return HighVoltageWellFixture(
        cell,
        layout.schematic.package,
        {At("w above its rule", pdk.name): {"w": volts}},
    )


def high_voltage_well_layout(pdk: Pdk) -> Layout:
    """The high-voltage wells' fixture's layout, unfinished: its PMOS's row
    over its well's tap, placed from their diagram
    (testdata/well_over_tap.stk), its source and drain strapped to the tap's
    rail on m1, and its gate's pin on its strap, for a test that adds to it
    before it finishes it."""
    core = pdk.device_class("core")
    netlist = Netlist()
    pmos = core.pmos(w=core.min_width_nm, l=core.min_length_nm)
    netlist.add("MP", pmos, d="w", g="g", s="w", b="w")
    block = netlist.build("high_voltage_well", [inp("g")])
    layout, native = diagrams.rows(block, "well_over_tap.stk", pdk)
    strapped(layout, native, "w", "pmos", "well")
    tech = Tech(pdk)
    width = tech.width("m1")
    (gate,) = [shape for key, shape in native.pins.items() if key.startswith("pmos.g.")]
    half = tech.snap_up(width // 2)
    x, y = gate.rect.cx, gate.rect.y1 - width // 2
    layout.cell.pin("g", "m1", Rect(x - half, y - half, x + half, y + half))
    return layout


# The electromigration fixture's current from vdd to vss: 20 mA, far beyond
# the limits of the wires and cuts that it crosses on either PDK, the
# coolest column's among them: gf180mcuD's 2.09 mA per um of m1 at 85 C, of
# rails a few microns wide at most, and 0.58 mA a contact, of which its
# MOSFETs have a few each.
THROUGH_A = 20e-3


@dataclass(frozen=True)
class ElectromigrationFixture:
    """The electromigration check's fixture on a PDK
    (`electromigration_fixture`): an inverter's cell, its circuit, and a DC
    state of its devices' currents, as the check's pool gives them."""

    cell: Cell
    package: circuit_pb2.Package
    states: Mapping[At, Currents]


def electromigration_fixture(pdk: Pdk) -> ElectromigrationFixture:
    """The electromigration check's inverter of Ledare's own
    (ledare/signoff/electromigration/testing.py), 2 um wide, drawn on
    `pdk` from its rules, as the other fixtures are, and a DC state that
    puts `THROUGH_A` from vdd through both MOSFETs to vss, so that at each
    column of the limits, the PDK's and Ledare's estimates', Ledare's check
    finds a wire or a cut over its limit, and each layer whose figure an
    estimate gives there, as a contact's, as the conformance test holds
    it."""
    drawn = inverter_layout.draw(units.um(2), pdk)
    return ElectromigrationFixture(
        drawn.cell,
        drawn.schematic.package,
        {At("on", pdk.name): through_inverter(THROUGH_A)},
    )


# What the poly checks' fixture puts through its run of poly, in amperes:
# far over every figure per um of a least width that a PDK gives.
THROUGH_POLY_A = 2e-3


@dataclass(frozen=True)
class PolyFixture:
    """The poly checks' fixture on a PDK (`poly_fixture`): a cell of net a
    alone, and a DC state of what enters its diffusion, as `Inlets` gives
    it."""

    cell: Cell
    states: Mapping[At, Entering]


def poly_fixture(pdk: Pdk) -> PolyFixture:
    """A run of net a's poly at the poly layer's least width, 40 times as
    long, with a contact up to m1 at each end: the left one's m1 joined to
    a contacted diffusion, where `THROUGH_POLY_A` enters at a DC state, and
    the right one's m1 a pin, so that the run carries it all, drawn on
    `pdk` from its rules."""
    tech = Tech(pdk)
    cell = Cell("poly_run")
    width = tech.layer("poly").min_width_nm
    length = 40 * width
    pads: list[Rect] = []
    for x in (0, length):
        stack = primitives.via(tech, "poly", "m1", x, 0, "a")
        cut = next(s for s in stack if tech.is_cut(s.layer))
        cell.add("poly", primitives.enclose(tech, "poly", [cut]), "a")
        for shape in stack:
            cell.add(shape.layer, shape.rect, shape.net)
        pads.append(next(s.rect for s in stack if s.layer == "m1"))
    cell.add("poly", Rect(0, -(width // 2), length, width - width // 2), "a")
    # The diffusion, left of the run, whose contact's m1 joins the left
    # end's.
    left = -10 * width
    stack = primitives.via(tech, "diff", "m1", left, 0, "a")
    cut = next(s for s in stack if tech.is_cut(s.layer))
    region = len(cell.shapes)
    diffusion = primitives.enclose(tech, "diff", [cut])
    cell.add("diff", diffusion, "a")
    cell.add("nplus", diffusion.grown(tech.enclosure("nplus", "diff").sides))
    for shape in stack:
        cell.add(shape.layer, shape.rect, shape.net)
    landing = next(s.rect for s in stack if s.layer == "m1")
    cell.add("m1", Rect.bounding([landing, pads[0]]), "a")
    cell.pin("a", "m1", pads[1])
    cell.freeze()
    amperes = THROUGH_POLY_A
    return PolyFixture(
        cell, {At("on", pdk.name): Entering({region: amperes}, {region: amperes})}
    )


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def protected_inverter(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """The electromigration tests' inverter (testing.py's `inverter`), its
    input, the gates' net, protected by two diodes of their classes' least
    sides: an N+ diode in the substrate, D1, from vss, and a P+ diode in an
    n-well, D2, to vdd, each reverse-biased while the input stays within
    the supplies."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")
    netlist.add("D1", _least_diode(pdk, "ndiode"), a="vss", c="a")
    netlist.add("D2", _least_diode(pdk, "pdiode"), a="a", c="vdd")


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def protected_chain(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """Two protected inverters (`protected_inverter`), X1 driving X2
    through mid, so that the diodes are in its children."""
    netlist.add("X1", protected_inverter(p, pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", protected_inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


def _least_diode(pdk: Pdk, of: str) -> Part:
    """A diode of class `of`, at its class's least sides."""
    least = pdk.diode_class(of)
    return least.diode(
        w=least.descriptor.min_width_nm, l=least.descriptor.min_length_nm
    )


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), supply("vdd"), ground("vss")],
)
def protected_input(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """An input's diodes alone, `protected_inverter`'s without its
    MOSFETs: D1, N+ in the substrate, from vss, and D2, P+ in an n-well, to
    vdd."""
    del p
    netlist.add("D1", _least_diode(pdk, "ndiode"), a="vss", c="a")
    netlist.add("D2", _least_diode(pdk, "pdiode"), a="a", c="vdd")


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def protected_nmos(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """An NMOS `p` wide from y to vss, its gate a, which a P+ diode in an
    n-well, D1, protects to vdd: so that no PMOS has the diode's
    junction."""
    core = pdk.device_class("core")
    width = units.length_nm(p)
    netlist.add(
        "MN", core.nmos(w=width, l=core.min_length_nm), d="y", g="a", s="vss", b="vss"
    )
    netlist.add("D1", _least_diode(pdk, "pdiode"), a="a", c="vdd")
