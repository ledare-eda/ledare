"""Where a block's currents enter its cell's nets. What the check reads of
them: each device's at a DC state (`Currents`) and over a period of an
activity (`Waveforms`), and where it takes them, a state or an activity at
a condition (`At`, at.py). Where each device, at every level of the cell's
hierarchy, lets its terminals' currents in, found once from the cell's
shapes (`inlets`, `Inlets`): a MOSFET's by its fingers, at their sources
and drains, at the poly over their channels and at the tap of its bulk's
net nearest each; a resistor's by its strips, at their heads, and its
body's at the tap nearest each; a capacitor's by its plates, where they
face each other. Where poly is meshed, as the poly checks mesh it, a
gate's current enters the poly over its channel, and a resistor's each
head where its body meets it, each a face of its own (`Face`). And what
enters each region at a state, or at each time of an activity's period
(`Entering`)."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import assert_never

import numpy as np
import numpy.typing as npt

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.layout import fingers, names, passive_shapes
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.layout.indexing import Index
from ledare.layout.tech import Tech
from ledare.pdk import pdk_pb2
from ledare.signoff.electromigration.shapes import (
    ElectromigrationError,
    Face,
    Flat,
    plates,
    regions,
)

# A current smaller than this, in amperes, 1 pA, is none: far below any
# that wears a wire, and above the rounding of the simulator's and the
# solutions' arithmetic, so that leakage neither fails the balance nor
# fills the report. A resistor, a capacitor or a diode that draws less at
# every time lets nothing in, and what it would have let in is kept apart
# (`Entering.left_out`), which the balance tolerates.
FLOOR = 1e-12


# A DC state's currents: into each terminal of each device of the block, by
# the device's name in its flat netlist and the terminal, in amperes.
Currents = Mapping[str, Mapping[str, float]]


@dataclass(frozen=True)
class Waveforms:
    """The currents of a period of an activity: into each terminal of each
    device of the block, by the device's name in its flat netlist and the
    terminal, in amperes, at each of `times`, in seconds, which run from
    the period's start to its end, between which a current is linear."""

    times: npt.NDArray[np.float64]
    currents: Mapping[str, Mapping[str, npt.NDArray[np.float64]]]

    @staticmethod
    def over(
        times: npt.NDArray[np.float64],
        currents: Mapping[str, Mapping[str, npt.NDArray[np.float64]]],
        start: float,
        stop: float,
    ) -> Waveforms:
        """`currents` at `times`, a transient's, from `start`, where each is
        interpolated, to `stop`, the transient's last time (`period`)."""
        return Waveforms(*period(times, currents, start, stop))


# Each terminal of each device's waveform, by the device's name in the
# block's flat netlist and the terminal, at each time of a transient.
Series = Mapping[str, Mapping[str, npt.NDArray[np.float64]]]


def period(
    times: npt.NDArray[np.float64], series: Series, start: float, stop: float
) -> tuple[npt.NDArray[np.float64], dict[str, dict[str, npt.NDArray[np.float64]]]]:
    """The times of a transient, `times`, from `start`, to `stop`, its last
    time, and `series` at them, each interpolated at `start`, linearly, as
    a waveform is between a transient's times: the period that an
    activity's transient ends with, whose currents the electromigration
    check holds (`Waveforms`) and whose voltages the voltage check
    (ledare/signoff/voltages/voltages.py). Raises ElectromigrationError
    for a period that isn't within the transient."""
    if not times[0] <= start < stop <= times[-1] * (1 + 1e-9):
        raise ElectromigrationError(
            f"the period from {start:g} s to {stop:g} s isn't within the "
            f"transient's {times[0]:g} s to {times[-1]:g} s"
        )
    keep = times > start
    return np.concatenate([[start], times[keep]]), {
        device: {
            terminal: np.concatenate(
                [[float(np.interp(start, times, values))], values[keep]]
            )
            for terminal, values in terminals.items()
        }
        for device, terminals in series.items()
    }


# What the check reads of a DC state, or of a period of an activity.
Measured = Currents | Waveforms


# A current, in amperes: a DC state's, or an activity's at each time of its
# period.
Amperes = float | npt.NDArray[np.float64]


