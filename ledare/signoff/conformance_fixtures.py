# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The conformance suite's fixtures (fixture_files.py) that the sign-off
program reports (conformance_test.py): each hazard's layout of
hazard_fixtures.py's `FIXTURES`, on both PDKs, read on the PDK's own
descriptor and reported by its whole catalogue with Ledare's estimates, as
the suite measured them in its own process before step 15j, the antenna's
among them, which a deck answers, so that the program's failure on it fails
the suite as it did:

- `<hazard>`: the hazard's fixture, by its field of `HazardAnswers`;
- `redundant_cuts_two`: the redundant cuts' fixture with a second cut on its
  pad, a pitch in from its one;
- `redundant_cuts_stated`: the redundant cuts' fixture, its cell stating
  that its net b keeps single cuts;
- `matched_cuts_unmatched`: the matched cuts' pair unmatched;
- `repaired_in_cell`, `repaired_in_child`: the antenna fixture repaired by a
  diode on its long wire's net, in its cell or in a cell of its own.

And the fixtures of the checks that read the electromigration check's pool
that their own programs report, as the suite measured them in its own
process before step 16j:

- `resistors`, `preferred_resistors`: a resistor of each class of the PDK
  and a DC state of each that puts its current beyond the figure of the
  PDK's answer to the resistor currents, or to the current that it prefers,
  as its sign-off file gives it (`_resistors`), which the programs of both
  hazards report (resistor_currents_report.rs);
- `high_voltage_well`: the high-voltage wells' fixture, its well drawn
  without the marker, and a DC state that puts the well's net beyond the
  rule of the PDK's answer (`_high_voltage_well`), which the check's program
  reports of its cells (high_voltage_wells_report.rs);
- `voltage`: a device of the least size of each class of the PDK, and a DC
  state and an activity's period of each quantity that the voltage check
  holds to a figure that put it beyond the figure, and a use's supply beyond
  every class's (`_voltage`), which the check's program reports
  (voltages_report.rs), by the PDK's answers file of the voltage figures."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import assert_never

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.layout.cell import Cell
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.schematic.schematic import Block, Netlist, inp
from ledare.schematic.testing import fragment
from ledare.signoff import fixture_files, hazard_fixtures, items
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Currents
from ledare.signoff.fixture_files import Fixture, PoolFixture, Program
from ledare.signoff.flat_devices import flat_devices
from ledare.signoff.poly_currents import poly_currents_report_pb2
from ledare.signoff.readings import (
    VoltageReadings,
    Voltages,
    VoltageWaveforms,
    condition_part,
    currents_part,
    voltages_part,
)
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import voltages_report_pb2
from ledare.spec.conditions import SUPPLY_CLASS, Condition
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.high_voltage_wells import high_voltage_wells_program
from ledare.toolbox.signoff.poly_currents import poly_currents, poly_currents_program
from ledare.toolbox.signoff.resistor_currents import (
    preferred_resistor_currents_program,
    resistor_currents_program,
)
from ledare.toolbox.signoff.voltages import voltages_program


def _of(fixture: hazard_fixtures.Fixture, pdk: pdk_lib.Pdk) -> Fixture:
    """`fixture`'s cells on `pdk`, reported by its whole catalogue."""
    return Fixture(fixture.cell.library(pdk.name), fixture.circuit, pdk)


def _hazard(hazard: str) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        return _of(hazard_fixtures.FIXTURES[hazard](pdk), pdk)

    return case


