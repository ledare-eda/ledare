# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The resistor currents' fixtures (fixture_files.py,
proposals/done/layout_in_rust.md, step 16j): the readings of the loaded inverter
on gf180mcuD (signoff/testing.py) and of a block without a resistor, and
the PDK's sign-off file that they are measured by, as
resistor_currents_test.py measured them in process before the check's
Python was deleted, of which the programs of the resistor current check and
its guideline, the current that the PDK prefers, write their reports
(resistor_currents_report.rs, each of its hazard), as their actions run
them, which resistor_currents_fixtures_test.rs and the golden test read.
Each is read by the target "//t".

- `unanswered`: the loaded inverter, by a sign-off file that answers the
  resistor currents unchecked, its reason "r"; its readings without their
  pool's part, which the program is told it isn't given, so that it is
  written only where the check reads none of it (fixture_files.py's
  `pool_report`);
- `unloaded`, `unloaded_bare`: an inverter of no resistor, with its spec
  and without one, its readings without their pool's part, by the PDK's
  own file;
- `loaded`: the loaded inverter, 0.3 mA into its load at each condition of
  its use, 0.2 mA out at its other end and 0.1 mA through its body, made up
  (`_made_up`), by the PDK's own file;
- `guideline`: the same, by a guideline's figure made up, 0.1 mA per um of
  poly_high, which gf180mcuD answers unchecked;
- `decked`: the same, by a guideline answered by a deck;
- `no_lifetime`: the same, its use stating no lifetime;
- `simulated`: the loaded inverter at its nominal supply, its readings
  simulated by the pool rules that a block's pools are, on what the
  package's generator writes of its spec (`POOLS`, pool_inputs.py), and
  read as recorded (recordings.py), by the PDK's own file.

It holds no judging code (fixture_files.py), so it builds the inverter of
no resistor itself (`unloaded`), as the electromigration check's testing.py,
which holds that check's verdict, builds its own.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from ledare import units, units_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity
from ledare.schematic.procedural.testing import schematic_script
from ledare.signoff import fixture_files, pool_readings, recordings
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.fixture_files import PoolFixture, Program
from ledare.signoff.flat_devices import flat_devices
from ledare.signoff.pool_inputs import Pool
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.testing import LoadedSpec, loaded_spec
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.resistor_currents import (
    preferred_resistor_currents_program,
    resistor_currents_program,
)

# The check that the readings are of: the guideline reads the same.
_CHECK = "resistor_currents"

# The target that the programs are given.
_TARGET = "//t"


@schematic_script(parameters=units_pb2.Length)
def unloaded(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide, of no
    resistor, as the electromigration check's inverter."""
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {2 * width}, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {width}, l = {length})
    """


def _made_up(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    """0.3 mA into every resistor's end a, at each DC state and
    condition, of which 0.2 mA leaves at its end b and 0.1 mA through its
    body: its current is its ends' larger, 0.3 mA, what leaves through its
    body counting for nothing, as resistor_currents.py's `current_a` held
    it (commit 77d849af8)."""
    resistors = [
        flat
        for flat, _, device in flat_devices(spec.dut)
        if device.WhichOneof("kind") == "pdk_resistor"
    ]
    return {
        At(state, condition.describe()): {
            flat: {"a": 3e-4, "b": -2e-4, "body": -1e-4} for flat in resistors
        }
        for condition in conditions
        for state in ("midway",)
    }


def _answered(
    pdk: pdk_lib.Pdk, hazard: str, answer: signoff_pb2.ResistorCurrents
) -> signoff_pb2.HazardAnswers:
    """`pdk`'s sign-off file, `answer` its answer to `hazard`."""
    found = signoff_pb2.HazardAnswers()
    found.CopyFrom(signoff_lib.answers(pdk))
    getattr(found, hazard).CopyFrom(answer)
    return found


# A guideline's figure made up, of 0.1 mA per um of poly_high.
_GUIDELINE = signoff_pb2.ResistorCurrents(
    source="a guideline",
    guideline=True,
    limits=signoff_pb2.ResistorCurrentFigures(
        kind=pdk_pb2.VoltageFigures.RELIABILITY,
        resistors=[
            signoff_pb2.ResistorCurrentFigure(
                device_class="poly_high",
                at_most=Quantity(value=0.1, unit="mA/um"),
            )
        ],
    ),
)


