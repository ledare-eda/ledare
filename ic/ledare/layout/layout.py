"""Layout generators: functions from a block's parameters to its layout.

A layout generator is declared with `@layout(schematic=...)` and lays out the
block that schematic generator builds. It gets the block's parameters and a
`Layout`, which holds the schematic the layout must match. `Layout.mosfet`
builds a glayout transistor with the exact size of a schematic device, and
`Layout.pair` two matched ones, so sizes are never repeated in layout code;
`Layout.instance` places the layout of a block the schematic instantiates,
made from that block's parameters. The generator places devices and blocks,
routes them with `Layout.wires` or glayout's routing functions (re-exported
here) and marks the block's ports with `Layout.pin`. LVS then checks the
connections.

A finished layout is one cell, named after the schematic's module, with the
cells of the blocks it instantiates as references; everything else in it is
flattened. So the GDS's cells are the schematic's modules, and LVS compares
them one by one.

This module is the only one that imports glayout and gdsfactory, so the layout
backend can change without changing block code.
"""

from __future__ import annotations

import hashlib
import math
import os
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from typing import Any, Generic, TypeVar

import gdstk
import numpy as np
from google.protobuf.message import Message

from ic.ledare.circuit import circuit_pb2
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Generator, SchematicError

# glayout's mapped PDKs are None unless PDK_ROOT is set when glayout is first
# imported. They only use it to locate files for glayout's own DRC and LVS
# flows, which Ledare doesn't use: layouts are identical without the PDK.
os.environ.setdefault("PDK_ROOT", "/nonexistent")

# ruff: noqa: E402
from gdsfactory import Component, ComponentReference
from gdsfactory.components import rectangle
from gdsfactory.port import Port
from glayout import L_route, c_route, nmos, pmos, straight_route
from glayout.pdk.mappedpdk import MappedPDK
from glayout.primitives.fet import multiplier
from glayout.primitives.guardring import tapring
from glayout.primitives.via_gen import via_stack
from glayout.util.comp_utils import evaluate_bbox

__all__ = [
    "Component",
    "ComponentReference",
    "L_route",
    "Layout",
    "LayoutError",
    "LayoutGenerator",
    "Port",
    "c_route",
    "evaluate_bbox",
    "layout",
    "straight_route",
]

P = TypeVar("P", bound=Message)

# The database unit of the GDS files Ledare writes, in meters, for every PDK.
# glayout's PDKs write 5 nm, their manufacturing grid, but GF180MCU's KLayout
# DRC deck requires 1 nm. Shapes stay on the PDK's grid either way.
GDS_PRECISION = 1e-9


class LayoutError(ValueError):
    """A layout generator did something its schematic or PDK doesn't allow."""


def glayout_pdk(pdk: Pdk) -> MappedPDK:
    """glayout's description of `pdk`: its layers and design rules."""
    if pdk.name == "sky130A":
        from glayout.pdk.sky130_mapped import sky130_mapped_pdk as mapped
    elif pdk.name == "gf180mcuD":
        from glayout.pdk.gf180_mapped import gf180_mapped_pdk as mapped
    else:
        raise LayoutError(f"glayout has no mapping of {pdk.name}")
    if mapped is None:
        raise LayoutError(f"glayout could not load its mapping of {pdk.name}")
    return mapped


def _um(nm: int) -> float:
    return nm / 1000


def _level(metal: str) -> int:
    return int(metal.removeprefix("met"))


@dataclass(frozen=True)
class _Rect:
    """A rectangle on a glayout layer."""

    metal: str
    left: float
    bottom: float
    right: float
    top: float


