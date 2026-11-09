"""The routing over resistors' check of a finished cell: another net's
conductor over or under a resistor's body, of the classes whose every
resistor the PDK asks it of, matched or not, in the sign-off report's
findings (G4 of ic/ledare/docs/proposals/done/pdk_rules.md).

SKY130's rcx.rst says that "Routing and placement of devices over or under
Precision resistors (xhrpoly_X_X) should be avoided", as their coupling "is
not included in layout RCX", a guideline that no deck checks; its periphery
rules' rpm.1b to rpm.1f name res_high_po's five widths so. The check reads
the cell flat, its children's shapes with its own, each resistor's strips
as passive_units.py recognises them, as the matching test does, a strip's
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
lists without a finding."""

from __future__ import annotations

from collections import defaultdict

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import passive_units
from ic.ledare.layout.cell import Cell, Nets
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.signoff import items, report_pb2
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import signoff_pb2

HAZARD = "routing_over_resistors"

# The conductors below the metals that carry a net where its shapes are
# drawn on them: diffusion, taps and poly.
UNDER_METALS = ("diff", "tap", "poly")

# The conductors that lie under a strip, in the field beside it.
_BELOW = ("diff", "tap")


def _share(value: float) -> str:
    """A percentage in words, to three significant digits at most."""
    return f"{value:.3g} %"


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
    worst: dict[str, tuple[float, str, Rect]] = {}
    for unit in passive_units.units(cell, package, tech.rules):
        resistor = resistors.get((unit.module, unit.device))
        if unit.kind != "resistor" or resistor is None:
            continue
        own = {nets.net(unit.path, n) for n in (resistor.a, resistor.b, resistor.body)}
        body = unit.body
        crossing: dict[str, set[str]] = defaultdict(set)
        covered: list[Rect] = []
        for layer, rect, net in conductors:
            if net in own or not rect.overlaps(body):
                continue
            covered.append(
                Rect(
                    max(rect.x0, body.x0),
                    max(rect.y0, body.y0),
                    min(rect.x1, body.x1),
                    min(rect.y1, body.y1),
                )
            )
            crossing[layer].add(net)
        if not covered:
            continue
        share = 100 * union_area(covered) / body.area
        item = items.device(unit.path.split("/") if unit.path else (), unit.device)
        if item in worst and worst[item][0] >= share:
            continue
        # A strip lies over diffusion and taps, and under the rest.
        sides = [
            f"{side} "
            + " and ".join(
                f"{layer} of {', '.join(sorted(crossing[layer]))}"
                for layer in layers
                if layer in crossing and (layer in _BELOW) == below
            )
            for side, below in (("under", False), ("over", True))
            if any((layer in _BELOW) == below for layer in crossing)
        ]
        context = f"{_share(share)} of a strip's body {' and '.join(sides)}"
        worst[item] = (share, context, body)
    return [
        report_pb2.SignoffFinding(
            hazard=HAZARD,
            item=item,
            x_um=body.cx / 1000,
            y_um=body.cy / 1000,
            source=hazard.source,
            guideline=hazard.guideline,
            context=context,
        )
        for item, (_, context, body) in sorted(
            worst.items(), key=lambda entry: (-entry[1][0], entry[0])
        )
    ]
