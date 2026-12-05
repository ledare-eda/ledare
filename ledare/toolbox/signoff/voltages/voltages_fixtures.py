# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The voltage check's fixtures (fixture_files.py,
proposals/done/layout_in_rust.md, step 16j): a circuit whose modules state
forward-biased junctions, and the readings of the electromigration check's
inverter, at voltages made up for it or simulated in process, and of other
blocks, as voltages_test.py measured them before the check's Python was
deleted, by answers of the voltage check's figures made for each case, of
which the check's program (voltages_report.rs) writes its reports, as its
action runs it; which voltages_test.py, voltages_fixtures_test.rs and the
golden test read. Each is on gf180mcuD but where named, and read by the
target "//t:inverter" but where named.

Of a circuit alone, whose statements the Rust test finds:

- `stating`: a block of M1, an NMOS from a to vss, its drain stated
  forward-biased, and X1, a placed block of M3, its source stated
  forward-biased in its own module.

Of the program's reports, each by the descriptor's figures alone, unfilled
(`_unfilled`), but where named:

- `kinds` (sky130A): a device of each kind that the check holds, a MOSFET, a
  resistor, a capacitor and a diode, at a DC state of 0 V at one condition;
- `dc_state`: the inverter's input at half the supply at every condition,
  its output at a third of it (`_midway`);
- `dc_state` (sky130A): the same, at 90 °C;
- `at_cap`, on both PDKs: the same, of a use whose highest supply is the cap
  on a test's supplies exactly (`conditions.supply_cap`);
- `gate_body` (sky130A): the same, by answers filled from an estimate of the
  MOSFETs' |V_GB| made up for it;
- `estimates`: its output 0.4 V above vdd in one DC state and 0.2 V below
  ground in another, by answers filled from gf180mcuD's estimates of the
  voltage figures, as the check's program loads them;
- `activity`: of an activity alone, its output kicked 0.4 V above the rail;
- `bare`: a block of no device, read by "//t", its readings without their
  pool's part, which the program is told it isn't given, so that it is
  written only where the check reads none of it (fixture_files.py's
  `pool_report`);
- `classless`: by a descriptor that gives no voltage figures of the
  inverter's class, its readings without their pool's part;
- `lifeless`: of a use without a lifetime, its readings without their
  pool's part;
- `unanswered`, `unset`: by a descriptor that answers the hazard unchecked,
  and one that answers it not at all;
- `activity_simulated`, `simulated`: of the activity and of the DC state,
  simulated at the pool's first two conditions;
- `action`: of the DC state at the nominal supply, simulated as a block's
  pool is, by the PDK's answers file, filled from Ledare's estimates as the
  build writes it.

Each simulated by the pool rules that a block's pools are, on what the
package's generator writes of its spec (`POOLS`, pool_inputs.py), and read
as recorded (recordings.py).

