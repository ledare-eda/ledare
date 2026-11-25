"""Extracts a layout with its parasitics, flat, with the net names of its
schematic (`extract_parasitics`), for post-layout simulation: the
extraction's program (extract.py), a sweep and tests run it. It flattens
the layout's GDS with gdstk before Magic extracts it, which LVS's program
needn't load (eda.py)."""

from __future__ import annotations

import datetime
import math
import re
from collections import defaultdict
from collections.abc import Collection, Iterator, Mapping, Sequence
from dataclasses import dataclass, replace
from pathlib import Path

import gdstk

from ledare.circuit import circuit_pb2, external_spice
from ledare.circuit import devices as circuit_devices
from ledare.circuit.external_spice import Card, Spice
from ledare.layout import eda, extracted_marks, floating, names
from ledare.layout import turned as turned_lib
from ledare.layout.fill import fill_cells
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity

# The time written into the GDS files made here, rather than the time they
# are made: Magic writes a cell's time into its .ext file, which would then
# differ from one extraction to the next.
_GDS_TIMESTAMP = datetime.datetime(2000, 1, 1)


def _points(
    spice: Spice, res_ext: str, um_per_unit: float
) -> list[tuple[str, int, int]]:
    """The transistors of `spice`, the netlist that Magic extracted with
    resistance, parsed, before its nets are named, with a point of each one's
    channel, in nm: from the `device` lines of the cell's .res.ext file
    (see Magic's ext(5)), each with a point of its channel, in Magic's
    units (`um_per_unit`), and its substrate, gate and other terminals as
    the nodes that the netlist's devices are on. A transistor of the
    netlist is the device of the .res.ext file of its model on the same
    nodes; devices on the same nodes, which are in parallel, are paired
    in the order of their names and points."""
    by_nodes: dict[tuple[object, ...], list[tuple[int, int]]] = defaultdict(list)
    for line in res_ext.splitlines():
        words = line.split()
        if len(words) < 7 or words[0] != "device":
            continue
        terminals = [node.rstrip("#") for node in re.findall(r'"([^"]*)"', line)]
        if len(terminals) != 4:
            continue
        substrate, gate, one, other = terminals
        point = (
            round(float(words[3]) * um_per_unit * 1000),
            round(float(words[4]) * um_per_unit * 1000),
        )
        by_nodes[(words[2], gate, substrate, frozenset((one, other)))].append(point)
    by_device: dict[tuple[object, ...], list[str]] = defaultdict(list)
    for card in spice.cards:
        if (
            len(card.nodes) != 4
            or card.kind not in circuit_devices.KINDS["mosfet"].extracted_prefixes
        ):
            continue
        d, g, s, b = (node.rstrip("#") for node in card.nodes)
        by_device[(card.cell, g, b, frozenset((d, s)))].append(card.name)
    found: list[tuple[str, int, int]] = []
    for key, devices in by_device.items():
        points = sorted(by_nodes.get(key, []))
        for name, (x, y) in zip(sorted(devices), points):
            found.append((name, x, y))
    return sorted(found)


def _property(element: gdstk.Label | gdstk.Reference, attribute: int) -> str | None:
    """A GDS property of `element`, without the NULs that pad GDS strings to
    an even length."""
    value = element.get_gds_property(attribute)
    return None if value is None else str(value).rstrip("\0")


def _pins(cell: gdstk.Cell) -> list[gdstk.Label]:
    """The labels of `cell`'s pins: all but those that `gds.py` marks as
    naming nets (`names.NET_LABEL_PROPERTY`)."""
    return [
        label
        for label in cell.labels
        if _property(label, names.NET_LABEL_PROPERTY) != names.NET_LABEL
    ]


def _pin_shapes(
    cell: gdstk.Cell, pin_layers: Collection[tuple[int, int]]
) -> list[gdstk.Polygon]:
    """The shapes of `cell`'s pins: rectangles on the pin layers
    (`pin_layers`, GDS layer and datatype) with a pin's label on them, as
    Ledare's GDS writer draws them."""
    labels = [(label.layer, label.origin) for label in _pins(cell)]
    shapes = []
    for polygon in cell.polygons:
        if (
            len(polygon.points) != 4
            or (polygon.layer, polygon.datatype) not in pin_layers
        ):
            continue
        (x0, y0), (x1, y1) = polygon.bounding_box()
        if any(
            layer == polygon.layer and x0 <= x <= x1 and y0 <= y <= y1
            for layer, (x, y) in labels
        ):
            shapes.append(polygon)
    return shapes


def _pin_layers(pdk: Pdk) -> set[tuple[int, int]]:
    """The GDS layers (and datatypes) of the PDK's pins."""
    return {
        (layer.pin.layer, layer.pin.datatype)
        for layer in pdk.descriptor.layout.layers
        if layer.HasField("pin")
    }


def _labels_inside(cell: gdstk.Cell) -> list[gdstk.Label]:
    """The labels of the nets inside the blocks that `cell` places, as
    `cell` sees them: named with the path of their instances (`names.inside`),
    from the references' names (`names.INSTANCE_NAME_PROPERTY`). The nets of
    the blocks' pins are `cell`'s, which labels them itself, so the labels of
    the pins, and of nets with their names, are left out, as are those of
    unnamed references."""
    found: list[gdstk.Label] = []
    for reference in cell.references:
        child = reference.cell
        name = _property(reference, names.INSTANCE_NAME_PROPERTY)
        if not isinstance(child, gdstk.Cell) or name is None:
            continue
        pins = {label.text for label in _pins(child)}
        inner = gdstk.Cell("inner")
        inner.add(
            *(label.copy() for label in child.labels if label.text not in pins),
            *_labels_inside(child),
        )
        placed = gdstk.Reference(
            inner,
            reference.origin,
            reference.rotation,
            reference.magnification,
            reference.x_reflection,
        )
        for label in placed.get_labels(depth=0):
            label.text = names.inside(name, label.text)
            found.append(label)
    return found