def _redundant(stated: bool) -> fixture_files.Case:
    """The redundant cuts' fixture's cells, `stated` that their net b keeps
    single cuts, or else with a second cut on the pad, a pitch in from its
    one."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        fixture = hazard_fixtures.redundant_cuts(pdk)
        library = fixture.cell.library(pdk.name)
        (top,) = [c for c in library.cells if c.name == library.top]
        if stated:
            top.geometry.single_cuts.add(nets=["b"], why="a test's")
        else:
            via = Tech(pdk).cut_between("m1", "m2")
            (cut,) = [s for s in top.geometry.shapes if s.layer == via.name]
            moved = Rect.of(cut.rect).moved(-(via.size_nm + via.space_nm), 0)
            top.geometry.shapes.add(layer=via.name, net=cut.net, rect=moved.proto())
        return Fixture(library, fixture.circuit, pdk)

    return case


def _unmatched(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    return _of(hazard_fixtures.matched_cuts(pdk, matched=False), pdk)


def _repaired(in_child: bool) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        return _of(hazard_fixtures.repaired_antenna(pdk, in_child), pdk)

    return case


# How far beyond a resistor's figure the resistor fixture puts its current:
# `BEYOND` of it, as the other fixtures beyond theirs (hazard_fixtures.py),
# and 10 uA per um more, so that a figure of 0 is exceeded too.
_BEYOND_MA_PER_UM = 0.01

# The junction temperature of the resistor fixture's use, which both PDKs'
# electromigration limits cover, as the loaded inverter's (signoff/
# testing.py).
_CELSIUS = 90.0


def _resistors(hazard: str) -> fixture_files.Case:
    """A resistor of the least length of each resistor class of the PDK,
    each on ports of its own, and for each that the PDK's answer to
    `hazard` gives a figure of, a DC state that puts its current beyond it,
    `BEYOND`, every other's at 0, at its use's one condition, typical at
    `_CELSIUS`: drawn from the figures, as the other fixtures from the PDK's
    rules, so that it serves every PDK whose answer gives them, and Ledare's
    check finds each of them exceeded. A class of no figure, nor why, isn't
    held here: the check's report says so, its error. Of an answer of no
    figures, as one that answers the hazard unchecked, one DC state, held,
    of no current, so that the check's report says how the PDK answers
    it."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        answer = getattr(signoff_lib.answers(pdk), hazard)
        netlist = Netlist()
        for k, resistor_class in enumerate(pdk.descriptor.resistor_classes):
            resistor = pdk.resistor_class(resistor_class.name).resistor(
                l=resistor_class.min_length_nm
            )
            netlist.add(f"R{k}", resistor, a=f"ra{k}", b=f"rb{k}", body=f"rbody{k}")
        block = fragment(netlist, "resistor_currents", inp)
        condition = Condition(pdk=pdk, temperature_c=_CELSIUS)
        devices = [
            (flat, items.device(instances, device.name), device)
            for flat, instances, device in flat_devices(block)
            if device.WhichOneof("kind") == "pdk_resistor"
        ]
        rest = {flat: {"a": 0.0, "b": 0.0, "body": 0.0} for flat, _, _ in devices}
        states: dict[At, Currents] = {}
        for flat, item, device in devices:
            resistor = device.pdk_resistor
            held = next(
                (
                    f
                    for f in answer.limits.resistors
                    if f.device_class == resistor.device_class
                ),
                None,
            )
            if held is None or held.WhichOneof("figure") != "at_most":
                continue
            width_um = resistor.width_nm * max(resistor.multiplier, 1) / 1000
            ma_per_um = (
                hazard_fixtures.BEYOND * value_in(held.at_most, "mA/um")
                + _BEYOND_MA_PER_UM
            )
            amperes = ma_per_um * width_um * 1e-3
            states[At(item, condition.describe())] = {
                **rest,
                flat: {"a": amperes, "b": -amperes, "body": 0.0},
            }
        if answer.WhichOneof("answer") != "limits":
            # An answer of no figures: a DC state of no current, so that the
            # check reads the answer.
            states[At("held", condition.describe())] = rest
        readings = PoolReadings(spec=True, dut=block.package, read=True, kind=hazard)
        for at in states:
            readings.declared.states.add(name=at.state)
        readings.declared.no_activity = "the fixture's resistors, held at DC"
        readings.use.temperature_c = _CELSIUS
        readings.use.conditions.append(condition_part(condition))
        readings.currents.extend(currents_part(states))
        return PoolFixture(block.package, pdk, readings)

    return case


def _high_voltage_well(name: str) -> PoolFixture:
    """The high-voltage wells' fixture (hazard_fixtures.py's
    `high_voltage_well`), its PMOS's source, drain and body on its well's
    net, w, at a DC state beyond the rule of the PDK's answer, as its
    sign-off file gives it, its gate at 0, at its use's one condition,
    typical at `_CELSIUS` and the rule's supply (`supply_scale`), at which
    the rule reads its wells. Of an answer of no rule, as one that answers
    the hazard unchecked, on whose PDK the fixture's layout may not be
    drawn, a cell of one well, which the check counts before it reads the
    answer, and a DC state of no device, so that the check's report says
    how the PDK answers it."""
    pdk = pdk_testing.load(name)
    answer = signoff_lib.answers(pdk).high_voltage_wells
    limits = answer.WhichOneof("answer") == "limits"
    condition = Condition(
        pdk=pdk,
        temperature_c=_CELSIUS,
        supply_scale=answer.limits.supply_scale if limits else 1.0,
    )
    state = At("w above its rule", condition.describe())
    if limits:
        fixture = hazard_fixtures.high_voltage_well(pdk, answer.limits)
        cell, package, volts = fixture.cell, fixture.package, fixture.volts
        held: Voltages = {"MP": {"d": volts, "g": 0.0, "s": volts, "b": volts}}
    else:
        cell = Cell("t")
        cell.add("nwell", Rect(0, 0, 1000, 1000))
        package, held = circuit_pb2.Package(top="t"), {}
    readings = PoolReadings(
        spec=True, dut=package, read=True, kind="high_voltage_wells"
    )
    readings.declared.states.add(name=state.state)
    readings.declared.no_activity = "the fixture's well, held at DC"
    readings.use.temperature_c = _CELSIUS
    readings.use.conditions.append(condition_part(condition))
    readings.voltages.extend(voltages_part(VoltageReadings({state: held}, {})))
    return PoolFixture(package, pdk, readings, library=cell.library(pdk.name))


