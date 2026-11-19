"""The current through each MOSFET's channel over each activity's period,
which the hot carrier check reads (signoff/hot_carriers/hot_carriers.py),
from a pool of the
check's own (`catalog`): a transient of the activity's testbench with the
block's devices metered, as the electromigration check's pool simulates it
(ledare/signoff/electromigration/simulation.py's `_ActivityTerminals`),
at each of the same conditions, whose deck also saves every device's
currents (`savecurrents_bsim4`), each device's static drain current among
them, `@m...[id]`, the channel's, without the charge currents of its
capacitances, which the terminals' currents carry too.

Of a BSIM4 device, which both PDKs' MOSFETs are (level 54, version 4.5,
which ngspice simulates as BSIM4v5), `id` is the instance's `cd`
(b4v5.c: `OP("id", BSIM4v5_CD, ...)`; b4v5ask.c: `BSIM4v5cd` times the
device's multiplier), which the load sets once, to `cdrain`, the drain
current of the model's static equations, `Ids * Vdseff`, by its fingers
(b4v5ld.c), apart from the currents that it stamps beside it: the
junctions', GIDL's, the substrate's and the charges' (`Idtot = cd + csub -
cbd ...`). It is a magnitude, as the model swaps the drain and the source
where V_DS is negative (`mode = -1`), so the channel's current runs from
the higher of them to the lower: from the drain to the source where V_DS
is positive. At an operating point ngspice writes no device's current, and
no charge flows, so the DC states' channel currents are their terminals'
(signoff/hot_carriers/hot_carriers.py's `through`), from the
electromigration check's pool.

The deck is the simulator's (`Simulation.lowered`), with
`.options savecurrents_bsim4` before its control section, by which ngspice
saves each MOSFET's BSIM4 currents beside what the deck saves (src/
frontend/inp.c, `inp_savecurrents`): `id` with the junctions', GIDL's,
the substrate's and the gate's. Its plain `savecurrents` saves `is`, `ig`
and `ib` too, which a BSIM4 device has none of, so that they stay empty
and the deck's `write` fails where nothing else of the device fills them
(the transient figures' tests' transistor's did). So no other request's
deck changes, nor any action that simulates one. A device's vector is
found by its metered instance, the first instance of its path, whatever
the PDK's cell names inside it (`channel_vector`), so that this names no
PDK; a PDK whose MOSFETs are no BSIM4 devices would need another option.
"""

from __future__ import annotations

import dataclasses
import re
import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import numpy as np
import numpy.typing as npt

from ledare.signoff.channels_pb2 import ActivityChannels
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import period
from ledare.signoff.symmetry import operating_point
from ledare.sim import session_pb2
from ledare.sim.simulator import Lowered, Result
from ledare.spec import preparation, preparation_pb2
from ledare.spec.bench import (
    Bench,
    BenchUse,
    MeasurementData,
    Simulation,
    measurement,
    use,
)
from ledare.spec.conditions import Condition
from ledare.spec.spec import DeclaredActivity, Spec, activities

# A device's current or a terminal's voltage at each time of a period.
Series = npt.NDArray[np.float64]

# What the deck gains: ngspice's option that saves each BSIM4 device's
# currents, before its control section.
_OPTION = ".options savecurrents_bsim4\n"
_CONTROL = "\n.control\n"


class ChannelsError(ValueError):
    """A deck or a result that the channels' bench can't read."""


def channel_deck(deck: str) -> str:
    """`deck`, a transient's of the metered testbench, saving every
    device's currents too (`savecurrents_bsim4`). Raises ChannelsError for a
    deck without one control section."""
    if deck.count(_CONTROL) != 1:
        raise ChannelsError("a channels' deck has one control section")
    return deck.replace(_CONTROL, "\n" + _OPTION + _CONTROL[1:])


@dataclass(frozen=True)
class ChannelSimulation(Simulation):
    """A simulation whose request saves every device's currents too
    (`channel_deck`)."""

    def lowered(self) -> Lowered:
        found = super().lowered()
        if found.shared:
            raise ChannelsError("a channels' simulation shares no session")
        request = session_pb2.SessionRequest()
        request.CopyFrom(found.request)
        request.deck = channel_deck(request.deck)
        return dataclasses.replace(found, request=request)


def channel_vector(names: Sequence[str], k: int) -> str:
    """Of `names`, a result's vectors, the static drain current of the
    device that the metered testbench places as its `k`th
    (`operating_point.metered`), `i(@m.xmetered<k>.<cell's device>[id])`
    of a cell that is a subcircuit, `i(@mmetered<k>[id])` of one that
    isn't. Raises ChannelsError where none is, or several are, as a cell of
    two MOSFETs would give."""
    instance = re.compile(rf"(i\()?@m\.?x?metered{k}(\.[^\[]*)?\[id\](?(1)\))")
    found = [name for name in names if instance.fullmatch(name)]
    if len(found) != 1:
        raise ChannelsError(
            f"the metered device {k} has {len(found)} channel currents, not one: "
            f"{', '.join(found) or 'none'}"
        )
    return found[0]


@dataclass(frozen=True)
class Channels:
    """A period of an activity: at each of `times`, in seconds, which run
    from the period's start to its end, each MOSFET's current through its
    channel, positive from its drain to its source (`amperes`), and its
    terminals' voltages (`volts`), by its name in the block's flat
    netlist."""

    times: Series
    amperes: Mapping[str, Series]
    volts: Mapping[str, Mapping[str, Series]]


