# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Step 7b's temporary parity scaffold (proposals/measurement_api.md, step 7,
7b), which 7h removes: the comparisons that hold the crate
`signoff_measure`, through the testonly extension `_step7b_parity`, to the
Python that it is to replace, which step7b_parity_test.py makes of Ledare's
own fixtures and framework_tests' step7b_transform_parity_test of real
blocks:

- the testbenches, operating_point.py's `current_probes`, `held_devices`,
  `metered`, `unit_bench`, `passive_bench` and `passive_analyses`, and
  `flat_devices`, each circuit to the byte;
- the readers, `read_currents`, `read_voltages`, `metered_currents`,
  `metered_voltages`, `passive_values`, channels.py's `channels_of` and
  entering.py's `period`, as simulation.py's `activity_terminals` takes
  it, each value to the bit;
- a spec of data's hooks, its testbenches and its use, simulation.py's
  `use_of` and `conditions_of`, against data_spec.py's class;
- a raw file's swept variable as rawfile.py reads it, or its RawFileError's
  words (`plots`), and `period` on a corpus at random (`periods`).

Each compares an outcome, a value or the error that it raised by its class
and its words (`outcome`), and counts what it compared where both gave the
same value, so that a refusal that both share counts as no comparison;
`readers` gives the readers that read alike."""

from __future__ import annotations

import math
import struct
import unittest
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from random import Random
from typing import Any

import numpy as np
import numpy.typing as npt

from ledare.circuit import circuit_pb2, devices
from ledare.layout.tech import Tech
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.signoff import channels
from ledare.signoff.electromigration import entering, simulation
from ledare.signoff.measure import _step7b_parity as rust
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry import operating_point
from ledare.sim import rawfile
from ledare.sim.compile import compile_pb2
from ledare.sim.simulator import Ac, Analysis, Op, Result
from ledare.spec.conditions import Condition
from ledare.spec.measurements.framework.protocol import condition_proto
from ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
    no_steering_reason,
)

# The Python's errors that the crate raises as their bases, by their
# names, and those that a check reports, whose words it gives.
_AS = {"SchematicError": "ValueError", "CircuitError": "ValueError"}
_REPORTED = ("ElectromigrationError", "RequirementError", "TechError")


@dataclass
class Count:
    """What the comparisons compared, by what, where both gave a value."""

    compared: dict[str, int] = field(default_factory=dict)

    def add(self, what: str) -> None:
        self.compared[what] = self.compared.get(what, 0) + 1


def outcome(call: Callable[[], Any], crate: bool) -> tuple[str, Any]:
    """("ok", what `call` gives), or ("error", "<class>: <words>"), or
    ("error", "reported: <words>") of what a check reports: of the crate's,
    as the extension words its error; of the Python's, by its class."""
    try:
        return ("ok", call())
    except Exception as error:  # noqa: BLE001 - every error is compared.
        words = str(error.args[0]) if error.args else ""
        if crate:
            return ("error", words)
        name = type(error).__name__
        if name in _REPORTED:
            return ("error", f"reported: {words}")
        return ("error", f"{_AS.get(name, name)}: {words}")


def _itself(found: Any) -> Any:
    return found


def same(
    case: unittest.TestCase,
    count: Count,
    what: str,
    python: Callable[[], Any],
    crate: Callable[[], Any],
    shape: Callable[[Any], Any] = _itself,
    shaped: Callable[[Any], Any] = _itself,
) -> bool:
    """Holds the crate's outcome of `what` to the Python's, each value
    shaped to compare, the Python's by `shape` and the crate's by `shaped`;
    counts it, and gives True, where both gave the same value, so that a
    refusal that both share, or a difference, counts as none."""
    found = outcome(python, crate=False)
    given = outcome(crate, crate=True)
    if found[0] == "ok":
        found = ("ok", shape(found[1]))
    if given[0] == "ok":
        given = ("ok", shaped(given[1]))
    with case.subTest(what=what):
        case.assertEqual(given, found)
    if found == given and found[0] == "ok":
        count.add(what)
        return True
    return False


