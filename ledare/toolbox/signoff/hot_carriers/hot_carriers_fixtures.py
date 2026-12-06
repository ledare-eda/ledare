# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The hot carriers' fixtures (fixture_files.py, proposals/done/layout_in_rust.md,
step 16j): a circuit whose modules state aging-critical devices, and the
readings of the check's program (hot_carriers_report.rs), which reads the
electromigration check's pool and the check's own pool of channels
(`HotCarriersReadings`), as hot_carriers_test.py measured them in process
before the check's Python was deleted, by the PDK's tool configuration of
the check, filled from Ledare's estimates as the build writes it, or by one
made for a case, of which the program writes its reports, as its action
runs it; which hot_carriers_fixtures_test.rs and the golden test read. Each
is on gf180mcuD and read by the target "//t".

Of a circuit alone, whose stated devices the Rust test finds:

- `parent`: a child that states its M1, placed as X1 and X2 in a parent
  that states its own M3.

Of the program's reports, of the electromigration check's inverter
cycling (inverters.py's `LogicSpec`), 50 uA through each device's channel
at 3 V of V_DS, each in its own direction, at each condition (`_made_up`),
but where named:

- `made_up`: by the PDK's tool configuration;
- `stated`: the inverter, its NMOS stated aging-critical;
- `unanswered`: by answers of the hazard unchecked, of the reason "r",
  its readings without their pools' parts, which the program is told it
  isn't given, so that it is written only where the check reads none of
  them (fixture_files.py's `pool_report`);
- `bare`, `bare_unanswered`: a block of no MOSFET and no spec, its readings
  without their pools' parts, by the PDK's tool configuration and by a
  configuration of the hazard unchecked;
- `unfilled`: by the PDK's own answer, unfilled, which leaves each figure
  unchecked;
- `simulated`: the inverter at its nominal supply, its readings, the DC
  states' and the channels, simulated by the pool rules that a block's
  pools are, on what the package's generator writes of its spec (`POOLS`,
  pool_inputs.py), and read as recorded (recordings.py).

It holds no judging code (fixture_files.py): the inverter is inverters.py's,
apart from the electromigration check's testing.py, which holds that check's
verdict.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.pdk import check_estimates, pdk_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.intents import AgingCritical
from ledare.schematic.schematic import Netlist, ground, inp, out, supply
from ledare.signoff import fixture_files, pool_program, pool_readings, recordings
from ledare.signoff.channel_values import Channels
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.electromigration.inverters import LogicSpec, inverter_spec
from ledare.signoff.fixture_files import Fixture, PoolFixture, Program
from ledare.signoff.flat_devices import flat_devices
from ledare.signoff.hot_carriers import hot_carriers_config_pb2
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.pool_inputs import Pool
from ledare.signoff.readings import VoltageReadings
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.hot_carriers import hot_carriers_program

# The check that the readings are of.
_CHECK = "hot_carriers"

# The target that the program is given.
_TARGET = "//t"


def _parent(name: str) -> Fixture:
    """A child that states its M1 aging-critical, placed as X1 and X2 in a
    parent that states its own M3, as the schematic builds it."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    child = Netlist()
    for device in ("M1", "M2"):
        child.add(device, core.nmos(w=1000, l=280), d="y", g="a", s="vss", b="vss")
    child.add_intents(AgingCritical("M1"))
    made = child.build("child", [inp("a"), out("y"), ground("vss")])
    parent = Netlist()
    for instance in ("X1", "X2"):
        parent.add(instance, made, a="a", y="y", vss="vss")
    parent.add("M3", core.nmos(w=1000, l=280), d="y", g="a", s="vss", b="vss")
    parent.add_intents(AgingCritical("M3"))
    block = parent.build("parent", [inp("a"), out("y"), ground("vss")])
    return Fixture(None, block.package, pdk)


def _stated_spec(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    """The inverter of `inverter_spec`, its NMOS stated aging-critical."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add("MP", core.pmos(w=4000, l=280), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=2000, l=280), d="y", g="a", s="vss", b="vss")
    netlist.add_intents(AgingCritical("MN"))
    block = netlist.build(
        "stated_inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")]
    )
    plain = inverter_spec(cls=LogicSpec, pdk=pdk)
    return LogicSpec(block, pdk, units.um(2), requirements=plain.requirements)


