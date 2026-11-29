"""The canonical form of what layout code draws, in Python (golden.proto's
`Drawing`): the cells, each with every field of its geometry, those whose
order means nothing sorted, what was drawn of each device, the bounding box
and the rows' description; and the hashes that a golden file records of a
Drawing, whole and in its parts. The drawing program puts what it draws in
this form itself (draw/finishing_files.rs's `canonical`), and the golden
tests' runner, golden/block_golden.rs, hashes and compares it through the
crate `golden` (golden.rs); golden_test holds this form's cases, which
draw_finishing's tests are to hold before it goes
(proposals/layout_in_rust.md, step 12c). See "Changing what layout code
draws" in docs/layout.md.
"""

from __future__ import annotations

import hashlib
from collections.abc import Callable, Iterable, Mapping
from typing import Any

from google.protobuf.message import Message

from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.cell import Cell


def cell_drawing(
    cell: Cell,
    devices: Mapping[str, int],
    description: str,
) -> golden_pb2.Drawing:
    """The canonical form of a finished layout: `cell` and the cells below
    it, what was drawn of each device of `cell`, and its rows' description.
    A ValueError for a cell that places a subcell's cell (`Cell.subcell`),
    which its `finish` holds placed and no file holds; a subcell's own
    drawing's cell, a cut, is drawn as any cell is."""
    placed = sorted(
        f"{path}/{i.name}" if path else i.name
        for path, c in cell.walk()
        for i in c.instances
        if i.cell.subcell
    )
    if placed:
        raise ValueError(
            f"{cell.name}: it places the subcell {', '.join(placed)}, which its "
            "`finish` holds placed through its checks and then flattens, so no "
            'golden drawing holds it placed (stick_format.md, "Subcells")'
        )
    cells = cell.cells()
    return golden_pb2.Drawing(
        cells=canonical_cells(cells[name].proto() for name in cells),
        devices=_devices(devices),
        bbox=cell.bbox.proto(),
        description=description,
    )


def canonical_cells(cells: Iterable[cell_pb2.Cell]) -> list[cell_pb2.Cell]:
    """`cells` as a Drawing has them: sorted by name, each in its canonical
    form."""
    return [_canonical(c) for c in sorted(cells, key=lambda c: c.name)]


def _rect(rect: cell_pb2.Rect) -> tuple[int, int, int, int]:
    return (rect.x0, rect.y0, rect.x1, rect.y1)


def _serialized(message: Message) -> bytes:
    return message.SerializeToString(deterministic=True)


# The repeated fields of a Geometry whose order means nothing, each with the
# key that the canonical form sorts it by: the generator's order (cell.proto)
# is the order in which it was drawn, which a refactor may change without
# changing what is drawn. A record or a block's statement is sorted by its
# bytes. The repeated fields inside them keep their order, which may mean
# something (a transistor row's groups, left to right), and so does a
# repeated field of Geometry that isn't named here, such as one added later:
# it is hashed as made, so that a change of its order shows rather than
# hides. Name a field here once its order is known to mean nothing.
# `abutting` isn't, though its order means nothing: cell.py writes it in one
# canonical order (top, bottom, left, right), and it holds no messages.
_SORTED: dict[str, Callable[[Any], Any]] = {
    "shapes": lambda s: (s.layer, s.net, *_rect(s.rect), s.relaxed_strip, s.scope),
    "placements": lambda p: p.name,
    "pins": lambda p: (p.net, p.layer, *_rect(p.rect)),
    "dummies": lambda d: d.name,
    "single_cuts": _serialized,
    "named_cuts": _serialized,
    "least_widths": _serialized,
    "no_end_pads": _serialized,
    "g13_lines": _serialized,
    "end_pad_outcomes": _serialized,
    "g13_outcomes": _serialized,
    "guard_rings": _serialized,
    "no_matched_enclosures": _serialized,
    "least_rows": _serialized,
    "open_layers": _serialized,
    "tap_rows": _serialized,
    "transistor_rows": _serialized,
    "allow_unrelated_conductors": _serialized,
    "partial_same_metal": _serialized,
    "gaps_alike": _serialized,
    "subcells": lambda s: s.path,
}

# The repeated fields of a flattened subcell's scope (`Geometry.subcells`)
# whose order means nothing, sorted by their bytes, as the cell's own
# records are.
_SCOPE_SORTED = (
    "transistor_rows",
    "tap_rows",
    "guard_rings",
    "least_rows",
    "gaps_alike",
    "single_cuts",
    "no_end_pads",
    "least_widths",
    "named_cuts",
    "allow_unrelated_conductors",
)


