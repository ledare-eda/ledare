# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""OutputNoise: small-signal noise of a fixture at its DC operating point,
measured at one output net and referred to one driving voltage source.

Integrates the output and input-referred spectral densities over [start, stop]
by treating each positive frequency interval as a power law (a straight line in
log(density) against log(frequency), which is exact for white noise and 1/f
noise) and each interval with a zero endpoint as linear in density, and
evaluates the densities at each requested `spot` frequency on those same
segments. It shows the output's density and its rms summed over the band
up to each frequency (`summed_rms`), of the same segments, which ends at
its output_noise (`OutputNoise.show`).
"""

from __future__ import annotations

import math

import numpy as np
import numpy.typing as npt

from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Noise
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    RoleError,
    Simulation,
)
from ledare.spec.measurements.output_noise_pb2 import (
    OutputNoiseParameters,
    OutputNoiseResult,
)

# Relative tolerance for matching requested band/spot frequencies against
# ngspice's iteratively multiplied logarithmic frequency grid.
_GRID_RTOL = 1e-9


def _log_ratio(low: float, high: float) -> float:
    """ln(high / low) for 0 < low <= high without overflow or cancellation near 1."""
    if high <= 2.0 * low:
        return math.log1p((high - low) / low)
    return math.log(high) - math.log(low)


def _signed_log_ratio(a: float, b: float) -> float:
    """ln(b / a) for positive a, b without overflow or cancellation near 1."""
    if b >= a:
        return _log_ratio(a, b)
    return -_log_ratio(b, a)


def _eval_segment(f0: float, f1: float, s0: float, s1: float, freq: float) -> float:
    """Density at `freq` in [f0, f1] along the power law connecting (f0, s0)
    and (f1, s1), or linearly in density when either endpoint is 0."""
    if freq <= f0:
        return s0
    if freq >= f1:
        return s1
    if s0 > 0.0 and s1 > 0.0:
        if s0 == s1:
            return s0
        t = _log_ratio(f0, freq) / _log_ratio(f0, f1)
        return math.exp(math.log(s0) + t * _signed_log_ratio(s0, s1))
    if s0 == 0.0 and s1 == 0.0:
        return 0.0
    return s0 + (s1 - s0) * ((freq - f0) / (f1 - f0))


def _linear_rms(a: float, b: float, sa: float, sb: float) -> float:
    """sqrt(integral of s(f)^2 df over [a, b]) for s(f) linear from sa to sb,
    scaled to avoid squaring overflow or underflow."""
    peak = max(sa, sb)
    if peak == 0.0:
        return 0.0
    ua = sa / peak
    ub = sb / peak
    return peak * math.sqrt((b - a) / 3.0 * (ua * ua + ua * ub + ub * ub))


def _segment_rms(
    f0: float, f1: float, s0: float, s1: float, a: float, b: float
) -> float:
    """Exact RMS sqrt(integral of s(f)^2 df over [a, b] subset of [f0, f1])
    for the curve defined on the original segment (f0, s0) -> (f1, s1).

    For s0 > 0 and s1 > 0, s(f) = s0 * (f / f0)^alpha (power law, which stays
    the same power law on any subinterval [a, b]):
      integral(s(f)^2 df, a, b) = sa^2 * a * ln(b/a) * expm1(x)/x
                                = sb^2 * b * ln(b/a) * (-expm1(-x))/x
    where x = 2 * ln(sb / sa) + ln(b / a). Picking the form with non-positive
    exponent keeps the factor in (0, 1] and avoids overflow; keeping s outside
    the square root avoids squaring overflow and underflow.

    When either endpoint of the original segment is zero, s(f) is linear in
    density on [f0, f1] (matching `_eval_segment`), so on any subinterval
    [a, b] its exact integral is (b - a) / 3 * (sa^2 + sa*sb + sb^2).
    """
    if b <= a or (s0 == 0.0 and s1 == 0.0):
        return 0.0
    sa = _eval_segment(f0, f1, s0, s1, a)
    sb = _eval_segment(f0, f1, s0, s1, b)
    if s0 == 0.0 or s1 == 0.0 or sa == 0.0 or sb == 0.0:
        return _linear_rms(a, b, sa, sb)
    log_r = _log_ratio(a, b)
    x = 2.0 * _signed_log_ratio(sa, sb) + log_r
    if x <= 0.0:
        if abs(x) < 1e-8:
            factor = 1.0 + 0.5 * x + (x * x) / 6.0
        else:
            factor = math.expm1(x) / x
        return sa * (math.sqrt(a) * math.sqrt(log_r * factor))
    if abs(x) < 1e-8:
        factor = 1.0 - 0.5 * x + (x * x) / 6.0
    else:
        factor = -math.expm1(-x) / x
    return sb * (math.sqrt(b) * math.sqrt(log_r * factor))


def _check_spectrum(
    frequency: npt.NDArray[np.float64], density: npt.NDArray[np.float64]
) -> None:
    if frequency.ndim != 1 or density.ndim != 1 or len(frequency) != len(density):
        raise ValueError("frequency and density must be 1D arrays of the same length")
    if len(frequency) < 2:
        raise ValueError("a noise spectrum needs at least two frequency points")
    if not (np.all(np.isfinite(frequency)) and np.all(frequency > 0)):
        raise ValueError("noise frequencies must be finite and positive")
    if not np.all(np.diff(frequency) > 0):
        raise ValueError("noise frequencies must be strictly increasing")
    if not (np.all(np.isfinite(density)) and np.all(density >= 0)):
        raise ValueError("noise spectral density must be finite and non-negative")


def _clamped_in_grid(freq: float, low: float, high: float, what: str) -> float:
    if freq < low:
        if low - freq <= _GRID_RTOL * low:
            return low
        raise ValueError(
            f"{what} {freq:g} Hz is below the simulated grid [{low:g}, {high:g}] Hz"
        )
    if freq > high:
        if freq - high <= _GRID_RTOL * high:
            return high
        raise ValueError(
            f"{what} {freq:g} Hz is above the simulated grid [{low:g}, {high:g}] Hz"
        )
    return freq


def _band_segments(
    frequency: npt.NDArray[np.float64],
    density: npt.NDArray[np.float64],
    start_hz: float,
    stop_hz: float,
) -> tuple[float, float, list[tuple[float, float, float, float, float, float]]]:
    """The band [start_hz, stop_hz] clamped to the grid, and its segments:
    each grid interval that it covers, (f0, f1, s0, s1) and the part of it
    in the band, (a, b)."""
    _check_spectrum(frequency, density)
    low = float(frequency[0])
    high = float(frequency[-1])
    start = _clamped_in_grid(start_hz, low, high, "band start")
    stop = _clamped_in_grid(stop_hz, low, high, "band stop")
    if stop <= start:
        raise ValueError(
            f"noise integration band [{start_hz:g}, {stop_hz:g}] Hz is empty"
        )
    i0 = max(
        0,
        min(
            int(np.searchsorted(frequency, start, side="right")) - 1, len(frequency) - 2
        ),
    )
    i1 = max(
        1, min(int(np.searchsorted(frequency, stop, side="left")), len(frequency) - 1)
    )
    segments = []
    for k in range(i0, i1):
        f0, f1 = float(frequency[k]), float(frequency[k + 1])
        s0, s1 = float(density[k]), float(density[k + 1])
        segments.append((f0, f1, s0, s1, max(start, f0), min(stop, f1)))
    return start, stop, segments


def integrate_rms(
    frequency: npt.NDArray[np.float64],
    density: npt.NDArray[np.float64],
    start_hz: float,
    stop_hz: float,
) -> float:
    """RMS noise in V integrated over [start_hz, stop_hz] under piecewise
    power-law segments (or linear density where a segment endpoint is zero)."""
    _, _, segments = _band_segments(frequency, density, start_hz, stop_hz)
    return math.hypot(*(_segment_rms(*segment) for segment in segments))


def summed_rms(
    frequency: npt.NDArray[np.float64],
    density: npt.NDArray[np.float64],
    start_hz: float,
    stop_hz: float,
) -> tuple[list[float], list[float]]:
    """The band's start, and each segment's end in it, and the rms noise
    integrated from its start up to each, of the segments that
    `integrate_rms` sums: its last is integrate_rms's, to its rounding."""
    start, _, segments = _band_segments(frequency, density, start_hz, stop_hz)
    ends = [start]
    totals = [0.0]
    for segment in segments:
        ends.append(segment[5])
        totals.append(math.hypot(totals[-1], _segment_rms(*segment)))
    return ends, totals