@dataclass(frozen=True)
class Entering:
    """The current that enters each diffusion, tap and poly region of a
    cell's nets (`regions`) at a DC state, in amperes, by the region; and
    the sum of the sizes of the devices' currents that make it up, which
    the balance of what nothing leads out of is held to (KCL_TOLERANCE);
    and the sum of the sizes of the currents that the floor left out of
    it, the resistors', capacitors' and diodes' that draw less than 1 pA
    at every time (`FLOOR`), which the balance tolerates (`measure.unbalanced`),
    so that what balances with them balances without them too. Over a
    period of an activity, each at each of `times`, its `Waveforms.times`;
    None at a DC state."""

    amperes: Mapping[int, Amperes]
    gross: Mapping[int, Amperes]
    times: npt.NDArray[np.float64] | None = None
    left_out: Mapping[int, Amperes] = field(default_factory=dict)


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


def _nearest_tap(
    rect: Rect, taps: Sequence[int], shapes: Sequence[Shape]
) -> int | None:
    """Of `taps`, shapes of a net's taps, the nearest to `rect`, where a
    bulk's or a body's current from `rect` enters the net's metal: the
    well or the substrate carries it to the nearest, as it carries it
    least far, and the check has no network of the well's resistance that
    would share it; the first of those as near. None if there are none:
    its current then leaves the cell through the substrate, past its
    wires."""
    if not taps:
        return None
    return min(taps, key=lambda k: (rect.distance(shapes[k].rect), k))


def inlets(cell: Cell, package: circuit_pb2.Package, tech: Tech) -> Inlets:
    """Where each device of `package`'s top module, which `cell` draws, and
    of the modules that it places, at every level, lets its current into
    `cell`'s nets, measured flat (`Flat`, `Inlets`). Raises
    ElectromigrationError for a finger without poly with a net over its
    channel, a resistor body without two heads, and
    resistor strips or capacitor plates between two nets that the module's
    resistors or capacitors on them don't have as many of."""
    return inlets_of(Flat.of(cell, package), package, tech)


