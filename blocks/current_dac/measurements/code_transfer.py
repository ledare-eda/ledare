# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""CodeTransfer, the current DAC's own measurement type: a current-steering
DAC's code transfer, a testbench each code, its endpoint DNL and INL, its
gain error and offset, and each code's current and reference input voltage.

The fixture is the DAC's: its six complementary controls, each a source
behind its driver, its outputs held by their receiver through ammeters, the
reference current into its input and the drivers' supply. The codes are the
type's: it drives each control at the supply's level where the code sets it
and at 0 V where it doesn't, its complement the other, one operating point
a code, which differ only in their controls' sources, so that a merge
simulates every code's in one session (decisions/specs.md, "A source's
waveform in a transient that its bench fixes is its fixture's, ..."). One
user (proposals/done/measurements.md, "Custom types").
"""

from __future__ import annotations

import math
from collections.abc import Sequence

import numpy as np

from blocks.current_dac.measurements.code_transfer_pb2 import (
    CodeTransferParameters,
    TransferCurve,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Op
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program, roles_pb2
from ledare.spec.measurements.measurement_type import (
    Drive,
    Fixture,
    Results,
    RoleError,
    Simulation,
    drive,
)


def codes(controls: Sequence[roles_pb2.Source]) -> int:
    """How many codes `controls` set, each bit's true control and its
    complement; raises RoleError for an odd count or none."""
    if not controls or len(controls) % 2:
        raise RoleError(
            "the role controls: each bit's true control and its complement, "
            f"in pairs, and there are {len(controls)}"
        )
    return 2 ** (len(controls) // 2)


def check_code(code: int, count: int) -> None:
    """Raises ValueError unless `code` is one of `count` codes."""
    if not 0 <= code < count:
        raise ValueError(f"a code from 0 to {count - 1}, not {code}")


def high(fixture: Fixture, supply: roles_pb2.Source) -> float:
    """The level of a high control: the drivers' supply's DC level."""
    return fixture.source(supply).voltage_source.value.dc


def levels(code: int, controls: int, level: float) -> list[float]:
    """Each control's level at `code`, of `controls` controls in pairs from
    the least significant bit: `level` where it is high, 0 V where it is
    low, each complement the other."""
    found = []
    for control in range(controls):
        bit, complement = divmod(control, 2)
        on = bool(code & (1 << bit)) != bool(complement)
        found.append(level if on else 0.0)
    return found


def driven(
    controls: Sequence[roles_pb2.Source], code: int, level: float
) -> tuple[Drive, ...]:
    """The controls driven at `code`'s DC levels (`levels`)."""
    return tuple(
        drive(control, value)
        for control, value in zip(controls, levels(code, len(controls), level))
    )


def _quantities(values: np.ndarray, unit: str) -> list[Quantity]:
    """`values`, numbers in `unit`, as quantities."""
    return [Quantity(value=float(v), unit=unit) for v in values]


def _samples(
    parameters: CodeTransferParameters,
    fixture: Fixture,
    results: Results,
) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray, float]:
    """The per-code currents and input voltage from each code's operating
    point, and the reference current in amperes."""
    points = [session[0] for session in results.sessions]
    # A source's current flows from p through it to n: the supply's
    # into the circuit is its negative.
    return (
        np.array([point.scalar_i(parameters.outp.name) for point in points]),
        np.array([point.scalar_i(parameters.outn.name) for point in points]),
        np.array([point.scalar_v(fixture.net(parameters.input)) for point in points]),
        np.array([-point.scalar_i(parameters.supply.name) for point in points]),
        value_in(parameters.reference, "A"),
    )


