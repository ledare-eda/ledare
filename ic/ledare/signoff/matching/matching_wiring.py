"""The matching check's same wiring (matching.py): GF180MCU's MP.6, "Metal
connection width and lengths to each identical node of the matched pair
shall be similar", held from moderate up on every PDK (`EQUAL_WIRING`).

A member's wiring to a net that the group's members share, every member's
gate, or one of every member's source and drain (a resistor's or a
capacitor's a and b), as the symmetry test's drops compare them, is the
drawn metal, cuts and poly from its terminal there to the net's node,
which the rule weighs as their resistance: each conductor's widths and
lengths at its resistance per square, and each cut at its own, the
electromigration check's network of the net (ic/ledare/signoff/electromigration/network.py), at the descriptor's typical resistances,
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
parasitic symmetry."""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Callable, Mapping, Sequence

import numpy as np
import numpy.typing as npt
from scipy import sparse
from scipy.sparse import csgraph
from scipy.sparse import linalg as sparse_linalg

from ic.ledare.circuit import circuit_pb2
from ic.ledare.circuit import devices as circuit_devices
from ic.ledare.layout import names
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech
from ic.ledare.signoff.electromigration.entering import inlets_of
from ic.ledare.signoff.electromigration.network import Network, networks
from ic.ledare.signoff.electromigration.shapes import ElectromigrationError, Flat
from ic.ledare.signoff.matching import matching_report_pb2
from ic.ledare.signoff.matching.matching_rules import in_words, three_digits

# GF180MCU's MP.6, the rule of `EQUAL_WIRING`.
SAME_WIRING = "same wiring"

# Of the largest member's wiring on a net (see above).
WIRING = 0.10

# How much nearer, in nm, one terminal's entry must be to a contact than
# another's for the contact to be its alone (`_shares`): less is a tie,
# as on a strip of diffusion between two fingers, whose contacts are both
# fingers'.
TIE_NM = 1.0

# The quantities that the rule's verdict depends on, by net: how far apart
# the members' wiring is there, in percent of the largest's.
Parts = dict[str, float]


class Wiring:
    """A cell's nets as the same wiring reads them: the cell flat
    (`Flat`), where each device's terminals enter its nets (`inlets_of`),
    with each device's kind, and each net's resistor network of its drawn
    metal and cuts, built when first asked for (`networks`), its poly
    meshed at `poly`, its typical resistance per square in ohms, as the
    poly checks mesh it: a finger's gate entering the poly over its whole
    channel, and a resistor's ends over the whole of each head that its
    class's model holds (`heads_in_model`; `Inlets.held`), which the rule
    takes as one node, or else where its body meets the head. `poly` is
    None where the PDK gives no resistance of poly, which a network raises
    ElectromigrationError for. Raises ElectromigrationError where the
    electromigration check would, for a cell that it can't read."""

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
        self._networks: dict[str, Network] = {}

    def network(self, net: str) -> Network:
        """`net`'s resistor network, as the cell names it."""
        if net not in self._networks:
            if self.poly is None:
                raise ElectromigrationError(
                    f"{self.tech.pdk.name}'s sign-off file gives no resistance "
                    "of poly (signoff.poly_resistance), by which the same wiring "
                    "meshes a net's poly"
                )
            found = networks(
                self.flat.cell,
                self.tech,
                poly={"typical": self.poly},
                entries=self.inlets.faces,
                nets=[net],
            )
            self._networks[net] = found[net]
        return self._networks[net]


def compared_terminals(kind: circuit_devices.Kind) -> tuple[str, ...]:
    """The terminals of a device of `kind` whose wiring the rule compares:
    all but its body (`Facts.body`), which carries no current between them;
    a MOSFET's gate among them, as a net that is every member's gate is
    compared as their gates' (`shared`)."""
    facts = circuit_devices.KINDS[kind]
    return tuple(t for t in facts.terminals if t != facts.body)


def flat_name(path: str, name: str) -> str:
    """Device `name` of the cell placed at `path` ("X1/X3"), as the flat
    netlist of the top module names it, and the inlets do: "XX1.XX3.M1"."""
    for instance in reversed(path.split("/") if path else []):
        name = names.inside(instance, name)
    return name


def shared(
    terminals: Mapping[str, Mapping[str, str]],
) -> list[tuple[str, tuple[str, ...]]]:
    """The nets that every member is on, with the terminals that the rule
    compares there, from each member's terminals' nets (`terminals`, by
    member): a net that is every member's gate, by their gates; and a net
    that one of every member's other terminals is on, a source or a drain,
    a or b, by those; in the order of their names."""
    members = list(terminals.values())
    found: dict[str, tuple[str, ...]] = {}
    gates = {m.get("g") for m in members}
    if len(gates) == 1 and None not in gates:
        (gate,) = gates
        assert gate is not None
        found[gate] = ("g",)
    ends = [t for t in members[0] if t != "g"]
    for net in sorted({members[0][t] for t in ends}):
        if net not in found and all(
            any(m.get(t) == net for t in ends) for m in members
        ):
            found[net] = tuple(ends)
    return sorted(found.items())


