# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the electromigration check simulates: the conditions of a block's
use, at the limits that cover its junction temperature (limits.py), every MOSFET corner with every passive corner at each of its
supplies and its junction temperature (`conditions_of`); at each, the
devices' currents at the DC states that the block's spec declares, the
operating point and then each device held at its terminals' voltages, and
over its activities' periods, each terminal through a 0 V source in the
activity's testbench, as the benches of the check's pool (`catalog`); read
from their prepared results (`prepared`), or simulated in process
(`simulated`). The voltage check reads the same pool, each terminal's
voltage at each DC state and at each time of each activity's period, which
the benches keep beside their currents (`voltages`;
ledare/signoff/voltages/voltages.py)."""

from __future__ import annotations

import tempfile
from collections import Counter
from collections.abc import Callable, Sequence
from functools import partial
from pathlib import Path
from typing import Any, TypeVar

import numpy as np
import numpy.typing as npt

from ledare import requirements as requirements_lib
from ledare.layout.tech import Tech
from ledare.quantity import quantity
from ledare.schematic.schematic import Block
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import (
    Currents,
    Measured,
    Waveforms,
    period,
)
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.simulation_pb2 import (
    ActivityTerminals,
    DcTerminalsState,
)
from ledare.signoff.readings import (
    VoltageReadings,
    Voltages,
    VoltageWaveforms,
    condition_part,
    declared_names,
    held_conditions,
)
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry import operating_point
from ledare.sim.simulator import Op, Result
from ledare.spec import preparation
from ledare.spec.bench import (
    Bench,
    BenchUse,
    Done,
    MeasurementData,
    Simulation,
    Step,
    measurement,
    use,
)
from ledare.spec.conditions import (
    Condition,
    corners,
    passive_corners,
    temperatures,
    use_supplies,
)
from ledare.spec.spec import DcState, DeclaredActivity, Spec, activities, dc_states

T = TypeVar("T")


def declared(spec_class: type[Spec[Any, Any]] | None) -> list[str]:
    """What a block's spec class declares that the check reads, for
    people: its DC states and its activities, by their methods' names."""
    if spec_class is None:
        return []
    return declared_names(
        [state.name for state in dc_states(spec_class)],
        [found.name for found in activities(spec_class)],
    )


def use_of(spec: Spec[Any, Any], target: str, pdk: str) -> PoolReadings.Use | None:
    """The conditions of `spec`'s use, `target`'s on `pdk`, apart from the
    PDK's limits, as the readings record them: every combination of a
    MOSFET corner (`corners()`) and a corner of the resistors and capacitors
    (`passive_corners()`), the typical ones first, at each supply that the
    use states, never capped (`use_supplies`), as the voltage check holds
    them to the PDK's figures, at the junction temperature that it states;
    or why the use states no lifetime (`requirements.lifetime`), which
    `held_conditions` raises after it finds the PDK's limits. None where
    the spec declares no DC state and no activity."""
    if not declared(type(spec)):
        return None
    try:
        use = requirements_lib.lifetime(spec.requirements, target, pdk)
    except requirements_lib.RequirementError as error:
        return PoolReadings.Use(lifetime_error=str(error))
    celsius = quantity.value_in(use.temperature, "degC")
    stated = (
        corners()
        * passive_corners()
        * temperatures(celsius)
        * use_supplies(*use.supply_scales)
    )
    return PoolReadings.Use(
        temperature_c=celsius,
        conditions=[condition_part(found) for found in stated.resolve(spec.pdk)],
    )


def conditions_of(spec: Spec[Any, Any], tech: Tech, target: str) -> list[Condition]:
    """The conditions at which the check simulates the DC states and the
    activities that `spec` declares (`use_of`), held to `tech`'s limits
    (readings.py's `held_conditions`), as each check that reads the pool
    holds its readings' to its own. None (`[]`) where the spec declares
    neither. Raises ElectromigrationError for a PDK whose descriptor gives
    no limits, RequirementError for a use that states no lifetime
    (`requirements.lifetime`), and TechError for one that no limits
    cover."""
    return held_conditions(use_of(spec, target, tech.name), tech, target, spec.pdk)


