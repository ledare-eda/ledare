"""The current in a cell's poly at its block's DC states (`measure_poly`),
which the poly checks hold (ledare/signoff/poly_currents/poly_currents.py): each
net's network built with its poly meshed as metal is, at poly's resistance
per square (`networks`' `poly`), joined to its metal by its contacts, a
gate's current entering it over its channel and a resistor's a head of poly
where its body meets it (`inlets_of`'s `poly`); split over it at every set
of resistances and every exit, as the electromigration check splits a net's
current (measuring.rs's `measure_entering`); and each straight run of poly,
its cross-sections on one axis with unbroken poly between them (measuring.rs's
`wires`), that carries 1 pA
or more at a state (`FLOOR`), less being leakage: at its worst
cross-section, the most current per um of its width, with its narrowest
width, and its worst DC drop between its ends: the spread along it of the
potentials on either side of its cross-sections, each the mean of the
solved potentials of the cells on that side, the cells at its ends among
them, so that what varies across a cross-section, as where current turns
into a contact, adds nothing (`Run`).

The electromigration check's own network joins nothing through poly
(network.py), as no limit of its holds poly: this is the poly checks'
network alone, a library apart from the electromigration check's, whose
program doesn't contain it, so that an edit of it reruns the poly checks
alone.

The crate `em_poly` measures it (poly.rs, proposals/layout_in_rust.md, step
16g), through the extension `_poly`, apart from the electromigration
check's, as the crate is: the cell crosses once, as network.py's `crossed`
reads it, poly meshed, and each run crosses back."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.tech import Resistances, Tech, TechError
from ledare.signoff.electromigration import _poly
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Entering, Measured, Waveforms
from ledare.signoff.electromigration.inlets import inlets_of
from ledare.signoff.electromigration.mesh import MESH_ASPECT, MESH_SIZE
from ledare.signoff.electromigration.network import crossed
from ledare.signoff.electromigration.shapes import ElectromigrationError, Face, Flat

# The layer that the poly checks mesh.
POLY = "poly"


@dataclass(frozen=True)
class Run:
    """A straight run of a net's poly that carries 1 pA or more at a DC
    state, at its worst cross-section: its current per um of the
    cross-section's length, the run's width there, in mA per um and um,
    where its middle is, the state and the condition (`At`), the set of
    resistances and the exit that put the most through it, and the drawn
    shapes that it crosses; with the run's narrowest width, in um, and the
    instance one level down whose cell holds every shape that its worst
    cross-section crosses, with its net as that cell names it, as
    `Flat.held`; and its worst DC drop between its ends, in mV, with the
    state and condition, the set of resistances and the exit that gave it
    (`drop_at` None where nothing that it measured gave one)."""

    net: str
    ma_per_um: float
    width_um: float
    narrowest_um: float
    x_um: float
    y_um: float
    at: At
    resistances: str
    exit: str
    shapes: tuple[str, ...]
    instance: str
    instance_net: str
    drop_mv: float = 0.0
    drop_at: At | None = None
    drop_resistances: str = ""
    drop_exit: str = ""
    # The figures that the run's verdicts read, where they aren't its own
    # above: its worst cross-section's current per um and its worst drop,
    # as judged, where the run names a cross-section, a state, a set of
    # resistances or an exit among tied ones (ties.py's `tied`); None
    # where they are its own.
    judged_ma_per_um: float | None = None
    judged_drop_mv: float | None = None

    @property
    def judged(self) -> tuple[float, float]:
        """Its current per um and its drop as its verdicts read them."""
        return (
            self.ma_per_um if self.judged_ma_per_um is None else self.judged_ma_per_um,
            self.drop_mv if self.judged_drop_mv is None else self.judged_drop_mv,
        )

    @property
    def ma(self) -> float:
        """The current through its worst cross-section, in mA."""
        return self.ma_per_um * self.width_um


def measure_poly(
    flat: Flat,
    package: circuit_pb2.Package,
    tech: Tech,
    states: Mapping[At, Measured],
    poly: Mapping[Resistances, float],
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
) -> tuple[list[Run], list[str]]:
    """Each run of poly of `flat`'s cell, the layout of `package`'s top
    module, measured flat, that carries 1 pA or more at any of `states`'
    DC states, a state at a condition whose devices draw the currents given
    (an activity's are left out), its poly's resistance per square `poly` at
    each set of resistances (`measure_poly_entering`)."""
    found = inlets_of(flat, package, tech, poly=True)
    return measure_poly_entering(
        flat.cell,
        tech,
        {
            at: found.entering(measured)
            for at, measured in states.items()
            if not isinstance(measured, Waveforms)
        },
        poly,
        found.faces,
        size,
        aspect,
        flat.held,
    )


def measure_poly_entering(
    cell: Cell,
    tech: Tech,
    states: Mapping[At, Entering],
    poly: Mapping[Resistances, float],
    faces: Sequence[Face] = (),
    size: float = MESH_SIZE,
    aspect: float = MESH_ASPECT,
    held: Sequence[tuple[str, str]] = (),
) -> tuple[list[Run], list[str]]:
    """Each run of poly of `cell`, which places no other (`Flat`), that
    carries 1 pA or more at any of `states`, DC states at conditions, what
    enters its regions and its poly's `faces` (`Inlets.faces`), its poly's
    resistance per square `poly` at each set of resistances, its metal and
    poly meshed within `size` and `aspect`, each with the placed cell that
    holds it, as `held` says (`Flat.held`); by net, and in each net's order
    of its cross-sections, each with its worst DC drop between its ends;
    and what its network can't carry as drawn, current into a piece of its
    metal and poly that no pin leads out of where it doesn't add up to
    nothing, as the electromigration check reports it. The crate measures
    it (poly.rs); it raises what the Python raised: network.py's
    ElectromigrationError, tech.py's TechError, the solve's errors and the
    Python's arithmetic's."""
    shapes, pins, crossing, rules = crossed(cell, tech, True, faces)
    found, problems = _poly.measure(
        list(shapes),
        list(pins),
        list(crossing),
        rules,
        [(instance, net) for instance, net in held] or [("", "")] * len(cell.shapes),
        tech.descriptor_bytes,
        [
            (dict(entering.amperes), dict(entering.gross), dict(entering.left_out))
            for entering in states.values()
        ],
        (poly["typical"], poly["high"], poly["low"]),
        float(size),
        float(aspect),
        ElectromigrationError,
        TechError,
    )
    # Each state crosses by its place, named here by the caller's own.
    ats = list(states)
    runs = [
        Run(
            net=net,
            ma_per_um=ma_per_um,
            width_um=width_um,
            narrowest_um=narrowest_um,
            x_um=x_um,
            y_um=y_um,
            at=ats[at],
            resistances=resistances,
            exit=exit,
            shapes=tuple(crossed_shapes),
            instance=instance,
            instance_net=instance_net,
            drop_mv=drop_mv,
            drop_at=None if drop_at is None else ats[drop_at],
            drop_resistances=drop_resistances,
            drop_exit=drop_exit,
            judged_ma_per_um=judged_ma_per_um,
            judged_drop_mv=judged_drop_mv,
        )
        for (
            net,
            (ma_per_um, width_um, narrowest_um, x_um, y_um),
            at,
            (resistances, exit),
            crossed_shapes,
            (instance, instance_net),
            (drop_mv, drop_at, drop_resistances, drop_exit),
            (judged_ma_per_um, judged_drop_mv),
        ) in found
    ]
    words = [
        f"{ats[at].describe()}: {left * 1e6:.4g} uA enters a piece of {net}'s "
        "metal and poly that no pin leads out of"
        for at, left, net in problems
    ]
    return runs, words
