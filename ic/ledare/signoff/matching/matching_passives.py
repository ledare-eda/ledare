"""The matching check's rules as they hold a group of PDK resistors or of
MIM capacitors, measured from their units, a resistor's strips and a
capacitor's top plates (signoff/passive_units.py), where those of a group
of
transistors measure fingers; the rules that read the units' places alone
(the distance, interdigitation, common centroid, dispersion, compactness
and the metal over them) are matching_measures.py's, as for fingers.

* unit devices: every unit of every member drawn one size, W x L, as
  drawn; and every strip with as many cuts in each head, so that the
  heads' resistance is alike;
* gate direction: every strip's current runs one way;
* same well: one connected n-well under every strip or none under any,
  none across a well's edge, as GF180MCU's MP.13 asks of matched pairs,
  measured as a finger's channel is (matching_measures.py's
  `same_well`);
* current direction: every member has the same fraction of its strips
  with its terminal a below (on the left, for a strip along x), a
  schematic naming, as a transistor's source is;
* dummies: every unit of every member has an identical unit beside it,
  of any device, the group's own, a dummy (both ends on one net) or
  another, aligned with it, on each side across its current (a strip's
  two long sides; a plate's four), as near as the group's widest gap
  between its own facing units there, or, where none faces another, on
  any side, a reach of Ledare's own: so that each is etched as an inner
  one is, as MP.4 asks of "one row of identical dummy devices";
* non-minimum size: each unit's width and length at least the PDK's
  multiple of its class's least (`ResistorClass.min_width_nm`, ...,
  `CapacitorClass.min_length_nm`), as the descriptor states it: of a
  resistor class of one width, that one, its least, whatever other
  widths the PDK publishes in other classes.

Where a rule guards against what a kind of device doesn't have, it holds
the group by saying why (`MatchingRule.inapplicable`): the same diffusion
lengths and well edges, BSIM4's stress and well proximity of a channel,
of a strip of the gate's conductor, by its layout's head layer, or of a
plate; and, of a plate, the gate and current directions, as it carries
no current along it, the same well, as it is metal, with no well of its
own, and no MIM above, as its members are MIMs. A group of strips of
another conductor that asks for the first two isn't checked
(`unmeasured`), as no rule measures them on a strip.
"""

from __future__ import annotations

import itertools
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.circuit import devices as circuit_devices
from ic.ledare.layout.passive_shapes import SIDES
from ic.ledare.signoff.matching import matching_report_pb2
from ic.ledare.signoff.matching.matching_measures import (
    METALS,
    NO_MIM,
    NO_UNRELATED,
    NON_MINIMUM,
    SAME_WELL,
    WORDS,
    Least,
    Measured,
    Member,
    Parts,
    Sizes,
    common_centroid,
    compactness,
    conductors_at,
    dispersion,
    distance,
    gate_direction,
    interdigitation,
    make_rule,
    metal_over,
    no_mim,
    of_units,
    same_metal,
    same_well,
    um,
    unrelated_conductors,
)
from ic.ledare.signoff.matching.matching_rules import in_words, natural, three_digits
from ic.ledare.signoff.matching.matching_wiring import SAME_WIRING, same_wiring
from ic.ledare.signoff.passive_units import Kind, Side, Unit

# A group's members, each with its units.
Members = Sequence[tuple[str, Sequence[Unit]]]

# The conductor of a MOSFET's gate, as fingers.py reads it: a strip of it,
# as a resistor layout draws one with its heads on it, stands over field
# oxide, beside no diffusion and in no channel's well.
GATE = "poly"

# The rules that weigh a channel's diffusion and the wells near it, as
# BSIM4's stress and well proximity do: they don't apply to a strip of the
# gate's conductor, nor to a plate; a strip of another conductor, as a
# diffusion's or a well's, has them, and no rule measures them on a strip.
CHANNEL = ("same diffusion lengths", "same well edges")


# Why each rule that guards against what a kind lacks doesn't apply to it.
INAPPLICABLE: dict[Kind, dict[str, str]] = {
    "resistor": {
        "same diffusion lengths": (
            "a strip has no diffusion beside a gate, whose stress the rule "
            "weighs as BSIM4's SA and SB do"
        ),
        "same well edges": (
            "the well's proximity, which the rule weighs as BSIM4 does, moves "
            "a channel's threshold, not a strip's resistance"
        ),
        "same contact positions": (
            "a strip has no source or drain beside a gate, where the rule "
            "compares where the contacts stand"
        ),
    },
    "capacitor": {
        "gate direction": (
            "a plate carries no current along it: unit devices holds its sides as drawn"
        ),
        "current direction": (
            "a capacitor's current crosses its dielectric, the same way in every plate"
        ),
        "same well": "a MIM's plates are metal, with no well of their own",
        "same contact positions": (
            "a plate has no source or drain beside a gate, where the rule "
            "compares where the contacts stand"
        ),
        "same diffusion lengths": (
            "a plate has no diffusion beside a gate, whose stress the rule "
            "weighs as BSIM4's SA and SB do"
        ),
        "same well edges": (
            "the well's proximity, which the rule weighs as BSIM4 does, moves "
            "a channel's threshold, not a plate's capacitance"
        ),
        "no MIM above": (
            "its members are MIM capacitors, whose top plates are the MIM that "
            "the guideline keeps circuitry from under"
        ),
    },
}


