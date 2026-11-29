# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""CapacitorWeights, the CDAC's own measurement type: the weights of a
binary-weighted capacitor array's bits, and from them its DNL, INL and
gain, from one AC simulation.

A bit's weight is the fraction of a step on its bottom plate that reaches
the floating top plate: C_k / (C_total + C_parasitic), where C_total is the
array's capacitance and C_parasitic the top plate's to everything else.
Measuring the divider directly takes a simulation per bit. By reciprocity
it is also the ratio of the currents into bottom plate k and into the top
plate when the top plate is driven and every bottom plate is held at AC
ground, which one AC simulation gives for every bit, with the same Monte
Carlo values for all of them. Its fixture drives the top plate, a source
of an AC magnitude and phase 0, and holds each bottom plate, a source of
its own of no AC, which its parameters name, LSB first, then the dummy's.
One user (proposals/done/measurements.md, "Custom types").
"""

from __future__ import annotations

from collections.abc import Sequence

import numpy as np

from blocks.cdac.measurements.capacitor_weights_pb2 import (
    CapacitorWeightsParameters,
    CapacitorWeightsResult,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Ac
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    RoleError,
    Simulation,
)


def nonlinearity(bits: Sequence[float]) -> tuple[np.ndarray, np.ndarray]:
    """The DNL of each code from the first and the INL of each code, in
    LSB, of an array whose bits weigh `bits`, LSB first: each step's
    difference from the average step, and each level's from the line
    through the first and last codes' levels."""
    codes = np.arange(2 ** len(bits))
    on = (codes[:, None] >> np.arange(len(bits))) & 1
    # The top plate's step for each code, in units of a step on the
    # bottom plates.
    levels = on @ np.array(bits)
    steps = np.diff(levels)
    lsb = (levels[-1] - levels[0]) / (len(levels) - 1)
    return steps / steps.mean() - 1, (levels - levels[0]) / lsb - np.arange(len(levels))


def _lsb(values: np.ndarray) -> list[Quantity]:
    """`values`, numbers in LSB, as quantities."""
    return [Quantity(value=float(v), unit="LSB") for v in values]


def capacitor_weights(
    top: complex, into: Sequence[complex], frequency_hz: float, magnitude: float
) -> CapacitorWeightsResult:
    """The weights of an array from its AC currents at `frequency_hz`, of
    its top plate driven at `magnitude` volts: `top` into the top plate,
    and `into` out of each bottom plate, each bit's, LSB first, then the
    dummy's. Its DNL is by the code, code 0's 0 (`CapacitorWeightsResult`)."""
    omega = 2 * np.pi * frequency_hz
    weights = [(current / top).real for current in into]
    array = sum(current.imag for current in into) / omega / magnitude
    parasitic = top.imag / omega / magnitude - array
    *bit_weights, dummy = weights
    dnl, inl = nonlinearity(bit_weights)
    # No step reaches code 0.
    by_code = np.concatenate(([0.0], dnl))
    return CapacitorWeightsResult(
        bits=bit_weights,
        dummy=dummy,
        array=Quantity(value=array, unit="F"),
        parasitic=Quantity(value=parasitic, unit="F"),
        gain=Quantity(value=sum(bit_weights) + dummy, unit="V/V"),
        capacitance=Quantity(value=array + parasitic, unit="F"),
        dnl=_lsb(by_code),
        dnl_magnitude=_lsb(np.abs(by_code)),
        inl=_lsb(inl),
        inl_magnitude=_lsb(np.abs(inl)),
    )


def _magnitude(parameters: CapacitorWeightsParameters, fixture: Fixture) -> float:
    """The AC magnitude of the source that drives the top plate, each
    bottom plate's source checked: raises RoleError where the top's drives
    no AC of phase 0, a plate's drives any, or the plates are fewer than a
    bit's and the dummy's."""
    value = fixture.source(parameters.top).voltage_source.value
    if value.ac_magnitude == 0 or value.ac_phase_degrees != 0:
        raise RoleError(
            f"the role top: the fixture's {parameters.top.name} drives no AC "
            "analysis of phase 0"
        )
    if len(parameters.plates) < 2:
        raise RoleError(
            "the role plates: each bit's bottom plate's source, LSB first, then "
            f"the dummy's, at least two, and there are {len(parameters.plates)}"
        )
    for plate in parameters.plates:
        if fixture.source(plate).voltage_source.value.ac_magnitude != 0:
            raise RoleError(
                f"the role plates: the fixture's {plate.name} drives an AC "
                "analysis, where it holds its bottom plate at AC ground"
            )
    return value.ac_magnitude