def _symmetric_pair(
    g: MappedPDK, polarity: str, width: float, length: float, fingers: int, columns: int
) -> Component:
    """Two transistors in a row of 2 * `columns` columns ABAB..., each of
    `fingers` fingers; B's columns are A's turned half a turn about the row's
    centre, which is the origin. See `Layout.pair`."""
    sdlayer = "n+s/d" if polarity == "nfet" else "p+s/d"
    spacing = g.util_max_metal_seperation()

    def column(gate_extension: float) -> Component:
        """One column of A: its transistor, with its source and drain wires
        above it and its gate wire below."""
        return multiplier(
            g,
            sdlayer,
            width=width,
            length=length,
            fingers=fingers,
            dummy=False,
            gate_route_extension=gate_extension,
        )

    def x(port: Port) -> float:
        return float(np.asarray(port.center, dtype=float)[0])

    def y(port: Port) -> float:
        return float(np.asarray(port.center, dtype=float)[1])

    # A's gate wire must clear B's source and drain wires below the row, which
    # are A's turned about the centre of the diffusion.
    probe = column(0)
    centre_x = (x(probe.ports["diff_E"]) + x(probe.ports["diff_W"])) / 2
    centre_y = (y(probe.ports["diff_N"]) + y(probe.ports["diff_S"])) / 2
    highest = max(y(probe.ports["source_N"]), y(probe.ports["drain_N"]))
    extension = max(0.0, y(probe.ports["gate_N"]) - (2 * centre_y - highest - spacing))
    unit = column(g.snap_to_2xgrid(extension))
    pitch = g.snap_to_2xgrid(
        evaluate_bbox(unit)[0] + g.get_grule("active_diff")["min_separation"]
    )
    pair = Component()
    count = 2 * columns
    # Column centres, from the left.
    centres = [(index - (count - 1) / 2) * pitch for index in range(count)]
    for index, centre in enumerate(centres):
        ref = pair << unit
        if index % 2:
            ref.rotate(180, center=(centre_x, centre_y))
        ref.move((centre - centre_x, -centre_y))

    def box(layer: tuple[int, int], x0: float, y0: float, x1: float, y1: float) -> None:
        pair.add_polygon([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], layer=layer)

    # Each terminal's wire across the row, from the first column's end of it
    # to the last's: A's as drawn, B's turned.
    for name, side in (("A", 1), ("B", -1)):
        for terminal in ("source", "drain", "gate"):
            east, west = unit.ports[f"{terminal}_E"], unit.ports[f"{terminal}_W"]
            half_length = (x(east) - x(west)) / 2
            half_height = float(east.width or 0) / 2
            wire_y = side * (y(east) - centre_y)
            x0, x1 = centres[0] - half_length, centres[-1] + half_length
            box(east.layer, x0, wire_y - half_height, x1, wire_y + half_height)
            for suffix, port_x, orientation in (("W", x0, 180), ("E", x1, 0)):
                pair.add_port(
                    name=f"{name}_{terminal}_{suffix}",
                    center=(port_x, wire_y),
                    width=2 * half_height,
                    orientation=orientation,
                    layer=east.layer,
                )
    # One implant region over all columns.
    doped_half = (x(unit.ports["plusdoped_E"]) - x(unit.ports["plusdoped_W"])) / 2
    doped_top = max(
        y(unit.ports["plusdoped_N"]) - centre_y, centre_y - y(unit.ports["plusdoped_S"])
    )
    box(
        g.get_glayer(sdlayer),
        centres[0] - doped_half,
        -doped_top,
        centres[-1] + doped_half,
        doped_top,
    )
    # The bulk tie ring and well, as glayout's own interdigitated pairs have.
    separation = (
        max(spacing, g.get_grule("active_diff", "active_tap")["min_separation"])
        + g.get_grule(sdlayer, "active_tap")["min_enclosure"]
    )
    ring = pair << tapring(
        g,
        enclosed_rectangle=(
            g.snap_to_2xgrid(2 * (separation + pair.xmax)),
            g.snap_to_2xgrid(2 * (separation + pair.ymax)),
        ),
        sdlayer="p+s/d" if polarity == "nfet" else "n+s/d",
        horizontal_glayer="met2",
        vertical_glayer="met1",
    )
    pair.add_ports(ring.get_ports_list(), prefix="welltie_")
    well = "pwell" if polarity == "nfet" else "nwell"
    pair.add_padding(
        layers=(g.get_glayer(well),),
        default=g.get_grule(well, "active_tap")["min_enclosure"],
    )
    return pair


