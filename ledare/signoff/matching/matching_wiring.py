"""The matching check's same wiring (matching.py): GF180MCU's MP.6, "Metal
connection width and lengths to each identical node of the matched pair
shall be similar", held from moderate up on every PDK (`EQUAL_WIRING`).

A member's wiring to a net that the group's members share, every member's
gate, or one of every member's source and drain (a resistor's or a
capacitor's a and b), as the symmetry test's drops compare them, is the
drawn metal, cuts and poly from its terminal there to the net's node,
which the rule weighs as their resistance: each conductor's widths and
lengths at its resistance per square, and each cut at its own, the
electromigration check's network of the net (ledare/signoff/electromigration/network.py), at the descriptor's typical resistances,
its poly meshed as the poly checks mesh it, at the sign-off file's
typical poly per square (`Wiring`). The net's node is its pins, where a
parent joins it, as the drops take it; on a net without a pin, the
terminals of its other devices, and the members' other terminals on it,
but for a MOSFET's bulk and a resistor's body, which carry no current
(`Facts.body`; a capacitor's b is a live end).

A finger's gate enters the poly over its whole channel, and the poly
outside the channels, as a bar that gates several fingers, is wiring,
which no model holds and the extraction extracts. A finger's source or
drain enters at the contacts of its region of diffusion, and a
resistor's end over the whole of its head, one node, where its class's
model holds its heads (`heads_in_model`; `Inlets.held`), each head by
its own resistor's class, whichever group the rule compares, as a
MOSFET's model holds its diffusion's resistance, by nrs and nrd: meshing
either would count it twice. The poly beyond a head, as a run of it to
another device, is wiring. Where a unit's terminal alone enters such a
region, it is every one of its contacts, and the rule joins them
(`_joined`), as the region is one conductor. Where several terminals
enter it, as on a strip of diffusion between two members' fingers, each
is the contacts nearest where it enters, a contact as near two being
both's (`_shares`), and the rule joins none, so that a member's unit
isn't another's node; other regions, as a tap row's diffusion, stay
joined by their metal alone. A capacitor's current enters its plates
where they face. A unit at the node's own contacts is at it.

A member's wiring is its units' resistances in parallel, times their
number, their harmonic mean (`per_unit`), so that a ratioed group is
compared unit for unit: as its units share the current, a poorly wired
unit weighs little beside a well-wired one. A net where no metal joins
any member to the node, as in a cell not yet routed, isn't compared, and
the rule says so; one where it joins some units and not others is one
that the network can't follow, which the rule reports as not measured,
and which fails it.

The rule passes where, on each shared net, the members' wiring is within
`WIRING` of the largest's: 10 %, a tolerance of Ledare's own, as MP.6
states none. What sets it is what today's blocks measure, a narrow
margin: wiring that a picture mirrors or repeats unit for unit, 0 % to
8.46 % apart, and wiring that a pin or a feed on one side, or an array,
puts unalike, from 11.2 % apart, but for two such feeds on sky130A, at
8.75 and 9.84 %. The figure is the lower end of GF180MCU's 5.3 item 2,
"increase the minimum line and space values by 10% to 20%", a rule about
widening least widths from which the number comes, not its evidence.

Resistance stands in for widths and lengths, and doesn't establish them:
a wire twice as wide and twice as long has the same resistance and twice
the area, and so a different capacitance, and a contact's or a via's
resistance, which every member's wiring has, dilutes a difference in the
metal. The wiring's capacitance is the extraction's, which the symmetry
test compares where a group asks for the same coupling or the module for
parasitic symmetry.

The crate `matching_measures` measures it (wiring.rs, proposals/
layout_in_rust.md, step 16g), through matching's extension: the cell
read flat, with its inlets, as here, crosses once, as network.py's
`crossed` reads it, poly meshed (`Wiring.crossed`), and each net's network
is built there when the rule first asks for it, solved by sign-off's
sparse crate where the Python solved with SciPy's `splu`."""

from __future__ import annotations

from collections.abc import Callable, Mapping

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.layout import names
from ledare.layout.cell import Cell
from ledare.layout.tech import Tech, TechError
from ledare.signoff.cell_tree import rect
from ledare.signoff.electromigration.inlets import inlets_of
from ledare.signoff.electromigration.network import crossed
from ledare.signoff.electromigration.shapes import ElectromigrationError, Flat
from ledare.signoff.matching import _matching, matching_report_pb2

# GF180MCU's MP.6, the rule of `EQUAL_WIRING`.
SAME_WIRING = "same wiring"

# Of the largest member's wiring on a net (see above), the crate's
# (wiring.rs's `WIRING`).
WIRING = 0.10

