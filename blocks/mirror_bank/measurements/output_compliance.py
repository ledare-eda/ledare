# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""OutputCompliance, the mirror bank's own measurement type: a bank of
current mirrors fed its reference current, every output held at one
voltage by one source, swept from 0 V to a stop, each output's current and
the band around half the sweep in which it stays within a fraction of its
nominal current, its weight times the reference current: its compliance
below and its output impedance's limit above.

Its fixture holds the outputs, each through a 0 V source on its net, which
its parameters name in the outputs' order with each one's weight, and the
source that holds them all, which the type sweeps. It names each output by
its ammeter's `n`, the output's net. One user (proposals/done/measurements.md,
"Custom types").
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

import numpy as np

from blocks.mirror_bank.measurements.output_compliance_pb2 import (
    OutputComplianceParameters,
    OutputCurve,
    OutputSpan,
)
from blocks.mirror_bank.measurements.output_ratios import outputs
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Dc
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation

# The step of the outputs' voltage in the sweep, in volts: the compliance is
# interpolated between steps, to well within a millivolt.
SWEEP_STEP_V = 10e-3


def _span_points(
    voltage: np.ndarray, current: np.ndarray, nominal: float, fraction: float
) -> tuple[tuple[float, float], tuple[float, float]]:
    """The `(voltage, current / nominal)` endpoints of the span within
    `fraction` of `nominal` amperes around half the sweep: from where the
    output last rises into the band below half the sweep to where it first
    leaves it above, interpolated on the curve; half the sweep when outside
    the band there, or the sweep's end when the band is never left."""
    ratio = current / nominal
    error = np.abs(ratio - 1) - fraction
    middle = int(np.argmin(np.abs(voltage - voltage[-1] / 2)))
    if error[middle] > 0:
        point = (float(voltage[middle]), float(ratio[middle]))
        return point, point

    def edge(step: int) -> tuple[float, float]:
        k = middle
        while 0 <= k + step < len(voltage) and error[k + step] <= 0:
            k += step
        if not 0 <= k + step < len(voltage):
            return float(voltage[k]), float(ratio[k])
        # Where the error's magnitude crosses the band's edge between k and
        # k + step. Interpolating ratio with the same parameter puts the
        # marker on the drawn straight segment at that voltage, even when
        # adjacent points straddle unity.
        e0, e1 = error[k], error[k + step]
        v0, v1 = voltage[k], voltage[k + step]
        r0, r1 = ratio[k], ratio[k + step]
        return (
            float(v0 + (v1 - v0) * e0 / (e0 - e1)),
            float(r0 + (r1 - r0) * e0 / (e0 - e1)),
        )

    return edge(-1), edge(1)


def span(
    voltage: np.ndarray, current: np.ndarray, nominal: float, fraction: float
) -> tuple[float, float]:
    """The voltages between which `current` is within `fraction` of
    `nominal` amperes, around half the sweep: from where it last rises into
    that band below it to where it first leaves it above, interpolated.
    Both are half the sweep if it is outside the band there."""
    (low, _), (high, _) = _span_points(voltage, current, nominal, fraction)
    return low, high


def output_curve(
    swept: np.ndarray,
    currents: Mapping[str, np.ndarray],
    weights: Sequence[tuple[str, float]],
    reference: float,
    stop: float,
    band: float | None,
) -> OutputCurve:
    """The outputs' curve from a sweep of their voltage, `swept` in volts,
    and each output's current by its net, `currents`, in amperes, positive
    into the bank, at its points up to `stop`, which are a whole number of
    steps: with a `band`, each output's span within it of its nominal
    current, its weight in `weights`, net and weight in the outputs' order,
    times `reference`, in amperes."""
    kept = swept <= stop + SWEEP_STEP_V / 2
    voltage = swept[kept]
    curve = OutputCurve(voltage=voltage)
    for net, weight in weights:
        current = currents[net][kept]
        found = OutputSpan(current=current)
        if band is not None:
            low, high = span(voltage, current, weight * reference, band)
            found.low.CopyFrom(Quantity(value=low, unit="V"))
            found.high.CopyFrom(Quantity(value=high, unit="V"))
        curve.outputs[net].CopyFrom(found)
    return curve


