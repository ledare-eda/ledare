"""Measurements of a five-transistor OTA.

The OTA is biased by an ideal current source into `ibias` from the supply.
Most measurements are of the OTA as a unity-gain follower at DC: a large
inductor feeds the output back to `inn`, and a large capacitor holds `inn`
at its DC level for AC analysis, so that the loop is closed at DC (which
sets the operating point whatever the offset) and open at every frequency
the AC analysis looks at, which gives the open-loop gain at DC. With `inn`
held, its capacitance doesn't load the output, as it does in a follower,
where `inn` is the output, so `dc_gain`'s analysis gives no unity-gain
frequency or phase margin: `loop` measures the follower's loop gain with
`inn` joined to `out`, from which the specs read them.

Each figure is a measurement of its own, `offset`, `supply_current` and
`dc_gain`: the first two read one operating point, which merging
simulates in one session with `dc_gain`'s AC analysis at each corner
and temperature, and a test of Monte Carlo samples or gradients reads
`offset`, which simulates nothing else (decisions/specs.md, "A test of
Monte Carlo samples or gradients reads ..."). Each returns a quantity
(`ledare.Quantity`) in the unit that it computes it in, or a message of
ota.proto whose figures are, the gain a ratio of voltages in V/V, which
`expect` converts into the unit of its limit, as a requirement's dB
(decisions/specs.md, "A measurement's figures reach `expect` as
quantities, ...").

The bench holds its fixtures, preparations and readers apart
(decisions/specs.md, "A bench holds its fixtures, its preparations and its
readers apart, ..."): each testbench is a fixture, a method that builds it
from the bench's configuration, the DUT, the condition, the bias current,
the common mode and the load, and from its own arguments; each preparation
names a fixture and its analyses; and each reader reads its measurement's
parameters and its data alone, its `self` an `object`, so that ty refuses
any reading of the bench. What a reader needs beside its data, the
condition's supply scale or the common mode about which a curve sweeps,
is a parameter of its measurement; where the bench's configuration fixes
it, the measurement is private, `_systematic_drift` and `_transfer_curve`,
and the bench's method of its name, the call that a spec declares, binds
it from the configuration.
"""

from __future__ import annotations

from dataclasses import replace

import numpy as np

