"""Extracts a layout with its parasitics, flat, with the net names of its
schematic (`extract_parasitics`), for post-layout simulation: the
extraction's program (extract.py), a sweep and tests run it. It flattens
the layout's GDS with gdstk before Magic extracts it, which LVS's program
needn't load (eda.py)."""

from __future__ import annotations

import datetime
import re
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from pathlib import Path

import gdstk

from ic.ledare.circuit import circuit_pb2
from ic.ledare.circuit import devices as circuit_devices
from ic.ledare.layout import eda, extracted_marks, names
from ic.ledare.pdk.pdk import Pdk

# The time written into the GDS files made here, rather than the time they
# are made: Magic writes a cell's time into its .ext file, which would then
# differ from one extraction to the next.
_GDS_TIMESTAMP = datetime.datetime(2000, 1, 1)


def _points(spice: str, res_ext: str, um_per_unit: float) -> list[tuple[str, int, int]]:
    """The transistors of `spice`, the netlist that Magic extracted with
    resistance, before its nets are named, with a point of each one's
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
    for line in spice.splitlines():
        words = [word.rstrip("#") for word in line.split() if "=" not in word]
        if (
            len(words) != 6
            or words[0][0].upper()
            not in circuit_devices.KINDS["mosfet"].extracted_prefixes
        ):
            continue
        name, d, g, s, b, model = words
        by_device[(model, g, b, frozenset((d, s)))].append(name)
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


def _flat(
    gds: Path,
    workdir: Path,
    nets: bool,
    pin_layers: Collection[tuple[int, int]] = (),
) -> Path:
    """A copy of `gds` in `workdir`, flattened into its top cell, with the
    top cell's pins and, if `nets`, the labels of all nets.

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
    flat.add(*labels)
    result = gdstk.Library(library.name, library.unit, library.precision)
    result.add(flat)
    workdir.mkdir(parents=True, exist_ok=True)
    path = workdir / "flat.gds"
    result.write_gds(str(path), timestamp=_GDS_TIMESTAMP)
    return path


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