def _canonical(cell: cell_pb2.Cell) -> cell_pb2.Cell:
    """`cell` whole, with every field that it sets, its repeated fields
    whose order means nothing sorted (`_SORTED`), and its shapes without
    what drew them (`source`)."""
    canonical = cell_pb2.Cell()
    canonical.CopyFrom(cell)
    body = canonical.WhichOneof("body")
    if body == "external_gds":
        canonical.external_gds.pins.sort(key=_SORTED["pins"])
        return canonical
    if body != "geometry":
        return canonical
    geometry = canonical.geometry
    for name, key in _SORTED.items():
        getattr(geometry, name).sort(key=key)
    for scope in geometry.subcells:
        for name in _SCOPE_SORTED:
            getattr(scope, name).sort(key=_serialized)
    # What drew a shape (`source`) is checking metadata, which the checks
    # read to attribute what they find, and nothing that GDS has. Whether it
    # is a strip that G13's relaxation added (`relaxed_strip`) is kept: GDS
    # writes its net's metal on its layer merged into polygons where one is
    # (gds.py), so that it changes what is written.
    for shape in geometry.shapes:
        shape.ClearField("source")
    return canonical


def _devices(devices: Mapping[str, int]) -> list[golden_pb2.DeviceDrawn]:
    return [
        golden_pb2.DeviceDrawn(device=device, count=devices[device])
        for device in sorted(devices)
    ]


def _sha256(content: bytes) -> str:
    return hashlib.sha256(content).hexdigest()


def _component_hashes(drawn: golden_pb2.Drawing) -> tuple[str, str, str]:
    """Hashes of pins, geometry and remaining drawing data. The projections
    retain the canonical cell order and hierarchy; placement transforms
    affect both pins and geometry. External GDS is opaque geometry, while
    its declared pins are hashed just as generated cells' pins are.

    These supplement, and never replace or alter, the complete hash.
    """
    pins = golden_pb2.Drawing(cells=drawn.cells)
    shapes = golden_pb2.Drawing(cells=drawn.cells)
    other = golden_pb2.Drawing()
    other.CopyFrom(drawn)
    for pin_cell, shape_cell, other_cell in zip(
        pins.cells, shapes.cells, other.cells, strict=True
    ):
        if pin_cell.HasField("geometry"):
            # Construct only the selected fields, leaving new geometry
            # fields in `other` automatically rather than losing coverage.
            pin_cell.geometry.CopyFrom(
                cell_pb2.Geometry(
                    pins=pin_cell.geometry.pins,
                    placements=pin_cell.geometry.placements,
                )
            )
            shape_cell.geometry.CopyFrom(
                cell_pb2.Geometry(
                    shapes=shape_cell.geometry.shapes,
                    placements=shape_cell.geometry.placements,
                )
            )
            for field in ("pins", "shapes", "placements"):
                other_cell.geometry.ClearField(field)
        elif pin_cell.HasField("external_gds"):
            pin_cell.external_gds.CopyFrom(
                cell_pb2.ExternalGds(pins=pin_cell.external_gds.pins)
            )
            shape_cell.external_gds.ClearField("pins")
            for field in ("pins", "gds", "cell"):
                other_cell.external_gds.ClearField(field)
    return (
        _sha256(pins.SerializeToString(deterministic=True)),
        _sha256(shapes.SerializeToString(deterministic=True)),
        _sha256(other.SerializeToString(deterministic=True)),
    )


def hashes(drawing: golden_pb2.Drawing) -> golden_pb2.Drawn:
    """What a golden file records of `drawing`: the hashes of what it draws,
    whole and in its parts, and of its description, and facts about what
    it draws (golden.rs's `golden`)."""
    drawn = golden_pb2.Drawing()
    drawn.CopyFrom(drawing)
    drawn.ClearField("description")
    pins_hash, shapes_hash, other_hash = _component_hashes(drawn)
    description = drawing.description
    geometries = [c.geometry for c in drawing.cells if c.HasField("geometry")]
    pins = sum(len(c.external_gds.pins) for c in drawing.cells)
    box = drawing.bbox
    return golden_pb2.Drawn(
        sha256=_sha256(drawn.SerializeToString(deterministic=True)),
        pins_sha256=pins_hash,
        shapes_sha256=shapes_hash,
        other_sha256=other_hash,
        shapes=sum(len(g.shapes) for g in geometries),
        pins=pins + sum(len(g.pins) for g in geometries),
        cells=len(drawing.cells),
        bbox=golden_pb2.BoxUm(
            x0=box.x0 / 1000, y0=box.y0 / 1000, x1=box.x1 / 1000, y1=box.y1 / 1000
        ),
        description_sha256=_sha256(description.encode()) if description else "",
    )
