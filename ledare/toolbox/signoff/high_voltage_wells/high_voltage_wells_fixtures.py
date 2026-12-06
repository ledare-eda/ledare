# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The high-voltage wells' fixtures (fixture_files.py,
proposals/done/layout_in_rust.md, step 16j): cells that Ledare draws, and the
readings of the check's program (high_voltage_wells_report.rs), which reads
the drawn cells too, as high_voltage_wells_test.py measured them in process
before the check's Python was deleted, by the PDK's sign-off file or one
edited for a case, of which the program writes its reports, as its action
runs it; which high_voltage_wells_fixtures_test.rs and the golden test
read. Each is on sky130A but where named, and read by the target "//t".

Of cells alone, which the Rust test finds the wells of:

- `inverter`: the inverter of the electromigration check's tests, 2 um
  wide, as its layout draws it;
- `fixture_well`: the conformance suite's well (hazard_fixtures.py's
  `high_voltage_well`), by sky130A's rule;
- `finished_untied`: that fixture's layout with a well of w's net written
  into its cell before it is finished, which no tap ties.

Of the program's reports:

- `empty`, `empty_bare`: a cell of no well, with the inverter's spec and
  without one, its readings without their pool's part, which the program is
  told it isn't given, so that it is written only where the check reads
  none of it (fixture_files.py's `pool_report`);
- `untied`: a cell whose one well no tap ties, made up at 1.8 V;
- `unanswered` (gf180mcuD): the inverter, by gf180mcuD's answer, unchecked;
- `at_supply`, `above_supply`: the inverter, its PMOS's well made up at
  1.8 V and at 1.95 V at every condition of its use (`_made_up`);
- `whole_pool`: the inverter, each condition's PMOS's well at its supply;
- `activities`: the inverter of a spec that declares an activity and no DC
  state, its input cycling and its output kicked 0.4 V above the supply
  (`_cycling`);
- `activity_simulated`: that activity simulated at two conditions of the
  rule's supply;
- `no_rule_supply`: the inverter of a use of no supply at 1 of its nominal;
- `no_supply_scale`: the inverter, by a rule that states no supply;
- `decked`: the inverter, by an answer of a deck;
- `simulated`: the inverter at its nominal supply, its readings simulated
  as a block's pool is.

Each simulated by the pool rules that a block's pools are, on what the
package's generator writes of its spec (`POOLS`, pool_inputs.py), and read
as recorded (recordings.py).

It holds no judging code (fixture_files.py): the inverter is inverters.py's,
apart from the electromigration check's testing.py, which holds that check's
verdict.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff import fixture_files, hazard_fixtures, pool_readings, recordings
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.inverters import (
    BiasedSpec,
    LogicSpec,
    inverter_layout,
    inverter_spec,
)
from ledare.signoff.fixture_files import Fixture, PoolFixture, Program
from ledare.signoff.pool_inputs import Pool
from ledare.signoff.readings import VoltageReadings, Voltages, VoltageWaveforms
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.high_voltage_wells import high_voltage_wells_program

# The check that the readings are of.
_CHECK = "high_voltage_wells"

# The target that the program is given.
_TARGET = "//t"

# What reads a spec's voltages at the pool's conditions in place of its
# simulations (pool_readings.py's `of_spec`).
Read = Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings]


def _drawn(pdk: pdk_lib.Pdk) -> tuple[cell_pb2.Library, circuit_pb2.Package]:
    """The inverter, 2 um wide, as its layout draws it on `pdk`, and its
    circuit."""
    drawn = inverter_layout.draw(units.um(2), pdk)
    return drawn.cell.library(pdk.name), drawn.schematic.package


def _sky130_spec(
    cls: type[Spec[Any, Any]] = BiasedSpec,
    scales: tuple[float, ...] = (0.9, 1.0, 1.083),
) -> Spec[Any, Any]:
    """The inverter's spec of `cls` on sky130A at 90 C, its supply at
    `scales` of its nominal."""
    sky130 = pdk_testing.load("sky130A")
    return inverter_spec(cls=cls, celsius=90, pdk=sky130, scales=scales)


def _made_up(volts: float) -> Read:
    """The PMOS's source and body at `volts`, the NMOS's at 0, at each
    condition's DC state `midway`."""

    def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
        states: dict[At, Voltages] = {
            At("midway", condition.describe()): {
                "MP": {"d": 0.9, "g": 0.9, "s": volts, "b": volts},
                "MN": {"d": 0.9, "g": 0.9, "s": 0.0, "b": 0.0},
            }
            for condition in conditions
        }
        return VoltageReadings(states, {})

    return read


