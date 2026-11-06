"""Resistors and MIM capacitors of a PDK, drawn from its descriptor's rules
(`ResistorLayout` and `CapacitorLayout` in ic/ledare/pdk/pdk.proto).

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

Each returns a `Drawing`, in its own coordinates; it adds nothing to a cell.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Sequence
from dataclasses import dataclass, replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos, primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk_pb2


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
    if not devices:
        raise PassivesError("no resistors to draw")
    _, first = devices[0]
    for name, device in devices:
        size = (device.cell, device.width_nm, device.length_nm)
        if size != (first.cell, first.width_nm, first.length_nm):
            raise PassivesError(
                f"{name} and {devices[0][0]} differ in size; resistors in a row "
                "must be of one size"
            )
        if device.body != first.body:
            raise PassivesError(
                f"{name} and {devices[0][0]} have different body nets, but a row "
                "has one tap"
            )
    rules = next((r for r in tech.rules.resistors if r.cell == first.cell), None)
    if rules is None:
        raise PassivesError(f"{tech.name}'s layout rules don't draw {first.cell}")
    try:
        return _resistors(tech, rules, devices, flipped, matched)
    except TechError as error:
        raise PassivesError(str(error)) from error


def _resistors(
    tech: Tech,
    rules: pdk_pb2.ResistorLayout,
    devices: Sequence[tuple[str, circuit_pb2.PdkResistor]],
    flipped: Collection[str],
    matched: Collection[str] = (),
) -> Drawing:
    first = devices[0][1]
    held = any(name in matched for name, _ in devices) and tech.holds_matched_cuts()
    width, length = first.width_nm, first.length_nm
    head = rules.contact_end_nm + tech.enclosure(rules.head, "contact").ends
    shapes: list[Shape] = []
    terminals: list[Terminal] = []
    markers: dict[str, list[Rect]] = defaultdict(list)
    x = 0
    for name, device in devices:
        top, bottom = ("b", "a") if name in flipped else ("a", "b")
        pads: dict[str, list[Rect]] = defaultdict(list)
        for _ in range(device.multiplier):
            shapes.append(Shape(rules.body, Rect(x, 0, x + width, length)))
            ends = (
                (top, Rect(x, length, x + width, length + head), length, 1),
                (bottom, Rect(x, -head, x + width, 0), 0, -1),
            )
            for terminal, rect, start, sign in ends:
                net = getattr(device, terminal)
                shapes.append(Shape(rules.head, rect, net))
                y0, y1 = sorted(
                    (
                        start + sign * rules.contact_start_nm,
                        start + sign * rules.contact_end_nm,
                    )
                )
                contacts = _contacts(tech, rules, Rect(x, y0, x + width, y1), net)
                stack, pad = _up_to_m1(tech, contacts, net, held and name in matched)
                shapes += contacts + stack
                pads[terminal].append(pad)
            for marker in rules.markers:
                for rect in _marker(
                    marker, Rect(x, -head, x + width, length + head), length
                ):
                    markers[marker.layer].append(_at_least(tech, marker.layer, rect))
            x += width + rules.space_nm
        # Parallel strips are joined at their ends.
        for terminal, rects in pads.items():
            pad = Shape("m1", Rect.bounding(rects), getattr(device, terminal))
            if len(rects) > 1:
                shapes.append(pad)
            terminals.append(Terminal(name, terminal, pad, held and name in matched))
    merged = {layer: _merged(tech, layer, rects) for layer, rects in markers.items()}
    for layer, rects in merged.items():
        shapes += [Shape(layer, rect) for rect in rects]
    # The tap, across the row's markers.
    box = Rect.bounding(shape.rect for shape in shapes)
    tap = mos.tap_row(tech, "ptap", first.body, box.x0, box.x1)
    dy = -head - rules.tap_space_nm - tap.active.y1
    shapes += [Shape(s.layer, s.rect.moved(0, dy), s.net) for s in tap.shapes]
    implant = tap.active.moved(0, dy).grown(tech.enclosure("pplus", "tap").sides)
    shapes.append(Shape("pplus", implant))
    shapes += _bridges(tech, implant, merged.get("pplus", []))
    assert tap.rail is not None
    rail = Shape("m1", tap.rail.moved(0, dy), first.body)
    terminals += [Terminal(name, "body", rail) for name, _ in devices]
    clearance = max(
        (tech.layer(m.layer).min_space_nm for m in rules.markers), default=0
    )
    return Drawing(shapes, terminals, turnable=True, clearance=clearance)


def _contacts(
    tech: Tech, rules: pdk_pb2.ResistorLayout, region: Rect, net: str
) -> list[Shape]:
    """A head's contacts, across the strip in `region`: one slot, or as many
    squares as fit."""
    if rules.contact_slot_nm:
        slot = rules.contact_slot_nm
        x0 = tech.snap_down(region.cx - slot // 2)
        return [Shape("contact", Rect(x0, region.y0, x0 + slot, region.y1), net)]
    sides = tech.enclosure(rules.head, "contact").sides
    return primitives.cuts(tech, "contact", region.grown(-sides, 0), net)


def _up_to_m1(
    tech: Tech, cuts: list[Shape], net: str, matched: bool = False
) -> tuple[list[Shape], Rect]:
    """The conductors over `cuts` up to "m1", with the cuts between them,
    each enclosing the cuts below it and above it on every side by the PDK's
    figure for a matched device's cuts where `matched`, as the rows' straps
    do (mos.py, `_strap_stack`). Returns the shapes and the "m1" pad."""
    shapes: list[Shape] = []
    layer = tech.cut(cuts[0].layer).above
    while True:
        pad = primitives.enclose(tech, layer, cuts)
        if matched:
            pad = pad.union(_matched_around(tech, layer, cuts))
        if layer == "m1":
            shapes.append(Shape(layer, pad, net))
            return shapes, pad
        cut = tech.stack(layer, "m1")[0]
        sides = tech.enclosure(layer, cut.name).sides
        if matched:
            sides = max(sides, tech.matched_enclosure(layer, cut.name))
        above = primitives.cuts(tech, cut.name, pad.grown(-sides), net)
        if matched and above:
            pad = pad.union(_matched_around(tech, layer, above))
        shapes.append(Shape(layer, pad, net))
        shapes += above
        cuts = above
        layer = cut.above


def _matched_around(tech: Tech, layer: str, cuts: list[Shape]) -> Rect:
    """The least rectangle on `layer` that encloses `cuts` on every side by
    the PDK's figure for a matched device's cuts, on the grid."""
    around = tech.snap_up(tech.matched_enclosure(layer, cuts[0].layer))
    return Rect.bounding(c.rect for c in cuts).grown(around)


def _marker(marker: pdk_pb2.Marker, strip: Rect, length: int) -> list[Rect]:
    """Where `marker` is around a resistor's `strip`, whose body is from
    y = 0 to `length`."""
    sides, ends = marker.sides_nm, marker.ends_nm
    x0, x1 = strip.x0 - sides, strip.x1 + sides
    match marker.part:
        case pdk_pb2.Marker.BODY:
            return [Rect(x0, -ends, x1, length + ends)]
        case pdk_pb2.Marker.HEADS:
            return [
                Rect(x0, length, x1, strip.y1 + ends),
                Rect(x0, strip.y0 - ends, x1, 0),
            ]
        case pdk_pb2.Marker.STRIP:
            return [strip.grown(sides, ends)]
    raise PassivesError(f"marker {marker.layer} has no part")


def _at_least(tech: Tech, layer: str, rect: Rect) -> Rect:
    """`rect`, widened along x to `layer`'s minimum width and area, if it has
    them."""
    if not tech.layer(layer).min_width_nm:
        return rect
    return primitives.at_least(tech, layer, rect, horizontal=True)


def _merged(tech: Tech, layer: str, rects: list[Rect]) -> list[Rect]:
    """`rects` of a row, with neighbours of the same height that overlap or
    are closer than `layer`'s space joined into one."""
    space = tech.layer(layer).min_space_nm
    out: list[Rect] = []
    for rect in sorted(rects, key=lambda r: (r.y0, r.y1, r.x0)):
        last = out[-1] if out else None
        if (
            last is not None
            and (last.y0, last.y1) == (rect.y0, rect.y1)
            and rect.x0 - last.x1 < max(space, 1)
        ):
            out[-1] = last.union(rect)
        else:
            out.append(rect)
    return out