def _size(width: int, length: int) -> str:
    return f"{three_digits(width / 1000)} x {three_digits(length / 1000)} um"


def _counted(counts: Mapping[str, int]) -> str:
    return in_words([f"{n} of {name}" for name, n in counts.items()])


def unmeasured(kind: str, heads: Collection[str], rules: Collection[str]) -> str:
    """Why a group of `kind`, of strips whose heads are on the layers
    `heads`, as its resistor layouts draw them, isn't checked: its strips
    of another conductor than the gate's ask for a rule of `CHANNEL`,
    which none measures on a strip; "" where it is checked."""
    others = sorted(head for head in heads if head != GATE)
    asked = [rule for rule in CHANNEL if rule in rules]
    if kind != "resistor" or not others or not asked:
        return ""
    return (
        f"its members are resistors of {in_words(others)}, whose "
        f"{in_words(asked)} no rule measures on a strip"
    )


def inapplicable(kind: Kind, rule: str) -> matching_report_pb2.MatchingRule | None:
    """`rule` as it holds a group of `kind` that it doesn't apply to,
    passed, with why; None where it applies."""
    why = INAPPLICABLE[kind].get(rule)
    if why is None:
        return None
    found = make_rule(rule, 0, 0, "", True, f"doesn't apply: {why}")
    found.inapplicable = why
    return found


def unit_devices(kind: Kind, members: Members) -> matching_report_pb2.MatchingRule:
    """Every unit one size, W x L as drawn, and a strip's heads with the
    same cuts."""
    noun = WORDS[kind].unit
    sizes: dict[tuple[int, int], dict[str, int]] = defaultdict(lambda: defaultdict(int))
    heads: dict[tuple[int, ...], dict[str, int]] = defaultdict(lambda: defaultdict(int))
    for name, units in members:
        for u in units:
            sizes[(u.width, u.length)][name] += 1
            if kind == "resistor":
                heads[tuple(sorted(u.contacts))][name] += 1
    value = max(
        (
            max(abs(a[0] - b[0]), abs(a[1] - b[1]))
            for a, b in itertools.combinations(sizes, 2)
        ),
        default=0,
    )
    if len(sizes) == 1:
        ((size, _),) = sizes.items()
        alike = [f"every {noun} {_size(*size)}"]
    else:
        described = [
            f"{_size(*size)} ({_counted(counts)})"
            for size, counts in sorted(sizes.items(), reverse=True)
        ]
        alike = [f"{noun}s of {len(sizes)} sizes, W x L: {'; '.join(described)}"]
    if len(heads) == 1:
        ((cuts, _),) = heads.items()
        if len(set(cuts)) == 1:
            alike.append(f"each head of {cuts[0]} cut{'s' if cuts[0] != 1 else ''}")
        else:
            alike.append(f"its heads of {in_words([str(n) for n in cuts])} cuts")
    elif heads:
        described = [
            f"{in_words([str(n) for n in cuts])} ({_counted(counts)})"
            for cuts, counts in sorted(heads.items(), reverse=True)
        ]
        alike.append(
            f"heads of {len(heads)} kinds, by their cuts: {'; '.join(described)}"
        )
    passed = len(sizes) == 1 and len(heads) <= 1
    return make_rule("unit devices", value / 1000, 0, "um", passed, ", ".join(alike))


def current_direction(members: Members) -> matching_report_pb2.MatchingRule:
    """The fractions of the members' strips with terminal a first (below,
    or on the left), the same for each; a dummy, whose ends are one net,
    has none."""
    along_x = all(u.direction == "x" for _, units in members for u in units)
    side = "on the left" if along_x else "below"
    fractions: dict[str, float] = {}
    counts: list[tuple[int, str, int]] = []
    for name, units in members:
        conducting = [u for u in units if u.a_side is not None]
        if not conducting:
            continue
        first = sum(1 for u in conducting if u.a_side in ("left", "bottom"))
        fractions[name] = first / len(conducting)
        counts.append((first, name, len(conducting)))
    spread = max(fractions.values()) - min(fractions.values()) if fractions else 0.0
    if counts:
        parts = of_units(counts, "strip")
        detail = f"terminal a {side}: {parts}, {three_digits(spread * 100)} % apart"
    else:
        detail = "every member's ends are one net"
    return make_rule("current direction", spread * 100, 0, "%", spread < 1e-9, detail)


