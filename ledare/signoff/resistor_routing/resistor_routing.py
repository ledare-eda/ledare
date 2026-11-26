"""The routing over resistors' check of a finished cell: another net's
conductor over or under a resistor's body, of the classes whose every
resistor the PDK asks it of, matched or not, in the sign-off report's
findings (G4 of docs/proposals/done/pdk_rules.md).

SKY130's rcx.rst says that "Routing and placement of devices over or under
Precision resistors (xhrpoly_X_X) should be avoided", as their coupling "is
not included in layout RCX", a guideline that no deck checks; its periphery
rules' rpm.1b to rpm.1f name res_high_po's five widths so. The check reads
the cell flat, its children's shapes with its own, each resistor's strips
as signoff/passive_units.py recognises them, as the matching test does, a
strip's
body between its heads, of every resistor of a class that the PDK's answer
names (`limits.classes`):

- a conductor over or under a body is a shape of a net on a layer that cuts
  join, its metals, a MIM capacitor's top plate, and diffusion, taps and
  poly, as GF180MCU's MP.10 names "metal, poly or salicided diffusion",
  which no channel's diffusion and no resistor's body is, having none;
- another net's is one on none of the resistor's terminals, a, b and its
  body, as the cell names them, a placed block's by the nets that its
  instance joins its ports to (`cell.Nets`);
- an item is a resistor, a placed block's by the path of its instances,
  "X1:R1", as every check names a device, its ends on two nets or shorted
  as a dummy's, whose body couples to what crosses it all the same, a
  finding where any of its
  strips' area lies over or under another net's conductor, with how much of
  its worst strip's area and on which layers and nets. The check holds a
  rule with no figure, as the well bias does: rcx.rst gives none, and any of
  a body's area under another net's wire is the routing that it asks to
  avoid, so the check accepts none, where the matching test's no unrelated
  conductors, of matched devices, accepts 1 % of their area.

The descriptor's answer says what it holds: the classes (`limits`); a
hazard that a deck answers is DRC's, and one that is unchecked the report
lists without a finding.

The check's geometry is the crate `resistor_routing`'s (resistor_routing.rs),
which this module calls through the sign-off report's extension,
`ledare.signoff._report`, with the held resistors' strips and the cell's
conductors, each net as the cell's `Nets` name it, which stay Python until
the Rust cell tree reads them (proposals/layout_in_rust.md, step 15c). The
items and nets cross as their text's "surrogatepass" bytes, which the crate
compares and orders as Python's code points, and gives back in its
findings' items and words, of which this module makes their messages."""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, Nets
from ledare.layout.tech import Tech
from ledare.pdk import signoff_pb2
from ledare.signoff import _report, items, passive_units, report_pb2
from ledare.signoff.cell_tree import rect

HAZARD = "routing_over_resistors"

# The conductors below the metals that carry a net where its shapes are
# drawn on them: diffusion, taps and poly.
UNDER_METALS = ("diff", "tap", "poly")


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    hazard: signoff_pb2.RoutingOverResistors,
) -> list[report_pb2.SignoffFinding]:
    """The routing over resistors' findings of finished `cell`, whose
    modules `package` has, on the PDK of `tech`: each resistor of a class
    that the answer names over or under whose strips another net's
    conductor lies, worst first; none where the PDK doesn't answer the
    hazard by its classes. Raises a passive_units.UnitError where the
    cell's strips aren't its resistors'."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    held = set(hazard.limits.classes)
    resistors = {
        (module.name, d.name): d.pdk_resistor
        for module in package.modules
        if module.HasField("netlist")
        for d in module.netlist.devices
        if d.WhichOneof("kind") == "pdk_resistor"
        and d.pdk_resistor.device_class in held
    }
    if not resistors:
        return []
    nets = Nets(cell, package)
    layers = (*UNDER_METALS, *tech.wires)
    conductors = [
        (shape.layer, shape.rect, nets.net(path, shape.net))
        for path, shape in cell.flat()
        if shape.layer in layers and shape.net
    ]
    strips: list[tuple[bytes, tuple[int, int, int, int], list[bytes]]] = []
    for unit in passive_units.units(cell, package, tech.rules):
        resistor = resistors.get((unit.module, unit.device))
        if unit.kind != "resistor" or resistor is None:
            continue
        own = {nets.net(unit.path, n) for n in (resistor.a, resistor.b, resistor.body)}
        item = items.device(unit.path.split("/") if unit.path else (), unit.device)
        strips.append((_text(item), rect(unit.body), [_text(n) for n in own]))
    found = _report.resistor_routing_findings(
        strips,
        [(layer, rect(r), _text(net)) for layer, r, net in conductors],
        list(layers),
    )
    return [
        report_pb2.SignoffFinding(
            hazard=HAZARD,
            item=_words(item),
            x_um=x_um,
            y_um=y_um,
            source=hazard.source,
            guideline=hazard.guideline,
            context=_words(context),
        )
        for item, x_um, y_um, context in found
    ]


def _text(name: str) -> bytes:
    return name.encode("utf-8", "surrogatepass")


def _words(text: bytes) -> str:
    return text.decode("utf-8", "surrogatepass")
