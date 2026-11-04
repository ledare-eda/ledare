"""Runs Magic extraction and netgen LVS, and reads KLayout rule names."""

from __future__ import annotations

import datetime
import hashlib
import os
import re
import subprocess
import xml.etree.ElementTree as ElementTree
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import extracted_marks, names
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk

# Lines the Tcl scripts below print for this module to parse.
_MARK = "LEDARE"

# The time written into the GDS files made here, rather than the time they
# are made: Magic writes a cell's time into its .ext file, which would then
# differ from one extraction to the next.
_GDS_TIMESTAMP = datetime.datetime(2000, 1, 1)


class ToolError(RuntimeError):
    """Magic, netgen or KLayout failed, or didn't print what was expected."""


def _environment(pdk: Pdk) -> dict[str, str]:
    environment = dict(os.environ)
    # The tools' wrappers (Magic's, netgen's and KLayout's) find their files
    # in the runfiles. Tests set RUNFILES_DIR, but `bazel run` doesn't pass it
    # on to subprocesses.
    files = runfiles.Create()
    if files is not None:
        environment.update(files.EnvVars())
    environment["PDK_ROOT"] = str(pdk_lib.root(pdk))
    # Magic reads a GDS cell's date in the local time zone and writes it into
    # the cell's .ext file, which would then differ from machine to machine.
    environment["TZ"] = "UTC"
    return environment


def gds_sha256(gds: Path) -> str:
    """The SHA-256 of the file `gds`, in hex, which ties an LVS report and an
    extracted netlist to the layout they are of."""
    return hashlib.sha256(gds.read_bytes()).hexdigest()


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
        if len(words) != 6 or words[0][0].upper() not in "XM":
            continue
        name, d, g, s, b, model = words
        by_device[(model, g, b, frozenset((d, s)))].append(name)
    found: list[tuple[str, int, int]] = []
    for key, devices in by_device.items():
        points = sorted(by_nodes.get(key, []))
        for name, (x, y) in zip(sorted(devices), points):
            found.append((name, x, y))
    return sorted(found)


def _tcl_string(value: str) -> str:
    """`value` as a Tcl word in braces, which Tcl takes literally."""
    if any(c in value for c in "{}\\\n"):
        raise ValueError(f"cannot quote {value!r} for Tcl")
    return "{" + value + "}"


def _magic(
    magic: Path, pdk: Pdk, script: str, workdir: Path
) -> subprocess.CompletedProcess[str]:
    """Runs a Tcl script in batch Magic, in `workdir`, which fails unless
    Magic exits successfully. Magic writes its full output to `magic.log` in
    `workdir`, what it prints and then its errors, which it prints apart."""
    workdir.mkdir(parents=True, exist_ok=True)
    (workdir / "script.tcl").write_text(script + "\nquit -noprompt\n")
    rcfile = pdk_lib.root(pdk) / pdk.descriptor.verification.magicrc
    command = [str(magic), "-dnull", "-noconsole", "-rcfile", str(rcfile), "script.tcl"]
    result = subprocess.run(
        command,
        cwd=workdir,
        env=_environment(pdk),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )
    (workdir / "magic.log").write_text(result.stdout + result.stderr)
    if result.returncode != 0:
        raise ToolError(f"magic failed; see {workdir / 'magic.log'}")
    return result


def _marked(printed: str) -> list[str]:
    """The lines of `printed` starting with "LEDARE ", without that
    prefix."""
    prefix = _MARK + " "
    return [
        line[len(prefix) :] for line in printed.splitlines() if line.startswith(prefix)
    ]


def run_magic(magic: Path, pdk: Pdk, script: str, workdir: Path) -> list[str]:
    """Runs a Tcl script in batch Magic, in `workdir`.

    Returns the lines the script printed starting with "LEDARE ", without that
    prefix. Magic writes its full output to `magic.log` in `workdir`.
    """
    return _marked(_magic(magic, pdk, script, workdir).stdout)


def _load_top_cell(gds: Path) -> str:
    """Tcl that reads `gds` and loads its single top cell as `cell`."""
    return f"""
gds read {_tcl_string(str(gds))}
set tops {{}}
foreach name [cellname list top] {{
    if {{$name != "(UNNAMED)"}} {{ lappend tops $name }}
}}
if {{[llength $tops] != 1}} {{
    puts "{_MARK} TOPS $tops"
    quit -noprompt
}}
set cell [lindex $tops 0]
load $cell
puts "{_MARK} CELL $cell"
"""


def _cell(lines: list[str], gds: Path) -> str:
    for line in lines:
        if line.startswith("TOPS "):
            raise ToolError(f"{gds} must have one top cell, not {line[5:]!r}")
        if line.startswith("CELL "):
            return line[5:]
    raise ToolError(f"magic did not read {gds}")


def _report_categories(
    categories: ElementTree.Element | None, path: str = ""
) -> dict[str, str]:
    """The descriptions of a KLayout report's categories, by path ("a.b")."""
    found: dict[str, str] = {}
    for category in [] if categories is None else categories.findall("category"):
        name = path + (category.findtext("name") or "")
        found[name] = " ".join((category.findtext("description") or name).split())
        found |= _report_categories(category.find("categories"), name + ".")
    return found


def read_klayout_categories(report: Path) -> list[str]:
    """Every rule that the deck of a KLayout DRC report checked, violated or
    not, by its category's name,
    sorted: KLayout makes a category for each."""
    root = ElementTree.parse(report).getroot()
    return sorted(_report_categories(root.find("categories")))