def spot_density(
    frequency: npt.NDArray[np.float64],
    density: npt.NDArray[np.float64],
    freq_hz: float,
) -> float:
    """Spectral density in V/sqrt(Hz) at `freq_hz`, interpolated on the
    segment bracketing it."""
    _check_spectrum(frequency, density)
    freq = _clamped_in_grid(
        freq_hz, float(frequency[0]), float(frequency[-1]), "spot frequency"
    )
    index = max(
        0,
        min(
            int(np.searchsorted(frequency, freq, side="right")) - 1, len(frequency) - 2
        ),
    )
    return _eval_segment(
        float(frequency[index]),
        float(frequency[index + 1]),
        float(density[index]),
        float(density[index + 1]),
        freq,
    )


def _sweep_stop(start: float, stop: float, per_decade: int) -> float:
    """Stop frequency given to ngspice's `noise ... dec` so that its grid
    always covers `stop`: `stop` itself when `stop / start` is a whole number
    of decade steps, else the first grid step at or above `stop`."""
    steps = _log_ratio(start, stop) / math.log(10.0) * per_decade
    nearest = round(steps)
    if nearest >= 1 and abs(steps - nearest) <= 1e-9:
        return stop
    k = max(1, math.ceil(steps - 1e-9))
    grid_stop = start * (10.0 ** (k / per_decade))
    if grid_stop <= Noise.MAX_HZ * (1.0 + _GRID_RTOL):
        return min(grid_stop * (1.0 + 1e-6), Noise.MAX_HZ)
    return grid_stop


