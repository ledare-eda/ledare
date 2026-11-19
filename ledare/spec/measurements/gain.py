"""What the types that read a gain from an AC analysis share: the analysis
that they plan and the response that they read of it, OpenLoopResponse's,
LoopGain's and LowPassResponse's; and the figures that the first two
report of the gain that each makes of that response, `GainFigures`
(gain.proto).

OpenLoopResponse and LoopGain differ in what fixture they measure, and so
in how they make the gain of the response, which each type's `extract`
states; everything else is here, once (decisions/specs.md, "A measurement
type measures one thing of one kind of fixture; ..."). LowPassResponse
reads its response as OpenLoopResponse does, and reports other figures of
it (low_pass_response.py).
"""

from __future__ import annotations

from typing import Protocol

import numpy as np
import numpy.typing as npt

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Ac
from ledare.spec.measurements.gain_pb2 import GainFigures
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    RoleError,
    Simulation,
)
from ledare.spec.measurements.roles_pb2 import Net, Source


class AcParameters(Protocol):
    """The parameters of a type that reads a gain from an AC analysis: its
    roles, the output and the source that drives the analysis, and the
    analysis, from `start` to `stop`, `per_decade` points a decade."""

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


def unity_gain(
    frequency: npt.NDArray[np.float64], gain: npt.NDArray[np.complex128]
) -> tuple[float, float]:
    """Where a gain falls to 1, in hertz, and the phase margin there: 180
    degrees plus its phase, in degrees. Raises ValueError where it doesn't
    fall to 1."""
    unity_gain_hz = 10 ** analysis.crossing(
        np.log10(frequency), analysis.db(gain), 0.0, "falling"
    )
    phase_deg = np.degrees(np.unwrap(np.angle(gain)))
    phase_at_unity = float(
        np.interp(np.log10(unity_gain_hz), np.log10(frequency), phase_deg)
    )
    return unity_gain_hz, 180.0 + phase_at_unity


def _magnitude(parameters: AcParameters, fixture: Fixture) -> float:
    """The AC magnitude of the source that drives the analysis; raises
    RoleError where it has none, or a phase."""
    value = fixture.source(parameters.source).voltage_source.value
    if value.ac_magnitude == 0 or value.ac_phase_degrees != 0:
        raise RoleError(
            f"the role source: the fixture's {parameters.source.name} drives no "
            "AC analysis of phase 0"
        )
    return value.ac_magnitude