def _state(spec: Spec[Any, Any], name: str) -> DcState:
    return next(s for s in dc_states(type(spec)) if s.name == name)


def _activity(spec: Spec[Any, Any], name: str) -> DeclaredActivity:
    return next(a for a in activities(type(spec)) if a.name == name)


class _DcTerminals(Bench):
    """The devices' currents and terminals' voltages at a block's DC states,
    at one condition: the operating point, then a copy of each device held
    at its terminals' voltages (signoff/symmetry/operating_point.py),
    whose operating point
    gives both. The check declares one for each of its conditions
    (`catalog`)."""

    def __init__(self, spec: Spec[Any, Any], condition: Condition) -> None:
        self.spec = spec
        self.condition = condition

    def _bench(self, state: str) -> Block:
        return _state(self.spec, state).testbench(self.spec, self.condition)

    def _start(self, state: str) -> Step:
        bench = self._bench(state)
        return Step(
            simulations=(
                Simulation(
                    bench,
                    self.condition,
                    (Op(),),
                    operating_point.current_probes(bench, self.spec.dut),
                ),
            ),
            state=DcTerminalsState(phase=0),
        )

    def _advance(self, data: MeasurementData, state: str) -> Step | Done:
        phase = data.state_as(DcTerminalsState).phase
        bench = self._bench(state)
        if phase == 0:
            held = operating_point.held_devices(
                bench, self.spec.dut, data.sessions[0][0]
            )
            return Step(
                simulations=(Simulation(held, self.condition, (Op(),)),),
                state=DcTerminalsState(phase=1),
            )
        if phase != 1:
            raise ValueError("unknown phase of the DC currents' measurement")
        done = DcTerminalsState(phase=2)
        result = data.sessions[0][0]
        for device, terminals in operating_point.read_currents(
            bench, self.spec.dut, result
        ).items():
            done.currents[device].amperes.update(terminals)
        for device, terminals in operating_point.read_voltages(
            bench, self.spec.dut, result
        ).items():
            done.voltages[device].volts.update(terminals)
        return Done(state=done)

    @measurement(
        prepare=_start, advance=_advance, max_stages=2, result=DcTerminalsState
    )
    def terminals(self, data: MeasurementData, state: str) -> DcTerminalsState:
        """Each device's current into each terminal, and each terminal's
        voltage, at the DC state, as its last stage left them, which
        `dc_currents` and `dc_voltages` read."""
        return data.state_as(DcTerminalsState)


def dc_currents(found: DcTerminalsState) -> Currents:
    """The currents of a DC state that its measurement gives, `found`, as
    the electromigration check reads them, by device and terminal in the
    order of their names."""
    return {
        device: dict(sorted(terminals.amperes.items()))
        for device, terminals in sorted(found.currents.items())
    }


def dc_voltages(found: DcTerminalsState) -> Voltages:
    """The terminals' voltages of a DC state that its measurement gives,
    `found`, as the voltage check reads them, by device and terminal in the
    order of their names."""
    return {
        device: dict(sorted(terminals.volts.items()))
        for device, terminals in sorted(found.voltages.items())
    }


def activity_terminals(
    bench: Block, dut: Block, result: Result, start: float, stop: float
) -> ActivityTerminals:
    """Each device's current into each terminal, and each terminal's
    voltage, over the period from `start` to `stop` of `result`, a
    transient of the metered copy of testbench `bench`
    (`operating_point.metered`), whose device under test is `dut`, as the
    activity's measurement gives them, which `waveforms` and
    `voltage_waveforms` read."""
    times, currents = period(
        result.x, operating_point.metered_currents(bench, dut, result), start, stop
    )
    _, volts = period(
        result.x, operating_point.metered_voltages(bench, dut, result), start, stop
    )
    found = ActivityTerminals(times=times.tolist())
    for device, terminals in currents.items():
        amperes = found.currents[device].terminals
        for terminal, values in terminals.items():
            amperes[terminal].amperes.extend(values.tolist())
    for device, terminals in volts.items():
        held = found.voltages[device].terminals
        for terminal, values in terminals.items():
            held[terminal].volts.extend(values.tolist())
    return found


