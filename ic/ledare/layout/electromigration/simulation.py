"""What the electromigration check simulates: the conditions of a block's
use, every MOSFET corner with every passive corner at each of its
supplies and its junction temperature (`conditions_of`); at each, the
devices' currents at the DC states that the block's spec declares, the
operating point and then each device held at its terminals' voltages, and
over its activities' periods, each terminal through a 0 V source in the
activity's testbench, as the benches of the check's pool (`catalog`); read
from their prepared results (`prepared`), or simulated in process
(`simulated`). The voltage check reads the same pool, each terminal's
voltage at each DC state and at each time of each activity's period, which
the benches keep beside their currents (`voltages`;
ic/ledare/layout/signoff/voltages.py)."""

from __future__ import annotations

import tempfile
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from functools import partial
from pathlib import Path
from typing import Any, TypeVar

import numpy as np
import numpy.typing as npt

from ic.ledare import requirements as requirements_lib
from ic.ledare.layout import operating_point
from ic.ledare.layout.electromigration.entering import (
    At,
    Currents,
    Measured,
    Waveforms,
    period,
)
from ic.ledare.layout.electromigration.shapes import ElectromigrationError
from ic.ledare.layout.electromigration.simulation_pb2 import DcTerminalsState
from ic.ledare.layout.tech import Tech
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim.simulator import Op
from ic.ledare.spec import preparation
from ic.ledare.spec.bench import (
    Bench,
    BenchUse,
    Done,
    MeasurementData,
    Simulation,
    Step,
    measurement,
    use,
)
from ic.ledare.spec.conditions import (
    Condition,
    corners,
    passive_corners,
    temperatures,
    use_supplies,
)
from ic.ledare.spec.spec import (
    DcState,
    DeclaredActivity,
    Spec,
    activities,
    dc_states,
)

T = TypeVar("T")


def declared(spec_class: type[Spec[Any, Any]] | None) -> list[str]:
    """What a block's spec class declares that the check reads, for
    people: its DC states and its activities, by their methods' names."""
    if spec_class is None:
        return []
    return [
        *(f"the DC state {state.name}" for state in dc_states(spec_class)),
        *(f"the activity {found.name}" for found in activities(spec_class)),
    ]


def conditions_of(spec: Spec[Any, Any], tech: Tech, target: str) -> list[Condition]:
    """The conditions at which the check simulates the DC states and the
    activities that `spec` declares: every combination of a MOSFET corner
    (`corners()`) and a corner of the resistors and capacitors
    (`passive_corners()`), the typical ones first, at each supply that the
    use states, never capped (`use_supplies`), as the voltage check holds
    them to the PDK's figures, at the junction temperature that it states.
    None (`[]`) where the spec declares neither. Raises ElectromigrationError
    for a PDK whose descriptor gives no limits, RequirementError for a use
    that states no lifetime (`requirements.lifetime`), and TechError for one
    that no limits cover."""
    if not declared(type(spec)):
        return []
    if not tech.current_limits:
        raise ElectromigrationError(
            f"{target} on {tech.name}: {tech.name}'s descriptor gives no "
            "electromigration limits, which the check holds the layout's wires "
            "and cuts to: give it its sources' limits (`electromigration` in "
            "the descriptor, ElectromigrationRules in ic/ledare/pdk/pdk.proto)"
        )
    use = requirements_lib.lifetime(spec.requirements, target, tech.name)
    tech.limit_column(use.temperature.celsius)
    stated = (
        corners()
        * passive_corners()
        * temperatures(use.temperature.celsius)
        * use_supplies(*use.supply_scales)
    )
    return list(stated.resolve(spec.pdk))


def described(conditions: Sequence[Condition]) -> str:
    """`conditions`, every combination of their corners, passive corners,
    temperatures and supplies, for people: "tt, ff, ss, fs and sf, passives
    tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"."""

    def listed(items: Sequence[str]) -> str:
        unique = list(dict.fromkeys(items))
        return (
            f"{', '.join(unique[:-1])} and {unique[-1]}"
            if len(unique) > 1
            else "".join(unique)
        )

    return (
        f"{listed([c.corner for c in conditions])}, "
        f"passives {listed([c.passive_corner for c in conditions])}, "
        f"{listed([f'{c.temperature_c:g} °C' for c in conditions])}, "
        f"vdd {listed([f'{c.vdd:.4g}' for c in conditions])} V"
    )


