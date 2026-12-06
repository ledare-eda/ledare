# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The simulator's configuration of a PDK (ledare/pdk/simulation.proto,
`PdkInfo.simulator.config`), which only the simulator's readers in a
program's own process read: the deck compiler's in-process callers, the
netlister's tests and the block under test, which passes it on.

The PDK loader (pdk.py) doesn't read it, so that a program that reads none
of it, as block code and planning don't, links none of its format
(decisions/pdks_and_tools.md, "`Simulation` is a file of its own, ...").

For framework code only: block code must not read files.
"""

from __future__ import annotations

from dataclasses import dataclass, field, fields

from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, simulation_pb2


@dataclass(frozen=True)
class _Given(pdk_lib.Pdk):
    """A PDK of the simulator's configuration that it was made with
    (`with_simulation`)."""

    simulation: simulation_pb2.Simulation = field(
        default_factory=simulation_pb2.Simulation, repr=False, compare=False
    )


# Each configuration that a manifest names, by the manifest's kind of path
# and its path, loaded on first use, so that a program reads each file once.
_LOADED: dict[tuple[int, str], simulation_pb2.Simulation] = {}


def with_simulation(
    of: pdk_pb2.Pdk | pdk_lib.Pdk, simulation: simulation_pb2.Simulation
) -> pdk_lib.Pdk:
    """A PDK of `simulation`, its simulator's configuration: of `of`, a
    descriptor, without a manifest, of what a program was given, as the
    runner's files give them, or of a test's own; or of `of`, a PDK, with
    its descriptor, its manifest and its simulator's facts, as a test
    changes a loaded PDK's configuration."""
    if isinstance(of, pdk_pb2.Pdk):
        return _Given(of, simulation=simulation)
    kept = {found.name: getattr(of, found.name) for found in fields(pdk_lib.Pdk)}
    return _Given(**kept, simulation=simulation)


def simulation_of(pdk: pdk_lib.Pdk) -> simulation_pb2.Simulation:
    """The simulator's configuration of `pdk`: the one that `pdk` was made
    with (`with_simulation`), else the one that its manifest names, loaded
    on first use, so that a program that reads none of it needs no such
    file among its inputs."""
    if isinstance(pdk, _Given):
        return pdk.simulation
    manifest = pdk_lib.manifest_of(pdk)
    key = (manifest.path_kind, manifest.simulation)
    found = _LOADED.get(key)
    if found is None:
        path = pdk_lib.resolve(pdk, manifest.simulation, "simulation")
        found = simulation_pb2.Simulation.FromString(path.read_bytes())
        _LOADED[key] = found
    return found