def bits(value: float) -> str:
    """`value` to the bit, its sign of zero and its NaN too."""
    return struct.pack("<d", float(value)).hex()


Bits = list[tuple[str, list[tuple[str, str]]]]
WaveBits = list[tuple[str, list[tuple[str, list[str]]]]]


def held(found: Mapping[str, Mapping[str, float]]) -> Bits:
    """A DC state's values, by device and terminal in their order, each to
    the bit."""
    return [(d, [(t, bits(v)) for t, v in ts.items()]) for d, ts in found.items()]


def listed_held(found: Sequence[tuple[str, Sequence[tuple[str, float]]]]) -> Bits:
    """The crate's DC state's values, as `held` gives the Python's."""
    return [(d, [(t, bits(v)) for t, v in ts]) for d, ts in found]


def waves(found: Mapping[str, Mapping[str, npt.NDArray[np.float64]]]) -> WaveBits:
    """A transient's values, by device and terminal in their order."""
    return [
        (d, [(t, [bits(v) for v in values.tolist()]) for t, values in ts.items()])
        for d, ts in found.items()
    ]


def listed_waves(
    found: Sequence[tuple[str, Sequence[tuple[str, Sequence[float]]]]],
) -> WaveBits:
    """The crate's transient's values, as `waves` gives the Python's."""
    return [
        (d, [(t, [bits(v) for v in values]) for t, values in ts]) for d, ts in found
    ]


def raw(
    name: str, vectors: Sequence[tuple[str, Sequence[complex]]], is_complex: bool
) -> bytes:
    """A binary raw file of one plot, `name`, of `vectors`, as ngspice
    writes it."""
    points = len(vectors[0][1]) if vectors else 0
    header = (
        f"Title: * parity\nDate: now\nPlotname: {name}\n"
        f"Flags: {'complex' if is_complex else 'real'}\n"
        f"No. Variables: {len(vectors)}\nNo. Points: {points}\nVariables:\n"
    )
    header += "".join(f"\t{i}\t{n}\tvoltage\n" for i, (n, _) in enumerate(vectors))
    out = bytearray((header + "Binary:\n").encode())
    for at in range(points):
        for _, values in vectors:
            found = complex(values[at])
            out += struct.pack("<d", found.real)
            if is_complex:
                out += struct.pack("<d", found.imag)
    return bytes(out)


def result_of(found: bytes) -> Result:
    """The Python's `Result` of a raw file's one plot."""
    (plot,) = rawfile.read(found)
    return Result(Op(), plot)


def value(rng: Random) -> float:
    """A value at random, a zero of either sign at times."""
    return rng.choice([0.0, -0.0, rng.uniform(-5, 5), rng.uniform(-1e-3, 1e-3)])


def _vector(where: Sequence[str]) -> str:
    """The vector of a net at `where`, as `Result.v` names it."""
    return "v(" + ".".join([f"x{i}" for i in where[:-1]] + [where[-1]]) + ")"


def point(bench: Block, dut: Block, rng: Random) -> bytes:
    """An operating point of `bench` at random, of every net of the
    block's devices, as `held_devices` reads them."""
    names = sorted(
        {
            _vector(where)
            for _, _, nets in operating_point._flat_devices(bench, dut)
            for where in nets.values()
            if where != (GROUND,)
        }
    )
    return raw("Operating Point", [(n, [value(rng)]) for n in names], False)


def held_result(dut: Block, rng: Random) -> bytes:
    """The held devices' operating point at random, of each terminal's
    source's current and held net."""
    vectors: list[tuple[str, Sequence[complex]]] = []
    for k, (_, _, device) in enumerate(operating_point.flat_devices(dut)):
        for terminal, _ in devices.terminals(device):
            vectors.append((f"i(vv{k}_{terminal})", [value(rng)]))
            vectors.append((f"v(n{k}_{terminal})", [value(rng)]))
    return raw("Operating Point", vectors, False)