def _joined(nodes: int, regions: Sequence[frozenset[int]]) -> npt.NDArray[np.int64]:
    """Each of a network's `nodes` to the node that stands for it where the
    contacts of each of `regions` are joined: a region of diffusion, a
    resistor's head, a gate's face over its channel or the cells of a
    plate, that one unit's terminal alone enters, which the network keeps
    apart, as it lets a region's current in by its contacts, are one node
    here, as the unit's terminal is the whole region. A region that several
    terminals enter, and other regions, a tap row's, say, stay as the
    network has them, joined by their metal alone."""
    parent = np.arange(nodes)

    def find(k: int) -> int:
        while parent[k] != k:
            parent[k] = parent[parent[k]]
            k = int(parent[k])
        return k

    for region in regions:
        first, *rest = sorted(region)
        for k in rest:
            parent[find(k)] = find(first)
    return np.array([find(k) for k in range(nodes)], dtype=np.int64)


def _resistances(
    network: Network,
    tech: Tech,
    node: set[int],
    units: Sequence[frozenset[int]],
    whole: Sequence[frozenset[int]] = (),
) -> list[float]:
    """Each of `units`' resistance to `node`, each a set of the network's
    nodes, as `node` is, in ohms at the typical resistances, each unit's
    nodes joined, and the contacts of each of `whole`, a region that one
    unit's terminal alone enters (`_joined`): 0 where a unit touches the
    node, infinite where neither the metal nor its region joins them."""
    rep = _joined(network.nodes, whole)
    keep = rep[network.a] != rep[network.b]
    g = network.conductances(tech, "typical")[keep]
    a, b = rep[network.a][keep], rep[network.b][keep]
    n = network.nodes
    node = {int(rep[k]) for k in node}
    units = [frozenset(int(rep[k]) for k in unit) for unit in units]
    adjacency = sparse.coo_matrix((np.ones(len(a)), (a, b)), shape=(n, n))
    _, component = csgraph.connected_components(adjacency, directed=False)
    reached = {component[k] for k in node}
    keep_nodes = [
        k
        for k in sorted(set(int(r) for r in rep))
        if k not in node and component[k] in reached
    ]
    where = {k: i for i, k in enumerate(keep_nodes)}
    terminal = sorted(
        {k for unit in units for k in unit if k in where and not unit & node}
    )
    found = [0.0 if unit & node else np.inf for unit in units]
    if not terminal:
        return found
    laplacian = sparse.coo_matrix(
        (
            np.concatenate([g, g, -g, -g]),
            (np.concatenate([a, b, a, b]), np.concatenate([a, b, b, a])),
        ),
        shape=(n, n),
    ).tocsr()
    # The node held at 0 V, and the pieces of the net that reach it.
    grounded = laplacian[keep_nodes][:, keep_nodes].tocsc()
    column = {k: j for j, k in enumerate(terminal)}
    inject = np.zeros((len(keep_nodes), len(terminal)))
    for k, j in column.items():
        inject[where[k], j] = 1.0
    potentials = sparse_linalg.splu(grounded).solve(inject)
    for i, unit in enumerate(units):
        if unit & node or not all(k in where for k in unit):
            continue
        rows = [where[k] for k in sorted(unit)]
        columns = [column[k] for k in sorted(unit)]
        # The unit's nodes joined: its conductance to the node is the sum
        # of the inverse of their potentials' matrix.
        found[i] = float(1 / np.sum(np.linalg.inv(potentials[np.ix_(rows, columns)])))
    return found


def _places(network: Network) -> dict[int, tuple[float, float]]:
    """Where each node that a cut of `network` ends at is, in nm: the cut's
    middle, as a contact's node, below its cut, is its cut's alone."""
    found: dict[int, tuple[float, float]] = {}
    for k, cut in enumerate(network.cuts):
        for node in (int(network.a[k]), int(network.b[k])):
            found.setdefault(node, (cut.x_nm, cut.y_nm))
    return found


def _apart(place: tuple[float, float], rect: Rect) -> float:
    """How far `place` is from `rect`, in nm: 0 inside it."""
    x, y = place
    return math.hypot(
        max(rect.x0 - x, 0.0, x - rect.x1), max(rect.y0 - y, 0.0, y - rect.y1)
    )


def _shares(
    contacts: Sequence[int],
    entries: Sequence[Rect],
    places: Mapping[int, tuple[float, float]],
) -> list[frozenset[int]]:
    """Of a region's contacts, the nodes `contacts`, which of them each of
    the terminals that enter the region at `entries` takes for its own: a
    terminal that enters it alone, every one; of several, each the contacts
    nearer its entry than any other's (`TIE_NM`), a contact as near two
    being both's, or, where it has none, those nearest it. So two members'
    fingers that a strip of diffusion joins, which its model holds, are
    each at its contacts, and not one node. Where the region is a plate or
    a gate's face, whose nodes no cut places, every terminal takes every
    one."""
    if len(entries) == 1 or not all(k in places for k in contacts):
        return [frozenset(contacts)] * len(entries)
    apart = np.array([[_apart(places[k], e) for k in contacts] for e in entries])
    least = apart.min(axis=0)
    found = []
    for row in apart:
        own = [k for k, d, m in zip(contacts, row, least) if d <= m + TIE_NM]
        if not own:
            own = [k for k, d in zip(contacts, row) if d <= row.min() + TIE_NM]
        found.append(frozenset(own))
    return found


