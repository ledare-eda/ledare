"""Ledare's estimates of each MOSFET finger's stress from the length of its
diffusion, which a PDK's models leave out (`PdkEstimate.stress` in
estimates.proto), whose scale a spec check's planning and reports and the
sweeps give each finger of an extracted netlist, and which Ledare's copies
of the models write into the PDK's subcircuits (ic/ledare/sim/stress.py,
stress_models.py): those of `ESTIMATES` in ic/ledare/listing.bzl that fill
`stress`, through a listing of their own (`stress_estimates_listing`,
estimates.bzl), so that an estimate of another kind reruns none of them
(ic/ledare/docs/decisions/pdks_and_tools.md, "Estimates").
"""

from __future__ import annotations

from collections.abc import Mapping

from ic.ledare.pdk import estimate_part_pb2, estimates
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.stress_estimates_listing import ESTIMATES
from ic.ledare.sim import stress
from ic.ledare.sim.gradient import Polarity

LISTED = estimates.listed(ESTIMATES)


def load(pdk: pdk_lib.Pdk) -> list[estimate_part_pb2.EstimatePart]:
    """`pdk`'s estimates of a finger's stress, each from its library
    (`//ic/ledare/pdk:<pdk>_<name>`), which must be in the runfiles."""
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
                    kvth0=entry.kvth0_v_m,
                    ku0=entry.ku0_m,
                    wkvth0=entry.wkvth0_m,
                    wku0=entry.wku0_m,
                    reference=entry.reference_m,
                ),
            )
    return found