def _at_each_supply(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> VoltageReadings:
    """The PMOS's source and body at each condition's supply."""
    states: dict[At, Voltages] = {
        At("midway", c.describe()): {
            "MP": {"d": 0.9, "g": 0.9, "s": c.vdd, "b": c.vdd},
            "MN": {"d": 0.9, "g": 0.9, "s": 0.0, "b": 0.0},
        }
        for c in conditions
    }
    return VoltageReadings(states, {})


def _cycling(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
    """The inverter's input cycling at each of `conditions`, its supply at
    the condition's, and its output kicked 0.4 V above it."""
    times = np.array([1e-9, 1.5e-9, 2e-9])
    periods: dict[At, VoltageWaveforms] = {}
    for c in conditions:
        low, rail = np.zeros(3), np.full(3, c.vdd)
        output = np.array([0.0, c.vdd + 0.4, c.vdd])
        periods[At("cycling", c.describe())] = VoltageWaveforms(
            times,
            {
                "MP": {"d": output, "g": low, "s": rail, "b": rail},
                "MN": {"d": output, "g": low, "s": low, "b": low},
            },
        )
    return VoltageReadings({}, periods)


def _readings(spec: Spec[Any, Any], read: Read) -> PoolReadings:
    """`spec`'s readings, the pool's part what `read` gives, whole, as the
    pool's readings action writes them."""
    found = pool_readings.of_spec(spec, _TARGET, spec.pdk.name, _CHECK, voltages=read)
    return found.complete()


def _answered(
    pdk: pdk_lib.Pdk, answer: signoff_pb2.HighVoltageWells
) -> signoff_pb2.HazardAnswers:
    """`pdk`'s sign-off file, `answer` its answer to the high-voltage
    wells."""
    found = signoff_pb2.HazardAnswers()
    found.CopyFrom(signoff_lib.answers(pdk))
    found.high_voltage_wells.CopyFrom(answer)
    return found


def _inverter(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    library, package = _drawn(pdk)
    return Fixture(library, package, pdk)


def _fixture_well(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    rule = signoff_lib.answers(pdk).high_voltage_wells.limits
    fixture = hazard_fixtures.high_voltage_well(pdk, rule)
    return Fixture(fixture.cell.library(pdk.name), fixture.package, pdk)


def _finished_untied(name: str) -> Fixture:
    """The fixture's layout, a well of w's net, a net that a tap of the cell
    ties another well to, written into its cell before it is finished:
    `finish` gives it none, so that no net stands in for its missing tap."""
    pdk = pdk_testing.load(name)
    drawing = hazard_fixtures.high_voltage_well_layout(pdk)
    drawing.add("nwell", Rect(50_000, 0, 52_000, 2_000), "w", cell_pb2.Shape.BLOCK)
    cell = drawing.finish()
    return Fixture(cell.library(pdk.name), drawing.block.package, pdk)


def _empty(with_spec: bool) -> fixture_files.Case:
    """A cell of no well, with the inverter's spec, which declares a DC
    state, or without one, its readings without their pool's part."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        spec = _sky130_spec() if with_spec else None
        readings = pool_readings.base(
            spec, _TARGET, pdk.name if with_spec else "", _CHECK
        )
        return PoolFixture(
            circuit_pb2.Package(top="t"),
            pdk,
            readings,
            deferred=True,
            library=Cell("t").library(pdk.name),
        )

    return case


def _untied(name: str) -> PoolFixture:
    pdk = pdk_testing.load(name)
    cell = Cell("t")
    cell.add("nwell", Rect(0, 0, 1000, 1000))
    readings = _readings(_sky130_spec(), _made_up(1.8))
    return PoolFixture(
        circuit_pb2.Package(top="t"), pdk, readings, library=cell.library(pdk.name)
    )


def _unanswered(name: str) -> PoolFixture:
    pdk = pdk_testing.load(name)
    library, package = _drawn(pdk)
    readings = _readings(inverter_spec(pdk=pdk), _made_up(1.8))
    return PoolFixture(package, pdk, readings, library=library)


def _drawn_inverter(
    read: Read | None,
    spec: Callable[[], Spec[Any, Any]] = _sky130_spec,
    answer: Callable[[pdk_lib.Pdk], signoff_pb2.HighVoltageWells] | None = None,
    recorded: str = "",
) -> fixture_files.Case:
    """The inverter drawn on the PDK, its readings of `spec` what `read`
    gives, or, without it, the case `recorded`'s recording of them,
    simulated (recordings.py), by the PDK's sign-off file, its answer
    `answer`'s where given."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        library, package = _drawn(pdk)
        signoff = None if answer is None else _answered(pdk, answer(pdk))
        if read is None:
            readings = recordings.read(PACKAGE, recorded, pdk.name, PoolReadings)
        else:
            readings = _readings(spec(), read)
        return PoolFixture(package, pdk, readings, signoff, library=library)

    return case


def _no_supply_scale(pdk: pdk_lib.Pdk) -> signoff_pb2.HighVoltageWells:
    """The PDK's answer, its rule stating no supply."""
    answer = signoff_pb2.HighVoltageWells()
    answer.CopyFrom(signoff_lib.answers(pdk).high_voltage_wells)
    answer.limits.ClearField("supply_scale")
    return answer


def _decked(pdk: pdk_lib.Pdk) -> signoff_pb2.HighVoltageWells:
    return signoff_pb2.HighVoltageWells(
        deck=pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.MAGIC_DRC)
    )


def _simulated_spec(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    """The inverter's spec of a use at its nominal supply, at 90 °C, of the
    `simulated` case's fixture and of its simulation alike."""
    return inverter_spec(celsius=90, pdk=pdk, scales=(1.0,))


def _simulated(name: str) -> PoolFixture:
    """The inverter at its nominal supply, its readings simulated by its
    pools, recorded."""
    pdk = pdk_testing.load(name)
    library, _ = _drawn(pdk)
    readings = recordings.read(PACKAGE, "simulated", name, PoolReadings)
    return PoolFixture(_simulated_spec(pdk).dut.package, pdk, readings, library=library)


def _activity_spec() -> Spec[Any, Any]:
    """The cycling inverter's spec on sky130A at its nominal supply."""
    return _sky130_spec(LogicSpec, scales=(1.0,))


# The generator's package, whose testdata holds its recordings.
PACKAGE = "ledare/toolbox/signoff/high_voltage_wells"


CASES: Mapping[str, fixture_files.Case] = {
    "inverter": _inverter,
    "fixture_well": _fixture_well,
    "finished_untied": _finished_untied,
    "empty": _empty(with_spec=True),
    "empty_bare": _empty(with_spec=False),
    "untied": _untied,
    "unanswered": _unanswered,
    "at_supply": _drawn_inverter(_made_up(1.8)),
    "above_supply": _drawn_inverter(_made_up(1.95)),
    "whole_pool": _drawn_inverter(_at_each_supply),
    "activities": _drawn_inverter(_cycling, lambda: _sky130_spec(LogicSpec)),
    "activity_simulated": _drawn_inverter(
        None, _activity_spec, recorded="activity_simulated"
    ),
    "no_rule_supply": _drawn_inverter(
        _made_up(1.8), lambda: _sky130_spec(scales=(0.9, 1.083))
    ),
    "no_supply_scale": _drawn_inverter(_made_up(1.8), answer=_no_supply_scale),
    "decked": _drawn_inverter(_made_up(1.8), answer=_decked),
    "simulated": _simulated,
}

# The cases whose readings their pools simulated, which the generator reads
# as recorded (recordings.py): each one's spec, of which the package's generator
# writes what its pools are planned of (pool_inputs.py), on the PDKs, at
# the conditions and by the target that the BUILD file's
# `signoff_fixture_recordings` names.
POOLS: Mapping[str, Pool] = {
    # At the first two of the pool's conditions.
    "activity_simulated": Pool(lambda _: _activity_spec()),
    "simulated": Pool(_simulated_spec),
}


def _config(fixture: PoolFixture) -> Sequence[bytes | Path]:
    if fixture.signoff is not None:
        return (fixture.signoff.high_voltage_wells.SerializeToString(),)
    try:
        return (config_files.high_voltage_wells(fixture.pdk.name),)
    except FileNotFoundError:
        return (
            signoff_lib.answers(fixture.pdk).high_voltage_wells.SerializeToString(),
        )


# The check's program, which reads its `HighVoltageWells` configuration and
# the drawn cells.
PROGRAMS: Mapping[str, Program] = {
    high_voltage_wells_program.HAZARD: Program(
        high_voltage_wells_program.PROGRAM,
        signoff=False,
        cells=True,
        configs=_config,
        report=high_voltage_wells_program.REPORT,
    ),
}


if __name__ == "__main__":
    fixture_files.main(CASES, PROGRAMS)