# The quantities that the rule's verdict depends on, by net: how far apart
# the members' wiring is there, in percent of the largest's.
Parts = dict[str, float]


class Wiring:
    """A cell's nets as the same wiring reads them: the cell flat
    (`Flat`), where each device's terminals enter its nets (`inlets_of`),
    with each device's kind, and the cell as the crate reads its nets
    (`crossed`), its poly meshed at `poly`, its typical resistance per
    square in ohms, as the poly checks mesh it: a finger's gate entering
    the poly over its whole channel, and a resistor's ends over the whole
    of each head that its class's model holds (`heads_in_model`;
    `Inlets.held`), which the rule takes as one node, or else where its
    body meets the head. `poly` is None where the PDK gives no resistance
    of poly, which reading a net raises ElectromigrationError for. Raises
    ElectromigrationError where the electromigration check would, for a
    cell that it can't read."""

    def __init__(
        self,
        cell: Cell,
        package: circuit_pb2.Package,
        tech: Tech,
        poly: float | None,
    ) -> None:
        self.flat = Flat.of(cell, package)
        self.tech = tech
        self.poly = poly
        self.inlets = inlets_of(self.flat, package, tech, poly=True, held_heads=True)
        self._crossed: _matching.Wiring | None = None

    def crossed(self) -> _matching.Wiring:
        """The cell as the crate reads its nets, crossed the first time a
        rule reads one: its shapes, pins and faces, poly meshed, as
        network.py's `crossed` gives them, with where each device's
        terminals enter its regions. Raises ElectromigrationError where the
        PDK gives no resistance of poly, as the first net's network did."""
        if self.poly is None:
            raise ElectromigrationError(
                f"{self.tech.pdk.name}'s sign-off file gives no resistance "
                "of poly (signoff.poly_resistance), by which the same wiring "
                "meshes a net's poly"
            )
        if self._crossed is None:
            shapes, pins, faces, rules = crossed(
                self.flat.cell, self.tech, True, self.inlets.faces
            )
            kinds = self.inlets.kinds
            self._crossed = _matching.Wiring(
                list(shapes),
                list(pins),
                list(faces),
                rules,
                self.tech.descriptor_bytes,
                float(self.poly),
                [
                    (
                        device,
                        terminal,
                        region,
                        rect(entry),
                        _body(kinds.get(device), terminal),
                    )
                    for (device, terminal, region, _, _), entry in zip(
                        self.inlets.inlets, self.inlets.entries
                    )
                ],
                set(self.inlets.held),
                ElectromigrationError,
                TechError,
            )
        return self._crossed


def _body(kind: circuit_devices.Kind | None, terminal: str) -> bool:
    """Whether `terminal` is the body of a device of `kind` (`Facts.body`),
    which carries no current between its other terminals; none of a device
    of no kind."""
    return kind is not None and terminal == circuit_devices.KINDS[kind].body


def compared_terminals(kind: circuit_devices.Kind) -> tuple[str, ...]:
    """The terminals of a device of `kind` whose wiring the rule compares:
    all but its body (`Facts.body`), which carries no current between them;
    a MOSFET's gate among them, as a net that is every member's gate is
    compared as their gates' (the crate's `shared`)."""
    facts = circuit_devices.KINDS[kind]
    return tuple(t for t in facts.terminals if t != facts.body)


def same_wiring(
    wiring: Wiring,
    path: str,
    terminals: Mapping[str, Mapping[str, str]],
    named: Callable[[str], str],
    unit: str,
) -> tuple[matching_report_pb2.MatchingRule, Parts]:
    """The rule, of a group of the cell placed at `path` whose members'
    terminals are on the nets `terminals` gives, each member's by terminal,
    as their module names them, which `named` names as the measured cell
    does; and how far apart the members' wiring is on each net that they
    share, by their module's name for it, so that a placed block's group
    is compared with itself in its own cell (matching.py's `_adds`);
    `unit` names a member's units in words ("finger"). The crate measures
    it (wiring.rs's `same_wiring`)."""
    members = [(member, list(nets.items())) for member, nets in terminals.items()]
    shared = _matching.shared(members)
    found = {local: named(local) for local, _ in shared}
    (value, passed, detail), spreads = _matching.same_wiring(
        wiring.crossed() if shared else None,
        [(names.flat_name(path, member), member) for member in terminals],
        members,
        shared,
        found,
        unit,
    )
    rule = matching_report_pb2.MatchingRule(
        rule=SAME_WIRING, limit=WIRING * 100, unit="%", passed=passed, detail=detail
    )
    if value is not None:
        rule.value = value
    return rule, dict(spreads)
