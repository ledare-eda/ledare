"""Measurements of the mirror bank.

An ideal current source feeds the reference current into `ibias`, and a
voltage source holds every output at one voltage, through a 0 V source of
its own that measures its current. In an output-step measurement one of
those sources ramps its output, while the others stay at one voltage, half
the supply by default (the spec gives the outputs' nominal voltage).
"""

from __future__ import annotations

import math
from dataclasses import dataclass

import numpy as np

from blocks.mirror_bank.mirror_bank import OUTPUTS
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Dc, Op, Tran
from ledare.spec.bench import (
    UNDECLARED,
    Bench,
    MeasurementData,
    Simulation,
    measurement,
)
from ledare.spec.conditions import Condition

# The 0 V source that measures each output's current, by output net.
_AMMETERS = {"outa": "AA", "outb": "AB", "outc": "AC", "outd": "AD"}

# The step of the output voltage in a sweep, in volts: the compliance is
# interpolated between steps, to well within a millivolt.
_SWEEP_STEP = 10e-3


@dataclass(frozen=True)
class OperatingPoint:
    """The bank with every output at one voltage."""

    # The current each output sinks, in amperes, by output net.
    currents: dict[str, Quantity]
    # The reference's gate (and drain) voltage, which whatever feeds
    # `ibias` must leave room for, in volts.
    input_voltage: Quantity

    reference: float

    @property
    def ratios(self) -> dict[str, Quantity]:
        return {
            net: Quantity(value=value_in(current, "A") / self.reference, unit="A/A")
            for net, current in self.currents.items()
        }

    @property
    def normalized_ratios(self) -> dict[str, Quantity]:
        """Each output relative to its nominal weighted reference."""
        return {
            net: Quantity(
                value=value_in(self.currents[net], "A") / (weight * self.reference),
                unit="1",
            )
            for net, weight in OUTPUTS.values()
        }

    @property
    def total_current(self) -> Quantity:
        return Quantity(
            value=self.reference
            + sum(value_in(i, "A") for i in self.currents.values()),
            unit="A",
        )


@dataclass(frozen=True)
class OutputCurve:
    """The outputs' currents as their voltage sweeps from 0 to the
    supply."""

    voltage: np.ndarray
    # In amperes, by output net.
    currents: dict[str, np.ndarray]

    def span(
        self, output: str, nominal: float, fraction: float
    ) -> tuple[Quantity, Quantity]:
        """The output voltages between which `output` sinks within
        `fraction` of `nominal` amperes, around half the sweep: from where
        it last rises into that band below it to where it first leaves it
        above, interpolated. Both are half the sweep if it is outside the
        band there."""
        voltage, current = self.voltage, self.currents[output]
        error = np.abs(current / nominal - 1) - fraction
        middle = int(np.argmin(np.abs(voltage - voltage[-1] / 2)))
        if error[middle] > 0:
            return (
                Quantity(value=float(voltage[middle]), unit="V"),
                Quantity(value=float(voltage[middle]), unit="V"),
            )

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

        return Quantity(value=edge(-1), unit="V"), Quantity(value=edge(1), unit="V")