def _unanswered(name: str) -> PoolFixture:
    pdk = pdk_testing.load(name)
    spec = loaded_spec(pdk)
    unchecked = signoff_pb2.ResistorCurrents(unchecked=pdk_pb2.Unchecked(reason="r"))
    return PoolFixture(
        spec.dut.package,
        pdk,
        pool_readings.base(spec, _TARGET, pdk.name, _CHECK),
        signoff=_answered(pdk, "resistor_currents", unchecked),
        deferred=True,
    )


def _unloaded(with_spec: bool) -> fixture_files.Case:
    """The inverter of no resistor, with its spec, which declares a DC
    state, or without one, its readings without their pool's part."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        p = units.um(2)
        # The loaded inverter's use.
        use = loaded_spec(pdk).requirements
        spec = LoadedSpec(unloaded(p, pdk), pdk, p, requirements=use)
        given = spec if with_spec else None
        return PoolFixture(
            spec.dut.package,
            pdk,
            pool_readings.base(given, _TARGET, pdk.name if with_spec else "", _CHECK),
            deferred=True,
        )

    return case


def _loaded(
    answered: tuple[str, signoff_pb2.ResistorCurrents] | None = None,
    lifetime: bool = True,
) -> fixture_files.Case:
    """The loaded inverter, 0.3 mA through its load (`_made_up`), by the
    PDK's sign-off file, its answer to a hazard `answered`'s where given;
    its use without a lifetime where not `lifetime`."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        spec = loaded_spec(pdk)
        if not lifetime:
            spec.requirements.ClearField("lifetime")
        readings = pool_readings.of_spec(
            spec, _TARGET, pdk.name, _CHECK, currents=_made_up
        )
        signoff = None if answered is None else _answered(pdk, *answered)
        return PoolFixture(spec.dut.package, pdk, readings.complete(), signoff)

    return case


def _simulated_spec(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    """The loaded inverter's spec of a use at its nominal supply, of the
    `simulated` case's fixture and of its simulation alike."""
    return loaded_spec(pdk, scales=(1.0,))


def _simulated(name: str) -> PoolFixture:
    """The loaded inverter at its nominal supply, its readings simulated by
    its pools, recorded."""
    pdk = pdk_testing.load(name)
    readings = recordings.read(PACKAGE, "simulated", name, PoolReadings)
    return PoolFixture(_simulated_spec(pdk).dut.package, pdk, readings)


# The generator's package, whose testdata holds its recordings.
PACKAGE = "ledare/toolbox/signoff/resistor_currents"


CASES: Mapping[str, fixture_files.Case] = {
    "unanswered": _unanswered,
    "unloaded": _unloaded(with_spec=True),
    "unloaded_bare": _unloaded(with_spec=False),
    "loaded": _loaded(),
    "guideline": _loaded(("preferred_resistor_currents", _GUIDELINE)),
    "decked": _loaded(
        (
            "preferred_resistor_currents",
            signoff_pb2.ResistorCurrents(deck=pdk_pb2.DeckRules()),
        )
    ),
    "no_lifetime": _loaded(lifetime=False),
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


def _config(hazard: str) -> Callable[[PoolFixture], Sequence[bytes | Path]]:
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


# The checks' programs, each of its hazard, which read their `ResistorCurrents`
# configuration via `--config`.
PROGRAMS: Mapping[str, Program] = {
    resistor_currents_program.HAZARD: Program(
        resistor_currents_program.PROGRAM,
        signoff=False,
        configs=_config(resistor_currents_program.HAZARD),
        report=resistor_currents_program.REPORT,
    ),
    preferred_resistor_currents_program.HAZARD: Program(
        preferred_resistor_currents_program.PROGRAM,
        signoff=False,
        configs=_config(preferred_resistor_currents_program.HAZARD),
        report=preferred_resistor_currents_program.REPORT,
    ),
}


if __name__ == "__main__":
    fixture_files.main(CASES, PROGRAMS)