def _fill_layers(
    pdk: Pdk,
) -> tuple[dict[tuple[int, int], tuple[int, int]], set[tuple[int, int]]]:
    """Of the PDK's fill (`Verification.fill`): each fill layer that
    extraction reads as a conductor, with that conductor's drawing layer;
    and the marks, which it leaves out."""
    fill = pdk.descriptor.verification.fill
    drawn = {layer.name: layer.gds for layer in pdk.descriptor.layout.layers}
    conductors = {
        (f.gds.layer, f.gds.datatype): (
            drawn[f.extracted_as].layer,
            drawn[f.extracted_as].datatype,
        )
        for f in fill.layers
        if f.extracted_as
    }
    marks = {(m.gds.layer, m.gds.datatype) for m in fill.marks}
    return conductors, marks


def _stated_exclusions(gds: Path, pdk: Pdk) -> tuple[int, list[str]]:
    """How many areas the cells of `gds`, the block's own and its blocks',
    state fill-sensitive, each where it lands: the shapes of the first of
    the PDK's exclusions that cover only those
    (`LayoutRules.stated_fill_exclusions`), beside what the fill adds
    (layout/fill/fill.py's cells, which carry its marks); and the fill
    layers that the
    block leaves open: those of which a mark keeps the fill, and none of
    those marks is over the top cell (`Layout.leave_open`), none where
    the layout isn't filled."""
    rules = pdk.descriptor.layout
    names = set(rules.stated_fill_exclusions[:1])
    layers = {
        (layer.gds.layer, layer.gds.datatype)
        for layer in rules.layers
        if layer.name in names
    }
    library = gdstk.read_gds(str(gds))
    (top,) = library.top_level()
    if not isinstance(top, gdstk.Cell):
        raise eda.ToolError(f"{gds}: the top cell is not a cell")
    count = 0
    marked: set[tuple[int, int]] | None = None
    for cell in [top, *top.dependencies(True)]:
        if not isinstance(cell, gdstk.Cell):
            continue
        if cell.name.endswith(fill_cells.SUFFIX):
            if cell.name == top.name + fill_cells.SUFFIX:
                marked = {(p.layer, p.datatype) for p in cell.polygons}
            continue
        own = sum(1 for p in cell.polygons if (p.layer, p.datatype) in layers)
        count += own * _placements(top, cell.name)
    if marked is None:
        # Not filled: a layout as drawn, as Ledare's own tests extract.
        return count, []
    fill = pdk.descriptor.verification.fill
    opened = sorted(
        f.layer
        for f in fill.layers
        if (keeping := [m for m in fill.marks if f.layer in m.keeps])
        and not any((m.gds.layer, m.gds.datatype) in marked for m in keeping)
    )
    return count, opened


def _placements(top: gdstk.Cell, name: str) -> int:
    """How many times the cell `name` lands in `top`, `top` itself once."""
    if top.name == name:
        return 1
    return sum(
        _placements(r.cell, name)
        for r in top.references
        if isinstance(r.cell, gdstk.Cell)
    )


def _flat(
    gds: Path,
    workdir: Path,
    nets: bool,
    pin_layers: Collection[tuple[int, int]] = (),
    fill: tuple[dict[tuple[int, int], tuple[int, int]], set[tuple[int, int]]] = (
        {},
        set(),
    ),
) -> Path:
    """A copy of `gds` in `workdir`, flattened into its top cell, with the
    top cell's pins and, if `nets`, the labels of all nets.

    Of the PDK's fill (`fill`, as `_fill_layers` gives it), each square that
    extraction reads as a conductor is on that conductor's drawing layer, a
    net of its own that joins nothing, which Magic extracts with its
    capacitances as the conductor's; and the marks, which are no
    conductors, are left out, as some of the PDKs' tech files read them as
    material between wires (proposals/done/block_fill.md).

    The labels of nets inside blocks are named with the path of their
    instances (`_labels_inside`), and the shapes of the blocks' pins (on
    `pin_layers`) are left out: Magic makes a label on a pin shape a pin, so the labels with
    which the parent names the nets at its blocks' pins would make them pins
    of the flat cell. (The metal is under the squares, so the circuit stays
    the same.) Without `nets`, only the top cell's pins are labelled, and the
    blocks' labels are left out: they would join nets of the same name in
    different blocks.
    """
    library = gdstk.read_gds(str(gds))
    tops = library.top_level()
    if len(tops) != 1:
        raise eda.ToolError(f"{gds} must have one top cell, not {len(tops)}")
    (top,) = tops
    if not isinstance(top, gdstk.Cell):
        raise eda.ToolError(f"{gds}: the top cell is not a cell")
    if nets:
        labels = [label.copy() for label in top.labels] + _labels_inside(top)
        for cell in library.cells:
            if cell is not top and isinstance(cell, gdstk.Cell):
                cell.remove(*_pin_shapes(cell, pin_layers))
    else:
        labels = [label.copy() for label in _pins(top)]
    flat = top.copy(top.name).flatten()
    flat.remove(*flat.labels)
    conductors, marks = fill
    flat.remove(*(p for p in flat.polygons if (p.layer, p.datatype) in marks))
    for polygon in flat.polygons:
        moved = conductors.get((polygon.layer, polygon.datatype))
        if moved is not None:
            polygon.layer, polygon.datatype = moved
    flat.add(*labels)
    result = gdstk.Library(library.name, library.unit, library.precision)
    result.add(flat)
    workdir.mkdir(parents=True, exist_ok=True)
    path = workdir / "flat.gds"
    result.write_gds(str(path), timestamp=_GDS_TIMESTAMP)
    return path


