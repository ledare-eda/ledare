"""Standalone Python interface to the runner's Rust raw-plot decoder and
probe walk (`ledare/spec/runner/results.rs` and `lookup.rs`), used by
`data_run.answered_alone`, `measured.py`, and tests without pulling the
decoder into measurement types' own programs."""

from __future__ import annotations

from collections.abc import Sequence

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.sim import session_pb2
from ledare.sim.simulator import Probed
from ledare.spec import preparation_pb2
from ledare.spec.measurements import _decode, protocol_pb2
from ledare.spec.measurements.protocol import ProtocolError


def simulation_result(
    session: preparation_pb2.PreparedSession,
    result: session_pb2.SessionResult,
    fixture: protocol_pb2.Fixture,
    pdk: pdk_pb2.Pdk | None = None,
    probes: Sequence[str] = (),
) -> protocol_pb2.SimulationResult:
    """The decoded results of the simulation that `session` plans, from the
    solver's result `result`, decoded by the runner's Rust decoder (`raw_plot`)
    using `fixture`, `pdk` and `probes`; raises `ProtocolError` where the
    result is another request's, lacks an output or expected vector, or
    doesn't decode."""
    try:
        raw = _decode.simulation_result(
            session.SerializeToString(deterministic=True),
            result.SerializeToString(deterministic=True),
            fixture.SerializeToString(deterministic=True),
            pdk.SerializeToString(deterministic=True) if pdk is not None else None,
            list(probes),
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return protocol_pb2.SimulationResult.FromString(raw)


def probed(
    package: circuit_pb2.Package,
    probe: str,
    pdk: pdk_pb2.Pdk | None = None,
) -> Probed:
    """Resolves `probe` inside `package` (on `pdk`, for external SPICE
    modules) through the runner's Rust probe walk, returning a `Probed`."""
    try:
        inside, net, vector = _decode.probed(
            package.SerializeToString(deterministic=True),
            probe,
            pdk.SerializeToString(deterministic=True) if pdk is not None else None,
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return Probed(tuple(inside), net, vector)