# The sides of a unit that the dummies hold, across its current: a strip's
# long sides, and a plate's four.
def _sides(u: Unit) -> tuple[Side, ...]:
    if u.direction == "y":
        return ("left", "right")
    if u.direction == "x":
        return ("bottom", "top")
    return ("left", "right", "bottom", "top")


def _facing(u: Unit, side: Side, others: Sequence[Unit]) -> tuple[Unit, int] | None:
    """The nearest of `others` facing `u` beyond its `side`, overlapping it
    along that side, with the gap between them; None if none does."""
    b = u.body
    best: tuple[Unit, int] | None = None
    for v in others:
        if v is u:
            continue
        o = v.body
        if side in ("left", "right"):
            if min(o.y1, b.y1) <= max(o.y0, b.y0):
                continue
            gap = b.x0 - o.x1 if side == "left" else o.x0 - b.x1
        else:
            if min(o.x1, b.x1) <= max(o.x0, b.x0):
                continue
            gap = b.y0 - o.y1 if side == "bottom" else o.y0 - b.y1
        if gap < 0:
            continue
        if best is None or gap < best[1]:
            best = (v, gap)
    return best


def dummies(
    kind: Kind, members: Members, every: Sequence[Unit]
) -> matching_report_pb2.MatchingRule:
    """An identical unit, aligned, beside every unit on each side across
    its current, as near as the group's widest gap between its own
    neighbouring units; `every` is the cell's units of `kind`."""
    noun = WORDS[kind].unit
    own = {id(u) for _, units in members for u in units}
    same = [v for v in every if v.kind == kind]
    nearest: dict[tuple[int, Side], tuple[Unit, int] | None] = {}
    reach = 0
    for _, units in members:
        for u in units:
            for side in _sides(u):
                found = _facing(u, side, same)
                nearest[id(u), side] = found
                if found is not None and id(found[0]) in own:
                    reach = max(reach, found[1])
    if not reach:
        # No member faces another across its current, as strips end to end
        # don't: the group's widest gap between its own facing units, on
        # any side, says how near beside is.
        mine = [u for _, units in members for u in units]
        for u in mine:
            for side in SIDES:
                found = _facing(u, side, mine)
                if found is not None:
                    reach = max(reach, found[1])
    ends: dict[str, int] = {}
    for name, units in members:
        short = 0
        for u in units:
            for side in _sides(u):
                found = nearest[id(u), side]
                if (
                    found is None
                    or found[1] > reach
                    or found[0].body.width != u.body.width
                    or found[0].body.height != u.body.height
                    or (
                        (found[0].body.y0, found[0].body.y1) != (u.body.y0, u.body.y1)
                        if side in ("left", "right")
                        else (found[0].body.x0, found[0].body.x1)
                        != (u.body.x0, u.body.x1)
                    )
                ):
                    short += 1
                    break
        ends[name] = short
    count = sum(ends.values())
    within = f"within {um(reach)}, the group's widest gap between its {noun}s"
    if count == 0:
        detail = f"an identical {noun} beside every {noun} on each side, {within}"
    else:
        counts = [
            (ends[name], name, len(units)) for name, units in members if ends[name]
        ]
        detail = (
            f"without an identical {noun} beside it {within}: {of_units(counts, noun)}"
        )
    return make_rule("dummies", count, 0, "", count == 0, detail)


def non_minimum(
    kind: Kind,
    members: Members,
    devices: Mapping[str, circuit_pb2.PdkResistor | circuit_pb2.PdkCapacitor],
    least: Mapping[tuple[Kind, str], Least],
    multiple: float,
    rule: str,
) -> matching_report_pb2.MatchingRule:
    """Every unit's width and length against `multiple` of its class's
    least; its value the least ratio of either to its least, which must
    reach the multiple."""
    noun = WORDS[kind].unit
    worst: tuple[float, str, str, int, int] | None = None
    short: dict[str, tuple[float, str, int, int]] = {}
    for name, units in members:
        figures = least[kind, devices[name].device_class]
        for u in units:
            for what, size, smallest in (
                ("L", u.length, figures.length),
                ("W", u.width, figures.width),
            ):
                ratio = size / smallest
                if worst is None or ratio < worst[0]:
                    worst = (ratio, name, what, size, smallest)
                if ratio < multiple and (name not in short or ratio < short[name][0]):
                    short[name] = (ratio, what, size, smallest)
    assert worst is not None
    ratio, name, what, size, smallest = worst
    if not short:
        detail = (
            f"every {noun}'s L and W at least {multiple:g} times its class's "
            f"least: the nearest, {name}'s {what} {um(size)}, {ratio:.2f} times "
            f"{um(smallest)}"
        )
    else:
        alike: dict[tuple[float, str, int, int], list[str]] = defaultdict(list)
        for name, shortest in sorted(short.items(), key=lambda item: natural(item[0])):
            alike[shortest].append(name)
        parts = [
            f"the {w} of {in_words(names)}, {um(s)}, {r:.2f} times the least, {um(m)}"
            for (r, w, s, m), names in alike.items()
        ]
        detail = f"{'; '.join(parts)}: below {multiple:g} times"
    return make_rule(rule, ratio, multiple, "", not short, detail)