def _substrates(ext: str) -> set[str]:
    """The names of the substrate nodes of a .ext file, with and without
    the `#` of generated names, as ext2spice may write either."""
    found: set[str] = set()
    for line in ext.splitlines():
        words = line.split()
        if len(words) > 1 and words[0] == "substrate":
            name = words[1].strip('"')
            found |= {name, name.rstrip("#")}
    return found


def _nodes(ext: str) -> list[tuple[str, tuple[str, str, str]]]:
    """The nodes of a .ext file (see Magic's ext(5)): their names, without the
    `#` of generated names, and locations: a point of the node, and its type,
    which Magic picks from its shapes, whatever their labels."""
    nodes = []
    for line in ext.splitlines():
        words = line.split()
        if words and words[0] == "node":
            name = words[1].strip('"').rstrip("#")
            nodes.append((name, (words[4], words[5], words[6])))
    return nodes


# The suffix of a node of a net's resistor network: "mid.n3", "mid.t2".
_NETWORK_SUFFIX = re.compile(r"^\.[a-z]\d+$")


def _named_nets(spice: Spice, ext: str, named_ext: str) -> Spice:
    """The netlist `spice`, parsed, extracted from the cell whose .ext file is `ext`,
    with each net named as in `named_ext`, the .ext file of the same cell
    with every net labelled: Magic puts a net at the same location in both.

    A net that a resistor network replaced also gets a node with its name,
    so that simulations can probe it: Magic names only the network's nodes
    (`mid.n3`, `mid.t2`). It is the network's node with the most capacitance,
    where (patched) Magic puts the net's coupling capacitances; elsewhere on
    the net, the voltage differs by the drop across the network's resistors.
    """
    nets = dict(_nodes(ext))
    by_location: dict[tuple[str, str, str], str] = {}
    for name, location in _nodes(named_ext):
        if by_location.setdefault(location, name) != name:
            raise names.NamesError(
                f"nets {by_location[location]} and {name} are at one place"
            )
    names_of = {}
    for net, location in nets.items():
        name = by_location.get(location)
        if name is None:
            raise names.NamesError(f"net {net} is not in the extraction with labels")
        names_of[net] = name
    renamed: dict[str, str] = {}
    for net, name in names_of.items():
        if renamed.setdefault(name, net) != net:
            raise names.NamesError(
                f"two nets are labelled {name}: pieces of it that aren't connected"
            )

    used = {*spice.pins, *(node for card in spice.cards for node in card.nodes)}
    capacitance: dict[str, float] = {}
    for a, b, femtofarads in names.capacitors(spice):
        for node in (a, b):
            capacitance[node] = capacitance.get(node, 0.0) + femtofarads
    networks: dict[str, list[str]] = {}
    for word in used:
        net, dot, suffix = word.rpartition(".")
        if net in nets and _NETWORK_SUFFIX.match(dot + suffix):
            networks.setdefault(net, []).append(word)
    probed = {
        max(nodes, key=lambda node: (capacitance.get(node, 0.0), node)): net
        for net, nodes in networks.items()
        if net not in used and net + "#" not in used
    }

    def rename(word: str) -> str:
        word = probed.get(word, word)
        if word.rstrip("#") in names_of:
            return names_of[word.rstrip("#")]
        net, dot, suffix = word.rpartition(".")
        if net in names_of and _NETWORK_SUFFIX.match(dot + suffix):
            return names_of[net] + dot + suffix
        return word

    return replace(
        spice,
        pins=tuple(rename(pin) for pin in spice.pins),
        body=tuple(
            item
            if isinstance(item, str)
            else replace(
                item,
                words=tuple(
                    rename(word) if node else word
                    for word, node in zip(item.words, _nodes_of(item), strict=True)
                ),
            )
            for item in spice.body
        ),
    )


def _nodes_of(card: Card) -> list[bool]:
    """Which of `card`'s words are its nodes."""
    count = len(card.nodes)
    return [1 <= index <= count for index in range(len(card.words))]


# A rectangle in nm: x0, y0, x1, y1.
_Box = tuple[int, int, int, int]


def _diffusion_layers(pdk: Pdk) -> dict[str, tuple[int, int]]:
    """The GDS layers that a transistor's diffusion is read from, by their
    names in `_shapes`: "diff", "tap", "poly" and "contact", the cut that
    contacts diffusion. A PDK may draw diffusion and taps on one GDS layer,
    as GF180MCU's COMP."""
    cut = next(c.name for c in pdk.descriptor.layout.cuts if "diff" in c.below)
    return {
        "contact" if name == cut else name: (layer.gds.layer, layer.gds.datatype)
        for layer in pdk.descriptor.layout.layers
        for name in ("diff", "tap", "poly", cut)
        if layer.name == name
    }


def _shapes(
    gds: Path, layers: Mapping[str, tuple[int, int]]
) -> dict[str, list[gdstk.Polygon]]:
    """The shapes, in nm, of the flat layout `gds` on `layers`, by their
    names there."""
    library = gdstk.read_gds(str(gds))
    (top,) = library.top_level()
    assert isinstance(top, gdstk.Cell)
    nm = library.unit / 1e-9
    found: dict[str, list[gdstk.Polygon]] = {name: [] for name in layers}
    paths = [p for path in top.paths for p in path.to_polygons()]
    for polygon in [*top.polygons, *paths]:
        for name, layer in layers.items():
            if (polygon.layer, polygon.datatype) == layer:
                found[name].append(
                    gdstk.Polygon([(x * nm, y * nm) for x, y in polygon.points])
                )
    return found