class Layout:
    """A block's layout while its generator builds it.

    Generators add references to `top`, e.g. `layout.top << layout.mosfet("MN")`.
    """

    def __init__(self, schematic: Block, pdk: Pdk) -> None:
        self.schematic = schematic
        self.pdk = pdk
        # For glayout's routing functions and design rules.
        self.glayout = glayout_pdk(pdk)
        self.top = Component(f"{schematic.name}_unflattened")
        self._pins: dict[str, int] = {port.name: 0 for port in schematic.module.ports}
        # The finished cell's ports: a pin's port, by name.
        self._ports: dict[str, Port] = {}
        # The references of the blocks placed with `instance`, by name.
        self._instances: dict[str, ComponentReference] = {}

    def instance(
        self, name: str, generator: LayoutGenerator[Any]
    ) -> ComponentReference:
        """Places schematic instance `name`, a block, with the layout that
        `generator` makes from the block's parameters, and returns the
        reference to its cell. Move the reference to place the block.

        `generator` must lay out the schematic generator that made the block.
        The block's ports are the cell's ports, named after its nets (see
        `pin`). Every instance of the schematic is placed exactly once.
        """
        if name in self._instances:
            raise LayoutError(f"{name} is placed more than once")
        try:
            block = self.schematic.instance(name)
        except SchematicError as error:
            raise LayoutError(str(error)) from error
        origin = block.origin
        if origin is None:
            raise LayoutError(
                f"{name} ({block.name}) was not made by a schematic generator, so "
                "it has no layout"
            )
        if generator.schematic is not origin.generator:
            raise LayoutError(
                f"{name} is made by {origin.generator.name}, but {generator.name} "
                f"lays out {generator.schematic.name}"
            )
        if origin.generator(origin.params, self.pdk).name != block.name:
            raise LayoutError(
                f"{name}: {origin.generator.name} doesn't make {block.name} from "
                "the parameters it was made from"
            )
        reference = self.top << _block_cell(generator, origin.params, self.pdk)
        self._instances[name] = reference
        return reference

    def device(self, name: str) -> circuit_pb2.Device:
        """The schematic's device `name`."""
        for device in self.schematic.module.netlist.devices:
            if device.name == name:
                return device
        raise LayoutError(f"{self.schematic.name} has no device {name!r}")

    def mosfet(self, name: str, **options: Any) -> Component:
        """A glayout transistor for schematic device `name`, with its size.

        `options` are further arguments of glayout's `nmos` and `pmos`, e.g.
        `with_dummy`; the size comes from the schematic. By default the device
        has a bulk tie ring and no dummies, deep n-well or substrate tap.
        """
        sizing = {"width", "length", "fingers", "multipliers", "pdk"} & options.keys()
        if sizing:
            raise LayoutError(
                f"{name}: {', '.join(sorted(sizing))} come from the schematic"
            )
        m, polarity = self._mosfet(name)
        arguments: dict[str, Any] = {
            "with_tie": True,
            "with_dummy": False,
            "with_substrate_tap": False,
        }
        if polarity == "nfet":
            arguments["with_dnwell"] = False
        arguments.update(options)
        build = nmos if polarity == "nfet" else pmos
        return build(
            self.glayout,
            width=_um(m.finger_width_nm),
            length=_um(m.length_nm),
            fingers=m.fingers,
            multipliers=m.multiplier,
            **arguments,
        )

    def _mosfet(self, name: str) -> tuple[circuit_pb2.Mosfet, str]:
        """Schematic MOSFET `name` and its glayout polarity, "nfet" or "pfet"."""
        device = self.device(name)
        if device.WhichOneof("kind") != "mosfet":
            raise LayoutError(f"{name} is not a MOSFET")
        m = device.mosfet
        polarity = "nfet" if m.polarity == circuit_pb2.NMOS else "pfet"
        model = self.glayout.models[polarity]
        if m.cell != model:
            raise LayoutError(
                f"{name} is a {m.cell}, but glayout only makes {model} "
                f"{polarity}s on {self.pdk.name}"
            )
        return m, polarity

    def pair(self, a: str, b: str) -> Component:
        """Schematic MOSFETs `a` and `b`, of the same size, interdigitated in
        one row for matching: ABAB..., a column of each per multiplier.

        Each column is a row of the device's fingers, sharing diffusion, as
        in netlists: for most matching, give the devices multipliers of one
        finger. The B columns are the A columns turned half a turn, so the
        pair is symmetric about its centre: A's sources, drains and gates are
        joined by horizontal wires above the transistors, B's by the same
        wires below, and the two devices get the same parasitics. The wires'
        ends are ports named `A_source_W`, `B_gate_E` and so on, A being `a`.
        The row has a bulk tie ring and well, with ports such as
        `welltie_N_top_met_N`, and no dummies.
        """
        (ma, polarity), (mb, _) = self._mosfet(a), self._mosfet(b)
        size = (ma.cell, ma.finger_width_nm, ma.length_nm, ma.fingers, ma.multiplier)
        if size != (
            mb.cell,
            mb.finger_width_nm,
            mb.length_nm,
            mb.fingers,
            mb.multiplier,
        ):
            raise LayoutError(f"{a} and {b} differ in size, so they can't be a pair")
        return _symmetric_pair(
            self.glayout,
            polarity,
            width=_um(ma.finger_width_nm),
            length=_um(ma.length_nm),
            fingers=ma.fingers,
            columns=ma.multiplier,
        )

    def wires(
        self,
        nets: Sequence[Sequence[Port]],
        mirror: Sequence[Sequence[Port]] | None = None,
        layer: str = "met3",
    ) -> None:
        """Joins the ports of each net with a vertical wire on metal `layer`.

        The ports must all face west, or all east, and be on lower metals.
        Each net's vertical wire runs beside the references whose ports it
        joins (such as rows of transistors), over their full height, and as
        close to them as it can: it keeps `wire_pitch` from the wires of
        earlier nets beside it, which are nearer. It may pass other
        references, over which `layer` must be free. A straight wire on the
        port's metal runs from each port to the vertical wire, where a via
        joins them. Where a wire to an outer track passes a via, the via moves
        along its track away from the wire.

        `mirror`, if given, are nets on the other side, each the mirror image
        of the net in `nets` at the same index: their wires are at the same
        distance from x = 0.
        """
        g = self.glayout
        pitch = self.wire_pitch(layer)
        groups = [nets] if mirror is None else [nets, mirror]
        if mirror is not None and len(mirror) != len(nets):
            raise LayoutError("each net needs one mirror image")
        sides = []
        for group in groups:
            orientations = {
                None
                if port.orientation is None
                else round(float(port.orientation)) % 360
                for ports in group
                for port in ports
            }
            if orientations not in ({0}, {180}):
                raise LayoutError("the ports of wires must all face east or all west")
            sides.append(1 if orientations == {0} else -1)
        if len(set(sides)) != len(sides):
            raise LayoutError("mirrored nets must be on the other side")
        boxes = [np.asarray(ref.bbox, dtype=float) for ref in self.top.references]

        def holders(port: Port) -> list[np.ndarray]:
            """The bounding boxes of the references that hold `port`, from
            the smallest."""
            x, y = np.asarray(port.center, dtype=float)
            return sorted(
                (
                    box
                    for box in boxes
                    if box[0][0] <= x <= box[1][0] and box[0][1] <= y <= box[1][1]
                ),
                key=lambda box: float(np.prod(box[1] - box[0])),
            )

        def bound(ports: Sequence[Port], side: int) -> float:
            """How far from x = 0, on `side`, `ports` and the references
            that hold them reach."""
            return max(
                side * float(edge)
                for port in ports
                for edge in [np.asarray(port.center, dtype=float)[0]]
                + [box[1][0] if side > 0 else box[0][0] for box in holders(port)]
            )

        def span(ports: Sequence[Port]) -> tuple[float, float]:
            """The vertical wire's extent: the full height of the smallest
            references that hold the ports, such as rows of transistors, so
            that a net and its mirror image pass the same wires even if the
            ports are at different heights in them."""
            ys = [
                float(y)
                for port in ports
                for y in [np.asarray(port.center, dtype=float)[1]]
                + [edge for box in holders(port)[:1] for edge in (box[0][1], box[1][1])]
            ]
            return min(ys), max(ys)

        # Each net's distance from x = 0, and its spans on each side.
        placed: list[tuple[float, list[tuple[float, float]]]] = []
        for index in range(len(nets)):
            members = [group[index] for group in groups]
            if any(len(member) < 2 for member in members):
                raise LayoutError("a wire joins two or more ports")
            spans = [span(member) for member in members]
            offset = max(bound(m, side) for m, side in zip(members, sides)) + pitch / 2
            while True:
                beside = [
                    distance
                    for distance, other_spans in placed
                    if abs(distance - offset) < pitch - 1e-9
                    and any(
                        o_bottom - pitch < top and o_top + pitch > bottom
                        for (bottom, top), (o_bottom, o_top) in zip(spans, other_spans)
                    )
                ]
                if not beside:
                    break
                offset = max(beside) + pitch
            placed.append((g.snap_to_2xgrid(offset), spans))
        for index, (group, side) in enumerate(zip(groups, sides)):
            self._wires(
                group,
                [(side * distance, spans[index]) for distance, spans in placed],
                layer,
            )

    def _wires(
        self,
        nets: Sequence[Sequence[Port]],
        tracks: Sequence[tuple[float, tuple[float, float]]],
        layer: str,
    ) -> None:
        """Joins each net's ports with a vertical wire on its track: an x and
        a y extent that the wire covers at least."""
        g = self.glayout
        width = self.wire_pitch(layer) - g.util_max_metal_seperation()
        # The straight wires from the ports to the tracks, by net.
        stubs: list[tuple[int, _Rect]] = []
        for net, ((x, _), ports) in enumerate(zip(tracks, nets)):
            for port in ports:
                metal = g.layer_to_glayer(port.layer)
                if not metal.startswith("met") or _level(metal) >= _level(layer):
                    raise LayoutError(
                        f"port {port.name} is on {metal}, not below {layer}"
                    )
                if port.width is None:
                    raise LayoutError(f"port {port.name} has no width")
                port_x, port_y = (
                    float(v) for v in np.asarray(port.center, dtype=float)
                )
                half = float(port.width) / 2
                stub = _Rect(
                    metal, min(x, port_x), port_y - half, max(x, port_x), port_y + half
                )
                stubs.append((net, stub))
        # A via where each stub meets its track, moved along the track away
        # from other nets' stubs that pass it.
        shapes = list(stubs)
        via_ys: list[list[float]] = [[] for _ in nets]
        for net, stub in stubs:
            x, y = tracks[net][0], (stub.bottom + stub.top) / 2
            pad = max(evaluate_bbox(via_stack(g, stub.metal, layer))) / 2
            spacing = g.get_grule(stub.metal)["min_separation"]
            passing = [
                other
                for other_net, other in shapes
                if other_net != net
                and other.metal == stub.metal
                and other.left < x + pad + spacing
                and other.right > x - pad - spacing
            ]

            def clashes(other: _Rect, at: float) -> bool:
                return (
                    other.bottom - spacing < at + pad and other.top + spacing > at - pad
                )

            moved = y
            for other in passing:
                if clashes(other, moved):
                    moved = (
                        other.bottom - spacing - pad
                        if other.bottom >= y
                        else other.top + spacing + pad
                    )
            if any(clashes(other, moved) for other in passing):
                raise LayoutError(f"no room for a via at x={x:g}, y={y:g}")
            via = self.top << via_stack(g, stub.metal, layer)
            via.move((x, moved))
            # The via's pad, stretched to the stub if the via moved.
            pad_rect = _Rect(
                stub.metal,
                x - pad,
                min(moved - pad, stub.bottom),
                x + pad,
                max(moved + pad, stub.top),
            )
            self._add(pad_rect)
            shapes.append((net, pad_rect))
            via_ys[net].append(moved)
        for _, stub in stubs:
            self._add(stub)
        for (x, (low, high)), ys in zip(tracks, via_ys):
            self._add(
                _Rect(
                    layer,
                    x - width / 2,
                    min(min(ys) - width / 2, low),
                    x + width / 2,
                    max(max(ys) + width / 2, high),
                )
            )

    def _add(self, rect: _Rect) -> None:
        self.top.add_polygon(
            [
                (rect.left, rect.bottom),
                (rect.right, rect.bottom),
                (rect.right, rect.top),
                (rect.left, rect.top),
            ],
            layer=self.glayout.get_glayer(rect.metal),
        )

    def wire_pitch(self, layer: str = "met3") -> float:
        """The distance between the vertical wires of `wires` on `layer`."""
        via = via_stack(self.glayout, "met1", layer)
        return max(evaluate_bbox(via)) + self.glayout.util_max_metal_seperation()

    def pin(self, port: Port, net: str) -> None:
        """Marks schematic port `net` at `port`, the edge of a metal shape.

        The pin is a minimum-width square of the metal's pin layer inside the
        shape, behind the edge, with a label naming the net. A port may have
        several pins. Each pin is also a port of the finished cell, for the
        layouts of blocks that instantiate this one: the first pin of a net is
        named after it, later ones `net_2` and so on. Put pins where they can
        be reached from outside the block.
        """
        if net not in self._pins:
            raise LayoutError(f"{self.schematic.name} has no port {net!r}")
        metal = self.glayout.layer_to_glayer(port.layer)
        if not metal.startswith("met"):
            raise LayoutError(f"pin {net} is on {metal}, not a metal")
        size = self.glayout.get_grule(metal)["min_width"]
        if port.orientation is None:
            raise LayoutError(f"pin {net}: port {port.name} has no direction")
        angle = math.radians(float(port.orientation))
        center_x, center_y = np.asarray(port.center, dtype=float)
        x = float(center_x) - math.cos(angle) * size / 2
        y = float(center_y) - math.sin(angle) * size / 2
        square = self.top << rectangle(
            size=(size, size),
            layer=self.glayout.get_glayer(f"{metal}_pin"),
            centered=True,
        )
        square.move((x, y))
        self.top.add_label(
            net, position=(x, y), layer=self.glayout.get_glayer(f"{metal}_label")
        )
        self._pins[net] += 1
        count = self._pins[net]
        self._ports[net if count == 1 else f"{net}_{count}"] = port

    def finish(self) -> Component:
        """The finished layout: named after the schematic's module, with the
        blocks placed with `instance` as references to their cells, and
        everything else flat."""
        name = self.schematic.name
        missing = [net for net, count in self._pins.items() if count == 0]
        if missing:
            raise LayoutError(f"{name}: port {', '.join(missing)} has no pin")
        unplaced = sorted(
            {instance.name for instance in self.schematic.module.netlist.instances}
            - set(self._instances)
        )
        if unplaced:
            raise LayoutError(
                f"{name}: instance {', '.join(unplaced)} is not placed (with "
                "Layout.instance)"
            )
        blocks = [reference._reference for reference in self._instances.values()]
        cell: gdstk.Cell = self.top._cell
        placed = {id(reference) for reference in cell.references}
        if any(id(block) not in placed for block in blocks):
            raise LayoutError(f"{name}: the blocks must be placed in `top` itself")
        cell.remove(*blocks)
        flat = cell.copy(name).flatten()
        cell.add(*blocks)
        flat.add(*blocks)
        _check_cell_names(flat)
        finished = Component()
        # Setting Component.name appends "$n" if any component in the process
        # has had that name before, e.g. an earlier layout of the same block.
        # The cell is named directly instead; the names of its subcells are
        # checked above.
        finished._cell = flat
        if finished.name != name:
            raise LayoutError(f"could not name the layout {name}")
        for port_name, port in self._ports.items():
            finished.add_port(name=port_name, port=port)
        # Layouts are cached and used by other layouts, so they must not
        # change.
        finished.lock()
        return finished