def metered_result(
    dut: Block, rng: Random, points: int, drop: int | None = None
) -> bytes:
    """A transient of the metered copy at random, of `points` times, a time
    twice among them, as a breakpoint gives, of each terminal's source's
    current and net, and each MOSFET's static drain current under its
    cell's subcircuit, but the `drop`th's."""
    times = [0.0, *sorted(rng.uniform(0, 1e-8) for _ in range(points - 1))]
    times[2] = times[1]
    vectors: list[tuple[str, Sequence[complex]]] = [("time", times)]
    for k, (_, _, device) in enumerate(operating_point.flat_devices(dut)):
        for terminal, _ in devices.terminals(device):
            vectors.append((f"i(vvmetered{k}_{terminal})", [value(rng) for _ in times]))
            vectors.append((f"v(metered{k}_{terminal})", [value(rng) for _ in times]))
        if devices.kind(device) == "mosfet" and k != drop:
            vectors.append((f"i(@m.xmetered{k}.m0[id])", [value(rng) for _ in times]))
    return raw("Transient Analysis", vectors, False)


def surrounded(dut: Block) -> Block:
    """A testbench of `dut` alone, each port on a net of its own, a
    ground's on the testbench's ground, and a source of 1 V beside it."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.place(
        "DUT",
        dut,
        {
            p.name: GROUND if p.role == circuit_pb2.Port.GROUND else f"p_{p.name}"
            for p in dut.module.ports
        },
    )
    netlist.add("VREF", parts.vsource(1.0), p="vref", n=GROUND)
    return netlist.build("surrounded", [ground(GROUND)])


def _bytes(block: Block) -> bytes:
    return block.package.SerializeToString(deterministic=True)


def transforms(
    case: unittest.TestCase, count: Count, bench: Block, dut: Block, rng: Random
) -> None:
    """`bench`'s testbenches of `dut`: its probes, its devices held at an
    operating point at random, and its metered copy, each circuit to the
    byte; and their readers, of results at random."""
    b, d = _bytes(bench), _bytes(dut)
    same(
        case,
        count,
        "current_probes",
        lambda: operating_point.current_probes(bench, dut),
        lambda: rust.current_probes(b, d),
    )
    found = point(bench, dut, rng)
    same(
        case,
        count,
        "held_devices",
        lambda: _bytes(operating_point.held_devices(bench, dut, result_of(found))),
        lambda: rust.held_devices(b, d, found),
    )
    same(
        case,
        count,
        "metered",
        lambda: _bytes(operating_point.metered(bench, dut)),
        lambda: rust.metered(b, d),
    )
    readers(case, count, bench, dut, held_result(dut, rng), metered_result(dut, rng, 7))


def readers(
    case: unittest.TestCase,
    count: Count,
    bench: Block,
    dut: Block,
    held_raw: bytes | None,
    metered_raw: bytes | None,
    period: tuple[float, float] | None = None,
) -> set[str]:
    """The readers of the held devices' operating point, `held_raw`, and of
    the metered copy's transient, `metered_raw`, over `period`, or, where
    none is given, from a time of the transient's and from between two to
    its end. Gives the readers that read alike, each where both gave its
    every value alike."""
    b, d = _bytes(bench), _bytes(dut)
    read: dict[str, bool] = {}

    def held_to(what: str, alike: bool) -> None:
        read[what] = read.get(what, True) and alike

    if held_raw is not None:
        result = result_of(held_raw)
        for what, python, crate in (
            ("read_currents", operating_point.read_currents, rust.read_currents),
            ("read_voltages", operating_point.read_voltages, rust.read_voltages),
        ):
            held_to(
                what,
                same(
                    case,
                    count,
                    what,
                    lambda python=python: python(bench, dut, result),
                    lambda crate=crate: crate(b, d, held_raw),
                    held,
                    listed_held,
                ),
            )
    if metered_raw is not None:
        tran = result_of(metered_raw)
        for what, python, crate in (
            (
                "metered_currents",
                operating_point.metered_currents,
                rust.metered_currents,
            ),
            (
                "metered_voltages",
                operating_point.metered_voltages,
                rust.metered_voltages,
            ),
        ):
            held_to(
                what,
                same(
                    case,
                    count,
                    what,
                    lambda python=python: python(bench, dut, tran),
                    lambda crate=crate: crate(b, d, metered_raw),
                    waves,
                    listed_waves,
                ),
            )
        x = [float(t) for t in tran.x]
        periods = (
            [period]
            if period is not None
            else [(x[len(x) // 2], x[-1]), ((x[1] + x[-2]) / 2, x[-1])]
        )
        for start, stop in periods:
            for kind, crate in (
                ("currents", rust.metered_currents),
                ("voltages", rust.metered_voltages),
            ):
                held_to(
                    f"period of {kind}",
                    same(
                        case,
                        count,
                        f"period of {kind}",
                        lambda kind=kind, start=start, stop=stop: _terminals_of(
                            simulation.activity_terminals(
                                bench, dut, tran, start, stop
                            ),
                            kind,
                        ),
                        lambda crate=crate, start=start, stop=stop: rust.period(
                            rust.swept(metered_raw),
                            crate(b, d, metered_raw),
                            start,
                            stop,
                        ),
                        shaped=_period_bits,
                    ),
                )
            held_to(
                "channels_of",
                same(
                    case,
                    count,
                    "channels_of",
                    lambda start=start, stop=stop: _channels(
                        channels.channels_of(bench, dut, tran, start, stop)
                    ),
                    lambda start=start, stop=stop: rust.channels_of(
                        b, d, metered_raw, start, stop
                    ),
                    shaped=_channel_bits,
                ),
            )
    return {what for what, alike in read.items() if alike}


def _period_bits(found: Any) -> tuple[list[str], list[Any]]:
    times, values = found
    return (
        [bits(t) for t in times],
        sorted(
            (d, sorted((t, [bits(v) for v in vs]) for t, vs in ts)) for d, ts in values
        ),
    )


def _channel_bits(found: Any) -> tuple[list[str], list[Any]]:
    times, values = found
    return (
        [bits(t) for t in times],
        sorted(
            (f, [bits(v) for v in a], [bits(v) for v in dv], [bits(v) for v in s])
            for f, a, dv, s in values
        ),
    )


def _terminals_of(found: Any, kind: str) -> tuple[list[str], list[Any]]:
    """An activity's period's times and its terminals' `kind`, to the bit,
    by device and terminal sorted, as the proto's maps hold them."""
    if kind == "currents":
        values = {
            d: {t: list(s.amperes) for t, s in ts.terminals.items()}
            for d, ts in found.currents.items()
        }
    else:
        values = {
            d: {t: list(s.volts) for t, s in ts.terminals.items()}
            for d, ts in found.voltages.items()
        }
    return (
        [bits(t) for t in found.times],
        sorted(
            (d, sorted((t, [bits(v) for v in vs]) for t, vs in ts.items()))
            for d, ts in values.items()
        ),
    )