def _array(values: Sequence[float]) -> npt.NDArray[np.float64]:
    """A message's repeated doubles as an array, by `fromiter`, which reads
    upb's container about a third faster than `np.array`."""
    return np.fromiter(values, dtype=np.float64, count=len(values))


def waveforms(found: ActivityTerminals) -> Waveforms:
    """The currents of an activity's period that its measurement gives,
    `found`, as the electromigration check reads them, by device and
    terminal in the order of their names."""
    return Waveforms(
        _array(found.times),
        {
            device: {
                terminal: _array(series.amperes)
                for terminal, series in sorted(terminals.terminals.items())
            }
            for device, terminals in sorted(found.currents.items())
        },
    )


def voltage_waveforms(found: ActivityTerminals) -> VoltageWaveforms:
    """The terminals' voltages of an activity's period that its measurement
    gives, `found`, as the voltage check reads them, by device and terminal
    in the order of their names."""
    return VoltageWaveforms(
        _array(found.times),
        {
            device: {
                terminal: _array(series.volts)
                for terminal, series in sorted(terminals.terminals.items())
            }
            for device, terminals in sorted(found.voltages.items())
        },
    )


class _ActivityTerminals(Bench):
    """The devices' currents and terminals' voltages over a period of a
    block's activities, at one condition: a transient of a copy of the
    activity's testbench with the block's devices placed in it, each
    terminal through a 0 V source (`operating_point.metered`), as ngspice
    reports currents only of sources, whose net on the device's side gives
    the terminal's voltage. The check declares one for each of its
    conditions (`catalog`)."""

    def __init__(self, spec: Spec[Any, Any], condition: Condition) -> None:
        self.spec = spec
        self.condition = condition

    def _prepare(self, name: str) -> Simulation:
        built = _activity(self.spec, name).activity(self.spec, self.condition)
        return Simulation(
            operating_point.metered(built.testbench, self.spec.dut),
            self.condition,
            (built.transient,),
        )

    @measurement(prepare=_prepare, result=ActivityTerminals)
    def terminals(self, data: MeasurementData, name: str) -> ActivityTerminals:
        """Each device's current into each terminal, and each terminal's
        voltage, over the period that the activity's transient ends with
        (`activity_terminals`)."""
        built = _activity(self.spec, name).activity(self.spec, self.condition)
        return activity_terminals(
            built.testbench,
            self.spec.dut,
            data.sessions[0][0],
            built.start_s,
            built.transient.stop_s,
        )


def catalog(
    spec: Spec[Any, Any] | None, conditions: Sequence[Condition]
) -> preparation.Catalog:
    """The simulations of the DC states and the activities that `spec`
    declares, at each of `conditions` (`conditions_of`), a bench of each
    kind each; none without either."""
    if spec is None or not conditions:
        return preparation.Catalog.empty()
    states = [_DcTerminals.terminals.call(s.name) for s in dc_states(type(spec))]
    switching = [
        _ActivityTerminals.terminals.call(a.name) for a in activities(type(spec))
    ]
    uses: list[BenchUse[Any]] = []
    for condition in conditions:
        if states:
            uses.append(use(_DcTerminals(spec, condition), *states))
        if switching:
            uses.append(use(_ActivityTerminals(spec, condition), *switching))
    return preparation.Catalog.for_bench(*uses)