class OutputCompliance:
    """The outputs' currents as one source sweeps their voltage from 0 V to
    the stop, from one DC sweep, and each output's span within the band."""

    parameters = OutputComplianceParameters
    result = OutputCurve

    def plan(
        self,
        parameters: OutputComplianceParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """The sweep of the held outputs' source from 0 V to the stop;
        raises RoleError where a role names what the fixture lacks, and
        ValueError for weights that aren't one for each ammeter, each a
        whole number, or a stop or a band that isn't positive."""
        outputs(parameters.ammeters, parameters.weights, fixture)
        swept = fixture.source(parameters.swept)
        stop = value_in(parameters.stop, "V")
        if not stop > 0:
            raise ValueError(f"the sweep stops at {stop:g} V, which isn't above 0 V")
        if parameters.HasField("band") and not value_in(parameters.band, "1") > 0:
            raise ValueError("a band is a positive fraction of a nominal current")
        return Simulation(analyses=(Dc(swept.name, 0.0, stop, SWEEP_STEP_V),))

    def extract(
        self,
        parameters: OutputComplianceParameters,
        fixture: Fixture,
        results: Results,
    ) -> OutputCurve:
        found = outputs(parameters.ammeters, parameters.weights, fixture)
        (result,) = results.sessions[0]
        return output_curve(
            result.x,
            {net: np.real(result.i(name)).astype(np.float64) for net, name, _ in found},
            [(net, weight) for net, _, weight in found],
            value_in(parameters.reference, "A"),
            value_in(parameters.stop, "V"),
            value_in(parameters.band, "1") if parameters.HasField("band") else None,
        )

    def show(
        self,
        parameters: OutputComplianceParameters,
        fixture: Fixture,
        results: Results,
        result: OutputCurve,
    ) -> shown.Figure:
        """Each output's current over its nominal current (its weight times
        the reference) against output voltage; with `band`, reference lines at
        `1 ± band` and keyed markers at each output's `low` and `high`."""
        found = outputs(parameters.ammeters, parameters.weights, fixture)
        reference = value_in(parameters.reference, "A")
        band = value_in(parameters.band, "1") if parameters.HasField("band") else None
        voltage = np.asarray(result.voltage, dtype=np.float64)
        curves: list[shown.Curve] = []
        markers: list[shown.Marker] = []
        for net, _, weight in found:
            current = np.asarray(result.outputs[net].current, dtype=np.float64)
            nominal = weight * reference
            curves.append(
                shown.curve(
                    net,
                    voltage,
                    current / nominal,
                    collection="outputs" if band is not None else "",
                    key=net if band is not None else None,
                )
            )
            if band is not None:
                (low_v, low_r), (high_v, high_r) = _span_points(
                    voltage, current, nominal, band
                )
                markers.append(
                    shown.marker(low_v, low_r, f"{net} low", "outputs.low", key=net)
                )
                markers.append(
                    shown.marker(high_v, high_r, f"{net} high", "outputs.high", key=net)
                )
        if band is not None:
            pct = f"{band * 100:g}%"
            references = [
                shown.reference("y", 1.0 - band, f"1 − {pct}"),
                shown.reference("y", 1.0 + band, f"1 + {pct}"),
            ]
            places = [
                shown.place("outputs.low", 0, "x"),
                shown.place("outputs.high", 0, "x"),
            ]
            caption = (
                "Each output's current over its nominal current (its weight "
                "times the reference) as output voltage sweeps. "
                "About half the sweep, low and high are where the current's "
                "error, as a magnitude interpolated between the sweep's "
                f"points, meets {pct} (or half the sweep when outside the "
                "band there, or the sweep's end when the band is never left)."
            )
        else:
            references = []
            places = []
            caption = (
                "Each output's current over its nominal current (its weight "
                "times the reference) as output voltage sweeps."
            )
        return shown.figure(
            [
                shown.panel(
                    shown.axis("output voltage", "V"),
                    shown.axis("current / nominal", "A/A"),
                    curves,
                    markers=markers,
                    references=references,
                )
            ],
            caption,
            places,
        )


if __name__ == "__main__":
    program.serve(OutputCompliance())