def _edge(body: Rect, head: Rect) -> Rect:
    """Where a resistor's current enters `head` from `body`, which touches
    it at an end: the head's first nanometre from the edge that they share,
    along it."""
    if head.x0 == body.x1 or head.x1 == body.x0:
        x = head.x0 if head.x0 == body.x1 else head.x1 - 1
        return Rect(x, max(head.y0, body.y0), x + 1, min(head.y1, body.y1))
    y = head.y0 if head.y0 == body.y1 else head.y1 - 1
    return Rect(max(head.x0, body.x0), y, min(head.x1, body.x1), y + 1)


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
    the head is no wiring of the net's."""
    shapes = list(flat.cell.shapes)
    region_of = regions(shapes)
    faces: list[Face] = []

    def face(plate: int, rect: Rect) -> int:
        """The key of a new face of poly shape `plate` over `rect`: past
        those of regions and of capacitors' plates (`plates`)."""
        key = 2 * len(shapes) + len(faces)
        faces.append(Face(key, plate, "poly", rect))
        return key

    modules = {m.name: m for m in package.modules}
    taps: dict[str, list[int]] = defaultdict(list)
    polys = Index()
    for k, shape in enumerate(shapes):
        if shape.layer == "tap" and shape.net:
            taps[shape.net].append(k)
        if shape.layer == "poly" and shape.net:
            polys.add(k, shape.rect)
    # Each placed cell's module's devices, by its path, and their kinds by
    # their flat names.
    placed = {
        path: modules[cell.name].netlist.devices
        for path, cell in flat.hierarchy.walk()
        if cell.name in modules
    }
    kinds = {
        names.flat_name(path, d.name): circuit_devices.which(d)
        for path, devices in placed.items()
        for d in devices
    }
    found: list[tuple[str, str, int, float, float]] = []
    entries: list[Rect] = []
    counted: dict[str, int] = defaultdict(int)
    every = fingers.fingers(flat.hierarchy, package)
    for finger in every:
        if not finger.dummy:
            counted[finger.name] += 1
    bulks = {
        (path, d.name): d.mosfet.b
        for path, devices in placed.items()
        for d in devices
        if d.WhichOneof("kind") == "mosfet"
    }
    for finger in every:
        if finger.dummy:
            continue
        parts = counted[finger.name]
        name = names.flat_name(finger.path, finger.device)
        # The cell flat lists its shapes as `Cell.flat` does, by whose
        # indices the finger gives its diffusion.
        for terminal, diffusion in (
            ("s", finger.source_diffusion),
            ("d", finger.drain_diffusion),
        ):
            found.append((name, terminal, region_of[diffusion], 1.0, parts))
            entries.append(finger.channel)
        gate = next(
            (
                k
                for k in sorted(polys.near(finger.channel))
                if shapes[k].rect.overlaps(finger.channel)
            ),
            None,
        )
        if gate is None:
            raise ElectromigrationError(
                f"{finger.name}'s finger at {finger.channel} has no poly with a "
                "net over it, its gate"
            )
        # The whole channel, whichever of the poly's shapes over it this
        # one is: the network's face takes every cell of poly over it.
        entry = face(gate, finger.channel) if poly else region_of[gate]
        found.append((name, "g", entry, 1.0, parts))
        entries.append(finger.channel)
        bulk = flat.nets.net(finger.path, bulks.get((finger.path, finger.device), ""))
        tap = _nearest_tap(finger.channel, taps.get(bulk, []), shapes)
        if tap is not None:
            found.append((name, "b", region_of[tap], 1.0, parts))
            entries.append(finger.channel)
    passives: dict[str, str] = {}
    drawn: set[str] = set()
    # Each resistor and capacitor by the path of the cell that draws it,
    # with its terminals' nets as the top cell names them.
    resistors: dict[str, list[tuple[str, circuit_pb2.PdkResistor]]] = defaultdict(list)
    capacitors: dict[str, list[tuple[str, circuit_pb2.PdkCapacitor]]] = defaultdict(
        list
    )
    diodes: dict[str, list[tuple[str, circuit_pb2.PdkDiode]]] = defaultdict(list)
    for path, devices in placed.items():
        for d in devices:
            name = names.flat_name(path, d.name)
            kind = circuit_devices.which(d)
            match kind:
                case "pdk_resistor":
                    r = d.pdk_resistor
                    resistors[path].append((name, r))
                    passives[name] = (
                        f"a resistor between {flat.nets.net(path, r.a)} and "
                        f"{flat.nets.net(path, r.b)}"
                    )
                case "pdk_capacitor":
                    c = d.pdk_capacitor
                    capacitors[path].append((name, c))
                    passives[name] = (
                        f"a capacitor between {flat.nets.net(path, c.a)} and "
                        f"{flat.nets.net(path, c.b)}"
                    )
                case "pdk_diode":
                    diode = d.pdk_diode
                    diodes[path].append((name, diode))
                    passives[name] = (
                        f"a diode from {flat.nets.net(path, diode.a)} to "
                        f"{flat.nets.net(path, diode.c)}"
                    )
                case (
                    "mosfet"
                    | "ideal_resistor"
                    | "ideal_capacitor"
                    | "ideal_inductor"
                    | "voltage_source"
                    | "current_source"
                    | "vcvs"
                    | "vccs"
                    | None
                ):
                    pass
                case _:
                    assert_never(kind)
    strips = _strips(shapes, tech)
    holds = {c.name: c.heads_in_model for c in tech.pdk.descriptor.resistor_classes}
    held: set[int] = set()
    by_nets: dict[tuple[str, frozenset[str]], list[tuple[int, int, int]]] = defaultdict(
        list
    )
    for heads in strips:
        nets = frozenset(shapes[h].net for h in heads[:2])
        by_nets[(flat.paths[heads[2]], nets)].append(heads)
    for (path, nets), found_strips in sorted(
        by_nets.items(), key=lambda item: (item[0][0], sorted(item[0][1]))
    ):
        names_ = sorted(
            (
                (n, r)
                for n, r in resistors.get(path, [])
                if {flat.nets.net(path, r.a), flat.nets.net(path, r.b)} == set(nets)
            ),
            key=lambda item: item[0],
        )
        drawn.update(n for n, _ in names_)
        expected = sum(r.multiplier for _, r in names_)
        if len(found_strips) != expected:
            raise ElectromigrationError(
                f"the cell has {len(found_strips)} resistor strips between "
                f"{' and '.join(sorted(nets))}{_in(path)}, where the module's "
                f"resistors on them ({', '.join(n for n, _ in names_) or 'none'}) "
                f"have {expected}"
            )
        # Whether these strips' models hold their heads.
        whole_heads = (
            held_heads
            and bool(names_)
            and all(holds.get(r.device_class, False) for _, r in names_)
        )
        for first, second, body in found_strips:
            heads = (first, second)
            # Where each head's current enters it: its region's contacts,
            # or, on poly that is meshed, the edge where the body meets it,
            # or the whole head, where its model holds it.
            entry = {
                h: (
                    face(
                        h,
                        shapes[h].rect
                        if whole_heads
                        else _edge(shapes[body].rect, shapes[h].rect),
                    )
                    if poly and shapes[h].layer == "poly"
                    else region_of[h]
                )
                for h in heads
            }
            if whole_heads:
                held.update(
                    entry[h] for h in heads if poly and shapes[h].layer == "poly"
                )
            for name, device in names_:
                for terminal in ("a", "b"):
                    net = flat.nets.net(path, getattr(device, terminal))
                    head = next(h for h in heads if shapes[h].net == net)
                    # A resistor whose ends the cell joins: one end a head.
                    if len(nets) == 1 and terminal == "b":
                        head = heads[1]
                    found.append((name, terminal, entry[head], 1.0, len(found_strips)))
                    entries.append(_edge(shapes[body].rect, shapes[head].rect))
                tap = _nearest_tap(
                    shapes[body].rect,
                    taps.get(flat.nets.net(path, device.body), []),
                    shapes,
                )
                if tap is not None:
                    found.append((name, "body", region_of[tap], 1.0, len(found_strips)))
                    entries.append(shapes[body].rect)
    # Each top plate and its bottom plate, by the path of the cell that
    # draws them and their nets as the top cell names them.
    by_plates: dict[tuple[str, str, str], list[tuple[Face, Face]]] = defaultdict(list)
    for top, bottom in plates(shapes, tech):
        key = (flat.paths[top.plate], shapes[top.plate].net, shapes[bottom.plate].net)
        by_plates[key].append((top, bottom))
    for (path, a, b), pairs in sorted(by_plates.items()):
        names_c = sorted(
            (
                (n, c)
                for n, c in capacitors.get(path, [])
                if (flat.nets.net(path, c.a), flat.nets.net(path, c.b)) == (a, b)
            ),
            key=lambda item: item[0],
        )
        drawn.update(n for n, _ in names_c)
        expected = sum(c.multiplier for _, c in names_c)
        if len(pairs) != expected:
            raise ElectromigrationError(
                f"the cell has {len(pairs)} capacitor top plates of {a} over "
                f"bottom plates of {b}{_in(path)}, where the module's capacitors "
                f"on them ({', '.join(n for n, _ in names_c) or 'none'}) have "
                f"{expected}"
            )
        area = sum(top.rect.area for top, _ in pairs)
        for name, _ in names_c:
            for top, bottom in pairs:
                found.append((name, "a", top.key, top.rect.area, area))
                found.append((name, "b", bottom.key, top.rect.area, area))
                entries += [top.rect, top.rect]
    for inlet, entry in _diode_inlets(
        shapes, flat, diodes, tech, taps, region_of, drawn
    ):
        found.append(inlet)
        entries.append(entry)
    return Inlets(
        found,
        kinds,
        passives,
        frozenset(drawn),
        tuple(faces),
        tuple(entries),
        frozenset(held),
    )


