"""The current in each wire and cut of a cell, at each of its block's
states and over each of its activities' periods (`measure`): what enters
its regions split over each net's network, at every set of resistances
and every exit, the worst kept wire by wire and figure by figure
(`measure_entering`); and what the network can't carry as drawn, current
into metal that no pin leads out of, or into diffusion that no contact
joins to metal, where it doesn't add up to nothing (`KCL_TOLERANCE`).

The crate `em_network` measures it (measuring.rs, proposals/layout_in_rust.md,
step 16g); `rested`, `unbalanced` and `Units` stay here for the poly checks
(poly.py), which measure on networks of their own."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

import numpy as np
import numpy.typing as npt

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.tech import Tech, TechError
from ledare.signoff.electromigration import _network, electromigration_report_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import (
    FLOOR,
    Amperes,
    Entering,
    Measured,
)
from ledare.signoff.electromigration.inlets import inlets_of
from ledare.signoff.electromigration.mesh import MESH_ASPECT, MESH_SIZE
from ledare.signoff.electromigration.network import Network, crossed
from ledare.signoff.electromigration.shapes import ElectromigrationError, Flat

# How far the currents into a part of a net's metal that has no pin, or
# into diffusion that no contact joins to metal, may be from adding up to
# nothing, as a fraction of their sizes: a numerical check that the
# simulated currents balance, within the simulator's tolerance on
# Kirchhoff's current law, so that none is left where nothing carries it
# out; not a design limit (decisions/verification.md, "Each net's current
# is split over a mesh of its drawn metal ...").
KCL_TOLERANCE = 1e-3


def rested(
    states: Sequence[Mapping[int, Amperes]], regions: Sequence[int]
) -> npt.NDArray[np.float64]:
    """What enters each of `regions` at each DC state of `states`, by
    region, a row for each region and a column for each state."""
    found = np.zeros((len(regions), len(states)))
    for column, amperes in enumerate(states):
        for row, region in enumerate(regions):
            found[row, column] = float(amperes.get(region, 0.0))
    return found


def unbalanced(left: Amperes, scale: Amperes, left_out: Amperes = 0.0) -> float | None:
    """`left`, what should add up to nothing, where it doesn't, at its worst
    time; None where it does. It doesn't where its size, less (1 +
    KCL_TOLERANCE) times `left_out`, is 1 pA or more (`FLOOR`) and more
    than KCL_TOLERANCE of `scale`, the sum of the sizes of the currents
    that make it up. `left_out` is the sum of the sizes of the currents
    that the floor left out of it (`Entering.left_out`), so that what
    balances with them balances without them too: with them, what is left
    is at least |left| - left_out, and the scale is scale + left_out, so
    each time that fails here fails with them, in exact arithmetic (at the
    boundary, rounding can tip one either way). The price: what is left
    may then exceed the cutoff without them by up to 1.001 left_out, and
    the cutoff with them by up to 2.001 left_out, unseen."""
    left_, scale_, out_ = np.broadcast_arrays(
        np.atleast_1d(left), np.atleast_1d(scale), np.atleast_1d(left_out)
    )
    excess = np.abs(left_) - (1 + KCL_TOLERANCE) * out_
    over = (excess >= FLOOR) & (excess > KCL_TOLERANCE * scale_)
    if not np.any(over):
        return None
    return float(left_[np.argmax(np.where(over, np.abs(left_), -1.0))])


def measure(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    temperature_c: float,
    states: Mapping[At, Measured],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
) -> tuple[electromigration_report_pb2.ElectromigrationReport, list[str]]:
    """The current in each wire and cut of `cell`, the layout of `package`'s
    top module, and of the cells that it places, measured flat (`Flat`),
    at each of `states`, a DC state or an activity at a condition, whose
    devices, at every level, draw the currents given (`inlets`,
    `measure_entering`)."""
    flat = Flat.of(cell, package)
    found = inlets_of(flat, package, tech)
    return measure_entering(
        flat.cell,
        tech,
        temperature_c,
        {at: found.entering(measured) for at, measured in states.items()},
        size,
        aspect,
        flat.held,
    )


def measure_entering(
    cell: Cell,
    tech: Tech,
    temperature_c: float,
    states: Mapping[At, Entering],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
    held: Sequence[tuple[str, str]] = (),
) -> tuple[electromigration_report_pb2.ElectromigrationReport, list[str]]:
    """The current in each wire and cut of `cell`, which places no other
    (`Flat`), at each of `states`, a DC state or an activity at a
    condition, what enters its regions, against `tech`'s limits at a
    junction of `temperature_c`, its metal meshed within `size` and
    `aspect` (`networks`), the worst of them taken wire by wire and figure
    by figure (`FIGURES`), each with the placed cell that holds it, as
    `held` says (`Flat.held`); and what the network can't carry as drawn:
    current into metal that no pin leads out of, or into diffusion that no
    contact joins to metal. A net that carries less than 1 pA isn't
    reported. The crate `em_network` measures it (measuring.rs), each net's
    network its own, and gives its nets and its problems."""
    # The column that holds at the junction, read first, as it refuses a
    # use that no column covers; its temperature the crate's, of the rules
    # that `Tech` read.
    tech.limit_column(temperature_c)
    dc = [at for at, found in states.items() if found.times is None]
    switching = [at for at, found in states.items() if found.times is not None]
    report = electromigration_report_pb2.ElectromigrationReport(
        cell=cell.name,
        pdk=tech.name,
        temperature_c=temperature_c,
        states=list(dict.fromkeys(at.state for at in dc)),
        activities=list(dict.fromkeys(at.state for at in switching)),
    )
    crossing = crossed(cell, tech)
    nets, problems = _network.measure(
        *crossing,
        list(held) or [("", "")] * len(cell.shapes),
        tech.descriptor_bytes,
        temperature_c,
        [_entering(at, found) for at, found in states.items()],
        size,
        aspect,
        ElectromigrationError,
        TechError,
    )
    report.MergeFrom(
        electromigration_report_pb2.ElectromigrationReport.FromString(nets)
    )
    return report, problems


def _entering(
    at: At, found: Entering
) -> tuple[
    str,
    str,
    npt.NDArray[np.float64] | None,
    list[tuple[int, npt.NDArray[np.float64]]],
    list[tuple[int, npt.NDArray[np.float64]]],
    list[tuple[int, npt.NDArray[np.float64]]],
]:
    """What enters the cell's regions at `at`, as the crate takes it: the
    state, the condition, an activity's times, and by region what enters
    it, the sizes of what makes it up and what the floor left out, a value
    at a DC state, else one value or one at each time, as the crate
    broadcasts them against the others as NumPy did, each a float64
    vector."""
    times = found.times
    if times is not None:
        times = np.ascontiguousarray(times, dtype=np.float64)

    def values(
        by_region: Mapping[int, Amperes],
    ) -> list[tuple[int, npt.NDArray[np.float64]]]:
        if times is None:
            return [(r, np.array([float(v)])) for r, v in by_region.items()]
        return [
            (r, np.ascontiguousarray(np.atleast_1d(np.asarray(v, dtype=float))))
            for r, v in by_region.items()
        ]

    return (
        at.state,
        at.condition,
        times,
        values(found.amperes),
        values(found.gross),
        values(found.left_out),
    )


@dataclass(frozen=True)
class Units:
    """What turns the currents through a net's cross-sections and cuts into
    what they are held to their limits by: mA per um of a cross-section's
    length, and mA per cut."""

    per_section: npt.NDArray[np.float64]
    per_cut: npt.NDArray[np.float64]

    @staticmethod
    def of(network: Network) -> Units:
        lengths = np.array([s.length_nm for s in network.sections], dtype=float)
        cuts = np.array([cut.cuts for cut in network.cuts], dtype=float)
        return Units(1e6 / lengths, 1e3 / np.maximum(cuts, 1))

    def scaled(
        self, sections: npt.NDArray[np.float64], cuts: npt.NDArray[np.float64]
    ) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
        """The currents through each cross-section, across its line, and
        each cut, from below, in their units, of those in amperes, a row
        each and a column for each state or region."""
        return sections * self.per_section[:, None], cuts * self.per_cut[:, None]
