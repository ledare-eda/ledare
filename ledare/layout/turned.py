"""The MIM capacitors and resistors that a layout draws turned a quarter, and
what LVS and the extraction make of them (decisions/layout_library.md, "A cell
records each MIM capacitor and resistor that it turns a quarter, ...").

A cell records the devices of its module whose drawing it turns a quarter,
in its own frame, and of a MIM capacitor the top plates of its units that
it turns (cell.proto's `Geometry.turned`). Magic reads a MIM capacitor's
width along x, so it reads such a capacitor's width and length swapped:

* LVS compares each cell in its own frame, a placed cell by itself
  (signoff/lvs/lvs_check.py), so its reference states each capacitor that
  the cell itself turns a quarter swapped (`swap`, which dummies.py's
  `drawn` applies to each module by `by_module`), whatever turns the
  placements above it give it.
* The extraction that post-layout simulation reads is flat, in the top
  cell's frame, so a capacitor's unit stands turned there where its own
  cell's turn and the placements above it, composed, turn it a quarter
  (`standing`, each such unit's top plate in the top cell's frame). The
  extraction finds each extracted capacitor by its plate, at the point of
  it that Magic gives, and gives each that stands turned the schematic's
  width and length back, which a model may read apart, as sky130A's MIM
  model's series resistance reads its length over its width (`intended`).

A resistor turned a quarter is recorded too, for the subcells that compose
the record (proposals/done/stick_hierarchy.md, Phase 2), but Magic reads its
width and length along its strip, whatever its turn, so neither LVS nor the
extraction changes it.
"""

from __future__ import annotations

from collections.abc import Collection, Iterator, Mapping, Sequence
from dataclasses import replace

from ledare.circuit import circuit_pb2
from ledare.circuit.external_spice import Card, Spice
from ledare.layout import _core, cell_pb2
from ledare.pdk import pdk_pb2

# Each module's devices that its cell turns a quarter, in its own frame, by
# the module's name.
ByModule = Mapping[str, Collection[str]]

# A rectangle in nm, (x0, y0, x1, y1).
Box = tuple[int, int, int, int]


def by_module(library: cell_pb2.Library) -> dict[str, frozenset[str]]:
    """The devices that each cell of `library` turns a quarter in its own
    frame, by the module that the cell lays out (its name); the cells that
    turn none are left out."""
    return {
        cell.name: frozenset(t.device for t in cell.geometry.turned)
        for cell in library.cells
        if cell.HasField("geometry") and cell.geometry.turned
    }


def standing(library: cell_pb2.Library, pdk: pdk_pb2.Pdk) -> list[Box]:
    """The top plates of the MIM capacitors' units of `library`'s top cell
    and of the cells placed in it, at any depth, that stand turned a quarter
    in the top cell's frame, there, sorted: each plate, a shape of a
    capacitor class's plate layer, that its own cell turns a quarter (its
    record's `plates`) or not, and that the placements from the top down to
    that cell turn a quarter more, an odd number of quarter turns in all; a
    mirror swaps no width for a length."""
    cells = {cell.name: cell for cell in library.cells}
    layers = {c.plate for c in pdk.layout.capacitors}

    def walk(
        name: str, placements: tuple[cell_pb2.Placement, ...], quarter: bool
    ) -> Iterator[Box]:
        cell = cells.get(name)
        if cell is None or not cell.HasField("geometry"):
            return
        own = {_box(p) for t in cell.geometry.turned for p in t.plates}
        for shape in cell.geometry.shapes:
            if shape.layer in layers and (_box(shape.rect) in own) != quarter:
                yield _placed(_box(shape.rect), placements)
        for placement in cell.geometry.placements:
            yield from walk(
                placement.cell,
                (placement, *placements),
                quarter != (placement.rotation % 180 == 90),
            )

    return sorted(set(walk(library.top, (), False)))


def _box(rect: cell_pb2.Rect) -> Box:
    return (rect.x0, rect.y0, rect.x1, rect.y1)


def _placed(box: Box, placements: Sequence[cell_pb2.Placement]) -> Box:
    """`box` in the frame of the cell above the outermost of `placements`,
    the innermost first: each mirrored about x where it mirrors, turned
    counterclockwise and moved, as a GDS reference places a cell."""
    corners = [(box[0], box[1]), (box[2], box[3])]
    for p in placements:
        moved = []
        for x, y in corners:
            if p.mirror:
                y = -y
            for _ in range(p.rotation // 90 % 4):
                x, y = -y, x
            moved.append((x + p.x, y + p.y))
        corners = moved
    (ax, ay), (bx, by) = corners
    return (min(ax, bx), min(ay, by), max(ax, bx), max(ay, by))


def swap(module: circuit_pb2.Module, turned: set[str] | frozenset[str]) -> None:
    """`module`, in place, with the width and the length of each of its MIM
    capacitors that `turned` names swapped, as Magic reads one that its
    cell turns a quarter.

    The swap is the crate `dummies`' (devices/dummies.rs), which this calls
    through ledare.layout._core, as dummies.py's `drawn` swaps by it
    (proposals/layout_in_rust.md, step 3): it chooses the capacitors, whose
    two fields alone it writes through `module`. It takes exactly what it
    states: `module` a circuit_pb2 `Module`, as protobuf's serializer writes
    it (one whose bytes don't decode and encode back to themselves is a
    ValueError), and `turned` a set or frozenset of str, each itself, not a
    subclass or another collection; anything else is a TypeError that names
    its type. A name is valid Unicode text: a lone surrogate is a
    UnicodeEncodeError."""
    _core.turned_swap(module, turned)


def intended(
    spice: Spice,
    pdk: pdk_pb2.Pdk,
    points: Mapping[str, tuple[int, int]],
    plates: Collection[Box],
) -> Spice:
    """`spice`, a flat extracted netlist, with the width and the length of
    each MIM capacitor whose unit stands turned a quarter swapped back to
    its schematic's: each card of a capacitor class's cell, or the cell
    that Magic extracts it as, whose point (`points`, by the card's name, in
    nm, a corner of its top plate, as Magic's .res.ext file gives it) is on
    one of `plates`, those that stand turned (`standing`)."""
    classes: dict[str, pdk_pb2.SpiceGeometry] = {}
    for c in pdk.capacitor_classes:
        classes[c.cell] = c.spice
        if c.extracted_cell:
            classes[c.extracted_cell] = c.spice

    def on(name: str) -> bool:
        point = points.get(name)
        return point is not None and any(
            x0 <= point[0] <= x1 and y0 <= point[1] <= y1 for x0, y0, x1, y1 in plates
        )

    swapped = {
        card.name for card in spice.cards if card.cell in classes and on(card.name)
    }
    if not swapped:
        return spice

    def back(card: Card) -> Card:
        geometry = classes[card.cell]
        given = card.parameters
        width, length = given[geometry.width], given[geometry.length]
        words = []
        for word in card.words:
            name, equals, _ = word.partition("=")
            if equals and name == geometry.width:
                words.append(f"{name}={length}")
            elif equals and name == geometry.length:
                words.append(f"{name}={width}")
            else:
                words.append(word)
        return replace(card, words=tuple(words))

    return replace(
        spice,
        body=tuple(
            back(item) if isinstance(item, Card) and item.name in swapped else item
            for item in spice.body
        ),
    )