def _made_up(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> Mapping[At, Channels]:
    """50 uA through each of the block's devices' channels at 3 V, its
    V_DS, each in its own direction, at each condition."""
    times = np.array([0.0, 1e-9])
    amperes = {}
    volts = {}
    for flat, _, device in flat_devices(spec.dut):
        sign = 1.0 if device.mosfet.polarity == circuit_pb2.NMOS else -1.0
        amperes[flat] = np.array([sign * 5e-5, 0.0])
        volts[flat] = {"d": np.array([sign * 3.0, 0.0]), "s": np.zeros(2)}
    ats = [At("cycling", condition.describe()) for condition in conditions]
    return {at: Channels(times, amperes, volts) for at in ats}


def _no_states(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> Mapping[At, Measured]:
    """No DC state's currents, as a spec of an activity alone gives."""
    return {}


def _no_voltages(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> VoltageReadings:
    return VoltageReadings({}, {})


def _whole(spec: Spec[Any, Any]) -> HotCarriersReadings:
    """`spec`'s readings, whole, its channels made up (`_made_up`), as the
    pool's readings action writes them."""
    found = pool_readings.of_spec(
        spec,
        _TARGET,
        spec.pdk.name,
        _CHECK,
        currents=_no_states,
        voltages=_no_voltages,
        channels=_made_up,
    )
    assert isinstance(found, ChannelReadings)
    return found.whole()


def _answers(
    filled: check_estimates.Filled[signoff_pb2.HazardAnswers],
) -> hot_carriers_config_pb2.HotCarriersConfig:
    """`filled` as the tool's configuration file keeps it, of its own answer
    unfilled, each fill's record made (hot_carriers_program.py's
    `_recorded`)."""
    records, unmade = pool_program.recorded(filled.fills)
    assert not unmade, unmade
    return hot_carriers_config_pb2.HotCarriersConfig(
        own=filled.answers.hot_carriers,
        answers=filled.answers.hot_carriers,
        fills=records,
    )


def _unchecked(pdk: pdk_lib.Pdk) -> hot_carriers_config_pb2.HotCarriersConfig:
    """The PDK's answers, the hazard answered unchecked of the reason "r",
    of no fills."""
    answers = signoff_lib.answers(pdk)
    answers.hot_carriers.CopyFrom(
        signoff_pb2.HotCarriers(unchecked=pdk_pb2.Unchecked(reason="r"))
    )
    return _answers(check_estimates.Filled(answers, ()))


def _inverter(stated: bool = False) -> fixture_files.Case:
    """The cycling inverter, its NMOS stated aging-critical where `stated`,
    its channels made up, by the PDK's answers file."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        spec = _stated_spec(pdk) if stated else inverter_spec(cls=LogicSpec, pdk=pdk)
        return PoolFixture(spec.dut.package, pdk, _whole(spec))

    return case


def _unanswered(name: str) -> PoolFixture:
    pdk = pdk_testing.load(name)
    spec = inverter_spec(cls=LogicSpec, pdk=pdk)
    readings = HotCarriersReadings(
        pool=pool_readings.base(spec, _TARGET, pdk.name, _CHECK), kind=_CHECK
    )
    return PoolFixture(
        spec.dut.package, pdk, readings, deferred=True, answers=_unchecked(pdk)
    )


def _bare(unanswered: bool) -> fixture_files.Case:
    """A block of no MOSFET and no spec, its readings without their pools'
    parts, by the PDK's answers file, or by answers of the hazard
    unchecked."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        package = circuit_pb2.Package(
            top="t", modules=[circuit_pb2.Module(name="t", netlist={})]
        )
        readings = HotCarriersReadings(
            pool=pool_readings.base(None, _TARGET, "", _CHECK), kind=_CHECK
        )
        answers = _unchecked(pdk) if unanswered else None
        return PoolFixture(package, pdk, readings, deferred=True, answers=answers)

    return case


def _unfilled(name: str) -> PoolFixture:
    """The cycling inverter by the PDK's own answer, unfilled."""
    pdk = pdk_testing.load(name)
    spec = inverter_spec(cls=LogicSpec, pdk=pdk)
    answers = _answers(check_estimates.Filled(signoff_lib.answers(pdk), ()))
    return PoolFixture(spec.dut.package, pdk, _whole(spec), answers=answers)


def _simulated_spec(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    """The cycling inverter's spec of a use at its nominal supply, of the
    `simulated` case's fixture and of its simulation alike."""
    return inverter_spec(cls=LogicSpec, pdk=pdk, scales=(1.0,))


def _simulated(name: str) -> PoolFixture:
    """The cycling inverter at its nominal supply, its readings, the DC
    states' and the channels, simulated by its pools, recorded."""
    pdk = pdk_testing.load(name)
    readings = recordings.read(PACKAGE, "simulated", name, HotCarriersReadings)
    return PoolFixture(_simulated_spec(pdk).dut.package, pdk, readings)


# The generator's package, whose testdata holds its recordings.
PACKAGE = "ledare/toolbox/signoff/hot_carriers"


CASES: Mapping[str, fixture_files.Case] = {
    "parent": _parent,
    "made_up": _inverter(),
    "stated": _inverter(stated=True),
    "unanswered": _unanswered,
    "bare": _bare(unanswered=False),
    "bare_unanswered": _bare(unanswered=True),
    "unfilled": _unfilled,
    "simulated": _simulated,
}

# The case whose readings its pools simulated, which the generator reads
# as recorded (recordings.py): its spec, of which the package's generator
# writes what its pools are planned of (pool_inputs.py), on the PDKs, at
# the conditions and by the target that the BUILD file's
# `signoff_fixture_recordings` names.
POOLS: Mapping[str, Pool] = {
    "simulated": Pool(_simulated_spec),
}


def _config(fixture: PoolFixture) -> Sequence[bytes | Path]:
    """The check's configuration file: the fixture's own, or the PDK's
    compiled `HotCarriersConfig`."""
    if fixture.answers is not None:
        return (fixture.answers.SerializeToString(),)
    return (config_files.hot_carriers(fixture.pdk.name),)


# The check's program, which reads the tool's compiled `HotCarriersConfig`
# and its own pool's part of the readings after the electromigration
# check's.
PROGRAMS: Mapping[str, Program] = {
    hot_carriers_program.HAZARD: Program(
        hot_carriers_program.PROGRAM,
        signoff=False,
        configs=_config,
        parts=("pool", "channels"),
        report=hot_carriers_program.REPORT,
    ),
}


if __name__ == "__main__":
    fixture_files.main(CASES, PROGRAMS)