def _state(spec: Spec[Any, Any], name: str) -> DcState:
    return next(s for s in dc_states(type(spec)) if s.name == name)


def _activity(spec: Spec[Any, Any], name: str) -> DeclaredActivity:
    return next(a for a in activities(type(spec)) if a.name == name)


# A DC state's voltages: of each terminal of each device of the block, by
# the device's name in its flat netlist and the terminal, in volts.
Voltages = Mapping[str, Mapping[str, float]]


@dataclass(frozen=True)
class VoltageWaveforms:
    """The voltages of a period of an activity: of each terminal of each
    device of the block, by the device's name in its flat netlist and the
    terminal, in volts, at each of `times`, in seconds, which run from the
    period's start to its end, as `Waveforms` gives their currents."""

    times: npt.NDArray[np.float64]
    volts: Mapping[str, Mapping[str, npt.NDArray[np.float64]]]


@dataclass(frozen=True)
class Terminals:
    """What a block's DC state gives at one condition: the current into
    each terminal of each device, which the electromigration check reads,
    and each terminal's voltage, which the voltage check reads."""

    currents: Currents
    voltages: Voltages


class _DcTerminals(Bench):
    """The devices' currents and terminals' voltages at a block's DC states,
    at one condition: the operating point, then a copy of each device held
    at its terminals' voltages (operating_point.py), whose operating point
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

    @measurement(prepare=_start, advance=_advance, max_stages=2)
    def terminals(self, data: MeasurementData, state: str) -> Terminals:
        done = data.state_as(DcTerminalsState)
        return Terminals(
            {
                device: dict(terminals.amperes)
                for device, terminals in done.currents.items()
            },
            {
                device: dict(terminals.volts)
                for device, terminals in done.voltages.items()
            },
        )


@dataclass(frozen=True)
class ActivityTerminals:
    """What a block's activity gives over its period at one condition: the
    current into each terminal of each device, which the electromigration
    check reads, and each terminal's voltage, which the voltage check
    reads."""

    currents: Waveforms
    voltages: VoltageWaveforms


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

    @measurement(prepare=_prepare)
    def terminals(self, data: MeasurementData, name: str) -> ActivityTerminals:
        """Each device's current into each terminal, and each terminal's
        voltage, over the period that the activity's transient ends with."""
        built = _activity(self.spec, name).activity(self.spec, self.condition)
        result = data.sessions[0][0]
        start, stop = built.start_s, built.transient.stop_s
        return ActivityTerminals(
            Waveforms.over(
                result.x,
                operating_point.metered_currents(
                    built.testbench, self.spec.dut, result
                ),
                start,
                stop,
            ),
            VoltageWaveforms(
                *period(
                    result.x,
                    operating_point.metered_voltages(
                        built.testbench, self.spec.dut, result
                    ),
                    start,
                    stop,
                )
            ),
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
        twice = sorted(
            {at.describe() for at, _ in ats if sum(a == at for a, _ in ats) > 1}
        )
        raise ElectromigrationError(
            "the DC states or the activities are simulated twice at one "
            f"condition: {', '.join(twice)}"
        )
    return found


def _currents(bench: _DcTerminals, state: str) -> Currents:
    return bench.terminals(state).currents


def _waveforms(bench: _ActivityTerminals, activity: str) -> Waveforms:
    return bench.terminals(activity).currents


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


@dataclass(frozen=True)
class VoltageReadings:
    """What the voltage check reads of the pool, by state or activity and
    condition: each DC state's terminals' voltages (`states`), and each
    activity's over its period (`periods`)."""

    states: Mapping[At, Voltages]
    periods: Mapping[At, VoltageWaveforms]


def _dc_voltages(bench: _DcTerminals, state: str) -> Voltages:
    return bench.terminals(state).voltages


def _activity_voltages(bench: _ActivityTerminals, activity: str) -> VoltageWaveforms:
    return bench.terminals(activity).voltages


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