class CapacitorWeights:
    """The weights of a capacitor array's bits, from one AC analysis of
    its fixture at `frequency`, each bottom plate's current over the top
    plate's."""

    parameters = CapacitorWeightsParameters
    result = CapacitorWeightsResult

    def plan(
        self,
        parameters: CapacitorWeightsParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        _magnitude(parameters, fixture)
        frequency_hz = value_in(parameters.frequency, "Hz")
        if not frequency_hz > 0:
            raise ValueError(f"an AC analysis at {frequency_hz:g} Hz")
        return Simulation(analyses=(Ac(frequency_hz, frequency_hz, 1),))

    def extract(
        self,
        parameters: CapacitorWeightsParameters,
        fixture: Fixture,
        results: Results,
    ) -> CapacitorWeightsResult:
        magnitude = _magnitude(parameters, fixture)
        (ac,) = results.sessions[0]
        # ngspice's currents flow from the circuit into a source's p: the
        # top's is the current into the top plate, negated, and a bottom
        # plate's source's is the current out of the plate.
        top = -complex(np.asarray(ac.i(parameters.top.name))[0])
        into = [complex(np.asarray(ac.i(plate.name))[0]) for plate in parameters.plates]
        return capacitor_weights(
            top, into, value_in(parameters.frequency, "Hz"), magnitude
        )

    def show(
        self,
        parameters: CapacitorWeightsParameters,
        fixture: Fixture,
        results: Results,
        result: CapacitorWeightsResult,
    ) -> shown.Figure:
        """DNL and INL magnitudes by code (excluding code 0 from DNL, as no
        step reaches it), and each plate's weight with their running sum ending
        at `gain`."""
        n_bits = len(result.bits)
        count = len(result.inl_magnitude)
        dnl_mag = [value_in(q, "LSB") for q in result.dnl_magnitude]
        inl_mag = [value_in(q, "LSB") for q in result.inl_magnitude]
        # Code 0 has no preceding step; draw DNL from code 1 only.
        step_codes = np.arange(1, count, dtype=float)
        all_codes = np.arange(count, dtype=float)
        plate_axis = np.arange(n_bits + 1, dtype=float)
        plate_weights = [*result.bits, result.dummy]
        cumulative = np.cumsum(plate_weights)
        gain_vv = value_in(result.gain, "V/V")
        dnl_markers = [
            shown.marker(float(k), dnl_mag[k], f"code {k}", "dnl_magnitude", key=str(k))
            for k in range(1, count)
        ]
        inl_markers = [
            shown.marker(float(k), inl_mag[k], f"code {k}", "inl_magnitude", key=str(k))
            for k in range(count)
        ]
        code_axis = shown.axis("code", "1")
        return shown.figure(
            [
                shown.panel(
                    code_axis,
                    shown.axis("|DNL|", "LSB"),
                    [shown.points("|DNL|", step_codes, dnl_mag[1:])],
                    markers=dnl_markers,
                ),
                shown.panel(
                    code_axis,
                    shown.axis("|INL|", "LSB"),
                    [shown.points("|INL|", all_codes, inl_mag)],
                    markers=inl_markers,
                ),
                shown.panel(
                    shown.axis("plate", "1"),
                    shown.axis("weight", "V/V"),
                    [
                        shown.points("cumulative weight", plate_axis, cumulative),
                        shown.points("plate weight", plate_axis, plate_weights),
                    ],
                    markers=[shown.marker(float(n_bits), gain_vv, "gain", "gain")],
                    references=[shown.reference("y", 1.0, "ideal 1 V/V")],
                ),
            ],
            f"|DNL| is drawn from code 1 to {count - 1} (no step reaches code "
            f"0) and |INL| from code 0 to {count - 1}, in fitted LSB, from "
            f"the reciprocity weights of the {n_bits} bits (plates 0 to "
            f"{n_bits - 1}, LSB first) and dummy (plate {n_bits}); their "
            "running sum ends at gain.",
            [
                shown.place("dnl_magnitude", 0, "y"),
                shown.place("inl_magnitude", 1, "y"),
                shown.place("gain", 2, "y"),
            ],
        )


if __name__ == "__main__":
    program.serve(CapacitorWeights())
