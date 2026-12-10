# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the types that read a gain from an AC analysis share: the analysis
that they plan (`sweep`), the response of an output to one source that
OpenLoopResponse, LoopGain and LowPassResponse read of it (`plan`,
`response`), and the figures that they report of it, `GainFigures`
(gain.proto) of the first two and of BrokenLoopGain's loop gain at a break,
and a low-pass response's, of LowPassResponse and
DifferentialLowPassResponse (`low_pass`).

OpenLoopResponse and LoopGain differ in what fixture they measure, and so
in how they make the gain of the response, which each type's `extract`
states; everything else is here, once, the figures that they show of it
too (`open_loop_figure`, `loop_figure`) (decisions/specs.md, "A measurement
type measures one thing of one kind of fixture; ..."). BrokenLoopGain reads
the framework's loop gain at a break rather than a response, and shows it
as `loop_figure` does, naming the break (`broken_loop_figure`;
broken_loop_gain.py). LowPassResponse
reads its response as OpenLoopResponse does, and DifferentialLowPassResponse
its own, of a pair of outputs per volt of a pair of sources' difference;
both report a low-pass response's figures of it and show its magnitude
against frequency (`low_pass_figure`) (low_pass_response.py,
differential_low_pass_response.py).
"""

from __future__ import annotations

import math
from typing import Protocol

import numpy as np
import numpy.typing as npt

from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.measurements import analysis
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements.library.gain_pb2 import GainFigures
from ledare.spec.measurements.library.low_pass_response_pb2 import LowPassResponseResult
from ledare.spec.measurements.measurement_type import (
    Ac,
    Fixture,
    Results,
    RoleError,
    Simulation,
)
from ledare.spec.measurements.roles_pb2 import Net, Source


class AcSweep(Protocol):
    """The AC analysis of a type that reads a gain from one: from `start`
    to `stop`, `per_decade` points a decade."""

    @property
    def start(self) -> Quantity: ...

    @property
    def stop(self) -> Quantity: ...

    @property
    def per_decade(self) -> int: ...


class AcParameters(Protocol):
    """The parameters of a type that reads the gain of one output's
    response to one source from an AC analysis: its roles, the output and
    the source that drives the analysis, and the analysis, from `start` to
    `stop`, `per_decade` points a decade, as `AcSweep`'s."""

    @property
    def output(self) -> Net: ...

    @property
    def source(self) -> Source: ...

    @property
    def start(self) -> Quantity: ...

    @property
    def stop(self) -> Quantity: ...

    @property
    def per_decade(self) -> int: ...


def plan(parameters: AcParameters, fixture: Fixture) -> Simulation:
    """The AC analysis that `parameters` state, of `fixture`, whose roles
    it checks; raises ValueError for an analysis that can't run."""
    fixture.net(parameters.output)
    _magnitude(parameters, fixture)
    return sweep(parameters)


def sweep(parameters: AcSweep) -> Simulation:
    """The AC analysis that `parameters` state; raises ValueError for one
    that can't run."""
    start = value_in(parameters.start, "Hz")
    stop = value_in(parameters.stop, "Hz")
    if not 0 < start < stop:
        raise ValueError(f"an AC analysis from {start:g} Hz to {stop:g} Hz")
    if parameters.per_decade < 1:
        raise ValueError(f"an AC analysis of {parameters.per_decade} points a decade")
    return Simulation(analyses=(Ac(start, stop, parameters.per_decade),))


def response(
    parameters: AcParameters, fixture: Fixture, results: Results
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.complex128]]:
    """The analysis's frequencies, in hertz, and the output's voltage at
    each per volt of the source's AC magnitude."""
    (ac,) = results.sessions[0]
    output = np.asarray(ac.v(fixture.net(parameters.output)))
    return ac.x, output / _magnitude(parameters, fixture)


def figures(
    frequency: npt.NDArray[np.float64], gain: npt.NDArray[np.complex128]
) -> GainFigures:
    """A gain's figures: its magnitude at the lowest frequency, where it
    falls to 1 and its phase margin there, these two unset where it doesn't
    fall to 1, which an expectation that reads one records as its error."""
    found = GainFigures(dc_gain=Quantity(value=float(np.abs(gain)[0]), unit="V/V"))
    try:
        unity_gain_hz, phase_margin_deg = unity_gain(frequency, gain)
    except ValueError:
        return found
    found.unity_gain_frequency.CopyFrom(Quantity(value=unity_gain_hz, unit="Hz"))
    found.phase_margin.CopyFrom(Quantity(value=phase_margin_deg, unit="deg"))
    return found