def _named_nets(spice: str, ext: str, named_ext: str) -> str:
    """The netlist `spice`, extracted from the cell whose .ext file is `ext`,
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

    lines = spice.splitlines()
    used = {word for line in lines if not line.startswith("*") for word in line.split()}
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

    return (
        "\n".join(
            line
            if line.startswith("*")
            else " ".join(rename(word) for word in line.split())
            for line in lines
        )
        + "\n"
    )


# A rectangle in nm: x0, y0, x1, y1.
_Box = tuple[int, int, int, int]


def _square_layers(pdk: Pdk) -> dict[tuple[int, int], str]:
    """The GDS layers that a transistor's sources and drains are read from,
    by their names in `_shapes`: "diff", "poly" and "contact", the cut that
    contacts diffusion."""
    cut = next(c.name for c in pdk.descriptor.layout.cuts if "diff" in c.below)
    return {
        (layer.gds.layer, layer.gds.datatype): "contact" if name == cut else name
        for layer in pdk.descriptor.layout.layers
        for name in ("diff", "poly", cut)
        if layer.name == name
    }


def _shapes(
    gds: Path, layers: Mapping[tuple[int, int], str]
) -> dict[str, list[gdstk.Polygon]]:
    """The shapes, in nm, of the flat layout `gds` on `layers`, by their
    names there."""
    library = gdstk.read_gds(str(gds))
    (top,) = library.top_level()
    assert isinstance(top, gdstk.Cell)
    nm = library.unit / 1e-9
    found: dict[str, list[gdstk.Polygon]] = {name: [] for name in layers.values()}
    paths = [p for path in top.paths for p in path.to_polygons()]
    for polygon in [*top.polygons, *paths]:
        name = layers.get((polygon.layer, polygon.datatype))
        if name is not None:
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


def _source_drain_squares(
    shapes: Mapping[str, Sequence[gdstk.Polygon]],
    points: Sequence[tuple[str, int, int]],
) -> dict[str, tuple[float, float]]:
    """Each transistor's squares of drain and source diffusion (nrd, nrs),
    by its name in `points`, which gives a point of its channel, its lower
    left corner. A channel is a piece of poly over diffusion, and a source
    or a drain a piece of diffusion that no poly covers, however the
    shapes are cut into polygons: on each side of the channel, of the piece
    of diffusion beside it, the distance from the gate's edge to the
    nearest edge of the nearest contact cut on it within the channel's
    width, or, where another gate beside the piece comes first, as in a
    series stack, half the distance to it, over the channel's width; with
    neither, none. The channel's length runs along the sides that
    diffusion is beside, and a channel that is no rectangle, or has
    diffusion beside sides of both directions, of a gate that bends or
    rings, has none; the source is the low side, left or bottom, as
    Magic writes a transistor's terminals, and the drain the high side
    (decisions/verification.md, "A transistor's nrs and nrd are its
    diffusion's squares from its gate to its contacts, ...")."""
    diffusion = gdstk.boolean(shapes["diff"], [], "or")
    channels = gdstk.boolean(diffusion, shapes["poly"], "and")
    regions = gdstk.boolean(diffusion, shapes["poly"], "not")
    cuts = [_box(c) for c in shapes["contact"]]
    channel_boxes = [_box(c) for c in channels]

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
    squares: dict[str, tuple[float, float]] = {}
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
            squares[name] = (0.0, 0.0)
            continue
        # Along the channel's length (a) and its width (b).
        a0, a1, b0, b1 = (x0, x1, y0, y1) if upright else (y0, y1, x0, x1)
        low, high = ("left", "right") if upright else ("bottom", "top")

        def span(box: _Box) -> _Box:
            return (
                (box[0], box[2], box[1], box[3])
                if upright
                else (box[1], box[3], box[0], box[2])
            )

        def reach(side: str) -> float:
            contacts = [span(c) for k in beside[side] for c in found[k][0]]
            gates = [
                span(channel_boxes[g])
                for k in beside[side]
                for g in found[k][1]
                if g != index
            ]
            contacts, gates = (
                [c for c in boxes if c[2] < b1 and c[3] > b0]
                for boxes in (contacts, gates)
            )
            if side == low:
                cut = max((c[1] for c in contacts if c[1] <= a0), default=None)
                gate = max((g[1] for g in gates if g[1] <= a0), default=None)
                edge = a0
            else:
                cut = min((c[0] for c in contacts if c[0] >= a1), default=None)
                gate = min((g[0] for g in gates if g[0] >= a1), default=None)
                edge = a1
            if cut is not None and (
                gate is None or abs(cut - edge) <= abs(gate - edge)
            ):
                return abs(cut - edge)
            if gate is not None:
                return abs(gate - edge) / 2
            return 0.0

        width = b1 - b0
        squares[name] = (reach(high) / width, reach(low) / width)
    return squares


def _with_squares(spice: str, squares: Mapping[str, tuple[float, float]]) -> str:
    """`spice` with each transistor of `squares` given its nrd and nrs."""
    lines = []
    for line in spice.splitlines():
        words = line.split()
        if words and words[0] in squares:
            nrd, nrs = squares[words[0]]
            line += f" nrd={nrd:.6g} nrs={nrs:.6g}"
        lines.append(line)
    return "\n".join(lines) + "\n"


def extract_parasitics(
    magic: Path,
    pdk: Pdk,
    gds: Path,
    workdir: Path,
    schematic: circuit_pb2.Package | None = None,
    dummies: Mapping[str, Sequence[circuit_pb2.Device]] | None = None,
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
    Devices get their source and drain geometry (ad, as, pd, ps).

    Nets have the names of the layout's labels (see `gds.py`), which
    are the schematic's, with the path of their instances inside blocks
    (`XX1.mid`; see `names.inside`). They are extracted with only the pins
    labelled, as Magic builds a net's resistor network around its labels, and
    then renamed (`_named_nets`): a second extraction, without resistance, of
    a copy with every label names the nets. With the `schematic` the layout
    is of, the netlist must name its nets as it does (`names.check`), its
    devices being the schematic's and the `dummies` that its cells report (by
    module, see `dummies.by_module`).

    If the nets can't be named, the netlist has Magic's names and says why
    (`extracted_marks.naming_error`), rather than this failing: a layout that
    doesn't pass LVS rarely has the schematic's nets, and its post-layout
    test reports LVS first.

    Every finger is a transistor of its own in the netlist, and a comment
    line after the GDS's hash says where a point of each one's channel is
    (`extracted_marks.device_points`), from Magic's .res.ext file, so that a
    gradient across the layout can shift each finger by its place (see
    ic/ledare/layout/places.py).
    """
    gds_hash = eda.gds_sha256(gds)
    netlist = workdir / "extracted.spice"
    heads = "".join(
        f"extresist modelheads {eda.tcl_string(c.cell)}\n"
        for c in pdk.descriptor.resistor_classes
        if c.heads_in_model
    )
    script = (
        eda.load_top_cell(_flat(gds, workdir, nets=False))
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
    found = _points(netlist.read_text(), res_ext.read_text(), scale)
    points = "".join(
        f"{extracted_marks.DEVICE}{name} at {x} {y}\n" for name, x, y in found
    )
    named = workdir / "names"
    eda.loaded_cell(
        eda.run_magic(
            magic,
            pdk,
            eda.load_top_cell(_flat(gds, named, nets=True, pin_layers=_pin_layers(pdk)))
            + "extract all\n",
            named,
            parasitics=True,
        ),
        gds,
    )
    named_ext = named / f"{cell}.ext"
    if not named_ext.exists():
        raise eda.ToolError(f"magic did not extract {gds}; see {named / 'magic.log'}")
    spice = eda.in_netlist_units(netlist.read_text(), pdk)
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
    shapes = _shapes(workdir / "flat.gds", _square_layers(pdk))
    spice = _with_squares(spice, _source_drain_squares(shapes, found))
    netlist.write_text(
        f"{extracted_marks.EXTRACTED_FROM}{gds_hash}\n{problem}{points}" + spice
    )
    unconnected = _unconnected_pins(netlist.read_text())
    if unconnected:
        raise eda.ToolError(
            f"pins {', '.join(unconnected)} of {gds} are connected to nothing in "
            f"the extracted netlist {netlist}"
        )
    return netlist


def _unconnected_pins(spice: str) -> list[str]:
    """The pins of the subcircuits in `spice` that no element uses."""
    unconnected: list[str] = []
    pins: list[str] = []
    used: set[str] = set()
    header = False
    for line in spice.splitlines():
        words = line.split()
        if not words or words[0].startswith("*"):
            continue
        keyword = words[0].lower()
        if keyword == ".subckt":
            pins, used, header = [w for w in words[2:] if "=" not in w], set(), True
            continue
        if keyword.startswith("+") and header:
            pins += [w for w in words[1:] if "=" not in w]
            continue
        header = False
        if keyword == ".ends":
            unconnected += [pin for pin in pins if pin not in used]
            pins = []
        else:
            used.update(words[1:])
    return unconnected