def _diode_inlets(
    shapes: Sequence[Shape],
    flat: Flat,
    diodes: Mapping[str, Sequence[tuple[str, circuit_pb2.PdkDiode]]],
    tech: Tech,
    taps: Mapping[str, Sequence[int]],
    region_of: Mapping[int, int],
    drawn: set[str],
) -> list[tuple[tuple[str, str, int, float, float], Rect]]:
    """Where each of `diodes`, by the path of the cell that draws them, lets
    its current into the cell's nets: its diffusion's terminal, the
    cathode of N+ diffusion in the substrate and the anode of P+ in an
    n-well, at each diffusion of its own (`_diode_diffusions`), by their
    areas, as diodes of one class, size and pair of nets in one cell are in
    parallel there; and its other terminal at the tap that ties the
    substrate or the well under each; each with where its current enters,
    the diffusion (`Inlets.entries`). Adds those that have such diffusions
    to `drawn`."""
    found: list[tuple[tuple[str, str, int, float, float], Rect]] = []
    for path, placed in sorted(diodes.items()):
        drawings = _diode_diffusions(shapes, flat, tech, taps, path)
        for name, device in placed:
            junction, inner, outer = _sides(tech, device)
            net = flat.nets.net(path, getattr(device, inner))
            other = flat.nets.net(path, getattr(device, outer))
            diffusions = [
                (k, tap)
                for k, tap, nets in drawings
                if nets == (device.cell, net, other)
                and sorted((shapes[k].rect.width, shapes[k].rect.height))
                == sorted((device.width_nm, device.length_nm))
            ]
            if junction is None or not diffusions:
                continue
            drawn.add(name)
            area = sum(shapes[k].rect.area for k, _ in diffusions)
            for k, tap in diffusions:
                part = shapes[k].rect.area
                found.append(((name, inner, region_of[k], part, area), shapes[k].rect))
                found.append(
                    ((name, outer, region_of[tap], part, area), shapes[k].rect)
                )
    return found


