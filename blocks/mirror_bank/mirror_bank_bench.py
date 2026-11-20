"""Measurements of the mirror bank.

An ideal current source feeds the reference current into `ibias`, and a
voltage source holds every output at one voltage, through a 0 V source of
its own that measures its current. In an output-step measurement one of
those sources ramps its output, while the others stay at one voltage, half
the supply by default (the spec gives the outputs' nominal voltage).

The bench holds its fixtures, its preparations and its readers apart
(decisions/specs.md, "A bench holds its fixtures, its preparations and its
readers apart, ..."): `testbench` and `output_step_testbench` build the
testbenches from the bench's configuration, the DUT, the condition and the
reference current, and from their own arguments; each preparation names a
fixture and its analyses; and each reader reads its measurement's
parameters and its data alone, its `self` an `object`, so that ty refuses
any reading of the bench. The reference current, against which the readers
take the outputs' ratios and spans, the outputs' weights, read from the
DUT's circuit (`outputs`), and the supply, to which the output curve is
kept, are parameters of the measurements that read them, which the bench's
configuration fixes, so each is private, `_operating_point` and
`_output_curve`, and the bench's method of its name, the call that a spec
declares, binds them.
"""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence

import numpy as np

from blocks.mirror_bank.mirror_bank_pb2 import (
    OperatingPoint,
    OutputCurve,
    OutputResponse,
    OutputSpan,
    OutputStep,
)
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Dc, Op, Tran
from ledare.spec.bench import (
    Bench,
    MeasurementCall,
    MeasurementData,
    Simulation,
    measurement,
)
from ledare.spec.conditions import Condition

# The 0 V source that measures each output's current, by output net.
_AMMETERS = {"outa": "AA", "outb": "AB", "outc": "AC", "outd": "AD"}

# The schematic's reference, the diode-connected M0, and its outputs' transistors,
# in the outputs' order, outa to outd.
_REFERENCE = "M0"
_OUTPUT_TRANSISTORS = ("M1", "M2", "M3", "M4")

# The step of the output voltage in a sweep, in volts: the compliance is
# interpolated between steps, to well within a millivolt.
_SWEEP_STEP = 10e-3


def outputs(dut: Block) -> tuple[tuple[str, int], ...]:
    """The bank's outputs, outa to outd, each its net and its weight, read
    from `dut`'s circuit, an extracted block's from its source schematic's
    (decisions/schematics.md, "Python imports the generator of a schematic
    file from a module that the build writes, ..."): M1 to M4's drains'
    nets, and each one's multiplier over M0's, a whole number, as every
    transistor is copies of one unit."""
    module = (dut.schematic or dut).module
    devices = {device.name: device.mosfet for device in module.netlist.devices}
    reference = devices[_REFERENCE].multiplier
    found: list[tuple[str, int]] = []
    for name in _OUTPUT_TRANSISTORS:
        weight, rest = divmod(devices[name].multiplier, reference)
        if rest:
            raise ValueError(
                f"{name}'s multiplier, {devices[name].multiplier}, is no whole "
                f"number of {_REFERENCE}'s, {reference}"
            )
        found.append((devices[name].d, weight))
    return tuple(found)


def _ramp_end(rise_s: float) -> float:
    """When an output step's ramp ends, in seconds: the initial operating
    point is held for twenty ramp times, then the ramp takes `rise_s`."""
    start = 20 * rise_s
    return start + rise_s


