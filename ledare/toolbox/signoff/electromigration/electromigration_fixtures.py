# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The electromigration check's fixtures (fixture_files.py,
proposals/done/layout_in_rust.md, step 16j): the cells, the circuit and the
readings that the check's program reads (electromigration_report.rs), and
the reports that it writes of them, run as its action runs it, by the
answers of the PDK's limits that check_test.py measured the check by in
process before (check.py's `answers`); which check_test.py judges, the
golden test holds whole and electromigration_fixtures_test.rs reads the
steering of. Each reported case's fixture is written of its inputs
(`Inputs`, `REPORTED`), which check_test.py gives check.py's
`measure_target` in process too, as a sweep does. Each is on gf180mcuD, but
`inverter` on sky130A too.

Of the inverter of inverters.py, 2 um wide, drawn on gf180mcuD, of the
target //t:inverter, its use at 125 °C at 0.9, 1.0 and 1.1 of the nominal
supply, 0.1 mA through it at every condition (`_alike`), of its DC state
`midway` (`BiasedSpec`), but where named:

- `inverter`: on sky130A, its spec sky130A's, whose limits are tabulated
  at 90 °C alone;
- `inverter_over`: 20 mA through it at every condition (`_over`), which its
  supplies' wires can't carry;
- `logic`: of the activity of `LogicSpec`;
- `idle`, `no_spec`: of a spec that declares no DC state and no activity
  (`IdleSpec`), and of none, its readings without their pool's part, which
  the check reads none of (deferred), simulating nothing (`_unsimulated`);
- `bare`, `bare_idle`: on gf180mcuD's descriptor without its limits, and
  of `IdleSpec`, deferred;
- `estimated`: on gf180mcuD's limits filled from Ledare's estimates, a
  column at 150 °C and the MIM top plate's figures (limits.py's
  `limits_of`, inverters.py's `estimated_column` and `estimated_plate`),
  at a use at 150 °C at the nominal supply alone;
- `estimated_covered`: the same at 125 °C, which the PDK's own columns
  cover;
- `declined`: the same at 150 °C, the column declined;
- `no_way_out`: its cell without vdd's pins;
- `hot`: at a use at 130 °C;
- `no_lifetime`: of a use that sets no lifetime;
- `corners`: at 85 °C at 0.8 and 1.2 of the nominal supply, the current
  scaled by the supply and, as a resistor's, by the passive corner
  (`by_corner`).

Of the chain of two of them, X1 and X2 (inverters.py's `chain`), of the
target //t:chain, at the nominal supply alone, of its DC state `midway`:

- `chain`: 0.05 mA through X1 and 0.1 mA through X2;
- `chain_over`: 20 mA through each, which its wires can't carry;
- `chain_over_stage`: the same, the inverter a child, `stage`, of the
  target //t:inverter, at 2 um, as the chain places it.

Of a differential pair, M1 on inp and M2 on inn (`differential_pair`), of
the target //t:pair:

- `pair_steered`: its row, placed unrouted, of a spec that holds each input
  above the other in a DC state (`_Steered`), at the nominal supply alone,
  0.1 mA through the drain of the MOSFET on the input held high, half each
  balanced (`_split`);
- `pair_idle`: an empty cell, of `IdleSpec`, deferred.

Of readings alone, of what a spec declares and refuses, its steered states
among them, with the pair's circuit, of which the Rust test reads
`steering_problem` and `steered_splits` of the crate: `steered`
(`_Steered`), `slewing` (`_Slewing`), `one_way` (`_OneWay`), `wrong`
(`_Wrong`), `balanced` (`_Balanced`) and `biased` (`BiasedSpec`); and of
circuits alone, of which it reads `differential_inputs`: `one_sided`
(`one_sided_pair`) and `placed_pair` (`placed_pair`). The inverter's
circuit is `inverter`'s.

Of cells drawn, with their circuits, which the crate's tests measure at
currents of their own (check_tests.rs), as measure_test.py measured them
before measure.py went: `capacitors`, two capacitors on one bottom plate
(inverters.py's `drawn_capacitors`); `oriented_<rotation>` and
`oriented_<rotation>_mirrored`, the chain's two stages, each the inverter's
cell drawn alone, the second turned and mirrored every way (`_oriented`);
`chains`, two chains, two levels of hierarchy (`chains`); `drawn_inverter`
on sky130A, the inverter drawn there; `plates`, a capacitor of two
multipliers as the passives' drawing draws it (`capacitor`); and
`resistor`, a poly resistor of two strips as the passives' drawing draws
it (`resistor`), whose heads of poly the poly checks' tests measure
(poly_currents_tests.rs).

It holds no judging code (fixture_files.py): the inverter is inverters.py's,
apart from the check's testing.py, which holds its verdict.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, replace
from typing import Any

from ledare import units, units_pb2
from ledare.child import Child
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, Nets, Shape
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff import finish_placed, fixture_files, placed_rows, pool_readings
from ledare.signoff.electromigration import electromigration_report_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.electromigration.inverters import (
    BiasedSpec,
    IdleSpec,
    LogicSpec,
    chain,
    drawn_capacitors,
    drawn_chain,
    drawn_inverter,
    estimated_column,
    estimated_plate,
    inverter,
    inverter_layout,
    inverter_spec,
    lifetime,
    through_chain,
    through_inverter,
    without_pins,
)
from ledare.signoff.electromigration.limits import Limits, limits_of
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.fixture_files import Fixture, PoolFixture, Program
from ledare.signoff.fixture_specs import fixture_specs
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec
from ledare.toolbox.signoff.electromigration import check

# The check that the readings are of, and its hazard.
_CHECK = "electromigration"

# The targets that the program is given.
_INVERTER = "//t:inverter"
_CHAIN = "//t:chain"
_PAIR = "//t:pair"

# A milliampere, in amperes.
_MA = 1e-3

Simulate = Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]]


def _alike(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> dict[At, Measured]:
    """0.1 mA through the inverter at every condition."""
    return {At("midway", c.describe()): through_inverter(0.1 * _MA) for c in conditions}


def _over(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> dict[At, Measured]:
    """20 mA through the inverter at every condition."""
    return {At("midway", c.describe()): through_inverter(20 * _MA) for c in conditions}


def _unsimulated(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    raise AssertionError("an unchecked target simulates nothing")


# As a resistor's current, which a low resistance raises, by the passive
# corner.
_DRAWN = {"tt": 1.0, "ll": 1.2, "hh": 0.8, "hl": 0.8, "lh": 1.2}


def by_corner(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    """0.1 mA through the inverter at each condition, scaled by its supply
    and by its passive corner (`_DRAWN`)."""
    return {
        At("midway", c.describe()): through_inverter(
            0.1 * _MA * c.supply_scale * _DRAWN[c.passive_corner]
        )
        for c in conditions
    }


@dataclass(frozen=True)
class Inputs:
    """What the check of a case whose report the program writes measures,
    as a sweep gives it to check.py's `measure_target` in process: `cell`,
    the layout of `package`, on `pdk`, by `limits` where given, the PDK's
    own limits else; its `readings`, built in process, the pool's part read
    the first time that the check reads it; the target; and whether the
    fixture's readings defer the pool's part, as the check reads none of
    it. Its fixture is written of it (`_fixture`), so that check_test.py
    holds `measure_target` of the same inputs to the action's report."""

    cell: Cell
    package: circuit_pb2.Package
    pdk: pdk_lib.Pdk
    readings: Readings
    target: str
    limits: Limits | None = None
    deferred: bool = False


# A reported case's inputs, of the PDK's name.
Made = Callable[[str], Inputs]


def _inputs(
    spec: Spec[Any, Any] | None,
    cell: Cell,
    package: circuit_pb2.Package,
    target: str,
    simulate: Simulate,
    pdk: pdk_lib.Pdk,
    limits: Limits | None = None,
    children: Sequence[Child] = (),
    deferred: bool = False,
) -> Inputs:
    """The inputs of `target`'s check of `cell`, the layout of `package`,
    whose block's spec is `spec`, on `pdk`, or on `limits`' PDK: its
    readings, the currents those that `simulate` gives, the block's
    children `children`, deferred where `deferred`."""
    given = pdk if limits is None else limits.pdk
    readings = pool_readings.of_spec(
        spec, target, given.name, _CHECK, currents=simulate, children=children
    )
    return Inputs(cell, package, given, readings, target, limits, deferred)


def _fixture(inputs: Inputs) -> PoolFixture:
    """The fixture of `inputs`, by their configuration (check.py's `config`): its
    readings whole, as the pool's readings action writes them, or, where
    deferred, without their pool's part."""
    readings = inputs.readings
    return PoolFixture(
        inputs.package,
        inputs.pdk,
        readings.message if inputs.deferred else readings.complete(),
        deferred=inputs.deferred,
        target=inputs.target,
        library=inputs.cell.library(inputs.pdk.name),
        answers=check.config(inputs.pdk, inputs.limits),
    )


def _written(made: Made) -> fixture_files.Case:
    """The case whose fixture is written of `made`'s inputs."""

    def case(name: str) -> PoolFixture:
        return _fixture(made(name))

    return case


def _inverter(
    spec: Callable[[pdk_lib.Pdk], Spec[Any, Any] | None],
    simulate: Simulate = _alike,
    deferred: bool = False,
    without: str = "",
) -> Made:
    """The inverter's inputs, of the spec that `spec` gives of the PDK, its
    cell without the pins of the net `without`, if any."""

    def case(name: str) -> Inputs:
        pdk = pdk_testing.load(name)
        cell, package = drawn_inverter()
        if without:
            cell = without_pins(cell, without)
        return _inputs(
            spec(pdk), cell, package, _INVERTER, simulate, pdk, deferred=deferred
        )

    return case


def _bare(spec_class: type[Spec[units_pb2.Length, Use]]) -> Made:
    """The inverter's inputs, of `spec_class`, on the PDK's descriptor
    without its limits, deferred where its spec declares nothing."""

    def case(name: str) -> Inputs:
        base = pdk_testing.load(name)
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(base.descriptor)
        bare.signoff.electromigration.limits.ClearField("columns")
        pdk = replace(base, descriptor=bare)
        cell, package = drawn_inverter()
        idle = spec_class is IdleSpec
        return _inputs(
            inverter_spec(cls=spec_class),
            cell,
            package,
            _INVERTER,
            _unsimulated if idle else _alike,
            pdk,
            deferred=idle,
        )

    return case


def _estimated(celsius: float, declined: bool = False) -> Made:
    """The inverter's inputs on the PDK's limits filled from Ledare's
    estimates, the column above its hottest declined where `declined`, at
    a use at `celsius` at the nominal supply alone."""

    def case(name: str) -> Inputs:
        pdk = pdk_testing.load(name)
        limits = limits_of(
            pdk,
            [estimated_column()],
            [estimated_plate()],
            declined=["estimated_column"] if declined else [],
        )
        cell, package = drawn_inverter()
        spec = inverter_spec(celsius=celsius, scales=(1.0,))
        return _inputs(spec, cell, package, _INVERTER, _alike, pdk, limits=limits)

    return case


def _no_lifetime(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    return BiasedSpec(
        inverter(units.um(2), pdk), pdk, units.um(2), requirements=Use(load=1)
    )


def chained(first: float, second: float, child: units_pb2.Length | None = None) -> Made:
    """The chain's inputs, `first` through X1's MOSFETs and `second`
    through X2's at every condition, its child the inverter at `child`,
    where given."""

    def case(name: str) -> Inputs:
        pdk = pdk_testing.load(name)
        p = units.um(2)
        drawn = drawn_chain(p, pdk)
        spec = BiasedSpec(
            chain(p, pdk), pdk, p, requirements=Use(lifetime=lifetime(scales=(1.0,)))
        )

        def simulate(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> dict[At, Measured]:
            return {
                At("midway", c.describe()): through_chain(first, second)
                for c in conditions
            }

        children = (
            [
                Child(
                    "inv",
                    _INVERTER,
                    f"{inverter.module}:{inverter.name}",
                    inverter,
                    "",
                    child,
                )
            ]
            if child is not None
            else []
        )
        return _inputs(
            spec,
            drawn.cell,
            drawn.schematic.package,
            _CHAIN,
            simulate,
            pdk,
            children=children,
        )

    return case


@schematic_script(parameters=units_pb2.Length)
def differential_pair(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """A differential pair, M1 on inp and M2 on inn, mirror images; `tail`
    an input too, but its own mirror image."""
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
    ports([inp("inp"), inp("inn"), out("outp"), out("outn"), inp("tail"), ground("vss")])
    nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("tail"), b = net("vss"), w = {width}, l = {length})
    nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("tail"), b = net("vss"), w = {width}, l = {length})
    intents([symmetric(part("M1"), part("M2"))])
    """


@schematic_script(parameters=units_pb2.Length)
def one_sided_pair(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """A pair that only mirrored pairs map, as a five-transistor OTA's,
    whose load's diode is on one side: inp and inn are mirror images, out
    has none."""
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
    ports([inp("inp"), inp("inn"), out("out"), inp("tail"), ground("vss")])
    nmos("M1", "core", d = net("x"), g = net("inp"), s = net("tail"), b = net("vss"), w = {width}, l = {length})
    nmos("M2", "core", d = net("out"), g = net("inn"), s = net("tail"), b = net("vss"), w = {width}, l = {length})
    pmos("M3", "core", d = net("x"), g = net("x"), s = net("tail"), b = net("tail"), w = {width}, l = {length})
    pmos("M4", "core", d = net("out"), g = net("x"), s = net("tail"), b = net("tail"), w = {width}, l = {length})
    intents([mirrored(part("M1"), part("M2")), mirrored(part("M3"), part("M4"))])
    """


@schematic_script(
    parameters=units_pb2.Length,
    children={"pair": differential_pair},
)
def placed_pair(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """A block of blocks: `differential_pair` on its axis, X1; two
    switches, mirror images, from its outputs to vss, their gates on clkp
    and clkn, as a clock's; two capacitors, mirror images, their bottom
    plates on plp and pln, as a capacitor DAC's; and a replica of the pair,
    mirror images whose drains are joined too, on inp and inn."""
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    mim = pdk.capacitor_class("mim").descriptor
    return f"""
    ports([
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        inp("tail"),
        inp("clkp"),
        inp("clkn"),
        inp("plp"),
        inp("pln"),
        ground("vss"),
    ])
    instance("X1", child("pair"), inp = net("inp"), inn = net("inn"), outp = net("outp"), outn = net("outn"), tail = net("tail"), vss = net("vss"))
    nmos("MS1", "core", d = net("outn"), g = net("clkp"), s = net("vss"), b = net("vss"), w = {width}, l = {length})
    nmos("MS2", "core", d = net("outp"), g = net("clkn"), s = net("vss"), b = net("vss"), w = {width}, l = {length})
    capacitor("CP", "mim", a = net("outp"), b = net("plp"), w = {mim.min_width_nm}, l = {mim.min_length_nm})
    capacitor("CN", "mim", a = net("outn"), b = net("pln"), w = {mim.min_width_nm}, l = {mim.min_length_nm})
    nmos("M6", "core", d = net("tail"), g = net("inp"), s = net("ref"), b = net("vss"), w = {width}, l = {length})
    nmos("M7", "core", d = net("tail"), g = net("inn"), s = net("ref"), b = net("vss"), w = {width}, l = {length})
    intents([symmetric(part("MS1"), part("MS2")), symmetric(part("CP"), part("CN")), symmetric(part("M6"), part("M7"))])
    """


# The pair's specs, of data (ledare/signoff/fixture_specs, on pair.bench),
# whose states and activities the check reads and whose currents the cases
# give, none simulated: each input of the pair held above the other in a DC
# state (`_Steered`); both in turn, in one activity (`_Slewing`); inp above
# inn, and nothing the other way (`_OneWay`); a mark on a port that no pair
# maps to another input (`_Wrong`); and no input held apart, and why
# (`_Balanced`).
_Steered = fixture_specs.spec_class("pair_steered")
_Slewing = fixture_specs.spec_class("pair_slewing")
_OneWay = fixture_specs.spec_class("pair_one_way")
_Wrong = fixture_specs.spec_class("pair_wrong")
_Balanced = fixture_specs.spec_class("pair_balanced")


def _split(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> dict[At, Measured]:
    """At each condition, each state's currents through M1's and M2's
    drains: half each balanced, and all through the MOSFET on the input
    held high."""
    return {
        At(state, condition.describe()): {
            "M1": {"d": first, "g": 0.0, "s": -first, "b": 0.0},
            "M2": {"d": second, "g": 0.0, "s": -second, "b": 0.0},
        }
        for condition in conditions
        for state, first, second in (
            ("balanced", 5e-5, 5e-5),
            ("high_inp", 1e-4, 0.0),
            ("high_inn", 0.0, 1e-4),
        )
    }


def _pair_steered(name: str) -> Inputs:
    """The pair's row, placed unrouted, of `_Steered`."""
    pdk = pdk_testing.load(name)
    block = differential_pair(units.um(2), pdk)
    placed = placed_rows.rows(
        block,
        "pair.stk",
        pdk,
        text=placed_rows.frame_of(
            'nmos := row("M1 M2", sd = "down")', 'ground := rail(net("vss"))'
        ),
    )
    placed.cell.freeze()
    spec = _Steered(
        block, pdk, units.um(2), requirements=Use(lifetime=lifetime(125, (1.0,)))
    )
    return _inputs(spec, placed.cell, block.package, _PAIR, _split, pdk)


def _pair_idle(name: str) -> Inputs:
    """An empty cell of the pair, of `IdleSpec`, deferred."""
    pdk = pdk_testing.load(name)
    block = differential_pair(units.um(2), pdk)
    spec = IdleSpec(block, pdk, units.um(2), requirements=Use(lifetime=lifetime()))
    return _inputs(
        spec, Cell(block.name), block.package, _PAIR, _unsimulated, pdk, deferred=True
    )


def _declared(spec_class: type[Spec[Any, Any]]) -> fixture_files.Case:
    """What `spec_class` declares and refuses, as the check's readings give
    it, its steered states among them, of the pair's circuit, without the
    conditions of its use and its pool's part."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        readings = PoolReadings(
            spec=True,
            declared=pool_readings.declared_part(spec_class, steering=True),
            kind=_CHECK,
        )
        package = differential_pair(units.um(2), pdk).package
        return PoolFixture(package, pdk, readings, target=_PAIR)

    return case


def _circuit(
    make: Callable[[units_pb2.Length, pdk_lib.Pdk], Block],
) -> fixture_files.Case:
    """The circuit alone of `make`'s block, 2 um wide."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        return Fixture(None, make(units.um(2), pdk).package, pdk)

    return case


def _capacitors(name: str) -> Fixture:
    """inverters.py's two capacitors on one bottom plate, drawn."""
    cell, package = drawn_capacitors()
    return Fixture(cell.library(name), package, pdk_testing.load(name))


def _placed(cell: Cell, package: circuit_pb2.Package) -> None:
    """Gives `cell` its instances' ports, on its nets, and finishes it."""
    nets = Nets(cell, package)
    for instance in cell.instances:
        for pin in instance.pins():
            cell.pin(nets.net(instance.name, pin.net), pin.layer, pin.rect)
    cell.freeze()


def _oriented(rotation: int, mirror: bool) -> fixture_files.Case:
    """The chain's two stages, each the inverter's cell drawn alone, the
    second turned by `rotation` and mirrored where `mirror`, level with the
    first, whose edges cross its own along x."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        p = units.um(2)
        leaf = inverter_layout.draw(p, pdk).cell
        block = chain(p, pdk)
        parent = Cell(block.name)
        parent.place("X1", leaf)
        x2 = parent.place("X2", leaf).orient(rotation, mirror)
        x2.move(60000 - x2.bbox.x0, 0)
        _placed(parent, block.package)
        return Fixture(parent.library(name), block.package, pdk)

    return case


chains = schematic_script(
    "chains",
    """
    ports([inp("a"), out("y"), supply("vdd"), supply("vdd2"), ground("vss")])
    instance("X1", child("chain"), a = net("a"), y = net("m"), vdd = net("vdd"), vss = net("vss"))
    instance("X2", child("chain"), a = net("m"), y = net("y"), vdd = net("vdd2"), vss = net("vss"))
    """,
    parameters=units_pb2.Length,
    children={"chain": chain},
    module=__name__,
)


def _chains(name: str) -> Fixture:
    """`chains`, each the chain's cell, the second turned and mirrored."""
    pdk = pdk_testing.load(name)
    p = units.um(2)
    inner = drawn_chain(p, pdk).cell
    block = chains(p, pdk)
    parent = Cell(block.name)
    parent.place("X1", inner)
    x2 = parent.place("X2", inner).orient(180, True)
    x2.move(80000 - x2.bbox.x0, 0)
    _placed(parent, block.package)
    return Fixture(parent.library(name), block.package, pdk)


def _drawn_inverter(name: str) -> Fixture:
    """The inverter drawn on the PDK, 2 um wide."""
    pdk = pdk_testing.load(name)
    drawn = inverter_layout.draw(units.um(2), pdk)
    return Fixture(drawn.cell.library(name), drawn.schematic.package, pdk)


capacitor = schematic_script(
    "capacitor",
    """
    ports([inout("a"), inout("b")])
    capacitor("C1", "mim", a = net("a"), b = net("b"), w = 10000, l = 10000, multiplier = 2)
    """,
    module=__name__,
)


def _plates(name: str) -> Fixture:
    """`capacitor` as the passives' drawing draws it, a pin over each
    terminal."""
    pdk = pdk_testing.load(name)
    block = capacitor(NoParameters(), pdk)
    (device,) = block.module.netlist.devices
    drawing = passives.capacitor(Tech(pdk), "C1", device.pdk_capacitor)
    cell = Cell(block.name)
    for shape in drawing.shapes:
        cell.add(shape.layer, shape.rect, shape.net)
    for terminal in drawing.terminals:
        cell.pin(terminal.shape.net, terminal.shape.layer, terminal.shape.rect)
    return Fixture(cell.library(name), block.package, pdk)


resistor = schematic_script(
    "resistor",
    """
    ports([inout("a"), inout("b")])
    resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("b"), l = 5000, multiplier = 2)
    """,
    module=__name__,
)


def _resistor(name: str) -> Fixture:
    """`resistor` as the passives' drawing draws it, a pin on m1 over each
    end's pad."""
    pdk = pdk_testing.load(name)
    block = resistor(NoParameters(), pdk)
    (device,) = block.module.netlist.devices
    drawing = passives.resistors(
        Tech(pdk), [("R1", device.pdk_resistor)], (), tap="down"
    )
    cell = Cell(block.name)
    for shape in drawing.shapes:
        cell.add(shape.layer, shape.rect, shape.net)
    for terminal in drawing.terminals:
        if terminal.name in ("a", "b"):
            cell.pin(terminal.shape.net, "m1", terminal.shape.rect)
    return Fixture(cell.library(name), block.package, pdk)


# The cells of entering_test.py's cases, drawn as it drew them in process
# until the network's third tests-move MR moved its cases to the crate's
# (entering_cases_tests.rs): a poly resistor whose body is on vss, a parent
# of a resistor and a capacitor, a placed finger beside its parent's own
# diffusion, a placed diode, and complementary protection diodes.


@schematic_script(parameters=units_pb2.Length)
def body_resistor(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    del pdk
    return f"""
    ports([inout("a"), inout("b"), ground("vss")])
    resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("vss"), l = {units.length_nm(p)}, multiplier = 2)
    """


passives_parent = schematic_script(
    "passives_parent",
    """
    ports([inout("n"), inout("t"), ground("vss")])
    instance("X1", child("resistor"), a = net("n"), b = net("n"), vss = net("vss"))
    instance("X2", child("capacitor"), a = net("t"), b = net("vss"))
    """,
    children={
        "resistor": lambda _p, pdk: body_resistor(units.um(5), pdk),
        "capacitor": capacitor,
    },
    module=__name__,
)

diode = schematic_script(
    "diode",
    """
    ports([inout("g"), ground("vss")])
    diode("D1", "ndiode", a = net("vss"), c = net("g"), w = 2000, l = 1000)
    """,
    module=__name__,
)

protection = schematic_script(
    "protection",
    """
    ports([inout("g"), inout("vdd1"), inout("vdd2"), ground("vss")])
    diode("D1", "ndiode", a = net("vss"), c = net("g"), w = 2000, l = 1000)
    diode("D2", "pdiode", a = net("g"), c = net("vdd1"), w = 2000, l = 1000)
    diode("D3", "pdiode", a = net("g"), c = net("vdd2"), w = 2000, l = 1000)
    """,
    module=__name__,
)

diode_parent = schematic_script(
    "diode_parent",
    """
    ports([inout("g"), ground("vss")])
    instance("X1", child("diode"), g = net("g"), vss = net("vss"))
    """,
    children={"diode": diode},
    module=__name__,
)


def _finished(name: str, shapes: Sequence[Any]) -> Cell:
    """A finished cell of `shapes`."""
    cell = Cell(name)
    for shape in shapes:
        cell.add(shape.layer, shape.rect, shape.net)
    cell.freeze()
    return cell


def _body_resistor(name: str) -> Fixture:
    """`body_resistor`, 5 um long, as the passives' drawing draws it."""
    pdk = pdk_testing.load(name)
    block = body_resistor(units.um(5), pdk)
    (device,) = block.module.netlist.devices
    drawing = passives.resistors(
        Tech(pdk), [("R1", device.pdk_resistor)], (), tap="down"
    )
    return Fixture(
        _finished(block.name, drawing.shapes).library(name), block.package, pdk
    )


def _passives_parent(name: str) -> Fixture:
    """`passives_parent`, each child as the passives' drawing draws it, the
    capacitor 40 um to the right."""
    pdk = pdk_testing.load(name)
    tech = Tech(pdk)
    block = passives_parent(NoParameters(), pdk)
    child_r, child_c = block.blocks["X1"], block.blocks["X2"]
    (r,) = child_r.module.netlist.devices
    (c,) = child_c.module.netlist.devices
    parent = Cell(block.name)
    resistors = passives.resistors(tech, [("R1", r.pdk_resistor)], (), tap="down")
    parent.place("X1", _finished(child_r.name, resistors.shapes))
    plates = passives.capacitor(tech, "C1", c.pdk_capacitor)
    parent.place("X2", _finished(child_c.name, plates.shapes)).move(40000, 0)
    parent.freeze()
    return Fixture(parent.library(name), block.package, pdk)


def _placed_finger(name: str) -> Fixture:
    """A placed NMOS finger, its cell drawn by hand, in a parent that draws
    diffusion of the finger's source's net beside its channel's left edge,
    above the child's own source diffusion and apart from it."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    inner = Netlist()
    inner.add("MA", core.nmos(w=400, l=500), d="y", g="a", s="vss", b="vss")
    child = inner.build("one", [inout(net) for net in inner.nets])
    outer = Netlist()
    outer.add("X1", child, a="a", y="y", vss="vss")
    block = outer.build("two", [inout(net) for net in outer.nets])
    drawn = Cell(child.name)
    drawn.add("diff", Rect(0, 0, 600, 150), "vss")
    drawn.add("diff", Rect(600, 0, 1100, 400))
    drawn.add("diff", Rect(1100, 0, 1700, 400), "y")
    drawn.add("poly", Rect(600, -300, 1100, 700), "a")
    drawn.freeze()
    cell = Cell(block.name)
    cell.add("diff", Rect(0, 250, 600, 400), "vss")
    cell.place("X1", drawn)
    cell.freeze()
    return Fixture(cell.library(name), block.package, pdk)


def _diode_parent(name: str) -> Fixture:
    """`diode_parent`, its diode as the passives' drawing draws it."""
    pdk = pdk_testing.load(name)
    block = diode_parent(NoParameters(), pdk)
    child = block.blocks["X1"]
    (d,) = child.module.netlist.devices
    drawing = passives.diode(Tech(pdk), "D1", d.pdk_diode)
    parent = Cell(block.name)
    parent.place("X1", _finished(child.name, drawing.shapes))
    parent.freeze()
    return Fixture(parent.library(name), block.package, pdk)


def _protection(name: str) -> Fixture:
    """`protection`, each diode as the passives' drawing draws it, left to
    right, 5 um apart, their lower edges level."""
    pdk = pdk_testing.load(name)
    tech = Tech(pdk)
    block = protection(NoParameters(), pdk)
    devices = {d.name: d for d in block.module.netlist.devices}
    cell = Cell(block.name)
    x = 0
    for device in ("D1", "D2", "D3"):
        drawing = passives.diode(tech, device, devices[device].pdk_diode)
        box = Rect.bounding(shape.rect for shape in drawing.shapes)
        for shape in drawing.shapes:
            cell.add(shape.layer, shape.rect.moved(x - box.x0, 0), shape.net)
        x += box.width + 5000
    cell.freeze()
    return Fixture(cell.library(name), block.package, pdk)


def _flared_nfet(name: str) -> Fixture:
    """Finished narrow 220 nm flared NMOS cell on gf180mcuD: 2-finger ordinary
    M1 (`d1`, `g1`, `vss`) and 2-finger butted M2 (`d2`, `g2`, `vss`), so EM
    merges touching/overlapping flared diff (and butted tap) rectangles into
    one connected region per diffusion island carrying current from both necks."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    length = core.min_length_nm
    netlist = Netlist()
    two = core.nmos(w=220 * 2, l=length, fingers=2)
    netlist.add("M1", two, d="d1", g="g1", s="vss", b="vss")
    netlist.add("M2", two, d="d2", g="g2", s="vss", b="vss")
    block = netlist.build(
        "flared_nfet",
        [inout("d1"), inout("g1"), inout("d2"), inout("g2"), ground("vss")],
    )
    drawing = finish_placed.rows(
        block,
        "flared_nfet.stk",
        pdk,
        finish_placed.frame_of(
            'r1 := row("M1", sd = "down")',
            'rail1 := rail(net("vss"))',
            'r2 := row("M2", sd = "down", butted = True)',
            'rail2 := rail(net("vss"))',
        ),
    )
    tech = Tech(pdk)
    width = tech.width("m1")
    rail1 = drawing.pins["rail1.rail"].rect
    rail2 = drawing.pins["rail2.rail"].rect
    drawn: list[Shape] = []
    for key, shape in drawing.pins.items():
        if key.startswith(("rail1.", "rail2.")):
            continue
        row_name, net = key.split(".")[0], key.split(".")[1]
        if net == "vss":
            rail_rect = rail1 if row_name == "r1" else rail2
            drawn += finish_placed.wire(
                tech,
                "vss",
                "m1",
                (shape.rect.cx, shape.rect.y1 - width // 2),
                (shape.rect.cx, rail_rect.cy),
            )
        else:
            drawing.pin(net, "m1", shape.rect)
    x_join = max(s.rect.x1 for s in drawing.shapes) + 1000
    for r in (rail1, rail2):
        drawn += finish_placed.wire(
            tech, "vss", "m1", (r.x1 - width // 2, r.cy), (x_join, r.cy)
        )
    drawn += finish_placed.wire(
        tech, "vss", "m1", (x_join, rail1.cy), (x_join, rail2.cy)
    )
    drawing.pin("vss", "m1", rail2)
    drawing.add_shapes(drawn)
    cell = drawing.finish()
    return Fixture(cell.library(name), block.package, pdk)


def _diode(name: str) -> Fixture:
    """`diode`'s circuit alone, which the crate's test draws no cell of."""
    pdk = pdk_testing.load(name)
    return Fixture(None, diode(NoParameters(), pdk).package, pdk)


# The cases whose reports the program writes, by their inputs, which
# check_test.py measures in process too.
REPORTED: Mapping[str, Made] = {
    "inverter": _inverter(lambda pdk: inverter_spec(pdk=pdk)),
    "inverter_over": _inverter(lambda pdk: inverter_spec(pdk=pdk), _over),
    "logic": _inverter(lambda pdk: inverter_spec(cls=LogicSpec, pdk=pdk)),
    "idle": _inverter(
        lambda pdk: inverter_spec(cls=IdleSpec, pdk=pdk), _unsimulated, deferred=True
    ),
    "no_spec": _inverter(lambda pdk: None, _unsimulated, deferred=True),
    "bare": _bare(BiasedSpec),
    "bare_idle": _bare(IdleSpec),
    "estimated": _estimated(150),
    "estimated_covered": _estimated(125),
    "declined": _estimated(150, declined=True),
    "no_way_out": _inverter(lambda pdk: inverter_spec(pdk=pdk), without="vdd"),
    "hot": _inverter(lambda pdk: inverter_spec(celsius=130, pdk=pdk)),
    "no_lifetime": _inverter(_no_lifetime),
    "corners": _inverter(
        lambda pdk: inverter_spec(celsius=85, pdk=pdk, scales=(0.8, 1.2)), by_corner
    ),
    "chain": chained(0.05 * _MA, 0.1 * _MA),
    "chain_over": chained(20 * _MA, 20 * _MA),
    "chain_over_stage": chained(20 * _MA, 20 * _MA, units.um(2)),
    "pair_steered": _pair_steered,
    "pair_idle": _pair_idle,
}

CASES: Mapping[str, fixture_files.Case] = {
    **{case: _written(made) for case, made in REPORTED.items()},
    "steered": _declared(_Steered),
    "slewing": _declared(_Slewing),
    "one_way": _declared(_OneWay),
    "wrong": _declared(_Wrong),
    "balanced": _declared(_Balanced),
    "biased": _declared(BiasedSpec),
    "one_sided": _circuit(one_sided_pair),
    "placed_pair": _circuit(placed_pair),
    "capacitors": _capacitors,
    "chains": _chains,
    "drawn_inverter": _drawn_inverter,
    "plates": _plates,
    "resistor": _resistor,
    "body_resistor": _body_resistor,
    "passives_parent": _passives_parent,
    "placed_finger": _placed_finger,
    "diode_parent": _diode_parent,
    "flared_nfet": _flared_nfet,
    "protection": _protection,
    "diode": _diode,
    **{
        f"oriented_{rotation}{'_mirrored' if mirror else ''}": _oriented(
            rotation, mirror
        )
        for rotation in (0, 90, 180, 270)
        for mirror in (False, True)
    },
}


def _config(fixture: PoolFixture) -> Sequence[bytes]:
    """The check's configuration of the fixture's block (`_fixture`)."""
    assert fixture.answers is not None
    return (fixture.answers.SerializeToString(),)


# The check's program, which reads the layout's cells, and the tool's
# configuration of the block, which holds the limits, in place of the pool's
# programs' answers.
PROGRAMS: Mapping[str, Program] = {
    _CHECK: Program(
        check.PROGRAM,
        signoff=False,
        cells=True,
        configs=_config,
        report=electromigration_report_pb2.ElectromigrationReport,
        pool_answers=False,
    ),
}


if __name__ == "__main__":
    fixture_files.main(CASES, PROGRAMS)