def _sides(
    tech: Tech, device: circuit_pb2.PdkDiode
) -> tuple[pdk_pb2.DiodeClass.Junction | None, str, str]:
    """`device`'s class's junction, None for a cell of no class, and its
    terminals: its diffusion's, then the substrate's or the well's."""
    junction = next(
        (
            c.junction
            for c in tech.pdk.descriptor.diode_classes
            if c.cell == device.cell
        ),
        None,
    )
    if junction == pdk_pb2.DiodeClass.N_IN_SUBSTRATE:
        return junction, "c", "a"
    return junction, "a", "c"


def _diode_diffusions(
    shapes: Sequence[Shape],
    flat: Flat,
    tech: Tech,
    taps: Mapping[str, Sequence[int]],
    path: str,
) -> list[tuple[int, int, tuple[str, str, str]]]:
    """Each diode's diffusion that the cell at `path` draws, as its drawing
    says whose it is: a "diff" shape of a net under a marker of a diode
    class's layout and in its implant, and, in an n-well where the class's
    junction is in one, outside every n-well where it is in the substrate;
    with the tap nearest it that ties that well or the substrate, and the
    class's cell, the diffusion's net and the tap's. So complementary
    diodes on one net, or diodes of one class to two wells, are each their
    own."""
    rules = {d.cell: d for d in tech.rules.diodes}
    junctions = {c.cell: c.junction for c in tech.pdk.descriptor.diode_classes}
    own = [s for k, s in enumerate(shapes) if not s.net and flat.paths[k] == path]
    wells = [s.rect for s in shapes if s.layer == "nwell"]
    every = sorted(k for found in taps.values() for k in found)
    found: list[tuple[int, int, tuple[str, str, str]]] = []
    for k, shape in enumerate(shapes):
        if shape.layer != "diff" or not shape.net or flat.paths[k] != path:
            continue
        rect = shape.rect
        for cell, layout in sorted(rules.items()):
            markers = {m.layer for m in layout.markers}
            if not any(
                s.layer in markers and s.rect.overlaps(rect) for s in own
            ) or not any(
                s.layer == layout.implant and s.rect.contains(rect) for s in own
            ):
                continue
            around = [w for w in wells if w.contains(rect)]
            in_well = junctions.get(cell) == pdk_pb2.DiodeClass.P_IN_NWELL
            if in_well != bool(around):
                continue
            if in_well:
                ties = [
                    t for t in every if any(shapes[t].rect.overlaps(w) for w in around)
                ]
            else:
                ties = [
                    t
                    for t in every
                    if not any(shapes[t].rect.overlaps(w) for w in wells)
                ]
            tap = _nearest_tap(rect, ties, shapes)
            if tap is not None:
                found.append((k, tap, (cell, shape.net, shapes[tap].net)))
    return found


def _in(path: str) -> str:
    """Where a placed cell is, after what it draws: " in X1/X3"; "" for the
    cell's own."""
    return f" in {path}" if path else ""


def entering(
    cell: Cell, package: circuit_pb2.Package, tech: Tech, measured: Measured
) -> Entering:
    """The current that enters each diffusion, tap and poly region of
    `cell`'s nets (`regions`), and each capacitor's plate (`plates`), at a
    DC state whose devices draw `measured`, or over a period of an activity
    (`inlets`, `Inlets.entering`)."""
    return inlets(cell, package, tech).entering(measured)


def _strips(
    shapes: list[Shape] | tuple[Shape, ...], tech: Tech
) -> list[tuple[int, int, int]]:
    """Each resistor strip of `shapes`, the PDK's resistor cells' bodies,
    as ledare/layout/passive_shapes.py recognises them: the indices of a
    head at each of its ends, the lower first, and of its body. Raises
    ElectromigrationError for a body that is no strip."""
    found, problems = passive_shapes.strips(shapes, tech.rules)
    if problems:
        k, problem = problems[0]
        raise ElectromigrationError(f"the resistor body at {shapes[k].rect}: {problem}")
    strips: list[tuple[int, int, int]] = []
    for strip in found:
        first, second = sorted((strip.start[0], strip.end[0]))
        strips.append((first, second, strip.body))
    return strips