def _box(polygon: gdstk.Polygon) -> _Box:
    (x0, y0), (x1, y1) = polygon.bounding_box()
    return (round(x0), round(y0), round(x1), round(y1))


def _meets(polygon: gdstk.Polygon, box: _Box) -> bool:
    """Whether `polygon` and the rectangle `box` overlap by some area."""
    (x0, y0), (x1, y1) = polygon.bounding_box()
    if x0 >= box[2] or x1 <= box[0] or y0 >= box[3] or y1 <= box[1]:
        return False
    return any(
        p.area() > 0
        for p in gdstk.boolean(polygon, gdstk.rectangle(box[:2], box[2:]), "and")
    )


@dataclass(frozen=True)
class _Diffusion:
    """What the extraction writes on a transistor's line of its diffusion,
    for its model: its drain's and its source's squares (nrd, nrs), and
    how far its active area runs from its gate on its low side and on its
    high side, left and right of a gate along y (sa, sb, in nm)."""

    nrd: float
    nrs: float
    sa_nm: int
    sb_nm: int
    # Whether its nrd or its nrs, as the netlist writes them, differs from
    # what the wide-contact reading alone gives, the distance to the
    # nearest cut over the width: where its result rests on Ledare's
    # estimate of the spreading (`_strips`).
    estimated: bool = False
    # The squares that the estimate adds to a terminal beyond that reading,
    # the larger of its drain's and its source's; 0 where it isn't
    # estimated.
    beyond: float = 0.0


def _stretch(
    g: float,
    left: tuple[float, float] | None,
    right: tuple[float, float] | None,
    depth: float,
) -> float:
    """The mean potential, times its length g, of a stretch of the width
    that no cut covers, which carries its current along the width through
    the piece's depth D to the covered width on each side that has some,
    `left` and `right`, each its potential f and the distance x to it
    through diffusion that no cut covers (0 where it adjoins the stretch):
    exactly, of a stretch fed from both sides with x 0, g (f_l + f_r) / 2
    + g^3 / (12 D); fed from one, g f + x g^2 / D + g^3 / (3 D), which the
    first tends to as its other side's x grows."""
    if left is None or right is None:
        one = right if left is None else left
        if one is None:
            raise ValueError("a stretch with no covered width on either side")
        f, x = one
        return g * f + x * g**2 / depth + g**3 / (3 * depth)
    (f_left, x_left), (f_right, x_right) = left, right
    # The potential along the stretch, a + b u - u^2 / (2 D) from its left
    # end, whose current b D on the left and g - b D on the right raises
    # each side's end over its potential by the current times x / D.
    b = (f_right - f_left + x_right * g / depth + g**2 / (2 * depth)) / (
        g + x_left + x_right
    )
    return g * (f_left + x_left * b) + b * g**2 / 2 - g**3 / (6 * depth)


def _strips(
    cuts: Sequence[tuple[float, int, int]], b0: int, b1: int, depth: float
) -> float:
    """The squares, times the width W = b1 - b0 squared, of a piece of
    diffusion contacted by `cuts`, each its distance from the gate's edge
    and its span along the width (d, start, end), `depth` nm deep (D),
    within the width or beyond its ends: the width cut at every cut's
    ends, each strip that a cut covers conducting to the nearest cut that
    covers it, w * d, and each stretch that none covers carrying its
    current along the width to the covered width on each side of it,
    within the width or beyond it (`_stretch`). A side's potential f is
    that of its covered width, each strip's d weighted by exp(-x / D) over
    its distance x from the stretch, so that a strip weighs as little as it
    is narrow, and where every cut on a side stands at one distance, f is
    it. Beyond the width the diffusion carries no channel's current, only
    a stretch's to the cuts there, each at its distance's potential or the
    stretch's other side's, where that is lower, so that none drives
    current through the stretch into the cuts across it; within a side's
    potential it weighs as a cut within the width does. So the sum moves
    continuously as any
    cut moves, along the width or the channel's length, across the width's
    ends and beyond them: a strip's distance is the least of continuous
    ones, a strip's weight shrinks with its width, a stretch shrinks to
    nothing where it closes, and a side's potential and its distance move
    continuously, the side's covered width never vanishing as it would if
    a cut past the width's end were dropped; a stretch fed from one side
    alone is the limit of one whose other side's cuts move away."""
    edges = sorted({b0, b1, *(s for _, s, _ in cuts), *(e for _, _, e in cuts)})
    pieces: list[tuple[int, int, float | None]] = []
    for start, end in zip(edges, edges[1:]):
        nearest = [d for d, s, e in cuts if s <= start and e >= end]
        pieces.append((start, end, min(nearest) if nearest else None))
    covered = [(s, e, d) for s, e, d in pieces if d is not None]

    def fed(at: int, below: bool, cap: float = math.inf) -> tuple[float, float] | None:
        """The potential of the covered width below `at`, or above it, each
        strip past the width's ends at most `cap`, and the distance to it."""
        spans = [
            (at - e, at - s, d if s >= b0 else min(d, cap))
            if below
            else (s - at, e - at, d if e <= b1 else min(d, cap))
            for s, e, d in covered
            if (e <= at if below else s >= at)
        ]
        if not spans:
            return None
        # Weighed from the nearest, so that no weight underflows.
        x = min(near for near, _, _ in spans)
        weights = [
            (math.exp(-(near - x) / depth) - math.exp(-(far - x) / depth), d)
            for near, far, d in spans
        ]
        return sum(w * d for w, d in weights) / sum(w for w, _ in weights), x

    total = 0.0
    for start, end, d in pieces:
        if end <= b0 or start >= b1:
            continue
        if d is not None:
            total += (end - start) * d
            continue
        # A cut past the width's ends carries none of the channel's current:
        # it takes the stretch's, at its distance's potential or the other
        # side's, where that is lower, and drives none through it.
        left, right = fed(start, True), fed(end, False)
        total += _stretch(
            end - start,
            fed(start, True, right[0]) if right else left,
            fed(end, False, left[0]) if left else right,
            depth,
        )
    return total


