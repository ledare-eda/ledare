"""Static linearity and code transitions of the current-steering DAC.

Static linearity holds both outputs at specified voltages. Transitions use
a receiver of 100 ohms to a voltage source at each output, by default, and
at half the supply by default (the spec gives the middle of its receiver's
range), giving its input a defined finite impedance and damping the
ideal-clamp current's numerical trapezoidal ringing. Currents are positive into the DAC. These measurements
include the DAC's switching and bias recovery, but do not establish a TIA's
bandwidth or closed-loop response. Complementary digital controls are driven
externally; their drive energy is outside the static current budget.
"""

from __future__ import annotations

import math
from dataclasses import dataclass, field

import numpy as np

from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import IntegrationMethod, Op, Tran
from ledare.spec.bench import (
    UNDECLARED,
    Bench,
    MeasurementData,
    Simulation,
    measurement,
)
from ledare.spec.conditions import Condition

_CONTROLS = (("a", "an"), ("b", "bn"), ("c", "cn"))
_CODES = 8
# A nonrecovering rail driver's Thevenin resistance, also on the
# permanently high dummy gate. It damps the ideal-source/capacitor
# singularity without changing the DC control levels.
_DRIVER_OHMS = 100.0
# The longest internal step of a transition's transient: a thousandth of
# the observation window, but no more than the 600 ps whose refinement to
# 50 ps decisions/blocks.md records ("The current-steering DAC opens ..."),
# so that a longer window doesn't coarsen it.
MAX_STEP_S = 600e-12


def _check_code(code: int) -> None:
    if not isinstance(code, int) or not 0 <= code < _CODES:
        raise ValueError("code must be an integer from 0 to 7")


@dataclass(frozen=True)
class OperatingPoint:
    """One code, with both outputs connected to specified receiver voltages.

    Currents are in amperes, positive into the block. Supply current is
    included for completeness even though vdd only drives a switch gate.
    """

    outp: Quantity
    outn: Quantity
    input_voltage: Quantity
    supply_current: Quantity

    @property
    def differential(self) -> Quantity:
        return Quantity(
            value=value_in(self.outp, "A") - value_in(self.outn, "A"), unit="A"
        )