# How far below its passband gain a low-pass response falls at its bandwidth,
# matching `analysis.cutoff_frequency`'s default and shared by `low_pass` and
# `low_pass_figure`.
_CUTOFF_DROP_DB = 3.0


def low_pass(
    frequency: npt.NDArray[np.float64], response: npt.NDArray[np.complex128]
) -> LowPassResponseResult:
    """A low-pass response's figures: its magnitude at the lowest
    frequency, the passband's gain, and the first frequency where it has
    fallen 3 dB below that, interpolated in decibels against the
    frequency's logarithm (`analysis.cutoff_frequency`), unset where it
    doesn't fall so far, which an expectation that reads it records as its
    error."""
    found = LowPassResponseResult(
        gain=Quantity(value=float(np.abs(response)[0]), unit="V/V")
    )
    try:
        bandwidth_hz = analysis.cutoff_frequency(
            frequency, response, drop_db=_CUTOFF_DROP_DB
        )
    except ValueError:
        return found
    found.bandwidth.CopyFrom(Quantity(value=bandwidth_hz, unit="Hz"))
    return found


def low_pass_figure(
    frequency: npt.NDArray[np.float64],
    response: npt.NDArray[np.complex128],
    result: LowPassResponseResult,
    name: str = "gain",
) -> shown.Figure:
    """A low-pass response's magnitude in dB against frequency, as `low_pass`
    reads it: `result`'s gain at the lowest frequency, the drop below it,
    and its bandwidth where it crosses that, each placed on its axis where
    its coordinates are finite."""
    x = shown.axis("frequency", "Hz", log=True)
    magnitude = analysis.db(response)
    passband = float(magnitude[0])
    target = passband - _CUTOFF_DROP_DB
    markers: list[shown.Marker] = []
    fields: list[shown.FieldPlace] = []
    references: list[shown.Reference] = []
    if math.isfinite(passband):
        if math.isfinite(float(frequency[0])):
            markers.append(shown.marker(frequency[0], passband, "gain", "gain"))
        fields.append(shown.place("gain", 0, "y"))
        if math.isfinite(target):
            references.append(
                shown.reference("y", target, f"gain − {_CUTOFF_DROP_DB:g} dB")
            )
    if result.HasField("bandwidth"):
        bandwidth = value_in(result.bandwidth, "Hz")
        if math.isfinite(bandwidth) and math.isfinite(target):
            markers.append(shown.marker(bandwidth, target, "bandwidth", "bandwidth"))
            fields.append(shown.place("bandwidth", 0, "x"))
    subject = "response" if name == "gain" else name
    return shown.figure(
        [
            shown.panel(
                x,
                shown.axis(name, "dB"),
                [shown.curve(name, frequency, magnitude)],
                markers=markers,
                references=references,
            )
        ],
        f"gain is the {subject} at the lowest frequency of the sweep, and "
        f"bandwidth where it has fallen {_CUTOFF_DROP_DB:g} dB below that.",
        fields,
    )


def unity_gain(
    frequency: npt.NDArray[np.float64], gain: npt.NDArray[np.complex128]
) -> tuple[float, float]:
    """Where a gain falls to 1, in hertz, and the phase margin there: 180
    degrees plus its phase, in degrees. Raises ValueError where it doesn't
    fall to 1."""
    unity_gain_hz = 10 ** analysis.crossing(
        np.log10(frequency), analysis.db(gain), 0.0, "falling"
    )
    phase_deg = phase(gain)
    phase_at_unity = float(
        np.interp(np.log10(unity_gain_hz), np.log10(frequency), phase_deg)
    )
    return unity_gain_hz, 180.0 + phase_at_unity


def phase(gain: npt.NDArray[np.complex128]) -> npt.NDArray[np.float64]:
    """A gain's phase in degrees, unwrapped along the sweep, which its
    phase margin is read of (`unity_gain`)."""
    return np.degrees(np.unwrap(np.angle(gain)))


