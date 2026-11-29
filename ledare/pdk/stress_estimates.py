# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's estimates of each MOSFET finger's stress from the length of its
diffusion, which a PDK's models leave out (`PdkEstimate.stress` in
estimates.proto), whose scale a spec check's planning and reports and the
sweeps give each finger of an extracted netlist, and which Ledare's copies
of the models write into the PDK's subcircuits (ledare/sim/stress.py,
stress_models.py): those of `ESTIMATES` in ledare/listing.bzl that fill
`stress`, through a listing of their own (`stress_estimates_listing`,
estimates.bzl), so that an estimate of another kind reruns none of them
(docs/decisions/pdks_and_tools.md, "Estimates").
"""

from __future__ import annotations

import functools
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.pdk import estimate_part_pb2, estimates
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.stress_estimates_listing import ESTIMATES
from ledare.quantity import quantity
from ledare.sim import stress
from ledare.sim.gradient import Polarity

LISTED = estimates.listed(ESTIMATES)


def load(pdk: pdk_lib.Pdk) -> list[estimate_part_pb2.EstimatePart]:
    """`pdk`'s estimates of a finger's stress, each from its library
    (`//ledare/pdk:<pdk>_<name>`), which must be in the runfiles."""
    return estimates.load(pdk, sorted(LISTED), LISTED, estimate_part_pb2.EstimatePart)


def cells(
    pdk: pdk_lib.Pdk, stresses: Mapping[str, estimate_part_pb2.DiffusionStress]
) -> dict[str, tuple[Polarity, stress.Coefficients]]:
    """The cells of `pdk`'s MOSFETs that `stresses`, each an estimate's
    `stress` by its name, shift, as the netlists name them, each with its
    polarity and coefficients: of each estimate's classes by their roles,
    the descriptor's cell of the polarity. Raises ValueError where two
    shift one cell."""
    found: dict[str, tuple[Polarity, stress.Coefficients]] = {}
    for name, given in sorted(stresses.items()):
        for entry in given.classes:
            device = pdk.device_class(entry.device_class).descriptor
            if entry.polarity not in ("nmos", "pmos"):
                raise ValueError(
                    f"{name}: {entry.polarity!r} is no polarity, nmos or pmos"
                )
            polarity: Polarity = "nmos" if entry.polarity == "nmos" else "pmos"
            cell = getattr(device, polarity).cell
            if cell in found:
                raise ValueError(f"{name}: {cell} is shifted twice")
            found[cell] = (
                polarity,
                stress.Coefficients(
                    kvth0=quantity.value_in(entry.kvth0, "V*m"),
                    ku0=quantity.value_in(entry.ku0, "m"),
                    wkvth0=quantity.value_in(entry.wkvth0, "m"),
                    wku0=quantity.value_in(entry.wku0, "m"),
                    reference=quantity.value_in(entry.reference, "m"),
                ),
            )
    return found


def coefficients(
    pdk: pdk_lib.Pdk, parts: Sequence[estimate_part_pb2.EstimatePart] | None = None
) -> dict[str, stress.Coefficients]:
    """The coefficients of each of `pdk`'s MOSFET cells that its estimates
    of a finger's stress shift (`cells`), against which the read-back of
    what ngspice simulated holds each instance (ledare/sim/readback.py):
    of `parts`, the estimates that a program loaded (`load`), or without,
    of the parts that hold their coefficients alone, which the copies of
    the models write into the PDK's subcircuits, from their libraries
    (`//ledare/pdk:<pdk>_<name>_coefficients`, on which the PDK's own
    library depends), which must be in the runfiles."""
    loaded = _coefficients(pdk.name) if parts is None else parts
    stresses = {part.name: part.stress for part in loaded}
    return {cell: found for cell, (_, found) in cells(pdk, stresses).items()}


@functools.cache
def _coefficients(name: str) -> tuple[estimate_part_pb2.EstimatePart, ...]:
    found = []
    files = runfiles.Create()
    for estimate, listed in sorted(LISTED.items()):
        if name not in listed.pdks:
            continue
        path = f"_main/ledare/pdk/{name}_{estimate}_coefficients.binpb"
        located = files.Rlocation(path) if files is not None else None
        if located is None or not Path(located).exists():
            raise FileNotFoundError(
                f"{path} is not in the runfiles: depend on "
                f"//ledare/pdk:{name}_{estimate}_coefficients"
            )
        found.append(
            estimate_part_pb2.EstimatePart.FromString(Path(located).read_bytes())
        )
    return tuple(found)
