# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The diode bias check's fixtures (fixture_files.py,
proposals/done/layout_in_rust.md, step 16j): the readings of Ledare's own blocks
of diodes, an inverter whose input two diodes protect and a chain of two
(`protected_inverter`, `protected_chain`), an input of diodes alone and an
NMOS that a P+ diode protects (`protected_input`, `protected_nmos`), at
voltages made up for them or simulated in process, as diode_bias_test.py
measured them before the check's Python was deleted, of which the check's
program (diode_bias_report.rs), and of two of them the voltage check's
(voltages_report.rs), write their reports, as their actions run them; which
diode_bias_test.py reads, with its test's verdict, and the golden test.
Each is read by the target "//t:protected", on gf180mcuD but where named,
by the PDK's sign-off file and answers file of the voltage check's figures,
but where named.

The protected inverter's, of a spec of a DC state, its input at half the
supply, and an activity, its input cycling (`BothSpec`), but where named:

- `reverse`: within the supplies at the DC state and over the period;
- `dc_state` (sky130A): of the DC state alone, at 90 °C;
- `below`: its input 0.5 V below ground at the DC state;
- `kicked`: its input kicked 0.4 V above the supply half-way into the
  period;
- `dc_only`: of the DC state alone, within the supplies;
- `chain`: the chain's, its middle node 0.4 V above the supply at the DC
  state;
- `idle`: of a spec that declares nothing, its readings without their
  pool's part, which the program is told it isn't given, so that it is
  written only where the check reads none of it (fixture_files.py's
  `pool_report`);
- `no_diode`: the electromigration check's inverter, of no diode, its
  readings without their pool's part;
- `nmos`, `input`: the NMOS's and the input's at the DC state, which the
  voltage check's program reports too;
- `unjoined`: by a descriptor whose P+ diode's class names no junction;
- `unanswered`: by a sign-off file that answers the hazard unchecked;
- `simulated_dc`, `simulated_cycling`: of the DC state and of the activity
  alone, simulated in the generator's process at the pool's first
  condition;
- `action`: of the DC state at the nominal supply, simulated in process, as
  a sweep reads it (`pool_readings.in_process`).

It holds no judging code (fixture_files.py): the inverter's specs are the
electromigration check's inverters.py's, apart from its testing.py, which
holds that check's verdict.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from typing import Any

import numpy as np

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.layout import names
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block
from ledare.signoff import fixture_files, pool_readings, recordings
from ledare.signoff.diode_bias import diode_bias_program
from ledare.signoff.diode_bias.protected import (
    protected_chain,
    protected_input,
    protected_inverter,
    protected_nmos,
)
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.inverters import (
    BiasedSpec,
    LogicSpec,
    inverter_spec,
    lifetime,
    midway_bench,
    toggling,
)
from ledare.signoff.electromigration.simulation import conditions_of, simulated_voltages
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.fixture_files import PoolFixture, Program
from ledare.signoff.readings import VoltageReadings, VoltageWaveforms
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import voltages_program
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition
from ledare.spec.spec import Activity, Spec

# The check that the readings are of, which the voltage check's program
# reads alike.
_CHECK = "diode_bias"

# The target that the programs are given, which the verdict's words name.
TARGET = "//t:protected"


class BothSpec(Spec[units_pb2.Length, Use]):
    """The protected inverter's spec, which declares a DC state, its input
    at half the supply, and an activity, its input cycling."""

    @spec_lib.operating_point(typical=True)
    def midway(self, condition: Condition) -> Block:
        return midway_bench(self.dut, condition)

    @spec_lib.activity
    def cycling(self, condition: Condition) -> Activity:
        return toggling(self.dut, condition)


class IdleSpec(
    Spec[units_pb2.Length, Use], no_operating_point="idle", no_activity="idle"
):
    """A spec that declares no DC state and no activity."""


def _spec(
    pdk: Pdk,
    generator: Callable[..., Block] = protected_inverter,
    cls: type[Spec[units_pb2.Length, Use]] = BothSpec,
    celsius: float = 125,
) -> Spec[units_pb2.Length, Use]:
    """The spec of `generator`'s block, 2 um wide, at a use's lifetime at
    `celsius`, as the electromigration tests' inverter's (`inverter_spec`)."""
    p = units.um(2)
    return cls(generator(p, pdk), pdk, p, requirements=Use(lifetime=lifetime(celsius)))


def _terminal_nets(dut: Block) -> dict[str, dict[str, str]]:
    """Each device of `dut`, by its name in its flat netlist, with each of
    its terminals' nets by the name of `dut`'s own net that carries it, as
    operating_point.py's `flat_devices` walks them: the blocks here place
    blocks whose nets are their ports alone."""
    modules = {module.name: module for module in dut.package.modules}
    found: dict[str, dict[str, str]] = {}

    def walk(module: circuit_pb2.Module, prefix: str, outer: Mapping[str, str]) -> None:
        for device in module.netlist.devices:
            found[prefix + device.name] = {
                terminal: outer.get(net, net)
                for terminal, net in circuit_devices.terminals(device)
            }
        for inner in module.netlist.instances:
            walk(
                modules[inner.module],
                prefix + names.inside(inner.name, ""),
                {c.port: outer.get(c.net, c.net) for c in inner.connections},
            )

    walk(modules[dut.package.top], "", {})
    return found