@dataclass(frozen=True)
class TransferCurve:
    """The eight DC codes with one correlated realization of mismatch.

    DNL and INL use the straight line through codes 0 and 7. A differential
    LSB is nominally twice the reference current. Gain and offset retain
    the absolute reference, which endpoint fitting removes from linearity.
    """

    outp_a: np.ndarray
    outn_a: np.ndarray
    input_voltage_v: np.ndarray
    supply_current_a: np.ndarray
    reference_a: float

    def __post_init__(self) -> None:
        if not math.isfinite(self.reference_a) or self.reference_a <= 0:
            raise ValueError("reference_a must be finite and positive")
        for vector in (
            self.outp_a,
            self.outn_a,
            self.input_voltage_v,
            self.supply_current_a,
        ):
            if vector.shape != (_CODES,) or not np.all(np.isfinite(vector)):
                raise ValueError(
                    "a transfer curve needs eight finite values per vector"
                )

    @property
    def differential_a(self) -> np.ndarray:
        return self.outp_a - self.outn_a

    @property
    def endpoint_lsb_a(self) -> float:
        current = self.differential_a
        step = float((current[-1] - current[0]) / (_CODES - 1))
        if not math.isfinite(step) or step <= 0:
            raise ValueError("the endpoint differential step must be positive")
        return step

    @property
    def _dnl_lsb(self) -> np.ndarray:
        """Signed errors of the seven adjacent code steps, in fitted LSB."""
        return np.diff(self.differential_a) / self.endpoint_lsb_a - 1

    @property
    def _inl_lsb(self) -> np.ndarray:
        """Signed departures from the endpoint line, including its zero ends."""
        current = self.differential_a
        line = current[0] + np.arange(_CODES) * self.endpoint_lsb_a
        return (current - line) / self.endpoint_lsb_a

    @property
    def dnl(self) -> list[Quantity]:
        """Signed errors of adjacent code steps, in fitted LSB."""
        return [Quantity(value=float(v), unit="LSB") for v in self._dnl_lsb]

    @property
    def inl(self) -> list[Quantity]:
        """Signed departures from the endpoint line, including its zero ends."""
        return [Quantity(value=float(v), unit="LSB") for v in self._inl_lsb]

    @property
    def gain_error(self) -> Quantity:
        """Fractional departure of the endpoint step from 2 Iref."""
        return Quantity(
            value=self.endpoint_lsb_a / (2 * self.reference_a) - 1, unit="1"
        )

    @property
    def offset(self) -> Quantity:
        """Code zero's error from -8 Iref, in nominal differential LSB."""
        return Quantity(
            value=float(self.differential_a[0] / (2 * self.reference_a) + 4), unit="LSB"
        )

    @property
    def current_budget(self) -> list[Quantity]:
        """Static reference plus both outputs and vdd, for every code.

        This is a current cost, not dynamic power: it excludes the six
        complementary controls' external drivers and their charging energy.
        """
        return [
            Quantity(value=float(i), unit="A")
            for i in self.reference_a
            + self.outp_a
            + self.outn_a
            + self.supply_current_a
        ]

    @property
    def input_voltage(self) -> list[Quantity]:
        """The reference input's headroom voltage at each code."""
        return [Quantity(value=float(v), unit="V") for v in self.input_voltage_v]

    def linearity(self) -> dict[str, Quantity]:
        """Signed per-code values, safe to differentiate and sample.

        Taking the worst absolute error before a central finite difference
        would hide odd gradient sensitivity at a symmetric placement. Monte
        Carlo likewise needs each code's spread before selecting the worst.
        The INL of codes 0 and 7 is left out: the endpoint line passes
        through them, so it is 0 in every realization, and its Monte Carlo
        spread would measure nothing.
        """
        inner = enumerate(self._inl_lsb[1:-1], start=1)
        return {
            **{
                f"dnl_{code}_{code + 1}": Quantity(value=float(v), unit="LSB")
                for code, v in enumerate(self._dnl_lsb)
            },
            **{
                f"inl_{code}": Quantity(value=float(v), unit="LSB") for code, v in inner
            },
        }


@dataclass(frozen=True)
class CodeTransition:
    """One transition, measured against an independent final-code DC point.

    Time is in seconds from the end of the last digital edge, including
    the initial hold and ramps at negative times. Current is in amperes.
    A differential LSB is nominally 2 Iref, so dynamic error has a fixed
    scale even when a variant's gain or static linearity is poor.
    """

    before_code: int
    after_code: int
    time: np.ndarray
    outp_a: np.ndarray
    outn_a: np.ndarray
    bias_voltage_v: np.ndarray
    final_differential_a: float
    reference_a: float
    # Supply energy of nonrecovering rail-to-rail control drivers,
    # including MD's vdd gate, the dummy LSB's switch's, over the full
    # waveform.
    drive_energy: Quantity = field(default_factory=lambda: Quantity(value=0, unit="J"))

    def __post_init__(self) -> None:
        if not math.isfinite(self.reference_a) or self.reference_a <= 0:
            raise ValueError("reference_a must be finite and positive")
        if not math.isfinite(self.final_differential_a):
            raise ValueError("final_differential_a must be finite")
        if (
            not math.isfinite(value_in(self.drive_energy, "J"))
            or value_in(self.drive_energy, "J") < 0
        ):
            raise ValueError("drive_energy must be finite and nonnegative")
        if (
            self.time.ndim != 1
            or len(self.time) < 2
            or not np.all(np.isfinite(self.time))
            or not np.all(np.diff(self.time) > 0)
            or self.time[0] > 0
            or self.time[-1] < 0
        ):
            raise ValueError("time must increase across the end of the digital edges")
        for vector in (self.outp_a, self.outn_a, self.bias_voltage_v):
            if vector.shape != self.time.shape or not np.all(np.isfinite(vector)):
                raise ValueError("transition vectors must be finite and match time")

    @property
    def differential_a(self) -> np.ndarray:
        return self.outp_a - self.outn_a

    @property
    def bias_kick(self) -> Quantity:
        return Quantity(
            value=float(np.max(np.abs(self.bias_voltage_v - self.bias_voltage_v[0]))),
            unit="V",
        )

    def _check_time(self, after_s: float) -> None:
        last = float(self.time[-1])
        if (
            not math.isfinite(after_s)
            or after_s < 0
            or (after_s > last and not math.isclose(after_s, last, rel_tol=1e-12))
        ):
            raise ValueError("after_s must be within the observation window")

    def error(self, after_s: float) -> Quantity:
        """Signed current error at `after_s` after the last digital edge."""
        self._check_time(after_s)
        measured = analysis.value_at(self.time, self.differential_a, after_s)
        return Quantity(
            value=(measured - self.final_differential_a) / (2 * self.reference_a),
            unit="LSB",
        )

    def absolute_error(self, after_s: float) -> Quantity:
        """Magnitude of the sampled error, in nominal differential LSB."""
        return Quantity(value=abs(value_in(self.error(after_s), "LSB")), unit="LSB")

    def settling(self, tolerance_lsb: float) -> Quantity:
        """First sample after the last excursion outside a final-DC band.

        Zero means it stays in band throughout the observation window;
        infinity means it is outside at the end of that window.
        """
        if not math.isfinite(tolerance_lsb) or tolerance_lsb <= 0:
            raise ValueError("tolerance_lsb must be finite and positive")
        return Quantity(
            value=analysis.settling_time(
                self.time,
                self.differential_a,
                self.final_differential_a,
                tolerance_lsb * 2 * self.reference_a,
            ),
            unit="s",
        )

    def residual_charge(self, after_s: float) -> Quantity:
        """Signed integral of final-code error from the last edge to `after_s`.

        This is residual charge delivered to the specified receiver, not a
        bound on voltage glitch or on a receiver's recovered signal.
        """
        self._check_time(after_s)
        return Quantity(
            value=analysis.integral(
                self.time,
                self.differential_a - self.final_differential_a,
                0.0,
                after_s,
            ),
            unit="C",
        )