def _span(
    voltage: np.ndarray, current: np.ndarray, nominal: float, fraction: float
) -> tuple[float, float]:
    """The voltages between which `current` is within `fraction` of
    `nominal` amperes, around half the sweep: from where it last rises into
    that band below it to where it first leaves it above, interpolated.
    Both are half the sweep if it is outside the band there."""
    error = np.abs(current / nominal - 1) - fraction
    middle = int(np.argmin(np.abs(voltage - voltage[-1] / 2)))
    if error[middle] > 0:
        return float(voltage[middle]), float(voltage[middle])

    def edge(step: int) -> float:
        k = middle
        while 0 <= k + step < len(voltage) and error[k + step] <= 0:
            k += step
        if not 0 <= k + step < len(voltage):
            return float(voltage[k])
        # Where the error crosses the band's edge between k and k + step.
        e0, e1 = error[k], error[k + step]
        v0, v1 = voltage[k], voltage[k + step]
        return float(v0 + (v1 - v0) * e0 / (e0 - e1))

    return edge(-1), edge(1)


def step_response(
    output: str,
    time: np.ndarray,
    voltage: np.ndarray,
    bias_voltage: np.ndarray,
    currents: Mapping[str, np.ndarray],
    sample_s: Sequence[float] = (),
    fractions: Sequence[float] = (),
) -> OutputStep:
    """The bank's response to a ramp on `output`, from its waveforms:
    `time` in seconds from the ramp's end, the stepped output's `voltage`,
    ibias's `bias_voltage` and each output's current by its net, positive
    into the bank. Each output's error at each of `sample_s`, which must
    be in the observation window, and its settling within each of
    `fractions` of its initial current, which must be finite and
    positive. An output whose initial current is 0 or not finite, whose
    fractional error is undefined, keeps its current but has none of
    these figures, and the others keep theirs."""
    last = float(time[-1])
    for after_s in sample_s:
        # Subtracting the ramp's end from the simulator's stop time can
        # round the observation window's endpoint by a few ulps.
        if not 0 <= after_s or (
            after_s > last and not math.isclose(after_s, last, rel_tol=1e-12)
        ):
            raise ValueError("after_s must be within the observation window")
    for fraction in fractions:
        if not math.isfinite(fraction) or fraction <= 0:
            raise ValueError("fraction must be finite and positive")
    responses: dict[str, OutputResponse] = {}
    for net, current in currents.items():
        response = OutputResponse(current=current)
        initial = float(current[0])
        if math.isfinite(initial) and initial != 0:
            for after_s in sample_s:
                error = analysis.value_at(time, current, after_s) / initial - 1
                response.error.add(value=error, unit="1")
                response.absolute_error.add(value=abs(error), unit="1")
            for fraction in fractions:
                response.settling.add(
                    value=analysis.settling_time(
                        time, current, initial, abs(initial) * fraction
                    ),
                    unit="s",
                )
        responses[net] = response
    return OutputStep(
        output=output,
        time=time,
        voltage=voltage,
        bias_voltage=bias_voltage,
        bias_kick=Quantity(
            value=float(np.max(np.abs(bias_voltage - bias_voltage[0]))), unit="V"
        ),
        outputs=responses,
    )