from blocks.ota.ota_pb2 import Loop, TransferCurve
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Ac, Dc, Op
from ledare.spec.bench import (
    Bench,
    MeasurementCall,
    MeasurementData,
    Simulation,
    dimension,
    measurement,
)
from ledare.spec.conditions import Condition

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

    def _biased(self) -> Netlist:
        """What every fixture holds: the OTA, the supply and the bias
        current into `ibias` from it, to which each adds its inputs, its
        load and its feedback."""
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
        return netlist

    def follower_testbench(self) -> Block:
        """The OTA as a follower of the common-mode level, closed at DC and
        open at the frequencies that `dc_gain` analyses."""
        netlist = self._biased()
        netlist.add("VIN", parts.vsource(self.common_mode, ac=1), p="inp", n=GROUND)
        netlist.add("CL", parts.capacitor(self.load_farads), a="out", b=GROUND)
        netlist.add("LF", parts.inductor(_FEEDBACK_HENRIES), a="out", b="inn")
        netlist.add("CF", parts.capacitor(_FEEDBACK_FARADS), a="inn", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def loop_testbench(self) -> Block:
        """The OTA as the follower that it is in use, `inn` joined to `out`
        by a source of 0 V, driving the load, from the common-mode level,
        the AC analysis's source."""
        netlist = self._biased()
        netlist.add("VIN", parts.vsource(self.common_mode, ac=1), p="inp", n=GROUND)
        netlist.add("CL", parts.capacitor(self.load_farads), a="out", b=GROUND)
        netlist.add("VFB", parts.vsource(0.0), p="out", n="inn")
        return netlist.build("testbench", [ground(GROUND)])

    def open_loop_testbench(self, common_mode: float) -> Block:
        """The OTA open loop and unloaded, each input at a source of
        `common_mode`, `inp`'s the one that a DC sweep moves."""
        netlist = self._biased()
        netlist.add("VIN", parts.vsource(common_mode), p="inp", n=GROUND)
        netlist.add("VCM", parts.vsource(common_mode), p="inn", n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_operating_point(self) -> Simulation:
        return Simulation(
            bench=self.follower_testbench(), condition=self.condition, analyses=(Op(),)
        )

    @measurement(prepare=_prepare_operating_point, result=dimension("V"))
    def offset(self: object, data: MeasurementData) -> Quantity:
        """The follower's input-referred offset: v(inp) - v(out), the
        differential input the OTA needs to hold its output at the input's
        level, from its operating point alone."""
        op = data.sessions[0][0]
        return Quantity(value=op.scalar_v("inp") - op.scalar_v("out"), unit="V")

    def _prepare_systematic_drift(
        self, nominal_common_mode: float, supply_scale: float
    ) -> tuple[Simulation, Simulation]:
        """The follower's operating point at the bench's condition and at
        the nominal one, about `nominal_common_mode`; `supply_scale` is the
        reader's alone."""
        nominal = OtaBench(
            self.dut,
            replace(self.condition, corner="tt", temperature_c=27.0, supply_scale=1.0),
            self.bias_current,
            nominal_common_mode,
            self.load_farads,
        )
        return self._prepare_operating_point(), nominal._prepare_operating_point()

    @measurement(prepare=_prepare_systematic_drift, result=dimension("V"))
    def _systematic_drift(
        self: object,
        data: MeasurementData,
        nominal_common_mode: float,
        supply_scale: float,
    ) -> Quantity:
        """The offset less its nominal value scaled with the supply: the
        part left after a ratiometric divider absorbs the nominal offset.
        `nominal_common_mode` is the divider's reference at nominal supply,
        and `supply_scale` the condition's supply over the nominal one."""
        current, nominal = (session[0] for session in data.sessions)
        offset = current.scalar_v("inp") - current.scalar_v("out")
        absorbed = supply_scale * (nominal.scalar_v("inp") - nominal.scalar_v("out"))
        return Quantity(value=offset - absorbed, unit="V")

    def systematic_drift(
        self, nominal_common_mode: float
    ) -> MeasurementCall[OtaBench, Quantity]:
        """`_systematic_drift` about `nominal_common_mode`, the follower's
        common mode at the nominal condition, which the spec gives, by the
        condition's supply scale, which it binds: the call that a spec
        declares."""
        return OtaBench._systematic_drift.call(
            nominal_common_mode=nominal_common_mode,
            supply_scale=self.condition.supply_scale,
        )

    @measurement(prepare=_prepare_operating_point, result=dimension("A"))
    def supply_current(self: object, data: MeasurementData) -> Quantity:
        """The follower's current from the supply, including the bias
        current, from the operating point that `offset` reads."""
        # The source's current flows from p through it to n; the OTA draws
        # current out of p.
        return Quantity(value=-data.sessions[0][0].scalar_i("VDD"), unit="A")

    def _prepare_dc_gain(self) -> Simulation:
        return Simulation(
            bench=self.follower_testbench(),
            condition=self.condition,
            analyses=(Ac(_AC_START_HZ, _AC_STOP_HZ, 20),),
        )

    @measurement(prepare=_prepare_dc_gain, result=dimension("V/V"))
    def dc_gain(self: object, data: MeasurementData) -> Quantity:
        """The follower's open-loop gain from inp to out at the lowest
        frequency, its magnitude, a ratio of voltages, from an AC analysis
        alone."""
        (ac,) = data.sessions[0]
        return Quantity(value=float(np.abs(np.asarray(ac.v("out")))[0]), unit="V/V")

    def _prepare_loop(self) -> Simulation:
        return Simulation(
            bench=self.loop_testbench(),
            condition=self.condition,
            analyses=[Op(), Ac(_AC_START_HZ, _AC_STOP_HZ, 20)],
        )

    @measurement(prepare=_prepare_loop, result=Loop)
    def loop(self: object, data: MeasurementData) -> Loop:
        """The loop gain of the OTA as the unity-gain follower it is in use,
        `inn` joined to `out`, so that what `inn` adds to the output's load
        is in it: its wiring, and M2's gate, whose capacitance to the tail
        and the bulk the follower testbench leaves out (M2's overlap with
        its drain, `out`, which that testbench counts as load, is shorted
        here). From the closed loop's response T, as T / (1 - T), the gain
        that gives T in unity feedback."""
        (_, ac) = data.sessions[0]
        closed = np.asarray(ac.v("out"))
        unity_gain_hz, phase_margin_deg = _unity_gain(ac.x, closed / (1 - closed))
        return Loop(
            unity_gain_frequency=Quantity(value=unity_gain_hz, unit="Hz"),
            phase_margin=Quantity(value=phase_margin_deg, unit="deg"),
        )

    def _prepare_transfer_curve(
        self, span: float, step: float, common_mode: float
    ) -> Simulation:
        return Simulation(
            bench=self.open_loop_testbench(common_mode),
            condition=self.condition,
            analyses=(Dc("VIN", common_mode - span, common_mode + span, step),),
        )

    @measurement(prepare=_prepare_transfer_curve, result=TransferCurve)
    def _transfer_curve(
        self: object,
        data: MeasurementData,
        span: float,
        step: float,
        common_mode: float,
    ) -> TransferCurve:
        """The output as inp sweeps from `span` below to `span` above inn,
        open loop, both inputs about `common_mode`."""
        result = data.sessions[0][0]
        difference = result.x - common_mode
        output = np.real(result.v("out"))
        gain = np.gradient(output, difference)
        amplifying = output[gain >= gain.max() / 2]
        return TransferCurve(
            difference=difference.tolist(),
            output=output.tolist(),
            high=Quantity(value=float(amplifying.max()), unit="V"),
            low=Quantity(value=float(amplifying.min()), unit="V"),
        )

    def transfer_curve(
        self, span: float, step: float
    ) -> MeasurementCall[OtaBench, TransferCurve]:
        """`_transfer_curve`, `span` either way in steps of `step`, which
        the spec chooses, about the bench's common mode, which it binds,
        and which its preparation gives the open loop too: the call that a
        spec declares."""
        return OtaBench._transfer_curve.call(
            span=span, step=step, common_mode=self.common_mode
        )