def open_loop_figure(
    frequency: npt.NDArray[np.float64],
    gain: npt.NDArray[np.complex128],
    result: GainFigures,
) -> shown.Figure:
    """The open-loop gain's magnitude in dB and its phase above -180
    degrees against frequency, with every figure of `result` where
    `figures` reads it (`_bode`)."""
    return _bode(frequency, gain, result, "open-loop gain", _read("open-loop gain"))


def loop_figure(
    frequency: npt.NDArray[np.float64],
    loop: npt.NDArray[np.complex128],
    result: GainFigures,
) -> shown.Figure:
    """The loop gain's magnitude in dB and its phase above -180 degrees
    against frequency, with every figure of `result` where `figures` reads
    it (`_bode`)."""
    return _bode(frequency, loop, result, "loop gain", _read("loop gain"))


def broken_loop_figure(
    frequency: npt.NDArray[np.float64],
    loop: npt.NDArray[np.complex128],
    result: GainFigures,
    broken_at: str,
    missing: str | None,
) -> shown.Figure:
    """The loop gain at a break, T, as `loop_figure` shows a loop gain, its
    caption naming the terminal `broken_at` where the loop is broken and,
    where `missing` is a sentence, saying with it why `result` lacks a
    figure (broken_loop_gain.py)."""
    caption = f"The loop is broken at {broken_at}. {_read('loop gain T')}"
    if missing is not None:
        caption += f" {missing}"
    return _bode(frequency, loop, result, "loop gain", caption)


def _read(name: str) -> str:
    """How `figures` reads a gain, `name`, in a sentence."""
    return (
        f"dc_gain is the {name} at the lowest frequency of the sweep, "
        "unity_gain_frequency where it crosses 0 dB, and phase_margin its "
        "phase there above −180°."
    )


def _bode(
    frequency: npt.NDArray[np.float64],
    gain: npt.NDArray[np.complex128],
    result: GainFigures,
    name: str,
    caption: str,
) -> shown.Figure:
    """A gain, `name`, as `figures` reads it: its magnitude in dB, with
    `result`'s dc_gain at the lowest frequency and its unity_gain_frequency
    where it crosses 0 dB, and its phase above -180 degrees, with its
    phase_margin there; each that `result` has placed on its axis, and
    `caption` under it."""
    x = shown.axis("frequency", "Hz", log=True)
    magnitude = analysis.db(gain)
    top = [shown.marker(frequency[0], magnitude[0], "dc_gain", "dc_gain")]
    bottom: list[shown.Marker] = []
    fields = [shown.place("dc_gain", 0, "y")]
    if result.HasField("unity_gain_frequency"):
        crossing = result.unity_gain_frequency.value
        top.append(shown.marker(crossing, 0.0, "unity gain", "unity_gain_frequency"))
        fields.append(shown.place("unity_gain_frequency", 0, "x"))
        if result.HasField("phase_margin"):
            bottom.append(
                shown.marker(
                    crossing, result.phase_margin.value, "phase margin", "phase_margin"
                )
            )
            fields.append(shown.place("phase_margin", 1, "y"))
    return shown.figure(
        [
            shown.panel(
                x,
                shown.axis(name, "dB"),
                [shown.curve(name, frequency, magnitude)],
                markers=top,
                references=[shown.reference("y", 0.0, "0 dB")],
            ),
            shown.panel(
                x,
                shown.axis("phase above −180°", "deg"),
                [shown.curve("phase", frequency, 180.0 + phase(gain))],
                markers=bottom,
                references=[shown.reference("y", 0.0, "−180°")],
            ),
        ],
        caption,
        fields,
        shared_x=True,
    )


def _magnitude(parameters: AcParameters, fixture: Fixture) -> float:
    """The AC magnitude of the source that drives the analysis; raises
    RoleError where it has none, or a phase."""
    value = fixture.source(parameters.source).value
    if value.ac_magnitude == 0 or value.ac_phase_degrees != 0:
        raise RoleError(
            f"the role source: the fixture's {parameters.source.name} drives no "
            "AC analysis of phase 0"
        )
    return value.ac_magnitude