# Each net's voltage at a time, by its name in the block's terms: of a DC
# state, a value; over a period, a series.
Nets = Callable[[Condition], Mapping[str, Any]]

Read = Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings]


def _readings(dc: Nets | None = None, period: Nets | None = None) -> Read:
    """A reader of the pool that gives each device's terminals, at every
    condition, the voltages of their nets that `dc` gives at the DC state
    midway and that `period` gives over the activity cycling's period, at
    three times 0.5 ns apart."""

    def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
        placed = _terminal_nets(spec.dut)

        def terminals(nets: Mapping[str, Any]) -> dict[str, dict[str, Any]]:
            return {
                flat: {t: nets[net] for t, net in device.items()}
                for flat, device in placed.items()
            }

        states = {
            At("midway", c.describe()): terminals(dc(c))
            for c in conditions
            if dc is not None
        }
        times = np.array([1e-9, 1.5e-9, 2e-9])
        periods = {
            At("cycling", c.describe()): VoltageWaveforms(times, terminals(period(c)))
            for c in conditions
            if period is not None
        }
        return VoltageReadings(states, periods)

    return read


def _midway(c: Condition) -> dict[str, float]:
    """The input at half the supply, the output low."""
    return {"a": c.vdd / 2, "mid": c.vdd / 2, "y": 0.0, "vdd": c.vdd, "vss": 0.0}


def _below(c: Condition) -> dict[str, float]:
    """The input 0.5 V below ground."""
    return {**_midway(c), "a": -0.5}


def _mid_kicked(c: Condition) -> dict[str, float]:
    """The chain's middle node 0.4 V above the supply."""
    return {**_midway(c), "mid": c.vdd + 0.4}


def _swinging(kick: float = 0.0) -> Nets:
    """The input from the rail at 0 V to the supply, `kick` above it in
    the middle of the period."""

    def nets(c: Condition) -> dict[str, Any]:
        rail = np.full(3, c.vdd)
        swing = np.array([0.0, c.vdd + kick, c.vdd])
        return {
            "a": swing,
            "mid": swing,
            "y": rail - swing,
            "vdd": rail,
            "vss": 0 * rail,
        }

    return nets


def _first_simulated(spec: Spec[Any, Any], _: Sequence[Condition]) -> VoltageReadings:
    """The spec's DC states and activities simulated at the pool's first
    condition, as its benches simulate them."""
    conditions = conditions_of(spec, Tech(spec.pdk), TARGET)[:1]
    return simulated_voltages(spec, conditions)


def _whole(spec: Spec[Any, Any], read: Read) -> PoolReadings:
    found = pool_readings.of_spec(spec, TARGET, spec.pdk.name, _CHECK, voltages=read)
    return found.complete()


def _readings_of(
    read: Read, spec: Callable[[Pdk], Spec[Any, Any]] = _spec
) -> Callable[[str], PoolReadings]:
    """The readings of `spec`'s block on a PDK, by its name, what `read`
    gives, whole."""
    return lambda name: _whole(spec(pdk_lib.load(name)), read)


def _measured(
    read: Read,
    spec: Callable[[Pdk], Spec[Any, Any]] = _spec,
    descriptor: Callable[[pdk_pb2.Pdk], None] | None = None,
    answer: signoff_pb2.DiodeBias | None = None,
    recorded: str = "",
) -> fixture_files.Case:
    """The block of `spec`'s, its readings what `read` gives, or the case
    `recorded`'s recording of them where `read` simulates
    (recordings.py), by the PDK's
    descriptor, as `descriptor` changes it where given, and its sign-off
    file, its answer to the hazard `answer` where given."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_lib.load(name)
        made = spec(pdk)
        if recorded:
            readings = recordings.read(PACKAGE, recorded, pdk.name, PoolReadings)
        else:
            readings = _whole(made, read)
        if descriptor is not None:
            changed = pdk_pb2.Pdk()
            changed.CopyFrom(pdk.descriptor)
            descriptor(changed)
            pdk = pdk_lib.Pdk(changed)
        signoff = None
        if answer is not None:
            signoff = signoff_pb2.Signoff()
            signoff.CopyFrom(signoff_lib.file_of(pdk))
            signoff.diode_bias.CopyFrom(answer)
        return PoolFixture(made.dut.package, pdk, readings, signoff, target=TARGET)

    return case


def _unread(spec: Callable[[Pdk], Spec[Any, Any]]) -> fixture_files.Case:
    """`spec`'s block, its readings without their pool's part."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_lib.load(name)
        made = spec(pdk)
        readings = pool_readings.base(made, TARGET, pdk.name, _CHECK)
        return PoolFixture(
            made.dut.package, pdk, readings, deferred=True, target=TARGET
        )

    return case