class CurrentDacBench(Bench):
    def __init__(self, dut: Block, condition: Condition, reference: float) -> None:
        if not math.isfinite(reference) or reference <= 0:
            raise ValueError("reference must be finite and positive")
        self.dut = dut
        self.condition = condition
        self.reference = reference

    def _netlist(
        self,
        output_voltage: float,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
    ) -> Netlist:
        negative = (
            output_voltage
            if output_negative_voltage is None
            else output_negative_voltage
        )
        if not all(math.isfinite(v) for v in (output_voltage, negative)):
            raise ValueError("output voltages must be finite")
        if not math.isfinite(receiver_resistance_ohms) or receiver_resistance_ohms < 0:
            raise ValueError("receiver_resistance_ohms must be finite and nonnegative")
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add(
            "DUT",
            self.dut,
            ibias="ibias",
            outp="outp",
            outn="outn",
            a="a",
            an="an",
            b="b",
            bn="bn",
            c="c",
            cn="cn",
            vdd="vdd",
            vss=GROUND,
        )
        netlist.add("IBIAS", parts.isource(self.reference), p=GROUND, n="ibias")
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="drive_vdd", n=GROUND)
        for control in ("vdd", *(net for pair in _CONTROLS for net in pair)):
            netlist.add(
                "RDRIVE" + control.upper(),
                parts.resistor(_DRIVER_OHMS),
                a="drive_" + control,
                b=control,
            )
        netlist.add("VOUTP", parts.vsource(output_voltage), p="vp", n=GROUND)
        netlist.add("VOUTN", parts.vsource(negative), p="vn", n=GROUND)
        for source, voltage, output in (("AP", "vp", "outp"), ("AN", "vn", "outn")):
            receiver = output + "_receiver" if receiver_resistance_ohms else output
            netlist.add(source, parts.vsource(0.0), p=voltage, n=receiver)
            if receiver_resistance_ohms:
                netlist.add(
                    "R" + source,
                    parts.resistor(receiver_resistance_ohms),
                    a=receiver,
                    b=output,
                )
        return netlist

    def testbench(
        self,
        code: int,
        output_voltage: float,
        *,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
    ) -> Block:
        """A constant code with specified receiver voltage and impedance.

        Zero resistance clamps each output ideally, the static-linearity
        default. A finite value puts that resistance between each output
        and its voltage source; its voltage drops as the DAC sinks current.
        """
        _check_code(code)
        netlist = self._netlist(
            output_voltage, output_negative_voltage, receiver_resistance_ohms
        )
        for bit, controls in enumerate(_CONTROLS):
            for complement, control in enumerate(controls):
                high = bool(code & (1 << bit)) != bool(complement)
                netlist.add(
                    f"V{control.upper()}",
                    parts.vsource(self.condition.vdd if high else 0.0),
                    p="drive_" + control,
                    n=GROUND,
                )
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_operating_point(
        self,
        code: int,
        output_voltage: float,
        *,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
    ) -> Simulation:
        return Simulation(
            bench=self.testbench(
                code,
                output_voltage,
                output_negative_voltage=output_negative_voltage,
                receiver_resistance_ohms=receiver_resistance_ohms,
            ),
            condition=self.condition,
            analyses=[Op()],
        )

    @measurement(prepare=_prepare_operating_point, result=UNDECLARED)
    def operating_point(
        self,
        data: MeasurementData,
        code: int,
        output_voltage: float,
        *,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
    ) -> OperatingPoint:
        (result,) = data.sessions[0]
        return OperatingPoint(
            outp=Quantity(value=result.scalar_i("AP"), unit="A"),
            outn=Quantity(value=result.scalar_i("AN"), unit="A"),
            input_voltage=Quantity(value=result.scalar_v("ibias"), unit="V"),
            supply_current=Quantity(value=-result.scalar_i("VDD"), unit="A"),
        )

    def _prepare_transfer(
        self,
        output_voltage: float | None = None,
        *,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
    ) -> tuple[Simulation, ...]:
        level = self.condition.vdd / 2 if output_voltage is None else output_voltage
        return tuple(
            Simulation(
                bench=self.testbench(
                    code,
                    level,
                    output_negative_voltage=output_negative_voltage,
                    receiver_resistance_ohms=receiver_resistance_ohms,
                ),
                condition=self.condition,
                analyses=[Op()],
            )
            for code in range(_CODES)
        )

    @measurement(prepare=_prepare_transfer, result=UNDECLARED)
    def transfer(
        self,
        data: MeasurementData,
        output_voltage: float | None = None,
        *,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
    ) -> TransferCurve:
        """The eight codes' operating points, each its own testbench's, with
        one physical array.

        A Monte Carlo sample's codes see one realization: each device's
        values in a sample depend on its seed and identity alone. The
        testbenches differ only in their controls' sources, so merging
        simulates every code's in one session, at each condition and each
        chunk of Monte Carlo seeds, which loads the models once and reads
        the circuit once a seed. No DAC is replicated for the measurement.
        """
        points = [session[0] for session in data.sessions]
        return TransferCurve(
            outp_a=np.array([point.scalar_i("AP") for point in points]),
            outn_a=np.array([point.scalar_i("AN") for point in points]),
            input_voltage_v=np.array([point.scalar_v("ibias") for point in points]),
            supply_current_a=np.array([-point.scalar_i("VDD") for point in points]),
            reference_a=self.reference,
        )

    def _prepare_transition(
        self,
        before_code: int,
        after_code: int,
        rise_s: float = 1e-09,
        observe_s: float = 6e-07,
        *,
        skew_s: float = 0.0,
        output_voltage: float | None = None,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 100.0,
        max_step_s: float | None = None,
        method: IntegrationMethod = "gear",
    ) -> tuple[Simulation, Simulation]:
        _check_code(before_code)
        _check_code(after_code)
        if before_code == after_code:
            raise ValueError("a transition needs different codes")
        if not all(math.isfinite(t) and t > 0 for t in (rise_s, observe_s)):
            raise ValueError("rise_s and observe_s must be finite and positive")
        if not math.isfinite(skew_s):
            raise ValueError("skew_s must be finite")
        if max_step_s is not None and (
            not math.isfinite(max_step_s) or max_step_s <= 0
        ):
            raise ValueError("max_step_s must be finite and positive")
        level = self.condition.vdd / 2 if output_voltage is None else output_voltage
        netlist = self._netlist(
            level, output_negative_voltage, receiver_resistance_ohms
        )
        start = 20 * rise_s + abs(skew_s)
        end = start + max(0.0, skew_s) + rise_s
        for bit, controls in enumerate(_CONTROLS):
            for complement, control in enumerate(controls):
                before = bool(before_code & (1 << bit)) != bool(complement)
                after = bool(after_code & (1 << bit)) != bool(complement)
                initial = self.condition.vdd if before else 0.0
                final = self.condition.vdd if after else 0.0
                edge = start + (skew_s if complement else 0.0)
                netlist.add(
                    f"V{control.upper()}",
                    parts.vsource(
                        initial,
                        transient=[
                            (0.0, initial),
                            (edge, initial),
                            (edge + rise_s, final),
                        ],
                    ),
                    p="drive_" + control,
                    n=GROUND,
                )
        bench = netlist.build("testbench", [ground(GROUND)])
        maximum = min(observe_s / 1000, MAX_STEP_S)
        if max_step_s is not None:
            maximum = min(maximum, max_step_s)
        return (
            Simulation(
                bench=bench,
                condition=self.condition,
                analyses=[
                    Tran(
                        min(rise_s / 50, maximum),
                        end + observe_s,
                        maximum,
                        method=method,
                    )
                ],
            ),
            self._prepare_operating_point(
                after_code,
                level,
                output_negative_voltage=output_negative_voltage,
                receiver_resistance_ohms=receiver_resistance_ohms,
            ),
        )

    @measurement(prepare=_prepare_transition, result=UNDECLARED)
    def transition(
        self,
        data: MeasurementData,
        before_code: int,
        after_code: int,
        rise_s: float = 1e-09,
        observe_s: float = 6e-07,
        *,
        skew_s: float = 0.0,
        output_voltage: float | None = None,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 100.0,
        max_step_s: float | None = None,
        method: IntegrationMethod = "gear",
    ) -> CodeTransition:
        """Ramp a code's controls into the defined finite-impedance receiver.

        Each output sees `receiver_resistance_ohms` to its voltage source:
        100 ohms by default, at most 4 mV of nominal DC drop. The final DC
        target uses exactly the same resistance and receiver voltages.

        The true controls start together after a twenty-edge-time hold.
        A positive `skew_s` delays the complements; a negative one advances
        them. Times in the result begin at the end of the later edges.
        This characterizes overlap and dead time without a digital decoder.
        `max_step_s` can refine the default internal step, a thousandth
        of the observation window and at most `MAX_STEP_S`, 600 ps. Gear
        integration, the default `method`,
        damps numerical RC ringing; fast peaks and initial band entry need
        a refined step. Refined edge checks also use `method="trapezoidal"`.
        """
        level = self.condition.vdd / 2 if output_voltage is None else output_voltage
        start = 20 * rise_s + abs(skew_s)
        end = start + max(0.0, skew_s) + rise_s
        (result,) = data.sessions[0]
        target = type(self).operating_point.read(
            self,
            MeasurementData(sessions=(data.sessions[1],)),
            after_code,
            level,
            output_negative_voltage=output_negative_voltage,
            receiver_resistance_ohms=receiver_resistance_ohms,
        )
        # A rail driver takes charge from its supply on a rising edge,
        # and dumps discharge to ground rather than recovering it. Net
        # signed charge, or ideal-source PWL voltage times current, would
        # credit that discharge against the driver's actual supply cost.
        drivers = ["VDD", *("V" + net.upper() for pair in _CONTROLS for net in pair)]
        charge = sum(
            analysis.integral(
                result.x,
                np.maximum(-np.real(result.i(source)), 0.0),
                float(result.x[0]),
                float(result.x[-1]),
            )
            for source in drivers
        )
        return CodeTransition(
            before_code=before_code,
            after_code=after_code,
            time=result.x - end,
            outp_a=np.real(result.i("AP")).astype(np.float64),
            outn_a=np.real(result.i("AN")).astype(np.float64),
            bias_voltage_v=np.real(result.v("ibias")).astype(np.float64),
            final_differential_a=value_in(target.differential, "A"),
            reference_a=self.reference,
            drive_energy=Quantity(value=self.condition.vdd * charge, unit="J"),
        )