def _check_cell_names(cell: gdstk.Cell) -> None:
    """Checks that no two of the cells in `cell`'s hierarchy share a name."""
    seen: dict[str, gdstk.Cell] = {cell.name: cell}
    for child in cell.dependencies(True):
        if not isinstance(child, gdstk.Cell):
            raise LayoutError(f"{cell.name} refers to a cell outside the layout")
        other = seen.setdefault(child.name, child)
        if other is not child:
            raise LayoutError(f"{cell.name} has two different cells {child.name}")


def _fingerprint(cell: gdstk.Cell) -> str:
    """A hash of a cell's shapes, labels and references to other cells."""
    items: list[str] = []
    for polygon in cell.polygons:
        points = np.round(np.asarray(polygon.points, dtype=float), 6).tolist()
        items.append(f"P {polygon.layer} {polygon.datatype} {points}")
    for path in cell.paths:
        for polygon in path.to_polygons():
            points = np.round(np.asarray(polygon.points, dtype=float), 6).tolist()
            items.append(f"P {polygon.layer} {polygon.datatype} {points}")
    for label in cell.labels:
        origin = np.round(np.asarray(label.origin, dtype=float), 6).tolist()
        items.append(f"L {label.layer} {label.texttype} {label.text} {origin}")
    for reference in cell.references:
        child = reference.cell
        child_name = child.name if isinstance(child, gdstk.Cell) else str(child)
        origin = np.round(np.asarray(reference.origin, dtype=float), 6).tolist()
        items.append(
            f"R {child_name} {origin} {reference.rotation} "
            f"{reference.magnification} {reference.x_reflection}"
        )
    return hashlib.sha256("\n".join(sorted(items)).encode()).hexdigest()


