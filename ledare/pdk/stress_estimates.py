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
(docs/internal/decisions/pdks_and_tools.md, "Estimates").
"""

from __future__ import annotations

import functools
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.pdk import _estimates, estimate_part_pb2, estimates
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
    polarity and coefficients, in the order of the estimates' names and of
    their classes: of each estimate's classes by their roles, the
    descriptor's cell of the polarity. Raises PdkError of a class that the
    descriptor doesn't have, ValueError of a polarity of neither MOSFET and
    where two shift one cell, and QuantityError of a coefficient of another
    dimension. The crate `estimates`' (estimates.rs's `stress_cells`), the
    one lookup, which sign-off's planners in Rust call too."""
    found: dict[str, tuple[Polarity, stress.Coefficients]] = {}
    for cell, polarity, kvth0, ku0, wkvth0, wku0, reference in _estimates.stress_cells(
        pdk.descriptor.SerializeToString(),
        [(name, given.SerializeToString()) for name, given in stresses.items()],
        pdk_lib.PdkError,
        quantity.QuantityError,
    ):
        found[cell] = (
            "nmos" if polarity == "nmos" else "pmos",
            stress.Coefficients(
                kvth0=kvth0, ku0=ku0, wkvth0=wkvth0, wku0=wku0, reference=reference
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
    the models write into the PDK's subcircuits, from `pdk`'s manifest."""
    if parts is not None:
        loaded: Sequence[estimate_part_pb2.EstimatePart] = parts
    elif pdk._manifest is not None:
        loaded = tuple(
            estimate_part_pb2.EstimatePart.FromString(path.read_bytes())
            for path in coefficient_files(pdk)
        )
    else:
        loaded = _coefficients(pdk.name)
    stresses = {part.name: part.stress for part in loaded}
    return {cell: found for cell, (_, found) in cells(pdk, stresses).items()}


def coefficient_files(pdk: pdk_lib.Pdk | str) -> list[Path]:
    """The files of the parts of `pdk`'s estimates of a finger's stress that
    hold their coefficients alone, in their estimates' names' order."""
    if isinstance(pdk, pdk_lib.Pdk):
        if pdk._manifest is not None:
            return [
                pdk_lib.resolve(
                    pdk,
                    pdk._manifest.stress_coefficients[estimate],
                    f"stress coefficients for {estimate}",
                )
                for estimate in sorted(pdk._manifest.stress_coefficients)
            ]
        name = pdk.name
    else:
        name = pdk
    found = []
    files = runfiles.Create()
    for estimate, listed in sorted(LISTED.items()):
        if name not in listed.pdks:
            continue
        path = ledare_runfiles.own_path(
            f"ledare/pdk/{name}_{estimate}_coefficients.binpb"
        )
        located = files.Rlocation(path) if files is not None else None
        if located is None or not Path(located).exists():
            raise FileNotFoundError(
                f"{path} is not in the runfiles: depend on "
                f"//ledare/pdk:{name}_{estimate}_coefficients"
            )
        found.append(Path(located))
    return found


@functools.cache
def _coefficients(name: str) -> tuple[estimate_part_pb2.EstimatePart, ...]:
    return tuple(
        estimate_part_pb2.EstimatePart.FromString(path.read_bytes())
        for path in coefficient_files(name)
    )