def _channels(found: Any) -> tuple[list[str], list[Any]]:
    """The channels of a period, to the bit, by device sorted."""
    return (
        [bits(t) for t in found.times],
        sorted(
            (
                f,
                [bits(v) for v in c.amperes],
                [bits(v) for v in c.drain_volts],
                [bits(v) for v in c.source_volts],
            )
            for f, c in found.channels.items()
        ),
    )


def flat(case: unittest.TestCase, count: Count, dut: Block) -> None:
    """The block's devices, each by its flat name, the instances that place
    it and its bytes."""
    same(
        case,
        count,
        "flat_devices",
        lambda: [
            (n, list(i), dv.SerializeToString(deterministic=True))
            for n, i, dv in operating_point.flat_devices(dut)
        ],
        lambda: [(n, i, bytes(dv)) for n, i, dv in rust.flat_devices(_bytes(dut))],
    )


def _analysis_proto(analysis: Analysis) -> bytes:
    """A passive bench's analysis as the deck compiler takes it."""
    if isinstance(analysis, Op):
        found = compile_pb2.Analysis(op=compile_pb2.Op())
    else:
        assert isinstance(analysis, Ac)
        found = compile_pb2.Analysis(
            ac=compile_pb2.Ac(
                start=Quantity(value=analysis.start_hz, unit="Hz"),
                stop=Quantity(value=analysis.stop_hz, unit="Hz"),
                points_per_decade=analysis.points_per_decade,
            )
        )
    return found.SerializeToString(deterministic=True)