# The cells of blocks that other blocks' layouts instantiate, by PDK and
# module name, with their fingerprints. A GDS has one cell per name, so a
# module has one layout.
_block_cells: dict[tuple[str, str], tuple[Component, str]] = {}


def _block_cell(
    generator: LayoutGenerator[Any], params: Message, pdk: Pdk
) -> Component:
    """The cell of the block that `generator` lays out with `params`, for a
    layout that instantiates it."""
    cell = generator(params, pdk)
    key = (pdk.name, cell.name)
    known = _block_cells.get(key)
    if known is None:
        _block_cells[key] = (cell, _fingerprint(cell._cell))
        return cell
    if known[0] is not cell and known[1] != _fingerprint(cell._cell):
        raise LayoutError(
            f"{cell.name} has two different layouts; a block's layout may only "
            "depend on its circuit"
        )
    return known[0]


class LayoutGenerator(Generic[P]):
    """A layout generator: a function from parameters and a PDK to a layout.

    Generators are pure, so layouts are cached by parameters and PDK.
    """

    def __init__(
        self,
        name: str,
        schematic: Generator[P],
        build: Callable[[P, Layout], None],
    ) -> None:
        self.name = name
        self.schematic = schematic
        self._build = build
        self._cache: dict[tuple[bytes, str], Component] = {}

    def __call__(self, params: P, pdk: Pdk) -> Component:
        key = (params.SerializeToString(deterministic=True), pdk.name)
        cell = self._cache.get(key)
        if cell is None:
            layout = Layout(self.schematic(params, pdk), pdk)
            self._build(params, layout)
            cell = layout.finish()
            self._cache[key] = cell
        return cell


def layout(
    *, schematic: Generator[P]
) -> Callable[[Callable[[P, Layout], None]], LayoutGenerator[P]]:
    """Declares the layout generator of the block `schematic` builds."""

    def decorator(function: Callable[[P, Layout], None]) -> LayoutGenerator[P]:
        name = getattr(function, "__name__", "layout")
        return LayoutGenerator(name, schematic, function)

    return decorator