# The voltage check's hazard, its field of the descriptor's `signoff`.
_VOLTAGES = "voltages"

# The times of the voltage fixture's activities' periods, in seconds: a
# quantity beyond its figure at the middle one alone, as an excursion is.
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
            | "switch"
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


def _voltage_block(pdk: pdk_lib.Pdk) -> Block:
    """A device of the least size of each class of the PDK, an NMOS and a
    PMOS of each device class, a resistor, a capacitor and a diode of each
    of theirs, every terminal on a port of its own, which a DC state may
    hold at any voltage, so that no gate floats."""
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
    return fragment(netlist, "voltages", inp)


def _voltage_readings(
    block: Block,
    condition: Condition,
    states: Mapping[At, Voltages],
    periods: Mapping[At, VoltageWaveforms],
) -> PoolReadings:
    """`block`'s readings of `states` and `periods`, at `condition`, its
    use's one, at `_CELSIUS`, each declared."""
    readings = PoolReadings(spec=True, dut=block.package, read=True, kind=_VOLTAGES)
    for at in states:
        readings.declared.states.add(name=at.state)
    for at in periods:
        readings.declared.activities.add(name=at.state)
    if not periods:
        readings.declared.no_activity = "the fixture's devices, held at DC"
    readings.use.temperature_c = _CELSIUS
    readings.use.conditions.append(condition_part(condition))
    readings.voltages.extend(voltages_part(VoltageReadings(states, periods)))
    return readings


def _voltage(name: str) -> PoolFixture:
    """`_voltage_block`'s devices; for each quantity that the voltage check
    holds one of them to a figure, of the PDK's answers file, the
    descriptor's figures with what it leaves out filled from Ledare's
    estimates as the check's program fills them, a DC state that puts that
    quantity beyond it, `BEYOND`, the other terminals at 0, and an
    activity's period that puts it beyond it at one time, within it before
    and after; and the use's one condition at a supply beyond the least
    figure of the descriptor's that it bounds of any class, as the check
    holds the use's highest supply to the PDK's figures alone, at
    `_CELSIUS`. The figures are those that the check's program reports of
    the devices at rest, at 0 V at the nominal supply: drawn from them, as
    the other fixtures from the PDK's rules, so that it serves every PDK
    whose descriptor answers the hazard by them, and Ledare's check finds
    each of them exceeded; and no copy of the check's figures in Python
    finds them."""
    pdk = pdk_testing.load(name)
    block = _voltage_block(pdk)
    devices = {flat: device for flat, _, device in flat_devices(block)}
    rest = {flat: _beyond(device, "V_GS", 0.0) for flat, device in devices.items()}
    nominal = Condition(pdk=pdk, temperature_c=_CELSIUS)
    at_rest = PoolFixture(
        block.package,
        pdk,
        _voltage_readings(
            block, nominal, {At("at rest", nominal.describe()): rest}, {}
        ),
    )
    held = voltages_report_pb2.VoltagesReport.FromString(
        fixture_files.pool_report(_VOLTAGES, at_rest, PROGRAMS[_VOLTAGES])
    )
    assert held.error == "", held.error
    bounded = [f.limit_v for f in held.supplies if not f.unchecked]
    supply_v = (
        hazard_fixtures.BEYOND * max(bounded, default=0.0) + hazard_fixtures.BEYOND_V
    )
    scale = supply_v / pdk.device_class(SUPPLY_CLASS).nominal_supply
    beyond = Condition(pdk=pdk, temperature_c=_CELSIUS, supply_scale=scale)
    states: dict[At, Voltages] = {}
    periods: dict[At, VoltageWaveforms] = {}
    for finding in held.terminals:
        if finding.unchecked:
            continue
        flat, quantity = finding.item.split(": ", 1)
        volts = hazard_fixtures.BEYOND * finding.limit_v + hazard_fixtures.BEYOND_V
        at = At(finding.item, beyond.describe())
        states[at] = {**rest, flat: _beyond(devices[flat], quantity, volts)}
        periods[at] = VoltageWaveforms(
            _TIMES,
            {
                other: {t: np.array([0.0, v, 0.0]) for t, v in terminals.items()}
                for other, terminals in states[at].items()
            },
        )
    readings = _voltage_readings(block, beyond, states, periods)
    return PoolFixture(block.package, pdk, readings)