class OutputNoise:
    """The small-signal noise at a fixture's output net and referred to its
    driving voltage source over [start, stop]: the integrated rms noise and
    the spectral density at each requested spot frequency."""

    parameters = OutputNoiseParameters
    result = OutputNoiseResult

    def plan(
        self,
        parameters: OutputNoiseParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        output = fixture.net(parameters.output)
        source_device = fixture.source(parameters.source)
        ac_mag = source_device.voltage_source.value.ac_magnitude
        if not math.isfinite(ac_mag) or ac_mag == 0:
            raise RoleError(
                f"the role source: the fixture's {parameters.source.name} has "
                "no nonzero finite AC magnitude"
            )
        start = value_in(parameters.start, "Hz")
        stop = value_in(parameters.stop, "Hz")
        per_decade = parameters.per_decade
        requested = Noise(output, source_device.name, start, stop, per_decade)
        for spot in parameters.spot:
            freq = value_in(spot, "Hz")
            if not (
                math.isfinite(freq) and requested.start_hz <= freq <= requested.stop_hz
            ):
                raise ValueError(
                    f"spot frequency {freq:g} Hz is outside the band "
                    f"[{requested.start_hz:g}, {requested.stop_hz:g}] Hz"
                )
        sim_stop = _sweep_stop(
            requested.start_hz, requested.stop_hz, requested.points_per_decade
        )
        return Simulation(
            analyses=(
                Noise(
                    output,
                    source_device.name,
                    requested.start_hz,
                    sim_stop,
                    requested.points_per_decade,
                ),
            )
        )

    def extract(
        self,
        parameters: OutputNoiseParameters,
        fixture: Fixture,
        results: Results,
    ) -> OutputNoiseResult:
        (noise,) = results.sessions[0]
        frequency = noise.x
        onoise = noise.onoise
        inoise = noise.inoise
        start = value_in(parameters.start, "Hz")
        stop = value_in(parameters.stop, "Hz")
        spots = [value_in(spot, "Hz") for spot in parameters.spot]
        return OutputNoiseResult(
            output_noise=Quantity(
                value=integrate_rms(frequency, onoise, start, stop), unit="V"
            ),
            input_noise=Quantity(
                value=integrate_rms(frequency, inoise, start, stop), unit="V"
            ),
            output_density=[
                Quantity(value=spot_density(frequency, onoise, freq), unit="V/Hz^(1/2)")
                for freq in spots
            ],
            input_density=[
                Quantity(value=spot_density(frequency, inoise, freq), unit="V/Hz^(1/2)")
                for freq in spots
            ],
        )

    def show(
        self,
        parameters: OutputNoiseParameters,
        fixture: Fixture,
        results: Results,
        result: OutputNoiseResult,
    ) -> shown.Figure:
        """The output's noise density against frequency, with its spot
        densities, and its rms summed over the band up to each frequency,
        which ends at the result's output_noise."""
        (noise,) = results.sessions[0]
        frequency = noise.x
        onoise = noise.onoise
        ends, totals = summed_rms(
            frequency,
            onoise,
            value_in(parameters.start, "Hz"),
            value_in(parameters.stop, "Hz"),
        )
        spots = [value_in(spot, "Hz") for spot in parameters.spot]
        x = shown.axis("frequency", "Hz", log=True)
        return shown.figure(
            [
                shown.panel(
                    x,
                    shown.axis("output noise density", "V/Hz^(1/2)", log=True),
                    [shown.curve("density", frequency, onoise)],
                    markers=[
                        shown.marker(freq, density.value, "spot")
                        for freq, density in zip(
                            spots, result.output_density, strict=True
                        )
                    ],
                ),
                shown.panel(
                    x,
                    shown.axis("output noise summed up to each frequency", "V"),
                    [shown.curve("summed", ends, totals)],
                    markers=[
                        shown.marker(
                            ends[-1],
                            result.output_noise.value,
                            "output_noise",
                            "output_noise",
                        )
                    ],
                ),
            ],
            "output_noise is the output's noise density summed as rms over the band, "
            "from its start to its stop.",
            [shown.place("output_noise", 1, "y")],
            shared_x=True,
        )


if __name__ == "__main__":
    program.serve(OutputNoise())