def _bridges(tech: Tech, implant: Rect, markers: list[Rect]) -> list[Shape]:
    """Implant between the tap's `implant` and the resistors' implant
    `markers` above it that are closer than the implant's space."""
    bridges = []
    for marker in markers:
        if 0 < marker.y0 - implant.y1 < tech.space("pplus"):
            x0, x1 = max(implant.x0, marker.x0), min(implant.x1, marker.x1)
            bridges.append(Shape("pplus", Rect(x0, implant.y1, x1, marker.y0)))
    return bridges


def capacitor(
    tech: Tech, name: str, device: circuit_pb2.PdkCapacitor, contacts: str = "right"
) -> Drawing:
    """Capacitor `name`: each multiplier a top plate, side by side from
    x = 0, on one bottom plate, whose cuts are on the `contacts` side
    ("left" or "right") of the top plates. The width is along x."""
    if contacts not in ("left", "right"):
        raise PassivesError(f"{name}'s contacts can be left or right, not {contacts}")
    rules = next((c for c in tech.rules.capacitors if c.cell == device.cell), None)
    if rules is None:
        raise PassivesError(f"{tech.name}'s layout rules don't draw {device.cell}")
    try:
        drawing = _capacitor(tech, rules, name, device)
    except TechError as error:
        raise PassivesError(str(error)) from error
    if contacts == "right":
        return drawing

    def mirrored(shape: Shape) -> Shape:
        r = shape.rect
        return Shape(shape.layer, Rect(-r.x1, r.y0, -r.x0, r.y1), shape.net)

    return Drawing(
        [mirrored(s) for s in drawing.shapes],
        [Terminal(t.device, t.name, mirrored(t.shape)) for t in drawing.terminals],
        drawing.turnable,
        drawing.clearance,
    )