def _diffusions(
    shapes: Mapping[str, Sequence[gdstk.Polygon]],
    points: Sequence[tuple[str, int, int]],
) -> dict[str, _Diffusion]:
    """Each transistor's diffusion for its model (`_Diffusion`), by its name
    in `points`, which gives a point of its channel, its lower left corner.
    A channel is a piece of poly over diffusion, and a source or a drain a
    piece of diffusion that no poly covers, however the shapes are cut into
    polygons; the channel's length runs along the sides that diffusion is
    beside, and a channel that is no rectangle, or has diffusion beside
    sides of both directions, of a gate that bends or rings, has none of
    these; the source is the low side, left or bottom, as Magic writes a
    transistor's terminals, and the drain the high side.

    On each side of the channel, its squares are Ledare's estimate in
    BSIM4's two forms (ngspice's b4geo.c), of the piece of diffusion
    beside it and its contact cuts, within the channel's width W or past
    its ends (`_strips`): each strip of the width that a cut covers
    conducting over its distance d, from the gate's edge to the cut's
    nearest edge, to the nearest cut that covers it, a wide contact's
    d / W, and each stretch that none covers carrying its current along
    the width to the covered width beside it, within the width or past
    its end, a point contact's spreading, through the piece's depth D from
    the gate, to its far end or half way to the next gate on it. Where
    another gate beside the piece comes first, as in a series
    stack, half the distance to it, over the width; with neither, none
    (decisions/verification.md, "A transistor's nrs and nrd are ...").

    Its sa and sb are how far the active area, its diffusion and the taps
    butted to it, runs from its gate's edge on each side, as wide as the
    channel, through the gates and the diffusion beside it: BSIM4's SA and
    SB, as `fingers.Finger.sa` and `sb` measure a drawn finger's run of
    diffusion, here with the taps butted to it (decisions/verification.md,
    "Each finger's sa and sb are ...")."""
    diffusion = gdstk.boolean(shapes["diff"], [], "or")
    active = gdstk.boolean([*shapes["diff"], *shapes.get("tap", [])], [], "or")
    channels = gdstk.boolean(diffusion, shapes["poly"], "and")
    regions = gdstk.boolean(diffusion, shapes["poly"], "not")
    cuts = [_box(c) for c in shapes["contact"]]
    channel_boxes = [_box(c) for c in channels]
    reach = max((max(b[2] - b[0], b[3] - b[1]) for b in map(_box, active)), default=0)

    def on(region: gdstk.Polygon) -> tuple[list[_Box], list[int]]:
        """The contact cuts on `region` and the channels beside it."""
        x0, y0, x1, y1 = _box(region)
        contacts = [
            c
            for c in cuts
            if x0 <= (c[0] + c[2]) / 2 <= x1
            and y0 <= (c[1] + c[3]) / 2 <= y1
            and region.contain(((c[0] + c[2]) / 2, (c[1] + c[3]) / 2))
        ]
        beside = [
            k
            for k, b in enumerate(channel_boxes)
            if _meets(region, (b[0] - 1, b[1] - 1, b[2] + 1, b[3] + 1))
        ]
        return contacts, beside

    found = [on(region) for region in regions]
    out: dict[str, _Diffusion] = {}
    for name, x, y in points:
        index = next(
            (k for k, c in enumerate(channels) if c.contain((x + 0.5, y + 0.5))),
            None,
        )
        if index is None:
            raise eda.ToolError(f"transistor {name} at ({x}, {y}) is in no channel")
        x0, y0, x1, y1 = channel_boxes[index]
        strips = {
            "left": (x0 - 1, y0, x0, y1),
            "right": (x1, y0, x1 + 1, y1),
            "bottom": (x0, y0 - 1, x1, y0),
            "top": (x0, y1, x1, y1 + 1),
        }
        beside = {
            side: [k for k, r in enumerate(regions) if _meets(r, strip)]
            for side, strip in strips.items()
        }
        upright = bool(beside["left"] or beside["right"])
        if (upright and (beside["bottom"] or beside["top"])) or channels[
            index
        ].area() < (x1 - x0) * (y1 - y0) - 1:
            # A gate that bends or rings has no one length and width.
            out[name] = _Diffusion(0.0, 0.0, 0, 0)
            continue
        # Along the channel's length (a) and its width (b).
        a0, a1, b0, b1 = (x0, x1, y0, y1) if upright else (y0, y1, x0, x1)
        low, high = ("left", "right") if upright else ("bottom", "top")
        width = b1 - b0

        def span(box: _Box) -> _Box:
            return (
                (box[0], box[2], box[1], box[3])
                if upright
                else (box[1], box[3], box[0], box[2])
            )

        def band(start: float, end: float) -> gdstk.Polygon:
            """The rectangle from `start` to `end` along the channel's
            length, across its width."""
            if upright:
                return gdstk.rectangle((start, b0), (end, b1))
            return gdstk.rectangle((b0, start), (b1, end))

        def depth(side: str) -> int:
            """How far the pieces of diffusion on `side` run from the
            gate's edge, within the channel's width."""
            near, far = (a0 - reach, a0) if side == low else (a1, a1 + reach)
            pieces = gdstk.boolean(
                [regions[k] for k in beside[side]], band(near, far), "and"
            )
            ends = [span(_box(p)) for p in pieces if p.area() > 1]
            if side == low:
                return a0 - min((e[0] for e in ends), default=a0)
            return max((e[1] for e in ends), default=a1) - a1

        def squares(side: str) -> tuple[float, float]:
            """The side's squares, and what the wide-contact reading alone
            gives: the distance to the nearest cut over the width."""
            contacts = [span(c) for k in beside[side] for c in found[k][0]]
            gates = [
                span(channel_boxes[g])
                for k in beside[side]
                for g in found[k][1]
                if g != index
            ]
            # Cuts past the width's ends feed the stretches at those ends
            # (`_strips`); only the gates within the width bound the piece.
            gates = [g for g in gates if g[2] < b1 and g[3] > b0]
            if side == low:
                spaced = [(a0 - c[1], c) for c in contacts if c[1] <= a0]
                gate = min((a0 - g[1] for g in gates if g[1] <= a0), default=None)
            else:
                spaced = [(c[0] - a1, c) for c in contacts if c[0] >= a1]
                gate = min((g[0] - a1 for g in gates if g[0] >= a1), default=None)
            if gate is not None:
                spaced = [(d, c) for d, c in spaced if d <= gate]
            half = 0.0 if gate is None else gate / 2 / width
            if not spaced:
                return half, half
            deep = gate / 2 if gate is not None else depth(side)
            cuts = [(float(d), c[2], c[3]) for d, c in spaced]
            inside = [d for d, c in spaced if c[2] < b1 and c[3] > b0]
            wide = min(inside) / width if inside else half
            return _strips(cuts, b0, b1, deep) / width**2, wide

        def lengths() -> tuple[int, int]:
            """How far the active area as wide as the channel runs from
            its gate's edge on its low side and on its high side."""
            pieces = gdstk.boolean(active, band(a0 - reach, a1 + reach), "and")
            middle = ((x0 + x1) / 2, (y0 + y1) / 2)
            piece = next(p for p in pieces if p.contain(middle))
            start, end = span(_box(piece))[:2]
            missing = gdstk.boolean(band(start, end), piece, "not")
            for gap in (span(_box(m))[:2] for m in missing if m.area() > 1):
                if gap[1] <= a0:
                    start = max(start, gap[1])
                elif gap[0] >= a1:
                    end = min(end, gap[0])
            return a0 - start, end - a1

        sa, sb = lengths()
        (nrd, wide_nrd), (nrs, wide_nrs) = squares(high), squares(low)
        estimated = any(
            f"{written:.6g}" != f"{wide:.6g}"
            for written, wide in ((nrd, wide_nrd), (nrs, wide_nrs))
        )
        beyond = max(nrd - wide_nrd, nrs - wide_nrs) if estimated else 0.0
        out[name] = _Diffusion(nrd, nrs, sa, sb, estimated, beyond)
    return out


