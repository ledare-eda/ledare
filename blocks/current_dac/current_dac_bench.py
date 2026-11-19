"""Static linearity and code transitions of the current-steering DAC.

Static linearity holds both outputs at specified voltages. Transitions use
a receiver of 100 ohms to a voltage source at each output, by default, and
at half the supply by default (the spec gives the middle of its receiver's
range), giving its input a defined finite impedance and damping the
ideal-clamp current's numerical trapezoidal ringing. Currents are positive into the DAC. These measurements
include the DAC's switching and bias recovery, but do not establish a TIA's
bandwidth or closed-loop response. Complementary digital controls are driven
externally; their drive energy is outside the static current budget.

The bench holds its fixtures, its preparations and its readers apart
(decisions/specs.md, "A bench holds its fixtures, its preparations and its
readers apart, ..."): `testbench` and `transition_testbench` build the
testbenches from the bench's configuration, the DUT, the condition and the
reference current, and from their own arguments; each preparation names
fixtures and their analyses; and each reader reads its measurement's
parameters and its data alone, its `self` an `object`, so that ty refuses
any reading of the bench. The reference current, in whose LSB the readers
measure, and the supply, at which the drivers' energy is drawn, are
parameters of the measurements that read them, which the bench's
configuration fixes, so each is private, `_transfer` and `_transition`, and
the bench's method of its name, the call that a spec declares, binds them.
"""

from __future__ import annotations

import math
from collections.abc import Sequence

import numpy as np

