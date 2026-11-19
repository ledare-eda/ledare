"""What the electromigration check simulates: the limits that cover a
use's junction temperature, the PDK's filled from Ledare's estimates that
the pool's planning reads (`limits_of`); the conditions of a block's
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
ledare/signoff/voltages/voltages.py)."""

from __future__ import annotations

import dataclasses
import re
import tempfile
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass
from functools import partial
from pathlib import Path
from typing import Any, TypeVar

import numpy as np
import numpy.typing as npt

from ledare import requirements as requirements_lib
from ledare.layout.tech import Tech
from ledare.pdk import check_estimates, estimate_part_pb2, estimates, pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity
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
    return [
        *(f"the DC state {state.name}" for state in dc_states(spec_class)),
        *(f"the activity {found.name}" for found in activities(spec_class)),
    ]


@dataclass(frozen=True)
class Limits:
    """A PDK with its electromigration limits filled from Ledare's estimates
    (`limits_of`): `pdk`, whose descriptor has them, of which a `Tech` reads
    them; `filled`, its answers to what sign-off checks with each fill, which
    says whose each filled figure is; `deratings`, of each estimate of a
    column above the PDK's hottest that fills one, Ledare's derating of the
    hottest, whether or not a block's own figure replaced it; and
    `declined`, of each such estimate that the block declines, the
    temperatures of its columns above the hottest, which then cover no
    use (`uncovered`)."""

    pdk: Pdk
    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff]
    deratings: Mapping[str, float]
    declined: Mapping[str, tuple[float, ...]]


def _celsius(column: pdk_pb2.CurrentLimits) -> float:
    """A column's temperature, in °C."""
    return quantity.value_in(column.temperature, "degC")


def _hottest(pdk: Pdk) -> pdk_pb2.CurrentLimits:
    """The PDK's own column of electromigration limits at its hottest
    temperature. Raises ElectromigrationError where it gives none."""
    columns = pdk.descriptor.signoff.electromigration.limits.columns
    if not columns:
        raise ElectromigrationError(
            f"{pdk.name}'s descriptor gives no electromigration limits"
        )
    return max(columns, key=lambda column: _celsius(column))


def _derated_columns(
    pdk: Pdk, estimate: estimate_part_pb2.EstimatePart
) -> list[pdk_pb2.CurrentLimits]:
    """The columns of `estimate` above the PDK's hottest."""
    hottest = _celsius(_hottest(pdk))
    return [
        column
        for column in estimate.signoff.electromigration.limits.columns
        if _celsius(column) > hottest
    ]


def derating(pdk: Pdk, estimate: estimate_part_pb2.EstimatePart) -> float:
    """The share of the PDK's hottest column that `estimate`'s column above
    it takes, its one figure, the same of every figure that it gives (the
    estimates' test holds it), to nine places. Raises ElectromigrationError
    where it gives no such column, or a figure that the hottest doesn't."""
    hottest = {(limit.layer, limit.below): limit for limit in _hottest(pdk).limits}
    for column in _derated_columns(pdk, estimate):
        for limit in column.limits:
            own = hottest.get((limit.layer, limit.below))
            if own is None or not own.HasField("unidirectional"):
                continue
            # Both in the hottest's unit, of the layer's kind.
            unit = own.unidirectional.unit
            steady = quantity.value_in(own.unidirectional, unit)
            if steady > 0:
                return round(quantity.value_in(limit.unidirectional, unit) / steady, 9)
    raise ElectromigrationError(
        f"{estimate.name} gives no column of {pdk.name}'s limits above its hottest "
        "to derate"
    )


def _derated(
    pdk: Pdk, estimate: estimate_part_pb2.EstimatePart, factor: float
) -> estimate_part_pb2.EstimatePart:
    """`estimate` with each figure of its column above the PDK's hottest
    `factor` times the hottest's: a block's own derating in place of
    Ledare's."""
    found = estimate_part_pb2.EstimatePart()
    found.CopyFrom(estimate)
    hottest = {(limit.layer, limit.below): limit for limit in _hottest(pdk).limits}
    for column in _derated_columns(pdk, found):
        for limit in column.limits:
            own = hottest.get((limit.layer, limit.below))
            if own is None:
                raise ElectromigrationError(
                    f"{estimate.name} gives {limit.layer} at "
                    f"{_celsius(column):g} °C, which {pdk.name}'s hottest "
                    "column doesn't limit, so that no derating of it gives the "
                    "block's own figure"
                )
            for figure in ("unidirectional", "bidirectional", "rms"):
                limit.ClearField(figure)
                if own.HasField(figure):
                    given = getattr(own, figure)
                    getattr(limit, figure).CopyFrom(
                        Quantity(
                            value=factor * quantity.value_in(given, given.unit),
                            unit=given.unit,
                        )
                    )
    return found