# The current through the poly fixture's run, at its DC state, in amperes:
# 2 mA, which its least width can't carry on any PDK (fixtures.py's
# `THROUGH_POLY_A`, as the suite measured it in its process before).
_THROUGH_POLY_A = 2e-3


def _poly(name: str) -> PoolFixture:
    """The poly checks' fixture: a run of net a's poly at the poly layer's
    least width, 40 times as long, with a contact up to m1 at each end, the
    left one's m1 joined to a contacted diffusion, the right one's m1 a pin,
    so that the run carries all that enters the diffusion (fixtures.py's
    `poly_fixture`, its shapes the same, as the suite drew it in its process
    before); the diffusion the drain of an NMOS of the PDK's core devices,
    one finger drawn left of it, its gate g and its source s, of a contact
    and a pin of its own; and a DC state, `on`, of `_THROUGH_POLY_A` into
    its drain and out of its source, at its use's one condition, typical at
    `_CELSIUS`, so that the run carries it, as it did."""
    pdk = pdk_testing.load(name)
    tech = Tech(pdk)
    width = tech.layer("poly").min_width_nm
    # The drain, left of the run, and the finger's width, of which the
    # circuit is built first, the cell taking its module's name.
    left = -10 * width
    drain_stack = primitives.via(tech, "diff", "m1", left, 0, "a")
    drain_cut = next(s for s in drain_stack if tech.is_cut(s.layer))
    drain = primitives.enclose(tech, "diff", [drain_cut])
    core = pdk.device_class("core")
    finger = max(drain.height, core.min_width_nm)
    netlist = Netlist()
    nmos = core.nmos(w=finger, l=core.min_length_nm)
    netlist.add("M1", nmos, d="a", g="g", s="s", b="s")
    block = fragment(netlist, "poly_run")
    cell = Cell(block.name)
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
    # The drain, whose contact's m1 joins the left end's.
    cell.add("diff", drain, "a")
    implant = tech.enclosure("nplus", "diff").sides
    cell.add("nplus", drain.grown(implant))
    for shape in drain_stack:
        cell.add(shape.layer, shape.rect, shape.net)
    landing = next(s.rect for s in drain_stack if s.layer == "m1")
    cell.add("m1", Rect.bounding([landing, pads[0]]), "a")
    cell.pin("a", "m1", pads[1])
    # The finger, left of the drain: its channel, diffusion of no net under
    # the gate, its least length long and as wide as the drain, or the core
    # devices' least width where the drain is narrower, about the drain's
    # middle, the drain as it is; the gate past it above and below; and the
    # source, as wide as the channel and three times the drain's length,
    # contacted at its far end, its m1 a pin, far from the drain's.
    low = drain.cy - finger // 2
    channel = Rect(drain.x0 - core.min_length_nm, low, drain.x0, low + finger)
    cell.add("diff", channel)
    reach = tech.extension("poly", "diff")
    gate = Rect(channel.x0, channel.y0 - reach, channel.x1, channel.y1 + reach)
    cell.add("poly", gate, "g")
    source = Rect(channel.x0 - 3 * drain.width, channel.y0, channel.x0, channel.y1)
    cell.add("diff", source, "s")
    cell.add("nplus", Rect.bounding([source, channel]).grown(implant))
    x = source.x0 + drain.width // 2
    stack = primitives.via(tech, "diff", "m1", x, source.cy, "s")
    for shape in stack:
        if not (shape.layer == "diff" and shape.net == "s"):
            cell.add(shape.layer, shape.rect, shape.net)
    cell.pin("s", "m1", next(s.rect for s in stack if s.layer == "m1"))
    condition = Condition(pdk=pdk, temperature_c=_CELSIUS)
    state = At("on", condition.describe())
    amperes = _THROUGH_POLY_A
    currents: dict[At, Currents] = {
        state: {"M1": {"d": amperes, "g": 0.0, "s": -amperes, "b": 0.0}}
    }
    readings = PoolReadings(spec=True, dut=block.package, read=True)
    readings.declared.states.add(name=state.state)
    readings.declared.no_activity = "the fixture's run of poly, held at DC"
    readings.use.temperature_c = _CELSIUS
    readings.use.conditions.append(condition_part(condition))
    readings.currents.extend(currents_part(currents))
    return PoolFixture(block.package, pdk, readings, library=cell.library(pdk.name))