from blocks.current_dac.current_dac_pb2 import (
    CodeTransition,
    OperatingPoint,
    TransferCurve,
)
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import IntegrationMethod, Op, Result, Tran
from ledare.spec.bench import (
    Bench,
    MeasurementCall,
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


def _edges(rise_s: float, skew_s: float) -> tuple[float, float]:
    """When a transition's true controls start their edges, after a hold
    of twenty edge times and the skew, and when the later edges end, in
    seconds."""
    start = 20 * rise_s + abs(skew_s)
    end = start + max(0.0, skew_s) + rise_s
    return start, end


def _operating_point(result: Result) -> OperatingPoint:
    """One code's operating point, from its testbench's."""
    outp, outn = result.scalar_i("AP"), result.scalar_i("AN")
    return OperatingPoint(
        outp=Quantity(value=outp, unit="A"),
        outn=Quantity(value=outn, unit="A"),
        input_voltage=Quantity(value=result.scalar_v("ibias"), unit="V"),
        supply_current=Quantity(value=-result.scalar_i("VDD"), unit="A"),
        differential=Quantity(value=outp - outn, unit="A"),
    )


def _quantities(values: np.ndarray, unit: str) -> list[Quantity]:
    """`values`, numbers in `unit`, as quantities."""
    return [Quantity(value=float(v), unit=unit) for v in values]


def transfer_curve(
    outp_a: np.ndarray,
    outn_a: np.ndarray,
    input_voltage_v: np.ndarray,
    supply_current_a: np.ndarray,
    reference_a: float,
) -> TransferCurve:
    """The transfer of eight codes whose output currents are `outp_a` and
    `outn_a`, positive into the block, at reference input voltages
    `input_voltage_v` and supply currents `supply_current_a`, from a
    reference of `reference_a` amperes. Raises ValueError unless every
    vector has eight finite values, the reference is finite and positive,
    and so is the endpoint line's step."""
    if not math.isfinite(reference_a) or reference_a <= 0:
        raise ValueError("reference_a must be finite and positive")
    for vector in (outp_a, outn_a, input_voltage_v, supply_current_a):
        if vector.shape != (_CODES,) or not np.all(np.isfinite(vector)):
            raise ValueError("a transfer curve needs eight finite values per vector")
    current = outp_a - outn_a
    lsb = float((current[-1] - current[0]) / (_CODES - 1))
    if not math.isfinite(lsb) or lsb <= 0:
        raise ValueError("the endpoint differential step must be positive")
    # Signed errors of the seven adjacent code steps, and departures from
    # the endpoint line, its zero ends included, in fitted LSB.
    dnl = np.diff(current) / lsb - 1
    line = current[0] + np.arange(_CODES) * lsb
    inl = (current - line) / lsb
    inner = enumerate(inl[1:-1], start=1)
    return TransferCurve(
        outp=outp_a,
        outn=outn_a,
        lsb=Quantity(value=lsb, unit="A"),
        dnl=_quantities(dnl, "LSB"),
        inl=_quantities(inl, "LSB"),
        gain_error=Quantity(value=lsb / (2 * reference_a) - 1, unit="1"),
        offset=Quantity(value=float(current[0] / (2 * reference_a) + 4), unit="LSB"),
        current_budget=_quantities(
            reference_a + outp_a + outn_a + supply_current_a, "A"
        ),
        input_voltage=_quantities(input_voltage_v, "V"),
        linearity={
            **{
                f"dnl_{code}_{code + 1}": Quantity(value=float(v), unit="LSB")
                for code, v in enumerate(dnl)
            },
            **{
                f"inl_{code}": Quantity(value=float(v), unit="LSB") for code, v in inner
            },
        },
    )


def code_transition(
    before_code: int,
    after_code: int,
    time: np.ndarray,
    outp_a: np.ndarray,
    outn_a: np.ndarray,
    bias_voltage_v: np.ndarray,
    final_differential_a: float,
    reference_a: float,
    drive_energy_j: float = 0.0,
    sample_s: Sequence[float] = (),
    band_lsb: float | None = None,
) -> CodeTransition:
    """An update from `before_code` to `after_code`, from its waveforms:
    `time` in seconds from the end of the last digital edge, the output
    currents `outp_a` and `outn_a`, positive into the block, and the
    reference input's `bias_voltage_v`, against the final code's
    differential current at its own operating point, `final_differential_a`,
    in LSB of twice `reference_a`. Its error and residual charge at each of
    `sample_s`, which must be in the observation window, and its settling
    into `band_lsb`, which must be finite and positive. Raises ValueError
    for waveforms that don't cross the end of the edges or have values
    that aren't finite, and for a reference, a final current or a drive
    energy that isn't finite, a negative energy or a reference that isn't
    positive."""
    if not math.isfinite(reference_a) or reference_a <= 0:
        raise ValueError("reference_a must be finite and positive")
    if not math.isfinite(final_differential_a):
        raise ValueError("final_differential_a must be finite")
    if not math.isfinite(drive_energy_j) or drive_energy_j < 0:
        raise ValueError("drive_energy must be finite and nonnegative")
    if (
        time.ndim != 1
        or len(time) < 2
        or not np.all(np.isfinite(time))
        or not np.all(np.diff(time) > 0)
        or time[0] > 0
        or time[-1] < 0
    ):
        raise ValueError("time must increase across the end of the digital edges")
    for vector in (outp_a, outn_a, bias_voltage_v):
        if vector.shape != time.shape or not np.all(np.isfinite(vector)):
            raise ValueError("transition vectors must be finite and match time")
    last = float(time[-1])
    for after_s in sample_s:
        if (
            not math.isfinite(after_s)
            or after_s < 0
            or (after_s > last and not math.isclose(after_s, last, rel_tol=1e-12))
        ):
            raise ValueError("after_s must be within the observation window")
    if band_lsb is not None and (not math.isfinite(band_lsb) or band_lsb <= 0):
        raise ValueError("tolerance_lsb must be finite and positive")
    differential = outp_a - outn_a
    transition = CodeTransition(
        before_code=before_code,
        after_code=after_code,
        time=time,
        differential=differential,
        bias_voltage=bias_voltage_v,
        final_differential=Quantity(value=final_differential_a, unit="A"),
        drive_energy=Quantity(value=drive_energy_j, unit="J"),
        bias_kick=Quantity(
            value=float(np.max(np.abs(bias_voltage_v - bias_voltage_v[0]))),
            unit="V",
        ),
    )
    for after_s in sample_s:
        measured = analysis.value_at(time, differential, after_s)
        error = (measured - final_differential_a) / (2 * reference_a)
        transition.error.add(value=error, unit="LSB")
        transition.absolute_error.add(value=abs(error), unit="LSB")
        transition.residual_charge.add(
            value=analysis.integral(
                time, differential - final_differential_a, 0.0, after_s
            ),
            unit="C",
        )
    if band_lsb is not None:
        transition.settling.CopyFrom(
            Quantity(
                value=analysis.settling_time(
                    time,
                    differential,
                    final_differential_a,
                    band_lsb * 2 * reference_a,
                ),
                unit="s",
            )
        )
    return transition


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

    @measurement(prepare=_prepare_operating_point, result=OperatingPoint)
    def operating_point(
        self: object,
        data: MeasurementData,
        code: int,
        output_voltage: float,
        *,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
    ) -> OperatingPoint:
        (result,) = data.sessions[0]
        return _operating_point(result)

    def _prepare_transfer(
        self,
        output_voltage: float | None = None,
        *,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
        reference: float,
    ) -> tuple[Simulation, ...]:
        """Each code's operating point, the outputs at `output_voltage`,
        half the supply if None; `reference` is the reader's alone."""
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

    @measurement(prepare=_prepare_transfer, result=TransferCurve)
    def _transfer(
        self: object,
        data: MeasurementData,
        output_voltage: float | None = None,
        *,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
        reference: float,
    ) -> TransferCurve:
        """The eight codes' operating points, each its own testbench's, with
        one physical array, in LSB of twice `reference`, the reference
        current, in amperes.

        A Monte Carlo sample's codes see one realization: each device's
        values in a sample depend on its seed and identity alone. The
        testbenches differ only in their controls' sources, so merging
        simulates every code's in one session, at each condition and each
        chunk of Monte Carlo seeds, which loads the models once and reads
        the circuit once a seed. No DAC is replicated for the measurement.
        """
        points = [session[0] for session in data.sessions]
        return transfer_curve(
            outp_a=np.array([point.scalar_i("AP") for point in points]),
            outn_a=np.array([point.scalar_i("AN") for point in points]),
            input_voltage_v=np.array([point.scalar_v("ibias") for point in points]),
            supply_current_a=np.array([-point.scalar_i("VDD") for point in points]),
            reference_a=reference,
        )

    def transfer(
        self,
        output_voltage: float | None = None,
        *,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 0.0,
    ) -> MeasurementCall[CurrentDacBench, TransferCurve]:
        """`_transfer` into the receiver that the spec gives, against the
        bench's reference current, which it binds: the call that a spec
        declares."""
        return CurrentDacBench._transfer.call(
            output_voltage,
            output_negative_voltage=output_negative_voltage,
            receiver_resistance_ohms=receiver_resistance_ohms,
            reference=self.reference,
        )

    def transition_testbench(
        self,
        before_code: int,
        after_code: int,
        rise_s: float,
        output_voltage: float,
        *,
        skew_s: float = 0.0,
        output_negative_voltage: float | None = None,
        receiver_resistance_ohms: float = 100.0,
    ) -> Block:
        """The controls stepping from `before_code` to `after_code`, each
        source ramping in `rise_s` through its driver after a hold of twenty
        ramps, the complements `skew_s` later, the outputs into the receiver
        at `output_voltage` (`output_negative_voltage` for outn, if given)
        through `receiver_resistance_ohms`."""
        netlist = self._netlist(
            output_voltage, output_negative_voltage, receiver_resistance_ohms
        )
        start, _ = _edges(rise_s, skew_s)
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
        return netlist.build("testbench", [ground(GROUND)])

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
        sample_s: tuple[float, ...] = (),
        band_lsb: float | None = None,
        reference: float,
        supply: float,
    ) -> tuple[Simulation, Simulation]:
        """The transition's transient, and the final code's operating point
        into the same receiver, the outputs at `output_voltage`, half the
        supply if None; `sample_s`, `band_lsb`, `reference` and `supply` are
        the reader's alone."""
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
        bench = self.transition_testbench(
            before_code,
            after_code,
            rise_s,
            level,
            skew_s=skew_s,
            output_negative_voltage=output_negative_voltage,
            receiver_resistance_ohms=receiver_resistance_ohms,
        )
        _, end = _edges(rise_s, skew_s)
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

    @measurement(prepare=_prepare_transition, result=CodeTransition)
    def _transition(
        self: object,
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
        sample_s: tuple[float, ...] = (),
        band_lsb: float | None = None,
        reference: float,
        supply: float,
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

        The error and the residual charge are read at each of `sample_s`
        after the last edge, and the settling into a band of `band_lsb`
        about the final code's current (`code_transition`), in LSB of twice
        `reference`, the reference current, in amperes; the drivers' energy
        is drawn from `supply`, in volts.
        """
        _, end = _edges(rise_s, skew_s)
        (result,) = data.sessions[0]
        (final,) = data.sessions[1]
        target = _operating_point(final)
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
        return code_transition(
            before_code,
            after_code,
            result.x - end,
            np.real(result.i("AP")).astype(np.float64),
            np.real(result.i("AN")).astype(np.float64),
            np.real(result.v("ibias")).astype(np.float64),
            value_in(target.differential, "A"),
            reference,
            supply * charge,
            sample_s,
            band_lsb,
        )

    def transition(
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
        sample_s: tuple[float, ...] = (),
        band_lsb: float | None = None,
    ) -> MeasurementCall[CurrentDacBench, CodeTransition]:
        """`_transition` with what the spec or a script gives, against the
        bench's reference current and from its supply, the condition's,
        which it binds: the call that a spec declares."""
        return CurrentDacBench._transition.call(
            before_code,
            after_code,
            rise_s,
            observe_s,
            skew_s=skew_s,
            output_voltage=output_voltage,
            output_negative_voltage=output_negative_voltage,
            receiver_resistance_ohms=receiver_resistance_ohms,
            max_step_s=max_step_s,
            method=method,
            sample_s=sample_s,
            band_lsb=band_lsb,
            reference=self.reference,
            supply=self.condition.vdd,
        )