def _plate_points(
    spice: Spice, ext: str, res_ext: str, um_per_unit: float, pdk: Pdk
) -> dict[str, tuple[int, int]]:
    """The MIM capacitors of `spice`, the netlist that Magic extracted with
    resistance, parsed, before its nets are named, each by its name with a
    point of its top plate, its lower left corner, in nm. Magic gives each
    device that corner, in its units (`um_per_unit`), which stands for the
    device in both of the cell's files: the .res.ext file's `device` line
    gives with it the nodes of the nets' networks that its terminals are
    on, and the .ext file's the width and the length that Magic read, which
    the netlist's card writes. A card of the netlist is the device of its
    cell on its nodes and of its width and length; devices that share all
    of these write cards that differ in nothing but their names, and are
    paired in the order of their names and points. A card that no device
    is is left out."""
    geometry = {
        name: c.spice
        for c in pdk.descriptor.capacitor_classes
        for name in (c.cell, c.extracted_cell)
        if name
    }
    unit = pdk.descriptor.simulation.length_unit_m

    def devices(text: str) -> Iterator[tuple[list[str], str, tuple[int, int]]]:
        """Each capacitor's `device` line of `text`: its words, its cell and
        its corner, in nm."""
        for line in text.splitlines():
            words = line.split()
            if len(words) < 7 or words[0] != "device" or words[2] not in geometry:
                continue
            nm = (
                round(float(words[3]) * um_per_unit * 1000),
                round(float(words[4]) * um_per_unit * 1000),
            )
            yield words, words[2], nm

    read: dict[tuple[str, tuple[int, int]], tuple[int, int]] = {}
    for words, cell, corner in devices(ext):
        given = {k: v for k, _, v in (w.partition("=") for w in words) if v}
        if "w" in given and "l" in given:
            read[(cell, corner)] = (
                round(float(given["w"]) * um_per_unit * 1000),
                round(float(given["l"]) * um_per_unit * 1000),
            )
    by_device: dict[tuple[object, ...], list[tuple[int, int]]] = defaultdict(list)
    for words, cell, corner in devices(res_ext):
        # The substrate, then the terminals, each in quotes.
        terminals = [
            node.rstrip("#") for node in re.findall(r'"([^"]*)"', " ".join(words))
        ]
        size = read.get((cell, corner))
        if size is not None:
            by_device[(cell, tuple(terminals[1:]), size)].append(corner)
    by_card: dict[tuple[object, ...], list[str]] = defaultdict(list)
    for card in spice.cards:
        if card.cell not in geometry:
            continue
        given = card.parameters
        try:
            size = tuple(
                round(external_spice.number(given[name]) * unit * 1e9)
                for name in (geometry[card.cell].width, geometry[card.cell].length)
            )
        except (KeyError, external_spice.SpiceError):
            continue
        nodes = tuple(n.rstrip("#") for n in card.nodes)
        by_card[(card.cell, nodes, size)].append(card.name)
    found: dict[str, tuple[int, int]] = {}
    for key, names_ in by_card.items():
        for name, corner in zip(sorted(names_), sorted(by_device.get(key, []))):
            found[name] = corner
    return found