It holds no judging code (fixture_files.py): the inverter's specs are the
electromigration check's inverters.py's, of data, apart from its
testing.py, which holds that check's verdict.
"""

from __future__ import annotations

import dataclasses
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.pdk import (
    check_estimates,
    estimate_part_pb2,
    pdk_pb2,
)
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.schematic.intents import ForwardBiased
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.signoff import fixture_files, pool_program, pool_readings, recordings
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.inverters import (
    BiasedSpec,
    LogicSpec,
    inverter_spec,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.fixture_files import Fixture, PoolFixture, Program
from ledare.signoff.pool_inputs import Pool
from ledare.signoff.readings import (
    VoltageReadings,
    VoltageWaveforms,
    condition_part,
    voltages_part,
)
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import voltages_config_pb2
from ledare.spec.conditions import SUPPLY_CLASS, Condition, supply_cap
from ledare.spec.spec import Spec
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.voltages import voltages_program

# The check that the readings are of.
_CHECK = "voltages"

# The target that the program is given.
TARGET = "//t:inverter"

Read = Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings]

Answers = voltages_config_pb2.VoltagesConfig


def _answers(
    own: pdk_pb2.Voltages, filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff]
) -> Answers:
    """`filled` as the check's config file keeps it, each fill's record
    made (pool_program.py's `recorded`)."""
    records, unmade = pool_program.recorded(filled.fills)
    assert not unmade, unmade
    return Answers(own=own, answers=filled.answers.voltages, fills=records)


def _unfilled(pdk: Pdk) -> Answers:
    """The descriptor's answers alone, none filled from Ledare's estimates,
    as voltages.py measured a block given none."""
    return _answers(
        pdk.descriptor.signoff.voltages,
        check_estimates.Filled(pdk.descriptor.signoff, ()),
    )


def _stating(name: str) -> Fixture:
    """A block of M1, an NMOS from a to vss, its drain stated forward-
    biased, and X1, a placed block of M3, an NMOS from c to vss, its source
    stated forward-biased in its own module."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm)
    child = Netlist()
    child.add("M3", nmos, d="c", g="g", s="vss", b="vss")
    child.add_intents(ForwardBiased("M3", "s", "the child's"))
    inner = child.build("stating_child", [inp("g"), out("c"), ground("vss")])
    parent = Netlist()
    parent.add("M1", nmos, d="a", g="g", s="vss", b="vss")
    parent.add("X1", inner, g="g", c="c", vss="vss")
    parent.add_intents(ForwardBiased("M1", "d", "the parent's"))
    block: Block = parent.build(
        "stating", [inp("g"), out("a"), out("c"), ground("vss")]
    )
    return Fixture(None, block.package, pdk)


# A device of each kind that the check holds.
_KINDS = (
    circuit_pb2.Device(
        name="M1",
        mosfet=circuit_pb2.Mosfet(
            d="d", g="g", s="s", b="b", device_class="core", polarity=circuit_pb2.NMOS
        ),
    ),
    circuit_pb2.Device(
        name="R1", pdk_resistor=circuit_pb2.PdkResistor(device_class="poly_high")
    ),
    circuit_pb2.Device(
        name="C1", pdk_capacitor=circuit_pb2.PdkCapacitor(device_class="mim")
    ),
    circuit_pb2.Device(
        name="D1", pdk_diode=circuit_pb2.PdkDiode(device_class="ndiode")
    ),
)


def _kinds(name: str) -> PoolFixture:
    """A device of each kind that the check holds, each terminal at 0 V at
    a DC state at one condition, at 90 °C and the nominal supply."""
    pdk = pdk_testing.load(name)
    package = circuit_pb2.Package(top="kinds")
    module = package.modules.add(name="kinds")
    for device in _KINDS:
        module.netlist.devices.add().CopyFrom(device)
    condition = Condition(pdk=pdk, temperature_c=90)
    readings = PoolReadings(spec=True, read=True, dut=package)
    readings.declared.states.add(name="held")
    readings.declared.no_activity = "the fixture's devices, held at DC"
    readings.use.temperature_c = 90
    readings.use.conditions.append(condition_part(condition))
    held = {
        device.name: {t: 0.0 for t, _ in circuit_devices.terminals(device)}
        for device in _KINDS
    }
    state = At("held", condition.describe())
    readings.voltages.extend(voltages_part(VoltageReadings({state: held}, {})))
    return PoolFixture(package, pdk, readings, target=TARGET, answers=_unfilled(pdk))


def _midway(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
    """The inverter's input at half the supply at every condition, its
    output at a third of it."""
    return VoltageReadings(
        {
            At("midway", c.describe()): {
                "MP": {"d": c.vdd / 3, "g": c.vdd / 2, "s": c.vdd, "b": c.vdd},
                "MN": {"d": c.vdd / 3, "g": c.vdd / 2, "s": 0.0, "b": 0.0},
            }
            for c in conditions
        },
        {},
    )


def _above_below(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> VoltageReadings:
    """The inverter's output 0.4 V above vdd, under the PMOS's n-well, in
    one DC state, and 0.2 V below ground, over the NMOS's substrate, in
    another: one junction past gf180mcuD's estimated 0.3 V, one within it."""
    return VoltageReadings(
        {
            At(state, c.describe()): {
                "MP": {"d": y, "g": c.vdd / 2, "s": c.vdd, "b": c.vdd},
                "MN": {"d": y, "g": c.vdd / 2, "s": 0.0, "b": 0.0},
            }
            for c in conditions
            for state, y in (("above", c.vdd + 0.4), ("below", -0.2))
        },
        {},
    )


def _kicked(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
    """The activity's every time, its output kicked 0.4 V above the rail
    half-way into the period."""
    times = np.array([1e-9, 1.5e-9, 2e-9])
    found: dict[At, VoltageWaveforms] = {}
    for c in conditions:
        low, rail = np.zeros(3), np.full(3, c.vdd)
        output = np.array([0.0, c.vdd + 0.4, c.vdd])
        found[At("cycling", c.describe())] = VoltageWaveforms(
            times,
            {
                "MP": {"d": output, "g": low, "s": rail, "b": rail},
                "MN": {"d": output, "g": low, "s": low, "b": low},
            },
        )
    return VoltageReadings({}, found)


def _gate_body(pdk: Pdk) -> Answers:
    """The descriptor's answers, their MOSFETs' |V_GB| filled from an
    estimate of 0.5 V made up for it."""
    part = estimate_part_pb2.EstimatePart(
        name="estimated_gate_body_voltage",
        phrase="gate-to-body voltage",
        firmness=estimate_part_pb2.ROUGH,
        basis=estimate_part_pb2.OTHER_PDK_RULE,
    )
    core = part.signoff.voltages.limits.mosfets.add(device_class="core")
    for polarity in (core.nmos, core.pmos):
        polarity.gate_body.at_most.CopyFrom(Quantity(value=0.5, unit="V"))
    return _answers(
        pdk.descriptor.signoff.voltages,
        check_estimates.filled(pdk.descriptor.signoff, [part]),
    )


def _estimated(pdk: Pdk) -> Answers:
    """The descriptor's answers filled from the PDK's estimates of the
    voltage figures, loaded from their libraries as the check's program
    loads them."""
    estimated = check_estimates.load(pdk, ("voltages",), estimate_part_pb2.EstimatePart)
    return _answers(
        pdk.descriptor.signoff.voltages,
        check_estimates.filled(pdk.descriptor.signoff, estimated),
    )


def _measured(
    read: Read | None,
    spec: Callable[[Pdk], Spec[Any, Any]] = lambda pdk: inverter_spec(pdk=pdk),
    answers: Callable[[Pdk], Answers] = _unfilled,
    descriptor: Callable[[pdk_pb2.Pdk], None] | None = None,
    recorded: str = "",
) -> fixture_files.Case:
    """The block of `spec`'s, its readings what `read` gives, or, without
    it, the case `recorded`'s recording of them, simulated
    (recordings.py), by the PDK's descriptor, as `descriptor` changes it
    where given, and `answers` of it."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        made = spec(pdk)
        if read is None:
            readings = recordings.read(PACKAGE, recorded, pdk.name, PoolReadings)
        else:
            readings = _readings_of(read, spec)(pdk.name)
        pdk = _changed(pdk, descriptor)
        return PoolFixture(
            made.dut.package, pdk, readings, target=TARGET, answers=answers(pdk)
        )

    return case


def _readings_of(
    read: Read, spec: Callable[[Pdk], Spec[Any, Any]]
) -> Callable[[str], PoolReadings]:
    """The readings of `spec`'s block on a PDK, by its name, what `read`
    gives, whole."""

    def readings(name: str) -> PoolReadings:
        pdk = pdk_testing.load(name)
        found = pool_readings.of_spec(spec(pdk), TARGET, name, _CHECK, voltages=read)
        return found.complete()

    return readings


def _changed(pdk: Pdk, descriptor: Callable[[pdk_pb2.Pdk], None] | None) -> Pdk:
    """`pdk`, its descriptor as `descriptor` changes it where given."""
    if descriptor is None:
        return pdk
    changed = pdk_pb2.Pdk()
    changed.CopyFrom(pdk.descriptor)
    descriptor(changed)
    return dataclasses.replace(pdk, descriptor=changed)


def _unread(
    spec: Callable[[Pdk], Spec[Any, Any]],
    package: Callable[[Spec[Any, Any]], circuit_pb2.Package] | None = None,
    descriptor: Callable[[pdk_pb2.Pdk], None] | None = None,
    target: str = TARGET,
) -> fixture_files.Case:
    """`spec`'s block, or the circuit that `package` gives, its readings
    without their pool's part, by the descriptor's answers alone, as
    `descriptor` changes them where given."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        made = spec(pdk)
        readings = pool_readings.base(made, target, pdk.name, _CHECK)
        circuit = made.dut.package if package is None else package(made)
        pdk = _changed(pdk, descriptor)
        return PoolFixture(
            circuit,
            pdk,
            readings,
            deferred=True,
            target=target,
            answers=_unfilled(pdk),
        )

    return case


def _bare(spec: Spec[Any, Any]) -> circuit_pb2.Package:
    """A block of no device."""
    return circuit_pb2.Package(
        top="t", modules=[circuit_pb2.Module(name="t", netlist={})]
    )


def _classless(descriptor: pdk_pb2.Pdk) -> None:
    """No voltage figures of the core class, the inverter's."""
    mosfets = descriptor.signoff.voltages.limits.mosfets
    kept = [m for m in mosfets if m.device_class != "core"]
    assert len(kept) < len(mosfets)
    del mosfets[:]
    mosfets.extend(kept)


def _unanswered(descriptor: pdk_pb2.Pdk) -> None:
    descriptor.signoff.voltages.unchecked.reason = "no figures"


def _unset(descriptor: pdk_pb2.Pdk) -> None:
    descriptor.signoff.voltages.Clear()


def _lifeless(pdk: Pdk) -> Spec[Any, Any]:
    """The inverter's spec of a use without a lifetime."""
    plain = inverter_spec(pdk=pdk)
    return BiasedSpec(plain.dut, pdk, plain.parameters, requirements=Use())


def _action_spec(pdk: Pdk) -> Spec[Any, Any]:
    """The inverter's spec of a use at the nominal supply, of the `action`
    case's fixture and of its simulation alike."""
    return inverter_spec(pdk=pdk, scales=(1.0,))


def _action(name: str) -> PoolFixture:
    """The inverter's DC state at the nominal supply, its readings
    simulated by its pools, recorded, by the PDK's answers file."""
    pdk = pdk_testing.load(name)
    readings = recordings.read(PACKAGE, "action", pdk.name, PoolReadings)
    return PoolFixture(_action_spec(pdk).dut.package, pdk, readings, target=TARGET)


def _plain(pdk: Pdk) -> Spec[Any, Any]:
    """The inverter's spec, of the `simulated` case's fixture and of its
    simulation alike."""
    return inverter_spec(pdk=pdk)


def _sky130(pdk: Pdk) -> Spec[Any, Any]:
    return inverter_spec(celsius=90, pdk=pdk)


def _at_cap(pdk: Pdk) -> Spec[Any, Any]:
    """The inverter's spec of a use at the cap on a test's supplies
    (`conditions.supply_cap`) exactly, at 90 °C on sky130A."""
    cap = supply_cap(pdk, SUPPLY_CLASS)
    assert cap is not None
    celsius = 90 if pdk.name == "sky130A" else 125
    return inverter_spec(celsius=celsius, pdk=pdk, scales=(cap.scale,))


def _logic(pdk: Pdk) -> Spec[Any, Any]:
    """The cycling inverter's spec."""
    return inverter_spec(cls=LogicSpec, pdk=pdk)


# The generator's package, whose testdata holds its recordings.
PACKAGE = "ledare/toolbox/signoff/voltages"

CASES: Mapping[str, fixture_files.Case] = {
    "stating": _stating,
    "kinds": _kinds,
    "dc_state": _measured(
        _midway, lambda pdk: _sky130(pdk) if pdk.name == "sky130A" else inverter_spec()
    ),
    "at_cap": _measured(_midway, _at_cap),
    "gate_body": _measured(_midway, _sky130, answers=_gate_body),
    "estimates": _measured(_above_below, answers=_estimated),
    "activity": _measured(_kicked, lambda pdk: inverter_spec(cls=LogicSpec, pdk=pdk)),
    "bare": _unread(lambda pdk: inverter_spec(pdk=pdk), package=_bare, target="//t"),
    "classless": _unread(lambda pdk: inverter_spec(pdk=pdk), descriptor=_classless),
    "lifeless": _unread(_lifeless),
    "unanswered": _measured(_midway, descriptor=_unanswered),
    "unset": _measured(_midway, descriptor=_unset),
    "activity_simulated": _measured(None, _logic, recorded="activity_simulated"),
    "simulated": _measured(None, _plain, recorded="simulated"),
    "action": _action,
}


# The cases whose readings their pools simulated, which the generator reads
# as recorded (recordings.py): each one's spec, of which the package's
# generator writes what its pools are planned of (pool_inputs.py), on the
# PDKs, at the conditions and by the target that the BUILD file's
# `signoff_fixture_recordings` names.
POOLS: Mapping[str, Pool] = {
    "activity_simulated": Pool(_logic),
    "simulated": Pool(_plain),
    "action": Pool(_action_spec),
}


def _config(fixture: PoolFixture) -> Sequence[bytes | Path]:
    """The voltage check's config file: the fixture's own, or the PDK's
    compiled `VoltagesConfig`."""
    if fixture.answers is not None:
        return (fixture.answers.SerializeToString(),)
    return (config_files.voltages(fixture.pdk.name),)


# The check's program, which reads the check's compiled `VoltagesConfig`.
PROGRAMS: Mapping[str, Program] = {
    "voltages": Program(
        voltages_program.PROGRAM,
        signoff=False,
        configs=_config,
        report=voltages_program.REPORT,
    ),
}


if __name__ == "__main__":
    fixture_files.main(CASES, PROGRAMS)