def _unjoined(descriptor: pdk_pb2.Pdk) -> None:
    """The P+ diode's class naming no device class whose junction it is."""
    next(c for c in descriptor.diode_classes if c.name == "pdiode").ClearField(
        "junction_class"
    )


def _action_spec(pdk: Pdk) -> Spec[Any, Any]:
    """The protected inverter's spec of a use at the nominal supply."""
    plain = _spec(pdk, cls=BiasedSpec)
    spec = BiasedSpec(
        plain.dut,
        pdk,
        plain.parameters,
        requirements=Use(lifetime=lifetime(125, scales=(1.0,))),
    )
    return spec


def _action_readings(name: str) -> PoolReadings:
    """The protected inverter's DC state at the nominal supply, its
    readings simulated in process, as a sweep reads them."""
    spec = _action_spec(pdk_lib.load(name))
    return pool_readings.in_process(spec, TARGET, name, _CHECK, None).complete()


def _action(name: str) -> PoolFixture:
    """The protected inverter's DC state at the nominal supply, its
    readings those that `_action_readings` simulated, recorded."""
    pdk = pdk_lib.load(name)
    readings = recordings.read(PACKAGE, "action", name, PoolReadings)
    return PoolFixture(_action_spec(pdk).dut.package, pdk, readings, target=TARGET)


# The generator's package, whose testdata holds its recordings.
PACKAGE = "ledare/signoff/diode_bias"


def _biased(pdk: Pdk) -> Spec[Any, Any]:
    """The protected inverter's spec of a biased use."""
    return _spec(pdk, cls=BiasedSpec)


def _logic(pdk: Pdk) -> Spec[Any, Any]:
    """The protected inverter's spec of a cycling use."""
    return _spec(pdk, cls=LogicSpec)


CASES: Mapping[str, fixture_files.Case] = {
    "reverse": _measured(_readings(_midway, _swinging())),
    "dc_state": _measured(
        _readings(_midway), lambda pdk: _spec(pdk, cls=BiasedSpec, celsius=90)
    ),
    "below": _measured(_readings(_below, _swinging())),
    "kicked": _measured(_readings(_midway, _swinging(kick=0.4))),
    "dc_only": _measured(_readings(_midway), lambda pdk: _spec(pdk, cls=BiasedSpec)),
    "chain": _measured(
        _readings(_mid_kicked),
        lambda pdk: _spec(pdk, generator=protected_chain, cls=BiasedSpec),
    ),
    "idle": _unread(lambda pdk: _spec(pdk, cls=IdleSpec)),
    "no_diode": _unread(lambda pdk: inverter_spec(pdk=pdk)),
    "nmos": _measured(
        _readings(_midway),
        lambda pdk: _spec(pdk, generator=protected_nmos, cls=BiasedSpec),
    ),
    "input": _measured(
        _readings(_midway),
        lambda pdk: _spec(pdk, generator=protected_input, cls=BiasedSpec),
    ),
    "unjoined": _measured(_readings(_midway), descriptor=_unjoined),
    "unanswered": _measured(
        _readings(_midway),
        answer=signoff_pb2.DiodeBias(unchecked=pdk_pb2.Unchecked(reason="no rule")),
    ),
    "simulated_dc": _measured(_first_simulated, _biased, recorded="simulated_dc"),
    "simulated_cycling": _measured(
        _first_simulated, _logic, recorded="simulated_cycling"
    ),
    "action": _action,
}

# The cases whose readings the generator simulated in its process, which it
# reads as recorded (recordings.py): each simulation, and the PDKs that its
# fixture is written on.
SIMULATED: Mapping[str, recordings.Simulated] = {
    "simulated_dc": recordings.Simulated(
        _readings_of(_first_simulated, _biased), ("gf180mcuD",)
    ),
    "simulated_cycling": recordings.Simulated(
        _readings_of(_first_simulated, _logic), ("gf180mcuD",)
    ),
    "action": recordings.Simulated(_action_readings, ("gf180mcuD",)),
}

# The diode bias's program, which reads the PDK's sign-off file and the
# voltage check's answers file, whose figures hold a diode; and the voltage
# check's, of the same readings.
PROGRAMS: Mapping[str, Program] = {
    "diode_bias": Program(
        diode_bias_program.PROGRAM,
        signoff=True,
        answers="voltages",
        report=diode_bias_program.REPORT,
    ),
    "voltages": Program(
        voltages_program.PROGRAM,
        signoff=False,
        answers="voltages",
        report=voltages_program.REPORT,
    ),
}


if __name__ == "__main__":
    fixture_files.main(CASES, PROGRAMS)