def _check_plates(
    spice: Spice,
    points: Mapping[str, tuple[int, int]],
    turned: list[turned_lib.Box] | tuple[turned_lib.Box, ...],
    pdk: Pdk,
) -> None:
    """Refuses, where a capacitor's plate stands turned (`turned`), a MIM
    capacitor of `spice` that `_plate_points` found no plate of, as which
    of them stands turned can't then be told."""
    if not turned:
        return
    cells = {
        name
        for c in pdk.descriptor.capacitor_classes
        for name in (c.cell, c.extracted_cell)
        if name
    }
    lost = sorted(
        c.name for c in spice.cards if c.cell in cells and c.name not in points
    )
    if lost:
        raise eda.ToolError(
            f"the extraction can't tell the top plates of MIM capacitors "
            f"{', '.join(lost)}, so not which of them stands turned a quarter: "
            "Magic's .ext and .res.ext files give no device on their nodes of "
            "their width and length"
        )


def _with_diffusions(
    spice: Spice, diffusions: Mapping[str, _Diffusion], pdk: Pdk
) -> Spice:
    """`spice`, parsed, with each transistor of `diffusions` given its nrd, nrs, sa
    and sb, the last two in the netlists' unit of length
    (`Simulation.length_unit_m`), as its w and l: ngspice runs a card of
    BSIM4 4.5, as SKY130's are and most of GF180MCU's, by its bsim4v5,
    which scales sa and sb by the models' `.option scale` as it does w and
    l (b4v5par.c); its 4.6 and later don't, which GF180MCU's few cards of
    4.6, at a scale of 1, read alike."""
    metres = 1e-9 / pdk.descriptor.simulation.length_unit_m

    def given(card: Card) -> Card:
        d = diffusions[card.name]
        return replace(
            card,
            words=(
                *card.words,
                f"nrd={d.nrd:.6g}",
                f"nrs={d.nrs:.6g}",
                f"sa={d.sa_nm * metres:.6g}",
                f"sb={d.sb_nm * metres:.6g}",
            ),
        )

    return replace(
        spice,
        body=tuple(
            given(item) if isinstance(item, Card) and item.name in diffusions else item
            for item in spice.body
        ),
    )


