"""Resistors, MIM capacitors and diodes of a PDK, drawn from its
descriptor's rules (`ResistorLayout`, `CapacitorLayout` and `DiodeLayout`
in ic/ledare/pdk/pdk.proto).

* `resistors`: a row of resistors side by side, upright, each a strip with a
  head at each end: contacts and the conductors over them up to "m1", where
  its terminals a and b are. Markers around the strips make them resistors,
  and a substrate tap below them, its rail on "m1", ties their body terminal
  (the substrate) to its net.
* `capacitor`: a MIM capacitor's top plate over its bottom plate, both
  reached from the metal above the bottom plate, where its terminals are: a
  over the top plate, b over cuts to the bottom plate beside it. The PDK's
  fill exclusion, if it has one, covers the bottom plate, and its length
  marker, if it has one, each top plate's edge at the start of its length.
* `capacitor_unit`: one of a capacitor's multipliers on a bottom plate of
  its own, for arrays that place their units one by one, which the fill
  exclusion covers too.
* `diode`: a junction diode's diffusion in its implant, with contacts and
  the conductors over them up to "m1", where the diffusion's terminal is;
  its markers; and a tap of the other implant below it, its rail on "m1"
  the terminal of the substrate or the n-well, which then encloses both.

Each returns a `Drawing`, in its own coordinates; it adds nothing to a cell.

They are drawn in Rust, by the crate `devices` (passives.rs), which this
module calls through ic.ledare.layout._core with the rules that its `Tech`
holds (proposals/rows_in_rust.md, step 7): it converts the arguments and
makes Python's values of what the Rust returns.
"""

from __future__ import annotations

from collections.abc import Collection, Sequence
from dataclasses import dataclass, replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import _core
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices.mos import MosError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech


class PassivesError(ValueError):
    """Devices that can't be drawn as asked."""


@dataclass(frozen=True)
class Terminal:
    """Where terminal `name` ("a", "b" or "body") of schematic device
    `device` can be reached: a shape of its net on a metal. A `matched`
    terminal is a matched resistor's head, whose cuts are enclosed as the
    PDK asks for a matched device's (`Tech.matched_enclosure`), and so is
    the first via above it."""

    device: str
    name: str
    shape: Shape
    matched: bool = False


@dataclass(frozen=True)
class Drawing:
    """Devices' shapes and terminals, in their own coordinates."""

    shapes: list[Shape]
    terminals: list[Terminal]
    # Whether it may be turned by a quarter: not a capacitor that isn't
    # square, whose width Magic measures along x.
    turnable: bool
    # How far other devices' shapes must stay from the bounding box: the
    # largest space the rules ask between the devices' outer layers and
    # others.
    clearance: int

    @property
    def bbox(self) -> Rect:
        return Rect.bounding(shape.rect for shape in self.shapes)


def _shape(layer: str, x0: int, y0: int, x1: int, y1: int, net: str) -> Shape:
    return Shape(layer, Rect(x0, y0, x1, y1), net)


def _drawing(
    found: tuple[
        list[tuple[str, int, int, int, int, str]],
        list[tuple[str, str, tuple[str, int, int, int, int, str], bool]],
        bool,
        int,
    ],
) -> Drawing:
    """The `Drawing` that the Rust returned as its fields."""
    shapes, terminals, turnable, clearance = found
    return Drawing(
        [_shape(*shape) for shape in shapes],
        [
            Terminal(device, name, _shape(*shape), matched)
            for device, name, shape, matched in terminals
        ],
        turnable,
        clearance,
    )


