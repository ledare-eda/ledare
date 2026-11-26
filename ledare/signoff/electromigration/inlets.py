"""Where each device of a block, at every level of its cell's hierarchy,
lets its terminals' currents into the cell's nets (`inlets`, `Inlets`),
found once from the cell's shapes by the crate `em_network`, through
electromigration's extension (entering.rs; proposals/layout_in_rust.md,
step 16g): a MOSFET's by its fingers, at their sources and drains, at the
poly over their channels and at the tap of its bulk's net nearest each; a
resistor's by its strips, at their heads, and its body's at the tap
nearest each; a capacitor's by its plates, where they face each other; a
diode's at its diffusion and the tap that ties its substrate or well.
Where poly is meshed, as the poly checks mesh it, a gate's current enters
the poly over its channel, and a resistor's each head where its body meets
it, each a face of its own (`Face`). And what enters each region at a
state, or at each time of an activity's period (`Inlets.entering`,
`entering`). Apart from entering.py, which the check's planner reads,
so that the planner carries no crate."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from typing import assert_never

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.layout import fingers
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.signoff.electromigration import _network
from ledare.signoff.electromigration.entering import (
    FLOOR,
    Amperes,
    Entering,
    Measured,
    Waveforms,
)
from ledare.signoff.electromigration.shapes import ElectromigrationError, Face, Flat


@dataclass(frozen=True)
class Inlets:
    """Where each device of a cell's circuit, at every level of its
    hierarchy, lets its current into the cell's nets, found once from its
    shapes, for its currents at every state and condition: each `(device,
    terminal, region, part, parts)`, a region (`regions`, or a capacitor's
    plate, `plates`) that `part` of `parts` of the terminal's current
    enters: a MOSFET's is shared equally by its fingers, at their sources
    and drains, at the poly over their channels, their gates, and at the
    tap of its bulk's net nearest each (`_nearest_tap`); a resistor's by
    its strips, at their heads, and its body's at the tap nearest each
    strip; a capacitor's by its plates, by their areas, where they face
    each other; and a diode's at its diffusion, and its other terminal's,
    the substrate's or the well's, at the tap nearest it. A device is
    named as in the flat netlist of the cell's module (`names.inside`),
    "XX1.M1" for M1 of instance X1."""

    inlets: list[tuple[str, str, int, float, float]]
    # Each device's kind, by its name in the flat netlist, and the
    # resistors, capacitors and diodes, which draw current only where the
    # cell has their strips, their plates or their diffusions.
    kinds: Mapping[str, circuit_devices.Kind | None]
    passives: Mapping[str, str]
    drawn: frozenset[str]
    # Where poly is meshed (`inlets_of`'s `poly`), the faces of the poly
    # where gates' and resistors' currents enter it, whose keys `inlets`
    # name; none where it isn't.
    faces: tuple[Face, ...] = ()
    # Where each of `inlets` lets its current in, in its order: a finger's
    # channel, for its source, drain, gate and bulk; a resistor strip's
    # edge with its head, for an end, and its body, for the body; a
    # capacitor's top plate, where the plates face each other; a diode's
    # diffusion, for both its terminals.
    entries: tuple[Rect, ...] = ()
    # Where `inlets_of`'s `held_heads` asks for them, the faces of the
    # resistors' heads that their classes' models hold (`heads_in_model`),
    # whose current enters over the whole head, by their keys.
    held: frozenset[int] = frozenset()

    def entering(self, measured: Measured) -> Entering:
        """The current that enters each region at a DC state whose devices
        draw `measured`, or at each time of a period of an activity; none of
        a resistor, a capacitor or a diode that draws less than 1 pA at
        every time, whose currents' sizes it gives apart
        (`Entering.left_out`). Raises ElectromigrationError for a current
        that it reads that isn't finite, at a DC state or at any time,
        for a device of another kind than a MOSFET, a resistor, a capacitor
        or a diode that draws current, and for a resistor, a capacitor or a
        diode that draws current where the cell has none of its strips, its
        plates or its diffusions."""
        if isinstance(measured, Waveforms):
            currents, times = measured.currents, measured.times
        else:
            currents, times = measured, None
        # The terminals whose currents let current in.
        fed = {(device, terminal) for device, terminal, _, _, _ in self.inlets}
        for name, device in currents.items():
            kind = self.kinds.get(name)
            if kind is None:
                continue
            # A current that the check reads and that isn't finite, as a
            # simulation that didn't converge gives, compares as none
            # (`_draws`), and would widen every balance that it reaches
            # (`Entering.left_out`): every terminal's of a passive and of a
            # kind that the check doesn't place, whether each draws reads
            # them all, and a MOSFET's where it lets current in, not a
            # bulk's whose net has no tap in the cell.
            whole = name in self.passives or not _placed(kind)
            for terminal, amperes in device.items():
                if not whole and (name, terminal) not in fed:
                    continue
                bad = np.asarray(amperes)[~np.isfinite(amperes)]
                if bad.size:
                    raise ElectromigrationError(
                        f"{name}'s current into its {terminal} is {bad.flat[0]}"
                        f"{' at a time of the period' if times is not None else ''}, "
                        "not a finite current"
                    )
            if _placed(kind):
                continue
            if _draws(device.values()):
                raise ElectromigrationError(
                    f"{name}, a {kind}, draws current, and the check knows only how "
                    "MOSFETs', resistors', capacitors' and diodes' enters their nets"
                )
        # Each strip is a resistor's and each plate a capacitor's, and each
        # that draws current has them, or its current would enter nothing.
        for name, what in sorted(self.passives.items()):
            if name not in self.drawn and _draws(currents.get(name, {}).values()):
                kind = self.kinds[name]
                # `inlets_of` names a passive of each kind of `_PARTS`.
                assert kind is not None
                raise ElectromigrationError(
                    f"{name}, {what}, draws current, and the cell has none of its "
                    f"{_PARTS[kind]}"
                )
        # A resistor, a capacitor or a diode that draws less than 1 pA at
        # every time draws none, as the check reads "draws current" above,
        # where it needs no strips, plates or diffusions: a capacitor at a
        # DC state, whose current is the simulator's rounding, and a
        # resistor in series with one. What they would have let in is kept
        # apart, by its size, which the balance tolerates.
        quiet = {
            name
            for name in self.passives
            if not _draws(currents.get(name, {}).values())
        }
        found: dict[int, Amperes] = defaultdict(float)
        gross: dict[int, Amperes] = defaultdict(float)
        left_out: dict[int, Amperes] = defaultdict(float)
        for device, terminal, region, part, parts in self.inlets:
            amperes = currents.get(device, {}).get(terminal, 0.0) * part / parts
            if device in quiet:
                left_out[region] = left_out[region] + abs(amperes)
                continue
            # Into the net, out of the device.
            found[region] = found[region] - amperes
            gross[region] = gross[region] + abs(amperes)
        return Entering(dict(found), dict(gross), times, dict(left_out))


def _placed(kind: circuit_devices.Kind) -> bool:
    """Whether the check lets the current of a device of `kind` into the
    cell's nets."""
    match kind:
        case "mosfet" | "pdk_resistor" | "pdk_capacitor" | "pdk_diode":
            return True
        case (
            "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
        ):
            return False
        case _:
            assert_never(kind)


