"""Measurements of a folded-cascode OTA.

The OTA is biased by an ideal current source into `ibias` from the supply,
and its inputs are at a common-mode level of their own, which a
switched-capacitor stage's virtual ground sets. Two testbenches:

* A follower with a level shift: a DC source in the feedback from `out` to
  `inn` holds the output at a chosen level, through a large inductor, while
  a large capacitor holds `inn` at its DC level for AC analysis. So the
  loop is closed at DC (which sets the operating point whatever the
  offset) and open at every frequency the AC analysis looks at, and the
  output can be put anywhere in its range with the inputs at their common
  mode, as in the switched-capacitor stage.
* The switched-capacitor stage itself, in its amplifying phase: a sampling
  capacitor from a stepped source into `inn`, a feedback capacitor from
  `inn` to `out` and the load on `out`, so that the feedback factor is the
  stage's, about one half. A level shift and a large resistor from `out`
  to `inn` set the DC levels, as in the follower; they carry no current
  that matters during a step.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from blocks import switched_capacitor
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Ac, Op, Tran
from ledare.spec.bench import (
    UNDECLARED,
    Bench,
    MeasurementData,
    Simulation,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition

# The follower's feedback: it resonates, at 1 / (2 pi sqrt(LF CF)), far
# below the lowest frequency analysed. As in blocks/ota.
_FEEDBACK_HENRIES = 1e9
_HOLD_FARADS = 1.0
# The stage's DC feedback: the OTA holds inn, so the resistor's current
# flows through the feedback capacitor, a time constant RF CF of 0.5 ms
# with the spec's 0.5 pF, which moves the output by 0.01 % of a step in a
# settling time (the tolerance is 0.2 %). (An inductor, as in the
# follower, left ngspice's transient analysis of the extracted netlists
# unable to start at some conditions: "timestep too small".)
_DC_FEEDBACK_OHMS = 1e9

# The AC analysis: from well below the OTA's dominant pole to well above
# its unity-gain frequency.
_AC_START_HZ = 1.0
_AC_STOP_HZ = 10e9

# The switched-capacitor stage's steps take this fraction of the settling
# time, as switches do; each phase lasts this many settling times, and the
# first starts after half of one.
_EDGE_FRACTION = 0.01
_PHASE = 2.0
# Time steps of the transient analysis, in settling times. With phases of 2
# settling times and steps of 1/1000 of one, an extracted netlist on
# sky130A (with the sizes in README.md) took a quarter of the time it took
# with 3 and 1/2000 (81 against 338 s, at sf, 125 C and 0.9 of the
# supply), and the steps settled within 0.3 ns of the times measured then
# (39.2 against 38.9 ns rising, 41.4 ns falling); on gf180mcuD, within
# 0.25 ns.
_STEP_FRACTION = 1 / 1000


@dataclass(frozen=True)
class OpenLoop:
    """The OTA with its output held at a level, open loop for AC."""

    # The input-referred offset: v(inp) - v(inn), the differential input
    # the OTA needs to hold its output at the level, in volts. inn follows
    # the output less the level shift, so it is the level less the output.
    offset: Quantity
    # From the supply, including the bias current, in amperes.
    supply_current: Quantity
    # The open-loop gain from inp to out at the lowest frequency: its
    # magnitude, a ratio of voltages, in V/V, which the spec holds to its
    # least in dB.
    dc_gain: Quantity
    # Where the open-loop gain falls to 1, in hertz.
    unity_gain_frequency: Quantity
    # 180 degrees plus the open-loop phase at the unity-gain frequency.
    phase_margin: Quantity


@dataclass(frozen=True)
class Settling:
    """The switched-capacitor stage's output after a step each way."""

    # From each step until the output stays within the tolerance of where
    # it ends, in seconds; infinite if it never does.
    rising: Quantity
    falling: Quantity
    # The output's levels before and after the rising step, in volts.
    low: float
    high: float
    # The times and the output, for looking at.
    time: np.ndarray
    output: np.ndarray