def resistors(
    tech: Tech,
    devices: Sequence[tuple[str, circuit_pb2.PdkResistor]],
    flipped: Collection[str] = (),
    matched: Collection[str] = (),
) -> Drawing:
    """`devices`, by name, as a row of strips side by side from x = 0, each
    multiplier a strip of its own, their bodies from y = 0 up to their
    length: a at the top and b at the bottom, or the other way round for
    the devices in `flipped`. They must be of one size, and share their
    body net, which the tap below them ties the substrate to. The heads of
    those in `matched`, the schematic's matched devices, have their
    contacts enclosed on every side as the PDK asks for a matched device's
    cuts (`Tech.matched_enclosure`).
    """
    found = _core.resistors(
        tech._core,
        tech.least_rows,
        MosError,
        PassivesError,
        devices,
        flipped,
        matched,
    )
    return _drawing(found)


def capacitor(
    tech: Tech, name: str, device: circuit_pb2.PdkCapacitor, contacts: str = "right"
) -> Drawing:
    """Capacitor `name`: each multiplier a top plate, side by side from
    x = 0, on one bottom plate, whose cuts are on the `contacts` side
    ("left" or "right") of the top plates. The width is along x."""
    return _drawing(_core.capacitor(tech._core, PassivesError, name, device, contacts))


def capacitor_unit(tech: Tech, name: str, device: circuit_pb2.PdkCapacitor) -> Drawing:
    """One of capacitor `name`'s multipliers on a bottom plate of its own,
    for arrays that place their units one by one (e.g. common-centroid
    ones): the top plate from (0, 0) to its width and length, with its cuts
    and terminal a on the metal above, as `capacitor` draws them, and the
    bottom plate around it as far as the rules ask, which is terminal b, on
    its own metal.

    The layout reaches the bottom plate with a wire on its metal from an
    edge, `clearance` from other bottom plates, and as wide as the pads of
    any vias on it: a pad wider than its wire is a notch in the plate,
    which MIMTM.1 and capm.11 measure as metal near the plate. Pins belong
    on such wires, not on the plate, whose middle Magic sees as the
    capacitor."""
    return _drawing(_core.capacitor_unit(tech._core, PassivesError, name, device))


def diode(tech: Tech, name: str, device: circuit_pb2.PdkDiode) -> Drawing:
    """Diode `name`: its diffusion from (0, 0) to its width and length, in
    its implant, its contacts as many as fit and the conductors over them up
    to "m1", its markers around it; and below it, its class's tap space
    away, a tap of the other implant at least as wide, on the net of the
    substrate or the well under the diffusion, with its rail on "m1", or,
    where its class's layout asks for one, a ring of tap around it, whose
    lower side alone is contacted, with the rail. The implants meet halfway between the diffusion
    and the tap, so that no gap narrower than their space is between them;
    the well, where its class's layout draws one, encloses both."""
    found = _core.diode(
        tech._core, tech.least_rows, MosError, PassivesError, name, device
    )
    return _drawing(found)


def matched_heads(tech: Tech, drawing: Drawing, *, least: bool = False) -> Drawing:
    """``drawing`` with each matched resistor's head ("a" and "b" of a
    matched terminal) at least wide enough on "m1" for two first vias side
    by side, each within it by the PDK's figure for a matched device's cuts
    (`Tech.matched_enclosure`), and as tall as one, as the lowering keeps a
    via at a matched terminal within its metal: a redundant pair, as a
    head's current asks for two cuts; with `least`, every head at least a
    via's pad either way, as a row of resistors draws them. Others are as
    drawn, and so is every head where the PDK gives no figure."""
    heads = [(t.name, t.matched, t.shape.rect) for t in drawing.terminals]
    found = _core.matched_heads(tech._core, heads, least)
    if found is None:
        return drawing
    shapes = list(drawing.shapes)
    terminals: list[Terminal] = []
    for t, head in zip(drawing.terminals, found, strict=True):
        if head is None:
            terminals.append(t)
            continue
        rect, grew = head
        shape = Shape(t.shape.layer, Rect(*rect), t.shape.net)
        if grew:
            shapes.append(shape)
        terminals.append(replace(t, shape=shape))
    return Drawing(shapes, terminals, drawing.turnable, drawing.clearance)