def _capacitor(
    tech: Tech,
    rules: pdk_pb2.CapacitorLayout,
    name: str,
    device: circuit_pb2.PdkCapacitor,
) -> Drawing:
    width, length = device.width_nm, device.length_nm
    top = tech.cut(rules.plate_cut).above
    inside = tech.enclosure(rules.plate, rules.plate_cut).sides
    shapes: list[Shape] = []
    terminals: list[Terminal] = []
    plates: list[Rect] = []
    pads: list[Rect] = []
    for k in range(device.multiplier):
        x = k * (width + rules.plate_space_nm)
        plate = Rect(x, 0, x + width, length)
        plates.append(plate)
        cuts = primitives.cuts(tech, rules.plate_cut, plate.grown(-inside), device.a)
        pads.append(primitives.enclose(tech, top, cuts))
        shapes += [Shape(rules.plate, plate, device.a), *cuts]
        for marker in rules.markers:
            shapes.append(
                Shape(marker.layer, plate.grown(marker.sides_nm, marker.ends_nm))
            )
        shapes += _length_marker(rules, plate)
    # One pad over all the top plates, which joins them.
    pad = Shape(top, Rect.bounding(pads), device.a)
    shapes.append(pad)
    terminals.append(Terminal(name, "a", pad))
    # The bottom plate, and its cuts in a column to the right.
    span = Rect.bounding(plates)
    cut = tech.cut_between(rules.bottom, top)
    around = tech.enclosure(rules.bottom, rules.plate).sides
    plate = span.grown(around)
    x = span.x1 + rules.contact_space_nm
    column = primitives.cuts(
        tech,
        cut.name,
        Rect(
            x,
            plate.y0 + rules.contact_enclosure_nm,
            x + cut.size_nm,
            plate.y1 - rules.contact_enclosure_nm,
        ),
        device.b,
    )
    right = max(c.rect.x1 for c in column) + rules.contact_enclosure_nm
    plate = Rect(plate.x0, plate.y0, max(plate.x1, right), plate.y1)
    strip = Shape(top, primitives.enclose(tech, top, column), device.b)
    shapes += [Shape(rules.bottom, plate, device.b), *column, strip]
    # A capacitor has no diffusion under it, which the foundry's fill would
    # put there unless it is kept out (GF180MCU's DCF.1a).
    if tech.rules.fill_exclusion:
        shapes.append(Shape(tech.rules.fill_exclusion, plate))
    terminals.append(Terminal(name, "b", strip))
    return Drawing(
        shapes, terminals, turnable=width == length, clearance=rules.space_nm
    )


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
    rules = next((c for c in tech.rules.capacitors if c.cell == device.cell), None)
    if rules is None:
        raise PassivesError(f"{tech.name}'s layout rules don't draw {device.cell}")
    try:
        top = tech.cut(rules.plate_cut).above
        inside = tech.enclosure(rules.plate, rules.plate_cut).sides
        around = tech.enclosure(rules.bottom, rules.plate).sides
    except TechError as error:
        raise PassivesError(str(error)) from error
    plate = Rect(0, 0, device.width_nm, device.length_nm)
    cuts = primitives.cuts(tech, rules.plate_cut, plate.grown(-inside), device.a)
    pad = Shape(top, primitives.enclose(tech, top, cuts), device.a)
    bottom = Shape(rules.bottom, plate.grown(around), device.b)
    shapes = [Shape(rules.plate, plate, device.a), *cuts, pad, bottom]
    for marker in rules.markers:
        shapes.append(Shape(marker.layer, plate.grown(marker.sides_nm, marker.ends_nm)))
    shapes += _length_marker(rules, plate)
    # As `capacitor`'s: every bottom plate keeps the foundry's fill out. An
    # array's units within the fill exclusion's space of each other need
    # it over the gaps between them too, which a block states
    # (`Layout.exclude_fill`).
    if tech.rules.fill_exclusion:
        shapes.append(Shape(tech.rules.fill_exclusion, bottom.rect))
    return Drawing(
        shapes,
        [Terminal(name, "a", pad), Terminal(name, "b", bottom)],
        turnable=device.width_nm == device.length_nm,
        clearance=rules.space_nm,
    )