@dataclass(frozen=True)
class OutputStep:
    """The bank's response to one output's voltage ramp.

    Time is in seconds from the end of the ramp; negative times include
    the initial hold and the ramp. Currents are positive into the bank,
    in amperes. Errors and recovery refer to the currents before the
    ramp, not to their final values, which may never recover.
    """

    output: str
    time: np.ndarray
    voltage: np.ndarray
    bias_voltage: np.ndarray
    currents: dict[str, np.ndarray]

    @property
    def bias_kick(self) -> Quantity:
        """The largest departure of ibias from its initial voltage,
        including the ramp, in volts."""
        return Quantity(
            value=float(np.max(np.abs(self.bias_voltage - self.bias_voltage[0]))),
            unit="V",
        )

    def _current(self, output: str) -> tuple[np.ndarray, float]:
        current = self.currents[output]
        initial = float(current[0])
        if not math.isfinite(initial) or initial == 0:
            raise ValueError(f"{output}'s initial current must be finite and nonzero")
        return current, initial

    def current_error(self, output: str, after_s: float) -> Quantity:
        """The signed fractional change of an output's current at
        `after_s` seconds after the ramp. The time must be in the
        observation window; values between samples are interpolated."""
        last = float(self.time[-1])
        # Subtracting the ramp's end from the simulator's stop time can
        # round the observation window's endpoint by a few ulps.
        if not 0 <= after_s or (
            after_s > last and not math.isclose(after_s, last, rel_tol=1e-12)
        ):
            raise ValueError("after_s must be within the observation window")
        current, initial = self._current(output)
        return Quantity(
            value=analysis.value_at(self.time, current, after_s) / initial - 1, unit="1"
        )

    def absolute_current_error(self, output: str, after_s: float) -> Quantity:
        """Magnitude of an output's fractional change at the sampling time."""
        return Quantity(
            value=abs(value_in(self.current_error(output, after_s), "1")), unit="1"
        )

    def settling(self, output: str, fraction: float) -> Quantity:
        """Seconds after the ramp until an output's current stays within
        `fraction` of its initial current for the rest of the observation
        window: zero if always inside, infinity if outside at the end.
        The first sample after the last excursion is used, as in
        `analysis.settling_time`."""
        if not math.isfinite(fraction) or fraction <= 0:
            raise ValueError("fraction must be finite and positive")
        current, initial = self._current(output)
        return Quantity(
            value=analysis.settling_time(
                self.time, current, initial, abs(initial) * fraction
            ),
            unit="s",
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

    def _prepare_operating_point(self, output_voltage: float) -> Simulation:
        return Simulation(
            bench=self.testbench(output_voltage),
            condition=self.condition,
            analyses=[Op()],
        )

    @measurement(prepare=_prepare_operating_point, result=UNDECLARED)
    def operating_point(
        self, data: MeasurementData, output_voltage: float
    ) -> OperatingPoint:
        """The outputs' currents with every output at `output_voltage`."""
        (result,) = data.sessions[0]
        return OperatingPoint(
            currents={
                net: Quantity(value=result.scalar_i(source), unit="A")
                for net, source in _AMMETERS.items()
            },
            input_voltage=Quantity(value=result.scalar_v("ibias"), unit="V"),
            reference=self.reference,
        )

    def _prepare_output_curve(self, stop: float | None = None) -> Simulation:
        vdd = self.condition.vdd
        return Simulation(
            bench=self.testbench(0.0),
            condition=self.condition,
            analyses=[Dc("VOUT", 0.0, max(vdd, stop or vdd), _SWEEP_STEP)],
        )

    @measurement(prepare=_prepare_output_curve, result=UNDECLARED)
    def output_curve(
        self, data: MeasurementData, stop: float | None = None
    ) -> OutputCurve:
        """The outputs' currents with every output swept from 0 to the
        supply. The simulation sweeps them to `stop` volts if that is
        higher: the bench has no supply, so conditions that differ only in
        the supply then simulate the same deck, which the simulator runs
        once."""
        vdd = self.condition.vdd
        (result,) = data.sessions[0]
        # The points up to the supply, which are a whole number of steps.
        kept = result.x <= vdd + _SWEEP_STEP / 2
        return OutputCurve(
            voltage=result.x[kept],
            currents={
                net: np.real(result.i(source)).astype(np.float64)[kept]
                for net, source in _AMMETERS.items()
            },
        )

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
        start = 20 * rise_s
        end = start + rise_s
        probe = parts.vsource(
            level - before_v,
            transient=[
                (0.0, level - before_v),
                (start, level - before_v),
                (end, level - after_v),
            ],
        )
        netlist = self._netlist(level)
        for net, source in _AMMETERS.items():
            netlist.add(
                source, probe if net == output else parts.vsource(0.0), p="vo", n=net
            )
        bench = netlist.build("testbench", [ground(GROUND)])
        maximum = min(rise_s / 10, observe_s / 1000)
        if max_step_s is not None:
            maximum = min(maximum, max_step_s)
        return Simulation(
            bench=bench,
            condition=self.condition,
            analyses=(
                Tran(min(rise_s / 50, maximum), end + observe_s, max_step_s=maximum),
            ),
        )

    @measurement(prepare=_prepare_output_step, result=UNDECLARED)
    def output_step(
        self,
        data: MeasurementData,
        output: str,
        before_v: float,
        after_v: float,
        rise_s: float,
        observe_s: float,
        *,
        held_v: float | None = None,
        max_step_s: float | None = None,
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
        """
        start = 20 * rise_s
        end = start + rise_s
        result = data.sessions[0][0]
        return OutputStep(
            output=output,
            time=result.x - end,
            voltage=np.real(result.v(output)),
            bias_voltage=np.real(result.v("ibias")),
            currents={
                net: np.real(result.i(source)) for net, source in _AMMETERS.items()
            },
        )