class MirrorBankBench(Bench):
    def __init__(self, dut: Block, condition: Condition, reference: float) -> None:
        self.dut = dut
        self.condition = condition
        self.reference = reference

    def testbench(self, output_voltage: float) -> Block:
        """The bank fed the reference current, with every output at
        `output_voltage`."""
        netlist = self._netlist(output_voltage)
        for net, source in _AMMETERS.items():
            netlist.add(source, parts.vsource(0.0), p="vo", n=net)
        return netlist.build("testbench", [ground(GROUND)])

    def _netlist(self, output_voltage: float) -> Netlist:
        """The bank and its bias, before adding the output-current probes."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add(
            "DUT",
            self.dut,
            ibias="ibias",
            outa="outa",
            outb="outb",
            outc="outc",
            outd="outd",
            vss=GROUND,
        )
        netlist.add("IBIAS", parts.isource(self.reference), p=GROUND, n="ibias")
        netlist.add("VOUT", parts.vsource(output_voltage), p="vo", n=GROUND)
        return netlist

    def _prepare_operating_point(
        self,
        output_voltage: float,
        reference: float,
        weights: tuple[tuple[str, int], ...],
    ) -> Simulation:
        """The operating point with every output at `output_voltage`;
        `reference` and `weights` are the reader's alone."""
        return Simulation(
            bench=self.testbench(output_voltage),
            condition=self.condition,
            analyses=[Op()],
        )

    @measurement(prepare=_prepare_operating_point, result=OperatingPoint)
    def _operating_point(
        self: object,
        data: MeasurementData,
        output_voltage: float,
        reference: float,
        weights: tuple[tuple[str, int], ...],
    ) -> OperatingPoint:
        """The outputs' currents with every output at `output_voltage`, and
        their ratios to `reference`, the reference current, in amperes, and
        to their nominal currents, each output's weight in `weights`, net and
        weight in the outputs' order, times the reference current."""
        (result,) = data.sessions[0]
        currents = {net: result.scalar_i(source) for net, source in _AMMETERS.items()}
        return OperatingPoint(
            currents={net: Quantity(value=i, unit="A") for net, i in currents.items()},
            input_voltage=Quantity(value=result.scalar_v("ibias"), unit="V"),
            ratios={
                net: Quantity(value=i / reference, unit="A/A")
                for net, i in currents.items()
            },
            normalized_ratios={
                net: Quantity(value=currents[net] / (weight * reference), unit="1")
                for net, weight in weights
            },
            total_current=Quantity(value=reference + sum(currents.values()), unit="A"),
        )

    def operating_point(
        self, output_voltage: float
    ) -> MeasurementCall[MirrorBankBench, OperatingPoint]:
        """`_operating_point` with every output at `output_voltage`, which
        the spec gives, against the bench's reference current and the DUT's
        outputs' weights, which it binds: the call that a spec declares."""
        return MirrorBankBench._operating_point.call(
            output_voltage, reference=self.reference, weights=outputs(self.dut)
        )

    def _prepare_output_curve(
        self,
        stop: float | None = None,
        *,
        fraction: float | None = None,
        reference: float,
        weights: tuple[tuple[str, int], ...],
        supply: float,
    ) -> Simulation:
        """The outputs swept from 0 to `supply`, or to `stop` if that is
        higher; `fraction`, `reference` and `weights` are the reader's
        alone."""
        return Simulation(
            bench=self.testbench(0.0),
            condition=self.condition,
            analyses=[Dc("VOUT", 0.0, max(supply, stop or supply), _SWEEP_STEP)],
        )

    @measurement(prepare=_prepare_output_curve, result=OutputCurve)
    def _output_curve(
        self: object,
        data: MeasurementData,
        stop: float | None = None,
        *,
        fraction: float | None = None,
        reference: float,
        weights: tuple[tuple[str, int], ...],
        supply: float,
    ) -> OutputCurve:
        """The outputs' currents with every output swept from 0 to
        `supply`, in volts, and with a `fraction`, the voltages between
        which each sinks within it of its nominal current, its weight in
        `weights`, net and weight in the outputs' order, times `reference`,
        the reference current, in amperes. The simulation
        sweeps them to `stop` volts if that is higher: the bench has no
        supply, so conditions that differ only in the supply then simulate
        the same deck, which the simulator runs once."""
        (result,) = data.sessions[0]
        # The points up to the supply, which are a whole number of steps.
        kept = result.x <= supply + _SWEEP_STEP / 2
        voltage = result.x[kept]
        curve = OutputCurve(voltage=voltage)
        for net, weight in weights:
            current = np.real(result.i(_AMMETERS[net])).astype(np.float64)[kept]
            span = OutputSpan(current=current)
            if fraction is not None:
                low, high = _span(voltage, current, weight * reference, fraction)
                span.low.CopyFrom(Quantity(value=low, unit="V"))
                span.high.CopyFrom(Quantity(value=high, unit="V"))
            curve.outputs[net].CopyFrom(span)
        return curve

    def output_curve(
        self, stop: float | None = None, *, fraction: float | None = None
    ) -> MeasurementCall[MirrorBankBench, OutputCurve]:
        """`_output_curve` to `stop` and with `fraction`, which the spec
        gives, from the bench's reference current, with the DUT's outputs'
        weights, to its supply, the condition's, which it binds: the call
        that a spec declares."""
        return MirrorBankBench._output_curve.call(
            stop,
            fraction=fraction,
            reference=self.reference,
            weights=outputs(self.dut),
            supply=self.condition.vdd,
        )

    def output_step_testbench(
        self,
        output: str,
        before_v: float,
        after_v: float,
        rise_s: float,
        held_v: float,
    ) -> Block:
        """The bank fed the reference current, `output` held at `before_v`
        for twenty ramp times and then ramped to `after_v` in `rise_s`, the
        other outputs held at `held_v`."""
        start = 20 * rise_s
        end = _ramp_end(rise_s)
        probe = parts.vsource(
            held_v - before_v,
            transient=[
                (0.0, held_v - before_v),
                (start, held_v - before_v),
                (end, held_v - after_v),
            ],
        )
        netlist = self._netlist(held_v)
        for net, source in _AMMETERS.items():
            netlist.add(
                source, probe if net == output else parts.vsource(0.0), p="vo", n=net
            )
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_output_step(
        self,
        output: str,
        before_v: float,
        after_v: float,
        rise_s: float,
        observe_s: float,
        *,
        held_v: float | None = None,
        max_step_s: float | None = None,
        sample_s: tuple[float, ...] = (),
        fractions: tuple[float, ...] = (),
    ) -> Simulation:
        if output not in _AMMETERS:
            raise ValueError(
                f"unknown output {output!r}; choose one of {tuple(_AMMETERS)}"
            )
        level = self.condition.vdd / 2 if held_v is None else held_v
        if not all(math.isfinite(v) for v in (before_v, after_v, level)):
            raise ValueError("output voltages must be finite")
        if not all(math.isfinite(t) and t > 0 for t in (rise_s, observe_s)):
            raise ValueError("rise_s and observe_s must be finite and positive")
        if max_step_s is not None and (
            not math.isfinite(max_step_s) or max_step_s <= 0
        ):
            raise ValueError("max_step_s must be finite and positive")
        end = _ramp_end(rise_s)
        maximum = min(rise_s / 10, observe_s / 1000)
        if max_step_s is not None:
            maximum = min(maximum, max_step_s)
        return Simulation(
            bench=self.output_step_testbench(output, before_v, after_v, rise_s, level),
            condition=self.condition,
            analyses=(
                Tran(min(rise_s / 50, maximum), end + observe_s, max_step_s=maximum),
            ),
        )

    @measurement(prepare=_prepare_output_step, result=OutputStep)
    def output_step(
        self: object,
        data: MeasurementData,
        output: str,
        before_v: float,
        after_v: float,
        rise_s: float,
        observe_s: float,
        *,
        held_v: float | None = None,
        max_step_s: float | None = None,
        sample_s: tuple[float, ...] = (),
        fractions: tuple[float, ...] = (),
    ) -> OutputStep:
        """Ramp `output` from `before_v` to `after_v`, either direction,
        in `rise_s`, with the other outputs held at `held_v`, half the
        supply if None.

        The reference current is constant. The initial operating point is
        held for twenty ramp times, followed by the ramp and `observe_s`
        seconds of observation. The internal time step is at most a
        tenth of the ramp or a thousandth of the observation window;
        `max_step_s` can refine it. Both voltages must be finite, and
        times finite and positive.

        Each output's current error is read at each of `sample_s` after
        the ramp, and its settling within each of `fractions` of its
        initial current (`step_response`).
        """
        result = data.sessions[0][0]
        return step_response(
            output,
            result.x - _ramp_end(rise_s),
            np.real(result.v(output)),
            np.real(result.v("ibias")),
            {net: np.real(result.i(source)) for net, source in _AMMETERS.items()},
            sample_s,
            fractions,
        )