def extract(magic: Path, pdk: Pdk, gds: Path, workdir: Path) -> tuple[str, Path]:
    """Extracts the top cell of `gds` as a netlist for LVS.

    Returns the cell's name and the netlist.
    """
    netlist = workdir / "extracted.spice"
    script = (
        _load_top_cell(gds)
        + f"""
extract all
ext2spice lvs
ext2spice -o {_tcl_string(str(netlist))}
"""
    )
    cell = _cell(run_magic(magic, pdk, script, workdir), gds)
    if not netlist.exists():
        raise ToolError(f"magic did not extract {gds}; see {workdir / 'magic.log'}")
    return cell, netlist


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
        raise ToolError(f"{gds} must have one top cell, not {len(tops)}")
    (top,) = tops
    if not isinstance(top, gdstk.Cell):
        raise ToolError(f"{gds}: the top cell is not a cell")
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
    gds_hash = gds_sha256(gds)
    netlist = workdir / "extracted.spice"
    heads = "".join(
        f"extresist modelheads {_tcl_string(c.cell)}\n"
        for c in pdk.descriptor.resistor_classes
        if c.heads_in_model
    )
    script = (
        _load_top_cell(_flat(gds, workdir, nets=False))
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
ext2spice -o {_tcl_string(str(netlist))}
# Micrometres per unit of Magic's coordinates, as in the .res.ext file.
puts "{_MARK} SCALE [cif scale out]"
"""
    )
    lines = run_magic(magic, pdk, script, workdir)
    cell = _cell(lines, gds)
    if not netlist.exists():
        raise ToolError(f"magic did not extract {gds}; see {workdir / 'magic.log'}")
    scale = next((float(s[6:]) for s in lines if s.startswith("SCALE ")), None)
    res_ext = workdir / f"{cell}.res.ext"
    if scale is None or not res_ext.exists():
        raise ToolError(f"magic did not extract {gds}; see {workdir / 'magic.log'}")
    points = "".join(
        f"{extracted_marks.DEVICE}{name} at {x} {y}\n"
        for name, x, y in _points(netlist.read_text(), res_ext.read_text(), scale)
    )
    named = workdir / "names"
    _cell(
        run_magic(
            magic,
            pdk,
            _load_top_cell(_flat(gds, named, nets=True, pin_layers=_pin_layers(pdk)))
            + "extract all\n",
            named,
        ),
        gds,
    )
    named_ext = named / f"{cell}.ext"
    if not named_ext.exists():
        raise ToolError(f"magic did not extract {gds}; see {named / 'magic.log'}")
    spice = netlist.read_text()
    problem = ""
    try:
        spice = _named_nets(
            spice,
            (workdir / f"{cell}.ext").read_text(),
            named_ext.read_text(),
        )
        if schematic is not None:
            names.check(spice, schematic, extracted_cells(pdk), dummies)
    except names.NamesError as error:
        problem = "".join(
            f"{extracted_marks.UNNAMED}{line}\n" for line in str(error).splitlines()
        )
    netlist.write_text(
        f"{extracted_marks.EXTRACTED_FROM}{gds_hash}\n{problem}{points}" + spice
    )
    unconnected = _unconnected_pins(netlist.read_text())
    if unconnected:
        raise ToolError(
            f"pins {', '.join(unconnected)} of {gds} are connected to nothing in "
            f"the extracted netlist {netlist}"
        )
    return netlist


def extracted_cells(pdk: Pdk) -> dict[str, str]:
    """The cells that Magic extracts devices of `pdk` as, where they differ
    from the schematic's, and the schematic's (see `names.check`)."""
    return {
        capacitor.extracted_cell: capacitor.cell
        for capacitor in pdk.descriptor.capacitor_classes
        if capacitor.extracted_cell
    }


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


@dataclass
class Lvs:
    netlists_match: bool
    properties_match: bool
    result: str


def lvs(
    netgen: Path,
    pdk: Pdk,
    layout: tuple[Path, str],
    schematic: tuple[Path, str],
    workdir: Path,
) -> Lvs:
    """Compares subcircuit `layout` with subcircuit `schematic` in netgen.

    Each is a netlist file and the name of the subcircuit in it. netgen's
    report is `lvs.report` in `workdir`.
    """
    workdir.mkdir(parents=True, exist_ok=True)
    setup = pdk_lib.root(pdk) / pdk.descriptor.verification.netgen_setup
    report = workdir / "lvs.report"
    command = [
        str(netgen),
        "-batch",
        "lvs",
        f"{layout[0]} {layout[1]}",
        f"{schematic[0]} {schematic[1]}",
        str(setup),
        str(report),
    ]
    result = subprocess.run(
        command,
        cwd=workdir,
        env=_environment(pdk),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )
    (workdir / "netgen.log").write_text(result.stdout + result.stderr)
    # netgen exits with 0 even if the netlists differ, so only the report
    # tells.
    if result.returncode != 0 or not report.exists():
        raise ToolError(f"netgen failed; see {workdir / 'netgen.log'}")
    text = report.read_text()
    final = re.findall(r"^Final result: (.*)$", text, re.MULTILINE)
    if not final:
        raise ToolError(f"netgen gave no result; see {report}")
    return Lvs(
        netlists_match=final[-1].strip() == "Circuits match uniquely.",
        properties_match="Property errors were found" not in text,
        result=final[-1].strip(),
    )