def channels_of(
    bench: Any, dut: Any, result: Result, start: float, stop: float
) -> ActivityChannels:
    """Each MOSFET's channel current and terminals' voltages over the
    period from `start` to `stop` of `result`, a transient of the metered
    copy of testbench `bench` (`operating_point.metered`), whose device
    under test is `dut`: its static drain current, a magnitude, signed by
    its V_DS, as the channel's current runs from the higher of its drain
    and its source to the lower; as the channels' measurement gives them,
    which `channels_from` reads."""
    volts = operating_point.metered_voltages(bench, dut, result)
    names = list(result.plot.vectors)
    series: dict[str, dict[str, Series]] = {}
    for k, (flat, terminals) in enumerate(volts.items()):
        if "d" not in terminals:
            continue
        drain = np.abs(np.real(result.plot.vectors[channel_vector(names, k)]))
        vds = terminals["d"] - terminals["s"]
        series[flat] = {
            "id": (np.sign(vds) * drain).astype(np.float64),
            "d": terminals["d"],
            "s": terminals["s"],
        }
    times, kept = period(result.x, series, start, stop)
    found = ActivityChannels(times=times.tolist())
    for flat, channel in kept.items():
        into = found.channels[flat]
        into.amperes.extend(channel["id"].tolist())
        into.drain_volts.extend(channel["d"].tolist())
        into.source_volts.extend(channel["s"].tolist())
    return found


def _array(values: Sequence[float]) -> Series:
    """A message's repeated doubles as an array, by `fromiter`, which reads
    upb's container about a third faster than `np.array`."""
    return np.fromiter(values, dtype=np.float64, count=len(values))


def channels_from(found: ActivityChannels) -> Channels:
    """The channels that the channels' measurement gives, `found`, as the
    hot carrier check reads them, by device in the order of their names."""
    kept = sorted(found.channels.items())
    return Channels(
        _array(found.times),
        {flat: _array(channel.amperes) for flat, channel in kept},
        {
            flat: {"d": _array(channel.drain_volts), "s": _array(channel.source_volts)}
            for flat, channel in kept
        },
    )


def _activity(spec: Spec[Any, Any], name: str) -> DeclaredActivity:
    return next(a for a in activities(type(spec)) if a.name == name)


class _ActivityChannels(Bench):
    """Each MOSFET's channel current over a period of a block's
    activities, at one condition: the electromigration check's transient
    of the metered testbench, saving every device's currents too
    (`ChannelSimulation`). The check declares one for each of its
    conditions (`catalog`)."""

    def __init__(self, spec: Spec[Any, Any], condition: Condition) -> None:
        self.spec = spec
        self.condition = condition

    def _prepare(self, name: str) -> Simulation:
        built = _activity(self.spec, name).activity(self.spec, self.condition)
        return ChannelSimulation(
            operating_point.metered(built.testbench, self.spec.dut),
            self.condition,
            (built.transient,),
        )

    @measurement(prepare=_prepare, result=ActivityChannels)
    def channels(self, data: MeasurementData, name: str) -> ActivityChannels:
        """Each MOSFET's channel current and terminals' voltages over the
        period that the activity's transient ends with."""
        built = _activity(self.spec, name).activity(self.spec, self.condition)
        return channels_of(
            built.testbench,
            self.spec.dut,
            data.sessions[0][0],
            built.start_s,
            built.transient.stop_s,
        )


def catalog(
    spec: Spec[Any, Any] | None, conditions: Sequence[Condition]
) -> preparation.Catalog:
    """The simulations of the activities that `spec` declares, at each of
    `conditions` (the electromigration check's `conditions_of`), a bench
    each; none without an activity."""
    if spec is None or not conditions:
        return preparation.Catalog.empty()
    switching = [
        _ActivityChannels.channels.call(a.name) for a in activities(type(spec))
    ]
    if not switching:
        return preparation.Catalog.empty()
    uses: list[BenchUse[Any]] = [
        use(_ActivityChannels(spec, condition), *switching) for condition in conditions
    ]
    return preparation.Catalog.for_bench(*uses)


def readings(spec: Spec[Any, Any], benches: Sequence[object]) -> dict[At, Channels]:
    """Each activity's channels at each condition, from `catalog`'s
    benches, bound to the pool's results."""
    switching = [found.name for found in activities(type(spec))]
    found: dict[At, Channels] = {}
    for bench in benches:
        assert isinstance(bench, _ActivityChannels)
        for name in switching:
            at = At(name, bench.condition.describe())
            if at in found:
                raise ChannelsError(f"{at.describe()} is simulated twice")
            found[at] = channels_from(bench.channels(name))
    return found


def bound(
    planned: preparation_pb2.Preparation,
    results: preparation.Results,
    spec: Spec[Any, Any],
    conditions: Sequence[Condition],
) -> dict[At, Channels]:
    """Each activity's channels at `conditions`, from the pool's plan and
    results, which must be `catalog`'s."""
    found = catalog(spec, conditions)
    found.validate(planned, complete=True)
    return readings(spec, found.bind(("bench", 0), planned, results))


def simulated(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Channels]:
    """Each activity's channels at each of `conditions`, simulated in
    process, as tests and a sweep simulate them."""
    found = catalog(spec, conditions)
    if not found.entries:
        return {}
    with tempfile.TemporaryDirectory(prefix="ledare-channels-") as directory:
        planned, results = preparation.local(found, Path(directory))
        return readings(spec, found.bind(("bench", 0), planned, results))