def extract_parasitics(
    magic: Path,
    pdk: Pdk,
    gds: Path,
    workdir: Path,
    schematic: circuit_pb2.Package | None = None,
    dummies: Mapping[str, Sequence[circuit_pb2.Device]] | None = None,
    turned: list[turned_lib.Box] | tuple[turned_lib.Box, ...] = (),
) -> Path:
    """Extracts the top cell of `gds` with its parasitic capacitances, for
    simulation. Returns the netlist: one subcircuit, named after the cell,
    after a comment that records the GDS's hash
    (see `extracted_marks.extracted_from`).

    A layout with subcells is extracted flat, so that the capacitance and
    resistance of wires is the same wherever in the hierarchy they are.

    Capacitances include coupling between nets. Every net with wire
    resistance becomes a network of resistors, whose nodes are named after
    the net (e.g. `outp.n3`), with the net's capacitance to substrate spread
    over them; if the network replaces the net's node, its coupling
    capacitances are on the network's largest node. The heads of resistors
    whose models have their resistance (`heads_in_model`) are one node with
    no resistance. (Magic is patched for these; see tools/magic.)
    Devices get their source and drain geometry (ad, as, pd, ps), and
    transistors their diffusion's squares (nrd, nrs) and their active
    area's length from the gate on each side (sa, sb), which BSIM4's stress
    model reads, from the flat GDS (`_diffusions`).

    Nets have the names of the layout's labels (see `gds.py`), which
    are the schematic's, with the path of their instances inside blocks
    (`XX1.mid`; see `names.inside`). They are extracted with only the pins
    labelled, as Magic builds a net's resistor network around its labels, and
    then renamed (`_named_nets`): a second extraction, without resistance, of
    a copy with every label names the nets. With the `schematic` the layout
    is of, the netlist must name its nets as it does (`names.check`), its
    devices being the schematic's and the `dummies` that its cells report (by
    module, see `dummies.by_module`).

    Magic reads a MIM capacitor's width along x, so a capacitor that
    stands turned a quarter in the top cell's frame, as its own cell and
    the placements above it turn it (`turned`, its units' top plates there,
    as `turned.standing` gives them), has its width and length swapped back
    to the schematic's (`turned.intended`): each extracted capacitor found
    by its plate, the device of its nodes and of the width and length that
    Magic read at that plate (`_plate_points`), so that of two on the same
    nets the one that stands turned is swapped, as a model may read the two
    apart, as sky130A's MIM model's series resistance does; where one
    stands turned, a capacitor of no plate is a ToolError.

    If the nets can't be named, the netlist has Magic's names and says why
    (`extracted_marks.naming_error`), rather than this failing: a layout that
    doesn't pass LVS rarely has the schematic's nets, and its post-layout
    test reports LVS first.

    Every finger is a transistor of its own in the netlist, and a comment
    line after the GDS's hash says where a point of each one's channel is
    (`extracted_marks.device_points`), from Magic's .res.ext file, so that a
    gradient across the layout can shift each finger by its place (see
    ledare/layout/places.py); and one how many of its transistors have
    an nrd or an nrs that rests on Ledare's estimate of the spreading,
    where the wide-contact reading alone would give another
    (`extracted_marks.estimated_squares`).
    """
    gds_hash = eda.gds_sha256(gds)
    netlist = workdir / "extracted.spice"
    heads = "".join(
        f"extresist modelheads {eda.tcl_string(c.cell)}\n"
        for c in pdk.descriptor.resistor_classes
        if c.heads_in_model
    )
    script = (
        eda.load_top_cell(_flat(gds, workdir, nets=False, fill=_fill_layers(pdk)))
        + f"""
extract do capacitance
extract do coupling
extract do resistance
# By default, Magic leaves out nets whose resistance it estimates at under
# 10 ohms, or whose RC delay at under 1 ps. But resistance also matters at DC,
# e.g. in the sources of a current mirror, and the estimate leaves out
# contacts and vias: a GF180MCU transistor's drain wiring estimated under 10
# ohms has 15.
extresist threshold 0
extresist mindelay 0
# Keep every alternate path. Magic 8.3.703 defaults to approximate pruning
# at 1%; the upgrade uses its exact star-mesh reduction alone.
extresist prune 0
# Magic drops resistors below `minres` (default 1 ohm) where it can, and in
# doing so can merge a port's node into another, which then has the other's
# name, leaving the port unconnected. 1 milliohm keeps them.
extresist minres 1
# The resistors whose models have their heads' resistance, contacts and all,
# which their nets' networks then leave out (Magic is patched for this).
{heads}extract all
ext2spice extresist on
ext2spice format ngspice
# Physical units: Magic would otherwise write GF180MCU sizes in its internal
# units with a global ".option scale", which rescales every other device.
ext2spice scale off
ext2spice subcircuit top on
ext2spice cthresh 0
ext2spice -o {eda.tcl_string(str(netlist))}
# Micrometres per unit of Magic's coordinates, as in the .res.ext file.
puts "{eda.MARK} SCALE [cif scale out]"
"""
    )
    lines = eda.run_magic(magic, pdk, script, workdir, parasitics=True)
    cell = eda.loaded_cell(lines, gds)
    if not netlist.exists():
        raise eda.ToolError(f"magic did not extract {gds}; see {workdir / 'magic.log'}")
    scale = next((float(s[6:]) for s in lines if s.startswith("SCALE ")), None)
    res_ext = workdir / f"{cell}.res.ext"
    if scale is None or not res_ext.exists():
        raise eda.ToolError(f"magic did not extract {gds}; see {workdir / 'magic.log'}")
    # Magic's text, parsed by the grammar of external SPICE before anything
    # reads it, with the names that Magic makes up for nets without a label,
    # which `_named_nets` renames.
    try:
        spice = external_spice.parse(
            cell,
            netlist.read_text(),
            external_spice.vocabulary(pdk.descriptor),
            generated=True,
        )
    except external_spice.SpiceError as error:
        raise eda.ToolError(
            f"magic's netlist of {gds} is outside the grammar of external SPICE: "
            f"{error}"
        ) from None
    found = _points(spice, res_ext.read_text(), scale)
    plates = _plate_points(
        spice, (workdir / f"{cell}.ext").read_text(), res_ext.read_text(), scale, pdk
    )
    _check_plates(spice, plates, turned, pdk)
    points = "".join(
        f"{extracted_marks.DEVICE}{name} at {x} {y}\n" for name, x, y in found
    )
    named = workdir / "names"
    eda.loaded_cell(
        eda.run_magic(
            magic,
            pdk,
            eda.load_top_cell(
                _flat(
                    gds,
                    named,
                    nets=True,
                    pin_layers=_pin_layers(pdk),
                    fill=_fill_layers(pdk),
                )
            )
            + "extract all\n",
            named,
            parasitics=True,
        ),
        gds,
    )
    named_ext = named / f"{cell}.ext"
    if not named_ext.exists():
        raise eda.ToolError(f"magic did not extract {gds}; see {named / 'magic.log'}")
    spice = eda.extracted_in_netlist_units(spice, pdk)
    # The squares of the block's own fill, each a conductor that joins no
    # net, taken out exactly as the couplings that they add (floating.py);
    # but the substrate, which only capacitors touch where no pin is on it.
    ext = (workdir / f"{cell}.ext").read_text()
    spice, taken = floating.eliminate(spice, kept=_substrates(ext))
    problem = ""
    try:
        spice = _named_nets(
            spice,
            (workdir / f"{cell}.ext").read_text(),
            named_ext.read_text(),
        )
        if schematic is not None:
            names.check(spice, schematic, eda.extracted_cells(pdk), dummies)
    except names.NamesError as error:
        problem = "".join(
            f"{extracted_marks.UNNAMED}{line}\n" for line in str(error).splitlines()
        )
    spice = turned_lib.intended(spice, pdk.descriptor, plates, turned)
    shapes = _shapes(workdir / "flat.gds", _diffusion_layers(pdk))
    diffusions = _diffusions(shapes, found)
    spice = _with_diffusions(spice, diffusions, pdk)
    rsh = quantity.value_in(
        pdk.descriptor.simulation.diffusion_sheet_resistance, "ohm/sq"
    )
    estimated = (
        extracted_marks.estimated_squares_line(
            sum(d.estimated for d in diffusions.values()),
            len(diffusions),
            rsh * max(d.beyond for d in diffusions.values()),
        )
        if diffusions
        else ""
    )
    own = extracted_marks.own_fill_line(taken.nodes, *_stated_exclusions(gds, pdk))
    netlist.write_text(
        f"{extracted_marks.EXTRACTED_FROM}{gds_hash}\n{problem}{points}{estimated}"
        + own
        + spice.text()
    )
    unconnected = _unconnected_pins(spice)
    if unconnected:
        raise eda.ToolError(
            f"pins {', '.join(unconnected)} of {gds} are connected to nothing in "
            f"the extracted netlist {netlist}"
        )
    return netlist


def _unconnected_pins(spice: Spice) -> list[str]:
    """The pins of `spice`'s subcircuit, parsed, that no element uses."""
    used = {node for card in spice.cards for node in card.nodes}
    return [pin for pin in spice.pins if pin not in used]