def _transfer(
    outp_a: np.ndarray,
    outn_a: np.ndarray,
    input_voltage_v: np.ndarray,
    supply_current_a: np.ndarray,
    reference_a: float,
) -> tuple[np.ndarray, float, np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """The differential current, fitted LSB, endpoint line, DNL, INL and
    static current budget of one code transfer, shared by `transfer_curve`
    and `show`."""
    codes = len(outp_a)
    if not math.isfinite(reference_a) or reference_a <= 0:
        raise ValueError("reference_a must be finite and positive")
    for vector in (outp_a, outn_a, input_voltage_v, supply_current_a):
        if codes < 2 or vector.shape != (codes,) or not np.all(np.isfinite(vector)):
            raise ValueError(
                "a transfer curve needs one finite value a code per vector"
            )
    current = outp_a - outn_a
    lsb = float((current[-1] - current[0]) / (codes - 1))
    if not math.isfinite(lsb) or lsb <= 0:
        raise ValueError("the endpoint differential step must be positive")
    # Signed errors of the adjacent code steps, and departures from the
    # endpoint line, its zero ends included, in fitted LSB.
    dnl = np.diff(current) / lsb - 1
    line = current[0] + np.arange(codes) * lsb
    inl = (current - line) / lsb
    budget = reference_a + outp_a + outn_a + supply_current_a
    return current, lsb, dnl, inl, line, budget


def transfer_curve(
    outp_a: np.ndarray,
    outn_a: np.ndarray,
    input_voltage_v: np.ndarray,
    supply_current_a: np.ndarray,
    reference_a: float,
) -> TransferCurve:
    """The transfer of the codes whose output currents are `outp_a` and
    `outn_a`, positive into the block, at reference input voltages
    `input_voltage_v` and supply currents `supply_current_a`, from a
    reference of `reference_a` amperes. Raises ValueError unless every
    vector has one finite value a code, at least two, the reference is
    finite and positive, and so is the endpoint line's step."""
    current, lsb, dnl, inl, _, budget = _transfer(
        outp_a, outn_a, input_voltage_v, supply_current_a, reference_a
    )
    codes = len(outp_a)
    inner = enumerate(inl[1:-1], start=1)
    return TransferCurve(
        outp=outp_a,
        outn=outn_a,
        lsb=Quantity(value=lsb, unit="A"),
        dnl=_quantities(dnl, "LSB"),
        inl=_quantities(inl, "LSB"),
        gain_error=Quantity(value=lsb / (2 * reference_a) - 1, unit="1"),
        offset=Quantity(
            value=float(current[0] / (2 * reference_a) + codes / 2), unit="LSB"
        ),
        current_budget=_quantities(budget, "A"),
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


class CodeTransfer:
    """Each code's operating point, a testbench of its own with its
    controls at the code's levels, read as one transfer."""

    parameters = CodeTransferParameters
    result = TransferCurve

    def plan(
        self,
        parameters: CodeTransferParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> tuple[Simulation, ...]:
        """An operating point a code, its controls driven at the code's
        levels; raises RoleError where a role names what the fixture lacks,
        and ValueError for a reference that isn't positive."""
        count = codes(parameters.controls)
        for control in parameters.controls:
            fixture.source(control)
        for ammeter in (parameters.outp, parameters.outn):
            fixture.source(ammeter)
        fixture.net(parameters.input)
        if not value_in(parameters.reference, "A") > 0:
            raise ValueError("a reference current that isn't positive")
        level = high(fixture, parameters.supply)
        return tuple(
            Simulation(
                analyses=(Op(),), drives=driven(parameters.controls, code, level)
            )
            for code in range(count)
        )

    def extract(
        self,
        parameters: CodeTransferParameters,
        fixture: Fixture,
        results: Results,
    ) -> TransferCurve:
        outp_a, outn_a, input_voltage_v, supply_current_a, reference_a = _samples(
            parameters, fixture, results
        )
        return transfer_curve(
            outp_a=outp_a,
            outn_a=outn_a,
            input_voltage_v=input_voltage_v,
            supply_current_a=supply_current_a,
            reference_a=reference_a,
        )

    def show(
        self,
        parameters: CodeTransferParameters,
        fixture: Fixture,
        results: Results,
        result: TransferCurve,
    ) -> shown.Figure:
        """Four stacked panels over integer code: the differential output
        current with its endpoint fit, DNL and INL together in fitted LSB,
        each code's static current, and each code's reference input voltage."""
        outp_a, outn_a, input_voltage_v, supply_current_a, reference_a = _samples(
            parameters, fixture, results
        )
        current, _, dnl, inl, line, budget = _transfer(
            outp_a, outn_a, input_voltage_v, supply_current_a, reference_a
        )
        count = len(current)
        code_axis = np.arange(count, dtype=float)
        step_axis = np.arange(count - 1, dtype=float) + 0.5
        x = shown.axis("code", "1")
        linearity_markers = [
            *(
                shown.marker(
                    step_axis[k],
                    float(dnl[k]),
                    f"dnl_{k}_{k + 1}",
                    "linearity",
                    key=f"dnl_{k}_{k + 1}",
                )
                for k in range(count - 1)
            ),
            *(
                shown.marker(
                    code_axis[k],
                    float(inl[k]),
                    f"inl_{k}",
                    "linearity",
                    key=f"inl_{k}",
                )
                for k in range(1, count - 1)
            ),
        ]
        budget_markers = [
            shown.marker(
                code_axis[k],
                float(budget[k]),
                f"code {k}",
                "current_budget",
                key=str(k),
            )
            for k in range(count)
        ]
        input_markers = [
            shown.marker(
                code_axis[k],
                float(input_voltage_v[k]),
                f"code {k}",
                "input_voltage",
                key=str(k),
            )
            for k in range(count)
        ]
        return shown.figure(
            [
                shown.panel(
                    x,
                    shown.axis("differential current", "A"),
                    [
                        shown.points("differential current", code_axis, current),
                        shown.curve(
                            "endpoint fit",
                            [0.0, float(count - 1)],
                            [float(line[0]), float(line[-1])],
                        ),
                    ],
                    markers=[
                        shown.marker(
                            (count - 1) / 2,
                            float((line[0] + line[-1]) / 2),
                            "LSB",
                            "lsb",
                            value=result.lsb,
                        )
                    ],
                ),
                shown.panel(
                    x,
                    shown.axis("linearity", "LSB"),
                    [
                        shown.points("DNL", step_axis, dnl),
                        shown.points("INL", code_axis, inl),
                    ],
                    markers=linearity_markers,
                    references=[shown.reference("y", 0.0, "0 LSB")],
                ),
                shown.panel(
                    x,
                    shown.axis("static current", "A"),
                    [shown.points("static current", code_axis, budget)],
                    markers=budget_markers,
                ),
                shown.panel(
                    x,
                    shown.axis("reference input voltage", "V"),
                    [shown.points("input voltage", code_axis, input_voltage_v)],
                    markers=input_markers,
                ),
            ],
            f"The endpoint line connects codes 0 and {count - 1}; its step is "
            "one fitted LSB. DNL of each step from code k to k+1 is drawn at "
            f"k+0.5, and INL at each code from 0 to {count - 1}, both in "
            "fitted LSB.",
            [
                shown.place("linearity", 1, "y"),
                shown.place("dnl", 1, "y"),
                shown.place("inl", 1, "y"),
                shown.place("current_budget", 2, "y"),
                shown.place("input_voltage", 3, "y"),
            ],
            shared_x=True,
        )


if __name__ == "__main__":
    program.serve(CodeTransfer())