def _length_marker(rules: pdk_pb2.CapacitorLayout, plate: Rect) -> list[Shape]:
    """The marker that names top plate `plate`'s length to a foundry's
    LVS, if the PDK has one: a strip inside it along its edge at the start
    of its length, across its width (`LengthMarker` in pdk.proto)."""
    if not rules.HasField("length_marker"):
        return []
    marker = rules.length_marker
    return [
        Shape(
            marker.layer,
            Rect(plate.x0, plate.y0, plate.x1, plate.y0 + marker.depth_nm),
        )
    ]


def matched_heads(tech: Tech, drawing: Drawing, *, least: bool = False) -> Drawing:
    """``drawing`` with each matched resistor's head ("a" and "b" of a
    matched terminal) at least wide enough on "m1" for two first vias side
    by side, each within it by the PDK's figure for a matched device's cuts
    (`Tech.matched_enclosure`), and as tall as one, as the lowering keeps a
    via at a matched terminal within its metal: a redundant pair, as a
    head's current asks for two cuts; with `least`, every head at least a
    via's pad either way, as a row of resistors draws them. Others are as
    drawn, and so is every head where the PDK gives no figure."""
    via = tech.cut_between("m1", tech.conductors[tech.conductors.index("m1") + 1])
    figure = (
        tech.snap_up(tech.matched_enclosure("m1", via.name))
        if any(t.matched for t in drawing.terminals)
        else 0
    )
    base = via.size_nm + 2 * tech.enclosure("m1", via.name).ends if least else 0
    if not figure and not base:
        return drawing
    shapes = list(drawing.shapes)
    terminals: list[Terminal] = []
    for t in drawing.terminals:
        if t.name == "body":
            terminals.append(t)
            continue
        wide = tall = base
        if t.matched and figure:
            wide = max(wide, 2 * via.size_nm + via.space_nm + 2 * figure)
            tall = max(tall, via.size_nm + 2 * figure)
        rect = t.shape.rect
        grown = rect.grown(
            _half(tech, wide - rect.width), _half(tech, tall - rect.height)
        )
        shape = Shape(t.shape.layer, grown, t.shape.net)
        if grown != rect:
            shapes.append(shape)
        terminals.append(replace(t, shape=shape))
    return Drawing(shapes, terminals, drawing.turnable, drawing.clearance)


def _half(tech: Tech, amount: int) -> int:
    """Half of ``amount``, rounded up to the grid; 0 if it isn't positive."""
    if amount <= 0:
        return 0
    return -(-amount // (2 * tech.grid)) * tech.grid