def measure(
    measured: Measured,
    path: str,
    module: circuit_pb2.Module,
    names: Sequence[str],
    kind: Kind,
    rules: Sequence[str],
    related: frozenset[str],
    sizes: Sizes | None,
) -> tuple[dict[str, matching_report_pb2.MatchingRule], dict[str, Parts]]:
    """`rules` of the group of resistors or capacitors, of `kind`, `names`
    of `module`, of the cell placed at `path` in `measured`, as
    matching_measures.py's `measure` measures a group of transistors': by
    its units, the same metal and no MIM above measured on the layers above
    them alone, every metal over a strip and those above its top plate over
    a plate, and no unrelated conductors on every conductor over or under
    them; `related` the members of the groups that share a member with it."""
    words = WORDS[kind]
    devices: dict[str, circuit_pb2.PdkResistor | circuit_pb2.PdkCapacitor] = {
        d.name: d.pdk_resistor if kind == "resistor" else d.pdk_capacitor
        for d in module.netlist.devices
        if (which := circuit_devices.which(d)) is not None
        and circuit_devices.KINDS[which].unit_passive
    }
    members: list[Member] = []
    for name in names:
        device = devices[name]
        nets = [device.a, device.b]
        if isinstance(device, circuit_pb2.PdkResistor):
            nets.append(device.body)
        members.append(
            Member(
                name,
                [],
                frozenset(measured.net(path, net) for net in nets),
                measured.units_of[(path, name)],
            )
        )
    units = [(m.name, m.units) for m in members]
    over = next((u.over for m in members for u in m.units), None)
    layers = METALS if over is None else tuple(m for m in METALS if m in over)
    metal = (
        {
            layer: shapes
            for layer, shapes in metal_over(members, measured).items()
            if layer in layers
        }
        if {"same metal", NO_MIM} & set(rules)
        else {}
    )
    out: dict[str, matching_report_pb2.MatchingRule] = {}
    parts: dict[str, Parts] = {}
    for rule in rules:
        not_applying = inapplicable(kind, rule)
        if not_applying is not None:
            out[rule] = not_applying
        elif rule == "unit devices":
            out[rule] = unit_devices(kind, units)
        elif rule == "gate direction":
            out[rule] = gate_direction(
                [(m.name, [u.direction or "" for u in m.units]) for m in members],
                words,
            )
        elif rule == "distance":
            out[rule] = distance(members, words)
        elif rule == SAME_WELL:
            out[rule] = same_well(
                [(m.name, [(u.well, u.region) for u in m.units]) for m in members],
                words,
            )
        elif rule == "current direction":
            out[rule] = current_direction(units)
        elif rule == "interdigitation":
            out[rule] = interdigitation(members)
        elif rule == "dummies":
            out[rule] = dummies(kind, units, measured.units)
        elif rule == "same metal":
            out[rule], parts[rule] = same_metal(members, metal, words, layers)
        elif rule == NO_MIM:
            out[rule], parts[rule] = no_mim(members, metal, words)
        elif rule == NON_MINIMUM:
            assert sizes is not None
            out[rule] = non_minimum(
                kind, units, devices, sizes.passive, sizes.multiple, NON_MINIMUM
            )
        elif rule == "common centroid":
            out[rule] = common_centroid(members)
        elif rule == "dispersion":
            out[rule] = dispersion(members)
        elif rule == "compactness":
            allowed = frozenset(names) | related
            out[rule], parts[rule] = compactness(path, members, allowed, measured)
        elif rule == NO_UNRELATED:
            out[rule], parts[rule] = unrelated_conductors(
                members, conductors_at(members, measured), words
            )
        elif rule == SAME_WIRING:
            assert measured.wiring is not None
            out[rule], parts[rule] = same_wiring(
                measured.wiring,
                path,
                {
                    name: {t: getattr(devices[name], t) for t in ("a", "b")}
                    for name in names
                },
                lambda net: measured.net(path, net),
                words.unit,
            )
        parts.setdefault(rule, {"value": out[rule].value})
    return out, parts
