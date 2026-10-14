"""Layout generators: functions from a block's parameters to its layout.

A layout generator is declared with `@layout(schematic=...)` and lays out the
block that schematic generator builds. It gets the block's parameters and a
`Layout`, which holds the schematic the layout must match. `Layout.mosfet`
builds a glayout transistor with the exact size of a schematic device, so sizes
are never repeated in layout code; the generator places devices, routes them
with glayout's routing functions (re-exported here) and marks the block's ports
with `Layout.pin`. LVS then checks the connections.

This module is the only one that imports glayout and gdsfactory, so the layout
backend can change without changing block code.
"""

from __future__ import annotations

import math
import os
from collections.abc import Callable
from typing import Any, Generic, TypeVar

import numpy as np
from google.protobuf.message import Message

from ic.ledare.circuit import circuit_pb2
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Generator

# glayout's mapped PDKs are None unless PDK_ROOT is set when glayout is first
# imported. They only use it to locate files for glayout's own DRC and LVS
# flows, which Ledare doesn't use: layouts are identical without the PDK.
os.environ.setdefault("PDK_ROOT", "/nonexistent")

# ruff: noqa: E402
from gdsfactory import Component
from gdsfactory.components import rectangle
from gdsfactory.port import Port
from glayout import L_route, c_route, nmos, pmos, straight_route
from glayout.pdk.mappedpdk import MappedPDK
from glayout.util.comp_utils import evaluate_bbox

__all__ = [
    "Component",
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
        device = self.device(name)
        if device.WhichOneof("kind") != "mosfet":
            raise LayoutError(f"{name} is not a MOSFET")
        m = device.mosfet
        sizing = {"width", "length", "fingers", "multipliers", "pdk"} & options.keys()
        if sizing:
            raise LayoutError(
                f"{name}: {', '.join(sorted(sizing))} come from the schematic"
            )
        polarity = "nfet" if m.polarity == circuit_pb2.NMOS else "pfet"
        model = self.glayout.models[polarity]
        if m.cell != model:
            raise LayoutError(
                f"{name} is a {m.cell}, but glayout only makes {model} "
                f"{polarity}s on {self.pdk.name}"
            )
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

    def pin(self, port: Port, net: str) -> None:
        """Marks schematic port `net` at `port`, the edge of a metal shape.

        The pin is a minimum-width square of the metal's pin layer inside the
        shape, behind the edge, with a label naming the net. A port may have
        several pins.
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

    def finish(self) -> Component:
        """The finished layout: flat, and named after the schematic's module."""
        missing = [name for name, count in self._pins.items() if count == 0]
        if missing:
            raise LayoutError(
                f"{self.schematic.name}: port {', '.join(missing)} has no pin"
            )
        flat = self.top.flatten()
        # Setting Component.name appends "$n" if any component in the process
        # has had that name before, e.g. an earlier layout of the same block.
        # A flat component has no subcells whose names it could clash with.
        flat._cell.name = self.schematic.name
        if flat.name != self.schematic.name:
            raise LayoutError(f"could not name the layout {self.schematic.name}")
        return flat


class LayoutGenerator(Generic[P]):
    """A layout generator: a function from parameters and a PDK to a layout."""

    def __init__(
        self,
        name: str,
        schematic: Generator[P],
        build: Callable[[P, Layout], None],
    ) -> None:
        self.name = name
        self.schematic = schematic
        self._build = build

    def __call__(self, params: P, pdk: Pdk) -> Component:
        layout = Layout(self.schematic(params, pdk), pdk)
        self._build(params, layout)
        return layout.finish()


def layout(
    *, schematic: Generator[P]
) -> Callable[[Callable[[P, Layout], None]], LayoutGenerator[P]]:
    """Declares the layout generator of the block `schematic` builds."""

    def decorator(function: Callable[[P, Layout], None]) -> LayoutGenerator[P]:
        name = getattr(function, "__name__", "layout")
        return LayoutGenerator(name, schematic, function)

    return decorator