# Of the passives, what of their drawing their current enters at.
_PARTS: dict[circuit_devices.Kind, str] = {
    "pdk_resistor": "strips, the bodies of the PDK's resistor cells between heads of its nets",
    "pdk_capacitor": "plates, the PDK's MIM capacitors' top plates over bottom plates of its nets",
    "pdk_diode": "diffusions, of its net under its class's markers",
}


def _draws(currents: Iterable[Amperes]) -> bool:
    """Whether any of `currents`, at any time, is 1 pA or more."""
    return any(bool(np.any(np.abs(amperes) >= FLOOR)) for amperes in currents)


def inlets(cell: Cell, package: circuit_pb2.Package, tech: Tech) -> Inlets:
    """Where each device of `package`'s top module, which `cell` draws, and
    of the modules that it places, at every level, lets its current into
    `cell`'s nets, measured flat (`Flat`, `Inlets`). Raises
    ElectromigrationError for a finger without poly with a net over its
    channel, a resistor body without two heads, and
    resistor strips or capacitor plates between two nets that the module's
    resistors or capacitors on them don't have as many of."""
    return inlets_of(Flat.of(cell, package), package, tech)


def inlets_of(
    flat: Flat,
    package: circuit_pb2.Package,
    tech: Tech,
    poly: bool = False,
    held_heads: bool = False,
) -> Inlets:
    """`inlets` of `flat`'s cell; with `poly`, where poly is meshed, as the
    poly checks mesh it (`networks`' `poly`), a gate's current entering the
    poly over its finger's whole channel, and a resistor's on a head of poly
    at the edge where its body meets it, each a face of its own
    (`Inlets.faces`), rather than at the region's contacts; and, with
    `held_heads` too, a resistor's over the whole of a head that its
    class's model holds (`heads_in_model`), which `Inlets.held` names, as
    the head is no wiring of the net's. The crate finds them (entering.rs)
    of what the Python read, as it read it: `flat`'s shapes, paths and nets,
    its cells, its fingers, which fingers.py finds as before, and `tech`'s
    rules and classes; it raises what the Python raised, where the Python
    raised it."""
    modules = {m.name: m for m in package.modules}
    walk = [(path, cell.name) for path, cell in flat.hierarchy.walk()]
    # Each terminal's net that the inlets read, as the top names it.
    ends: dict[tuple[str, str], str] = {}
    for path, name in walk:
        module = modules.get(name)
        if module is None:
            continue
        for device in module.netlist.devices:
            kind = circuit_devices.which(device)
            if kind is None:
                continue
            for terminal in _ENDS.get(kind, ()):
                net = getattr(getattr(device, kind), terminal)
                ends[(path, net)] = flat.nets.net(path, net)
    # What finding the fingers raises, the crate raises where the Python
    # found them, after what it raises before.
    found_fingers: list[tuple[str, str, tuple[int, int, int, int], int, int, bool]]
    refused: Exception | None = None
    try:
        found_fingers = [
            (
                f.path,
                f.device,
                _box(f.channel),
                f.source_diffusion,
                f.drain_diffusion,
                f.dummy,
            )
            for f in fingers.fingers(flat.hierarchy, package)
        ]
    except Exception as error:
        found_fingers, refused = [], error
    descriptor = tech.pdk.descriptor
    found, kinds, passives, drawn, faces, entries, held = _network.inlets(
        [(s.layer, _box(s.rect), s.net) for s in flat.cell.shapes],
        list(flat.paths),
        walk,
        package.SerializeToString(),
        ends,
        found_fingers,
        refused,
        tech.rules.SerializeToString(),
        [(c.name, c.heads_in_model) for c in descriptor.resistor_classes],
        [(c.cell, c.junction) for c in descriptor.diode_classes],
        poly,
        held_heads,
        ElectromigrationError,
    )
    return Inlets(
        list(found),
        {name: None if kind is None else _KINDS[kind] for name, kind in kinds},
        {name: words for name, words in passives},
        frozenset(drawn),
        tuple(
            Face(key, plate, layer, Rect(*rect)) for key, plate, layer, rect in faces
        ),
        tuple(Rect(*rect) for rect in entries),
        frozenset(held),
    )


# The terminals of each kind whose nets the inlets read: a MOSFET's bulk,
# a resistor's ends and body, a capacitor's and a diode's ends.
_ENDS: dict[circuit_devices.Kind, tuple[str, ...]] = {
    "mosfet": ("b",),
    "pdk_resistor": ("a", "b", "body"),
    "pdk_capacitor": ("a", "b"),
    "pdk_diode": ("a", "c"),
}


def _box(rect: Rect) -> tuple[int, int, int, int]:
    """`rect` as the crate takes it."""
    return rect.x0, rect.y0, rect.x1, rect.y1


# Each kind by its name, as the crate names it (circuit/devices.py's
# `which`).
_KINDS: dict[str, circuit_devices.Kind] = {kind: kind for kind in circuit_devices.KINDS}


def entering(
    cell: Cell, package: circuit_pb2.Package, tech: Tech, measured: Measured
) -> Entering:
    """The current that enters each diffusion, tap and poly region of
    `cell`'s nets (`regions`), and each capacitor's plate (`plates`), at a
    DC state whose devices draw `measured`, or over a period of an activity
    (`inlets`, `Inlets.entering`)."""
    return inlets(cell, package, tech).entering(measured)