def units(
    case: unittest.TestCase, count: Count, unit: circuit_pb2.Mosfet, amperes: float
) -> None:
    """A MOSFET unit's testbench at `amperes`."""
    same(
        case,
        count,
        "unit_bench",
        lambda: _bytes(operating_point.unit_bench(unit, amperes)),
        lambda: rust.unit_bench(unit.SerializeToString(deterministic=True), amperes),
    )


def passives(
    case: unittest.TestCase, count: Count, unit: circuit_pb2.Device, rng: Random
) -> None:
    """A passive unit's testbench, its analysis, and its two units' values
    read of results at random of its analysis, one with no current."""
    u = unit.SerializeToString(deterministic=True)
    same(
        case,
        count,
        "passive_bench",
        lambda: _bytes(operating_point.passive_bench(unit)),
        lambda: rust.passive_bench(u),
    )
    same(
        case,
        count,
        "passive_analyses",
        lambda: [_analysis_proto(a) for a in operating_point.passive_analyses(unit)],
        lambda: [bytes(a) for a in rust.passive_analyses(u)],
    )
    is_complex = unit.WhichOneof("kind") == "pdk_capacitor"
    for zero in (False, True):
        currents = [complex(0.0 if zero else value(rng), value(rng)) for _ in range(2)]
        vectors: list[tuple[str, Sequence[complex]]] = (
            [("frequency", [1e6]), ("i(vv1)", [currents[0]]), ("i(vv2)", [currents[1]])]
            if is_complex
            else [("i(vv1)", [currents[0].real]), ("i(vv2)", [currents[1].real])]
        )
        found = raw(
            "AC Analysis" if is_complex else "Operating Point", vectors, is_complex
        )
        same(
            case,
            count,
            "passive_values",
            lambda found=found: tuple(
                bits(v) for v in operating_point.passive_values(unit, result_of(found))
            ),
            lambda found=found: rust.passive_values(u, found),
            shaped=lambda got: tuple(bits(v) for v in got),
        )


def _held(condition: Condition) -> tuple[str, str, float, float, float, str]:
    return (
        condition.corner,
        condition.passive_corner,
        condition.temperature_c,
        condition.supply_scale,
        condition.vdd,
        condition.describe(),
    )


def _use(found: PoolReadings.Use | None) -> bytes | None:
    return None if found is None else found.SerializeToString(deterministic=True)


def hooks(
    case: unittest.TestCase,
    count: Count,
    hooked: Any,
    spec: Spec[Any, Any],
    tech: Tech,
    target: str,
    answers: bytes | None,
    rng: Random,
) -> list[Condition]:
    """A spec of data's hooks, `hooked` (the extension's `Hooks`), held to
    `spec`, data_spec.py's class's: what it declares; its use, and the
    conditions at which the check simulates its hooks, held to `tech`'s
    limits, which `answers` fill; and at each, each hook's testbench and
    its testbenches and readers. Gives the conditions."""
    kind = type(spec)
    states = dc_states(kind)
    switching = activities(kind)
    same(
        case,
        count,
        "declared",
        lambda: (
            [(s.name, s.typical, s.steered) for s in states],
            [(a.name, list(a.steered)) for a in switching],
            no_operating_point_reason(kind),
            no_activity_reason(kind),
            no_steering_reason(kind),
        ),
        lambda: hooked.declared(),
    )
    same(
        case,
        count,
        "use_of",
        lambda: _use(simulation.use_of(spec, target, tech.name)),
        lambda: None if (found := hooked.use_of(target)) is None else bytes(found),
    )
    found = same(
        case,
        count,
        "conditions_of",
        lambda: [_held(c) for c in simulation.conditions_of(spec, tech, target)],
        lambda: hooked.conditions_of(target, answers),
    )
    conditions = simulation.conditions_of(spec, tech, target) if found else []
    for condition in conditions:
        at = _held(condition)
        same(
            case,
            count,
            "condition_proto",
            lambda: condition_proto(condition).SerializeToString(deterministic=True),
            lambda: rust.condition_proto(at),
            shaped=bytes,
        )
        for state in states:
            bench = state.testbench(spec, condition)
            same(
                case,
                count,
                "dc_state",
                lambda: compile_pb2.Fixture(testbench=bench.package).SerializeToString(
                    deterministic=True
                ),
                lambda: hooked.dc_state(state.name, at),
                shaped=bytes,
            )
            transforms(case, count, bench, spec.dut, rng)
        for activity in switching:
            built = activity.activity(spec, condition)
            same(
                case,
                count,
                "activity",
                lambda: (
                    compile_pb2.Fixture(
                        testbench=built.testbench.package
                    ).SerializeToString(deterministic=True),
                    built.transient.stop_s,
                    built.transient.step_s,
                    built.transient.max_step_s,
                    built.period_s,
                ),
                lambda: hooked.activity(activity.name, at),
                shaped=lambda got: (bytes(got[0]), *got[1:]),
            )
            transforms(case, count, built.testbench, spec.dut, rng)
    return conditions