# The programs of the pool checks whose reports of the fixtures the suite
# reads, each of its hazard, which read the PDK's sign-off file, and the
# high-voltage wells' the drawn cells too; and the poly checks', which read
# the drawn cells and their own answers.
def _hv_wells_configs(fixture: PoolFixture) -> Sequence[bytes | Path]:
    if fixture.signoff is not None:
        return (fixture.signoff.high_voltage_wells.SerializeToString(),)
    try:
        return (config_files.high_voltage_wells(fixture.pdk.name),)
    except FileNotFoundError:
        return (
            signoff_lib.answers(fixture.pdk).high_voltage_wells.SerializeToString(),
        )


def _resistor_currents_configs(
    hazard: str,
) -> Callable[[PoolFixture], Sequence[bytes | Path]]:
    reader = (
        config_files.resistor_currents
        if hazard == resistor_currents_program.HAZARD
        else config_files.preferred_resistor_currents
    )

    def configs(fixture: PoolFixture) -> Sequence[bytes | Path]:
        if fixture.signoff is not None:
            return (getattr(fixture.signoff, hazard).SerializeToString(),)
        try:
            return (reader(fixture.pdk.name),)
        except FileNotFoundError:
            return (
                getattr(signoff_lib.answers(fixture.pdk), hazard).SerializeToString(),
            )

    return configs


def _poly_currents_configs(
    hazard: str,
) -> Callable[[PoolFixture], Sequence[bytes | Path]]:
    reader = (
        config_files.poly_currents
        if hazard == poly_currents.CURRENTS
        else config_files.narrow_poly
    )

    def configs(fixture: PoolFixture) -> Sequence[bytes | Path]:
        if fixture.answers is not None:
            return (fixture.answers.SerializeToString(),)
        return (reader(fixture.pdk.name),)

    return configs


def _voltages_configs(fixture: PoolFixture) -> Sequence[bytes | Path]:
    if fixture.answers is not None:
        return (fixture.answers.SerializeToString(),)
    return (config_files.voltages(fixture.pdk.name),)


PROGRAMS: Mapping[str, Program] = {
    resistor_currents_program.HAZARD: Program(
        resistor_currents_program.PROGRAM,
        signoff=False,
        configs=_resistor_currents_configs(resistor_currents_program.HAZARD),
        report=resistor_currents_program.REPORT,
    ),
    preferred_resistor_currents_program.HAZARD: Program(
        preferred_resistor_currents_program.PROGRAM,
        signoff=False,
        configs=_resistor_currents_configs(preferred_resistor_currents_program.HAZARD),
        report=preferred_resistor_currents_program.REPORT,
    ),
    high_voltage_wells_program.HAZARD: Program(
        high_voltage_wells_program.PROGRAM,
        signoff=False,
        cells=True,
        configs=_hv_wells_configs,
        report=high_voltage_wells_program.REPORT,
    ),
    **{
        hazard: Program(
            poly_currents_program.PROGRAMS[hazard],
            signoff=False,
            cells=True,
            configs=_poly_currents_configs(hazard),
            report=poly_currents_report_pb2.PolyCurrentsReport,
        )
        for hazard in (poly_currents.CURRENTS, poly_currents.NARROW)
    },
    _VOLTAGES: Program(
        voltages_program.PROGRAM,
        signoff=False,
        configs=_voltages_configs,
        report=voltages_program.REPORT,
    ),
}


CASES: dict[str, fixture_files.Case] = {
    **{hazard: _hazard(hazard) for hazard in hazard_fixtures.FIXTURES},
    "redundant_cuts_two": _redundant(stated=False),
    "redundant_cuts_stated": _redundant(stated=True),
    "matched_cuts_unmatched": _unmatched,
    "repaired_in_cell": _repaired(in_child=False),
    "repaired_in_child": _repaired(in_child=True),
    "resistors": _resistors("resistor_currents"),
    "preferred_resistors": _resistors("preferred_resistor_currents"),
    "high_voltage_well": _high_voltage_well,
    "voltage": _voltage,
    "poly": _poly,
}


if __name__ == "__main__":
    fixture_files.main(CASES, PROGRAMS)
