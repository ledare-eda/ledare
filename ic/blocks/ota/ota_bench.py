"""Measurements of a five-transistor OTA.

The OTA is biased by an ideal current source into `ibias` from the supply.
Most measurements are of the OTA as a unity-gain follower at DC: a large
inductor feeds the output back to `inn`, and a large capacitor holds `inn`
at its DC level for AC analysis, so that the loop is closed at DC (which
sets the operating point whatever the offset) and open at every frequency
the AC analysis looks at. With `inn` held, its capacitance doesn't load the
output, as it does in a follower, where `inn` is the output; `loop` measures
the follower's loop gain with it.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from ic.ledare import analysis
from ic.ledare.circuit import circuit_pb2
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ic.ledare.sim.simulator import Ac, Dc, Op
from ic.ledare.spec.bench import Bench, MeasurementData, Simulation, measurement
from ic.ledare.spec.conditions import Condition

# The follower's feedback: it resonates, at 1 / (2 pi sqrt(LF CF)), far
# below the lowest frequency analysed. An inductor rather than a resistor,
# which would have to be large not to load the output (1 Mohm halved the
# gain): with 1 Gohm, the extracted OTA's offset was 28 uV larger, from
# about 28 fA into `inn`.
_FEEDBACK_HENRIES = 1e9
_FEEDBACK_FARADS = 1.0

# The AC analysis: from well below the OTA's dominant pole to well above
# its unity-gain frequency.
_AC_START_HZ = 1.0
_AC_STOP_HZ = 10e9


@dataclass(frozen=True)
class Follower:
    """The OTA as a unity-gain follower."""

    # The input-referred offset: v(inp) - v(out), the differential input the
    # OTA needs to hold its output at the input's level, in volts.
    offset: float
    # From the supply, including the bias current, in amperes.
    supply_current: float
    # The open-loop gain from inp to out at the lowest frequency, in dB.
    dc_gain_db: float
    # Where the open-loop gain falls to 1, in hertz.
    unity_gain_hz: float
    # 180 degrees plus the open-loop phase at the unity-gain frequency.
    phase_margin_deg: float


@dataclass(frozen=True)
class Loop:
    """The loop gain of the OTA as a unity-gain follower, with `inn` joined
    to `out`."""

    # Where the loop gain falls to 1, in hertz.
    unity_gain_hz: float
    # 180 degrees plus the loop gain's phase at the unity-gain frequency.
    phase_margin_deg: float


@dataclass(frozen=True)
class TransferCurve:
    """The open-loop DC transfer curve, with `inn` at the common mode."""

    # The input differences (inp - inn) and output voltages, in volts.
    difference: np.ndarray
    output: np.ndarray
    # The highest and lowest output at which the gain is at least half its
    # peak: the output range over which the OTA still amplifies.
    high: float
    low: float


def _unity_gain(frequency: np.ndarray, gain: np.ndarray) -> tuple[float, float]:
    """Where an open-loop gain falls to 1, in hertz, and the phase margin
    there: 180 degrees plus its phase, in degrees."""
    unity_gain_hz = 10 ** analysis.crossing(
        np.log10(frequency), analysis.db(gain), 0.0, "falling"
    )
    phase_deg = np.degrees(np.unwrap(np.angle(gain)))
    phase_at_unity = float(
        np.interp(np.log10(unity_gain_hz), np.log10(frequency), phase_deg)
    )
    return unity_gain_hz, 180.0 + phase_at_unity


class OtaBench(Bench):
    def __init__(
        self,
        dut: Block,
        condition: Condition,
        bias_current: float,
        common_mode: float,
        load_farads: float,
    ) -> None:
        self.dut = dut
        self.condition = condition
        self.bias_current = bias_current
        self.common_mode = common_mode
        self.load_farads = load_farads

    def follower_testbench(self) -> Block:
        """The OTA as a follower of the common-mode level, closed at DC and
        open at the frequencies that `follower` analyses."""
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
        netlist.add("VIN", parts.vsource(self.common_mode, ac=1), p="inp", n=GROUND)
        netlist.add("CL", parts.capacitor(self.load_farads), a="out", b=GROUND)
        netlist.add("LF", parts.inductor(_FEEDBACK_HENRIES), a="out", b="inn")
        netlist.add("CF", parts.capacitor(_FEEDBACK_FARADS), a="inn", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_follower(self) -> Simulation:
        return Simulation(
            bench=self.follower_testbench(),
            condition=self.condition,
            analyses=[Op(), Ac(_AC_START_HZ, _AC_STOP_HZ, 20)],
        )

    @measurement(prepare=_prepare_follower)
    def follower(self, data: MeasurementData) -> Follower:
        """The operating point and open-loop frequency response of the OTA
        as a follower of the common-mode level, in one simulation."""
        (op, ac) = data.sessions[0]
        response = np.asarray(ac.v("out"))
        unity_gain_hz, phase_margin_deg = _unity_gain(ac.x, response)
        return Follower(
            offset=op.scalar_v("inp") - op.scalar_v("out"),
            # The source's current flows from p through it to n; the OTA
            # draws current out of p.
            supply_current=-op.scalar_i("VDD"),
            dc_gain_db=float(analysis.db(response)[0]),
            unity_gain_hz=unity_gain_hz,
            phase_margin_deg=phase_margin_deg,
        )

    def _prepare_offset(self) -> Simulation:
        return Simulation(
            bench=self.follower_testbench(), condition=self.condition, analyses=(Op(),)
        )

    @measurement(prepare=_prepare_offset)
    def offset(self, data: MeasurementData) -> float:
        """The follower's input-referred offset, as `follower` measures it,
        from its operating point alone: what a measurement that only needs
        the offset, such as one under gradients, simulates."""
        op = data.sessions[0][0]
        return op.scalar_v("inp") - op.scalar_v("out")

    def _prepare_loop(self) -> Simulation:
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
        netlist.add("VIN", parts.vsource(self.common_mode, ac=1), p="inp", n=GROUND)
        netlist.add("CL", parts.capacitor(self.load_farads), a="out", b=GROUND)
        netlist.add("VFB", parts.vsource(0.0), p="out", n="inn")
        bench = netlist.build("testbench", [ground(GROUND)])
        return Simulation(
            bench=bench,
            condition=self.condition,
            analyses=[Op(), Ac(_AC_START_HZ, _AC_STOP_HZ, 20)],
        )

    @measurement(prepare=_prepare_loop)
    def loop(self, data: MeasurementData) -> Loop:
        """The loop gain of the OTA as the unity-gain follower it is in use,
        `inn` joined to `out`, so that what `inn` adds to the output's load
        is in it: its wiring, and M2's gate, whose capacitance to the tail
        and the bulk `follower` leaves out (M2's overlap with its drain,
        `out`, which `follower` counts as load, is shorted here). From the
        closed loop's response T, as T / (1 - T), the gain that gives T in
        unity feedback."""
        (_, ac) = data.sessions[0]
        closed = np.asarray(ac.v("out"))
        unity_gain_hz, phase_margin_deg = _unity_gain(ac.x, closed / (1 - closed))
        return Loop(unity_gain_hz=unity_gain_hz, phase_margin_deg=phase_margin_deg)

    def _prepare_transfer_curve(self, span: float, step: float) -> Simulation:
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
        netlist.add("VIN", parts.vsource(self.common_mode), p="inp", n=GROUND)
        netlist.add("VCM", parts.vsource(self.common_mode), p="inn", n=GROUND)
        bench = netlist.build("testbench", [ground(GROUND)])
        return Simulation(
            bench=bench,
            condition=self.condition,
            analyses=(
                Dc("VIN", self.common_mode - span, self.common_mode + span, step),
            ),
        )

    @measurement(prepare=_prepare_transfer_curve)
    def transfer_curve(
        self, data: MeasurementData, span: float, step: float
    ) -> TransferCurve:
        """The output as inp sweeps from `span` below to `span` above inn,
        open loop."""
        result = data.sessions[0][0]
        difference = result.x - self.common_mode
        output = np.real(result.v("out"))
        gain = np.gradient(output, difference)
        amplifying = output[gain >= gain.max() / 2]
        return TransferCurve(
            difference=difference,
            output=output,
            high=float(amplifying.max()),
            low=float(amplifying.min()),
        )