def plots(case: unittest.TestCase, count: Count, found: bytes) -> None:
    """A raw file's swept variable, as `Result.x` reads it of the plot that
    rawfile.py reads, a complex plot's too, each value to the bit; or the
    RawFileError that refuses the file, by its words."""
    same(
        case,
        count,
        "swept",
        lambda: [bits(v) for v in result_of(found).x.tolist()],
        lambda: rust.swept(found),
        shaped=lambda got: [bits(v) for v in got],
    )


def periods(case: unittest.TestCase, count: Count, rng: Random, cases: int) -> None:
    """`period` of transients at random, against entering.py's: times
    increasing, a time twice at times; values finite, zeros of either sign,
    infinities and NaN; periods from a time, from between two, from before
    the first and to past the last, and empty."""
    pool = [0.0, -0.0, float("inf"), float("-inf"), float("nan"), 1.0, -2.5]
    for _ in range(cases):
        points = rng.randint(1, 6)
        times = sorted(
            rng.choice([0.0, 1.0, 2.0, 3.0, rng.uniform(0, 4)]) for _ in range(points)
        )
        # Half of the transients' values finite alone.
        chosen = pool if rng.random() < 0.5 else [0.0, -0.0, 1.0, -2.5]
        series = {
            "M1": {
                t: [rng.choice([*chosen, rng.uniform(-1, 1)]) for _ in times]
                for t in ("d", "s")
            }
        }
        start = rng.choice([*times, rng.uniform(-1, 5), (times[0] + times[-1]) / 2])
        stop = rng.choice(
            [times[-1], start, times[-1] + 1.0, rng.uniform(start, times[-1] + 0.5)]
        )
        finite = all(
            math.isfinite(v) for ts in series.values() for vs in ts.values() for v in vs
        )
        same(
            case,
            count,
            "period" if finite else "period of infinities or NaN",
            lambda times=times, series=series, start=start, stop=stop: _bits_of_period(
                period_of(np.array(times), series, start, stop)
            ),
            lambda times=times, series=series, start=start, stop=stop: rust.period(
                times, [(d, list(ts.items())) for d, ts in series.items()], start, stop
            ),
            shaped=_period_bits,
        )


def period_of(
    times: npt.NDArray[np.float64],
    series: Mapping[str, Mapping[str, Sequence[float]]],
    start: float,
    stop: float,
) -> Any:
    """entering.py's `period` of `series`, each a NumPy array."""
    return entering.period(
        times,
        {
            d: {t: np.array(v, dtype=np.float64) for t, v in ts.items()}
            for d, ts in series.items()
        },
        start,
        stop,
    )


def _bits_of_period(found: Any) -> tuple[list[str], list[Any]]:
    times, values = found
    return (
        [bits(t) for t in times.tolist()],
        sorted(
            (d, sorted((t, [bits(v) for v in vs.tolist()]) for t, vs in ts.items()))
            for d, ts in values.items()
        ),
    )