class FoldedCascodeBench(Bench):
    def __init__(
        self,
        dut: Block,
        condition: Condition,
        bias_current: float,
        input_level: float,
        load_farads: float,
    ) -> None:
        self.dut = dut
        self.condition = condition
        self.bias_current = bias_current
        self.input_level = input_level
        self.load_farads = load_farads

    def _prepare_open_loop(self, output_level: float) -> Simulation:
        return Simulation(
            bench=self.follower_testbench(output_level),
            condition=self.condition,
            analyses=[Op(), Ac(_AC_START_HZ, _AC_STOP_HZ, 20)],
        )

    @measurement(prepare=_prepare_open_loop, result=UNDECLARED)
    def open_loop(self, data: MeasurementData, output_level: float) -> OpenLoop:
        """The operating point and open-loop frequency response with the
        output held at `output_level`, in one simulation."""
        (op, ac) = data.sessions[0]
        response = np.asarray(ac.v("out"))
        frequency = ac.x
        magnitude_db = analysis.db(response)
        unity_gain_hz = 10 ** analysis.crossing(
            np.log10(frequency), magnitude_db, 0.0, "falling"
        )
        phase_deg = np.degrees(np.unwrap(np.angle(response)))
        phase_at_unity = float(
            np.interp(np.log10(unity_gain_hz), np.log10(frequency), phase_deg)
        )
        return OpenLoop(
            offset=Quantity(value=op.scalar_v("inp") - op.scalar_v("inn"), unit="V"),
            # The source's current flows from p through it to n; the OTA
            # draws current out of p.
            supply_current=Quantity(value=-op.scalar_i("VDD"), unit="A"),
            dc_gain=Quantity(value=float(np.abs(response[0])), unit="V/V"),
            unity_gain_frequency=Quantity(value=unity_gain_hz, unit="Hz"),
            phase_margin=Quantity(value=180.0 + phase_at_unity, unit="deg"),
        )

    def _prepare_offset(self, output_level: float) -> Simulation:
        return Simulation(
            bench=self.follower_testbench(output_level),
            condition=self.condition,
            analyses=(Op(),),
        )

    @measurement(prepare=_prepare_offset, result=dimension("V"))
    def offset(self, data: MeasurementData, output_level: float) -> Quantity:
        """The input-referred offset with the output held at
        `output_level`, from the operating point alone: for Monte Carlo
        samples, which need nothing else."""
        op = data.sessions[0][0]
        return Quantity(value=op.scalar_v("inp") - op.scalar_v("inn"), unit="V")

    def _prepare_settling(
        self,
        low: float,
        high: float,
        sampling_farads: float,
        feedback_farads: float,
        settling_s: float,
        tolerance: float,
    ) -> Simulation:
        swing = (high - low) * feedback_farads / sampling_farads
        edge = settling_s * _EDGE_FRACTION
        rise = settling_s / 2
        fall = rise + _PHASE * settling_s
        stop = fall + _PHASE * settling_s
        steps = [
            (0.0, swing),
            (rise, swing),
            (rise + edge, 0.0),
            (fall, 0.0),
            (fall + edge, swing),
        ]
        netlist = self._netlist(low)
        netlist.add("RF", parts.resistor(_DC_FEEDBACK_OHMS), a="fb", b="inn")
        netlist.add("VSTEP", parts.vsource(swing, transient=steps), p="step", n=GROUND)
        netlist.add("CS", parts.capacitor(sampling_farads), a="step", b="inn")
        netlist.add("CF", parts.capacitor(feedback_farads), a="inn", b="out")
        bench = netlist.build("testbench", [ground(GROUND)])
        step = settling_s * _STEP_FRACTION
        return Simulation(
            bench=bench,
            condition=self.condition,
            analyses=(Tran(step, stop, max_step_s=step),),
        )

    @measurement(prepare=_prepare_settling, result=UNDECLARED)
    def settling(
        self,
        data: MeasurementData,
        low: float,
        high: float,
        sampling_farads: float,
        feedback_farads: float,
        settling_s: float,
        tolerance: float,
    ) -> Settling:
        """The stage's output steps from `low` to about `high` and back, as
        the sampling capacitor's plate steps down and up by as much times
        the feedback capacitor over it; how long each step takes to settle
        within `tolerance` of where it ends, a phase later."""
        rise = settling_s / 2
        fall = rise + _PHASE * settling_s
        result = data.sessions[0][0]
        time = result.x
        output = np.real(result.v("out"))
        settled_high = analysis.value_at(time, output, fall)
        settled_low = float(output[-1])
        rising = analysis.settling_time(
            time[time <= fall], output[time <= fall], settled_high, tolerance, rise
        )
        falling = analysis.settling_time(time, output, settled_low, tolerance, fall)
        return Settling(
            rising=Quantity(value=rising - rise, unit="s"),
            falling=Quantity(value=falling - fall, unit="s"),
            low=analysis.value_at(time, output, rise),
            high=settled_high,
            time=time,
            output=output,
        )

    def stepping(
        self,
        low: float,
        high: float,
        sampling_farads: float,
        feedback_farads: float,
        phase_s: float,
    ) -> Block:
        """The stage stepping without pause (`switched_capacitor.stepping`),
        its output from `low` to about `high` in one phase, of `phase_s`,
        and back in the next, as the settling test's step, every phase."""
        netlist = self._netlist(low)
        netlist.add("RF", parts.resistor(_DC_FEEDBACK_OHMS), a="fb", b="inn")
        return switched_capacitor.stepping(
            netlist,
            low,
            high,
            sampling_farads,
            feedback_farads,
            phase_s,
            phase_s * _EDGE_FRACTION,
        )

    def stepping_transient(self, phase_s: float, periods: int) -> Tran:
        """`stepping`'s transient (`switched_capacitor.stepping_transient`)."""
        return switched_capacitor.stepping_transient(phase_s, periods)

    def _netlist(self, output_level: float) -> Netlist:
        """The supply, the bias current, the inputs' level, the load, and
        the DC feedback that holds the output at `output_level`."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add(
            "DUT",
            self.dut,
            inp="inp",
            inn="inn",
            out="out",
            ibias="ibias",
            vdd="vdd",
            vss=GROUND,
        )
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="vdd", n=GROUND)
        netlist.add("IBIAS", parts.isource(self.bias_current), p="vdd", n="ibias")
        netlist.add("VIN", parts.vsource(self.input_level, ac=1), p="inp", n=GROUND)
        netlist.add("CL", parts.capacitor(self.load_farads), a="out", b=GROUND)
        netlist.add(
            "VSHIFT", parts.vsource(output_level - self.input_level), p="out", n="fb"
        )
        return netlist

    def follower_testbench(self, output_level: float) -> Block:
        """The stage with its output fed back to `inn`, shifted so that it
        is held at `output_level`: closed at DC and open at the frequencies
        that `open_loop` analyses."""
        netlist = self._netlist(output_level)
        netlist.add("LF", parts.inductor(_FEEDBACK_HENRIES), a="fb", b="inn")
        netlist.add("CF", parts.capacitor(_HOLD_FARADS), a="inn", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])