def _once(ats: Sequence[tuple[At, T]]) -> dict[At, T]:
    """`ats` by their states and conditions. Raises ElectromigrationError
    where two benches of a kind are at one condition, as
    `Condition.describe` says it, whose currents one entry would keep."""
    found = dict(ats)
    if len(found) != len(ats):
        # Counted once, as accepted supplies that `describe` gives alike,
        # 1.0 and 1.000001 of the nominal, make every pair of a state and a
        # condition twice.
        counted = Counter(at for at, _ in ats)
        twice = sorted({at.describe() for at, count in counted.items() if count > 1})
        raise ElectromigrationError(
            "the DC states or the activities are simulated twice at one "
            f"condition: {', '.join(twice)}"
        )
    return found


def _currents(bench: _DcTerminals, state: str) -> Currents:
    return dc_currents(bench.terminals(state))


def _waveforms(bench: _ActivityTerminals, activity: str) -> Waveforms:
    return waveforms(bench.terminals(activity))


def prepared(spec: Spec[Any, Any], benches: Sequence[object]) -> dict[At, Measured]:
    """Each DC state's currents and each activity's at each condition, from
    `catalog`'s benches, prepared. Raises ElectromigrationError where two
    benches of a kind are at one condition (`_once`)."""
    states = [state.name for state in dc_states(type(spec))]
    switching = [found.name for found in activities(type(spec))]
    ats: list[tuple[At, Callable[[], Measured]]] = []
    for bench in benches:
        if isinstance(bench, _DcTerminals):
            ats += [
                (At(name, bench.condition.describe()), partial(_currents, bench, name))
                for name in states
            ]
        else:
            assert isinstance(bench, _ActivityTerminals)
            ats += [
                (At(name, bench.condition.describe()), partial(_waveforms, bench, name))
                for name in switching
            ]
    return {at: read() for at, read in _once(ats).items()}


def _dc_voltages(bench: _DcTerminals, state: str) -> Voltages:
    return dc_voltages(bench.terminals(state))


def _activity_voltages(bench: _ActivityTerminals, activity: str) -> VoltageWaveforms:
    return voltage_waveforms(bench.terminals(activity))


def voltages(spec: Spec[Any, Any], benches: Sequence[object]) -> VoltageReadings:
    """Each DC state's terminals' voltages, and each activity's over its
    period, at each condition, from `catalog`'s benches, prepared, as the
    voltage check reads them. Raises ElectromigrationError where two
    benches of a kind are at one condition (`_once`)."""
    states = [state.name for state in dc_states(type(spec))]
    switching = [found.name for found in activities(type(spec))]
    held: list[tuple[At, Callable[[], Voltages]]] = []
    cycled: list[tuple[At, Callable[[], VoltageWaveforms]]] = []
    for bench in benches:
        if isinstance(bench, _DcTerminals):
            held += [
                (
                    At(name, bench.condition.describe()),
                    partial(_dc_voltages, bench, name),
                )
                for name in states
            ]
        else:
            assert isinstance(bench, _ActivityTerminals)
            cycled += [
                (
                    At(name, bench.condition.describe()),
                    partial(_activity_voltages, bench, name),
                )
                for name in switching
            ]
    return VoltageReadings(
        {at: read() for at, read in _once(held).items()},
        {at: read() for at, read in _once(cycled).items()},
    )


def simulated(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    """Each DC state's currents and each activity's at each of
    `conditions`, simulated in process, as many at once as LEDARE_WORKERS
    allows (`preparation.local`), as a sweep simulates them, and the test
    without its pool."""
    found = catalog(spec, conditions)
    if not found.entries:
        return {}
    with tempfile.TemporaryDirectory(prefix="ledare-electromigration-") as directory:
        planned, results = preparation.local(found, Path(directory))
        return prepared(spec, found.bind(("bench", 0), planned, results))


def simulated_voltages(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> VoltageReadings:
    """Each DC state's terminals' voltages, and each activity's over its
    period, at each of `conditions`, simulated in process, as `simulated`
    simulates their currents."""
    found = catalog(spec, conditions)
    if not found.entries:
        return VoltageReadings({}, {})
    with tempfile.TemporaryDirectory(prefix="ledare-voltages-") as directory:
        planned, results = preparation.local(found, Path(directory))
        return voltages(spec, found.bind(("bench", 0), planned, results))