def limits_of(
    pdk: Pdk,
    planned: Sequence[estimate_part_pb2.EstimatePart],
    checked: Sequence[estimate_part_pb2.EstimatePart] = (),
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> Limits:
    """`pdk` with its electromigration limits filled from Ledare's estimates
    (check_estimates.py): `planned`, those that the pool's planning reads,
    a column above the PDK's hottest, by which `conditions_of` finds a use's
    temperature covered, but each that the block declines (`declined`), as
    a declining block's use above the PDK's hottest fails as where no source
    covers it, and each that it gives its own figure for (`overrides`), its
    derating of the PDK's hottest column, at that figure; and `checked`,
    those of the check's figures alone, as a licon's, which the check holds
    whatever the block takes of them, as its test judges that. Raises
    ValueError (`estimates.taken`) for a decline or an override of none of
    `planned`, and FillError for an estimate that fills what it may not."""
    estimates.taken(planned, declined, overrides)
    taken = [
        _derated(pdk, estimate, overrides[estimate.name])
        if estimate.name in overrides
        else estimate
        for estimate in planned
        if estimate.name not in declined
    ]
    filled = check_estimates.filled(pdk.descriptor.signoff, [*taken, *checked])
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.signoff.electromigration.CopyFrom(filled.answers.electromigration)
    return Limits(
        dataclasses.replace(pdk, descriptor=descriptor),
        filled,
        {
            estimate.name: derating(pdk, estimate)
            for estimate in planned
            if estimate.name not in declined
        },
        {
            estimate.name: tuple(
                _celsius(column) for column in _derated_columns(pdk, estimate)
            )
            for estimate in planned
            if estimate.name in declined
        },
    )


# A use's temperature that no column of the limits covers, as a Tech's
# error says it (`Tech.limit_column`).
_UNCOVERED = re.compile(r"no source covers \S+ at (-?[\d.]+) °C")


def uncovered(error: str, limits: Limits | None) -> str:
    """`error`, a check's, with each column above the PDK's hottest that
    the block declines named, where the error is that no limits cover the
    use's temperature (`Tech.limit_column`) and the declined column would
    have covered it, so that a test that fails on it says what to remove;
    `error` as it is otherwise."""
    found = _UNCOVERED.search(error)
    if limits is None or found is None:
        return error
    celsius = float(found.group(1))
    names = [
        name
        for name, temperatures in sorted(limits.declined.items())
        if any(celsius <= t for t in temperatures)
    ]
    if not names:
        return error
    return (
        f"{error}; the target declines {', '.join(names)}, Ledare's estimate of "
        "the limits above the PDK's hottest, which would cover it"
    )


def estimate_overrides(arguments: Sequence[str]) -> dict[str, float]:
    """A pool action's `--estimate-override` arguments, "<estimate>|<value>"
    (`planned_estimate_arguments` in ledare/listing.bzl), by estimate."""
    found: dict[str, float] = {}
    for argument in arguments:
        estimate, separator, value = argument.partition("|")
        if not separator:
            raise ValueError(f"--estimate-override={argument} isn't <estimate>|<value>")
        found[estimate] = float(value)
    return found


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
            "the descriptor, ElectromigrationRules in ledare/pdk/pdk.proto)"
        )
    use = requirements_lib.lifetime(spec.requirements, target, tech.name)
    celsius = quantity.value_in(use.temperature, "degC")
    tech.limit_column(celsius)
    stated = (
        corners()
        * passive_corners()
        * temperatures(celsius)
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
        twice = sorted(
            {at.describe() for at, _ in ats if sum(a == at for a, _ in ats) > 1}
        )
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


@dataclass(frozen=True)
class VoltageReadings:
    """What the voltage check reads of the pool, by state or activity and
    condition: each DC state's terminals' voltages (`states`), and each
    activity's over its period (`periods`)."""

    states: Mapping[At, Voltages]
    periods: Mapping[At, VoltageWaveforms]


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