def per_unit(resistances: Sequence[float]) -> float:
    """A member's wiring per unit from its units' resistances to the node,
    `resistances`: their harmonic mean, n / sum(1 / R), the member's units
    in parallel to the node, times their number, as the current shares
    them, so that a poorly wired unit weighs little beside a well-wired
    one; 0 where a unit is at the node."""
    if any(r == 0 for r in resistances):
        return 0.0
    return len(resistances) / sum(1 / r for r in resistances)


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
    `unit` names a member's units in words ("finger")."""
    flat = {flat_name(path, m): m for m in terminals}
    inlets = wiring.inlets
    worst: tuple[float, str] = (-1.0, "")
    spreads: Parts = {}
    alone: list[str] = []
    unjoined: list[str] = []
    for local, compared in shared(terminals):
        net = named(local)
        network = wiring.network(net)
        # The terminals that enter each region of the net, each a member's
        # unit's, by its member, or another's (None), with where it enters.
        entering: dict[int, list[tuple[str | None, Rect]]] = defaultdict(list)
        for (device, terminal, region, _, _), entry in zip(
            inlets.inlets, inlets.entries
        ):
            if not network.contacts.get(region):
                continue
            member = flat.get(device)
            kind = inlets.kinds.get(device)
            if (
                member is not None
                and terminal in compared
                and terminals[member].get(terminal) == local
            ):
                entering[region].append((member, entry))
            elif kind is None or terminal != circuit_devices.KINDS[kind].body:
                entering[region].append((None, entry))
        places = _places(network)
        units: dict[str, list[frozenset[int]]] = defaultdict(list)
        others: set[int] = set()
        whole: list[frozenset[int]] = []
        for region, found_entries in entering.items():
            contacts = [k for k, _ in network.contacts[region]]
            shares = _shares(contacts, [e for _, e in found_entries], places)
            for (member, _), share in zip(found_entries, shares):
                if member is None:
                    others |= share
                else:
                    units[member].append(share)
            # A region that one unit alone enters, and a head that its
            # model holds, whoever's, is one node.
            if region in inlets.held or (
                len(found_entries) == 1 and found_entries[0][0] is not None
            ):
                whole.append(frozenset(contacts))
        pins = {k for exits in network.pins for k in exits[0].nodes}
        node = pins or others
        if not node:
            alone.append(net)
            continue
        where = "pin" if pins else "other terminals"
        every = [u for member in terminals for u in units[member]]
        resistances = iter(_resistances(network, wiring.tech, node, every, whole))
        found = {m: [next(resistances) for _ in units[m]] for m in terminals}
        joined = sum(r < np.inf for rs in found.values() for r in rs)
        if not joined:
            # No metal joins any member to the node, as in a cell not yet
            # routed: there is no wiring to weigh.
            unjoined.append(net)
            continue
        apart = {
            m: sum(r == np.inf for r in rs) for m, rs in found.items() if np.inf in rs
        }
        missing = [m for m, rs in found.items() if not rs]
        if apart or missing:
            # Some are joined and some aren't, which the network can't
            # follow: the net isn't measured, which fails the rule.
            unjoined_units = [
                f"{n} of {m}'s {len(found[m])} {unit}s" for m, n in apart.items()
            ] + [f"{m}, which has no contact on it" for m in missing]
            detail = (
                f"on {net}, neither the drawn metal nor the regions join "
                f"{in_words(unjoined_units)} to its {where}, so the members' wiring "
                "there isn't measured"
            )
            spreads[local] = np.inf
            if np.inf > worst[0]:
                worst = (np.inf, detail)
            continue
        mean = {m: per_unit(rs) for m, rs in found.items()}
        largest = max(mean.values())
        spread = (largest - min(mean.values())) / largest if largest > 0 else 0.0
        spreads[local] = spread * 100
        values = in_words([f"{m}'s {three_digits(v)}" for m, v in mean.items()])
        detail = (
            f"each member's wiring on {net} to its {where}, its {unit}s in "
            f"parallel, per {unit}: {values} ohms, {three_digits(spread * 100)} % "
            "of the largest apart"
        )
        if spread > worst[0]:
            worst = (spread, detail)
    if worst[0] < 0:
        why = [f"nothing but the members on {in_words(alone)}"] if alone else []
        if unjoined:
            why.append(f"no wiring that joins them to {in_words(unjoined)}")
        detail = "; ".join(why) if why else "no net that every member is on"
        rule = matching_report_pb2.MatchingRule(
            rule=SAME_WIRING, limit=WIRING * 100, unit="%", passed=True, detail=detail
        )
        return rule, spreads
    spread, detail = worst
    rule = matching_report_pb2.MatchingRule(
        rule=SAME_WIRING,
        value=spread * 100,
        limit=WIRING * 100,
        unit="%",
        passed=bool(spread <= WIRING + 1e-12),
        detail=detail,
    )
    return rule, spreads
