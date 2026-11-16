"""statements.py's checks of a statement as written, as they were in Python
before the crate `statements` took them (commit bf0512393), kept verbatim
as the oracle that statements_messages_test and layout_test hold `_core` to:
`stated_problem` and the checks that it calls, and `block_width_problem`
and `spaced_from_shield`, which compare statements by their values. They
read statements.py's own dataclasses, whose text stays Python's. Test code
alone: nothing else may import it."""

from __future__ import annotations

from collections.abc import Collection, Sequence

from ic.ledare.layout.statements import (
    COVERAGES,
    CUT_MODES,
    RELATIONS,
    RELAXATIONS,
    Alike,
    AllowUnrelatedConductors,
    CutChoices,
    NoMatchedEnclosures,
    Ordered,
    SameMetal,
    Shielded,
    SingleCuts,
    Spaced,
    Stated,
    TwoCuts,
    Widened,
)
from ic.ledare.layout.tech import Tech


def same_metal_problem(members: Sequence[object], coverage: object) -> str:
    """What is wrong with keeping the metal over devices `members`' gates
    by `coverage`, as a routing statement (`SameMetal`, the routing IR's
    `SameMetal`) writes it; "" if nothing is. Whether the members are a
    matched group of the schematic's is the layout's to check."""
    if any(not isinstance(m, str) or not m or m.isspace() for m in members):
        return "name each member, a device of the schematic's"
    if len(set(members)) < 2:
        return "name the members of a matched group, at least two devices"
    repeated = sorted({str(m) for m in members if list(members).count(m) > 1})
    if repeated:
        return f"names {' and '.join(repeated)} twice"
    if coverage not in COVERAGES:
        return (
            f'coverage={coverage!r}: say "none", no metal over any member\'s '
            'gates, or "equal", the same share of each member\'s gates under '
            "each metal"
        )
    return ""


def width_problem(
    nets: Sequence[str], nm: object, layers: Sequence[object] = ()
) -> str:
    """What is wrong with drawing nets `nets`' routed wires `nm` wide, on
    every metal from "m2" up or on `layers`, as a routing statement
    (`Widened`, the routing IR's `Width`) writes it; "" if nothing is.
    Which layers are metals that a width can size is the PDK's, which the
    lowering and the layout check (`layers_problem`)."""
    if not nets or any(not isinstance(n, str) or not n or n.isspace() for n in nets):
        return "name a net, or nets"
    if type(nm) is not int or nm <= 0:
        return f"{nm!r}: a width is a whole number of nm, more than 0"
    if any(not isinstance(k, str) or not k or k.isspace() for k in layers):
        return (
            f"layers={_side_text(tuple(layers))}: name a metal, or metals, from m2 up"
        )
    return ""


def layers_problem(tech: Tech, statement: Widened) -> str:
    """Why `statement`'s layers aren't metals that a width sizes on `tech`:
    each from the second metal up, as the first is a contact's stubs and
    straps in its lane, whose width the rows' contacts set, and a tap row's
    rail, whose height is native placement's (`rail_widths`); "" if they
    are, or if it names none, every metal from "m2" up. The message names
    the statement, its nets and the layer."""
    for layer in statement.layers:
        if layer == tech.metals[0]:
            return (
                f"{statement}: {layer} is no layer that a width sizes: its "
                "wires are the contacts' stubs and straps, which keep their "
                "least, and a rail's height is place_rows's rail_widths"
            )
        if layer not in tech.metals:
            kind = (
                "a cut, not a metal"
                if tech.is_cut(layer)
                else f"no metal of {tech.name}"
            )
            return (
                f"{statement}: {layer} is {kind}; a width sizes "
                f"{', '.join(tech.metals[1:])}"
            )
    return ""


def _side_text(nets: tuple[object, ...]) -> str:
    """Nets, or a width's layers, as a block writes them: one bare, more as a
    tuple."""
    quoted = [f'"{n}"' if isinstance(n, str) else repr(n) for n in nets]
    return quoted[0] if len(quoted) == 1 else f"({', '.join(quoted)})"


def spacing_problem(a: Sequence[str], b: Sequence[str], times: object) -> str:
    """What is wrong with keeping nets `a` from nets `b` `times` the least
    spacing apart, as a routing statement (`Spaced`, the routing IR's
    `Spacing`) writes it; "" if nothing is."""
    for nets in (a, b):
        if not nets or any(
            not isinstance(n, str) or not n or n.isspace() for n in nets
        ):
            return "name a net, or nets, on each side"
    both = sorted(set(a) & set(b))
    if both:
        return f"{' and '.join(both)} {'is' if len(both) == 1 else 'are'} on both sides"
    if type(times) is not int or times < 2:
        return (
            f"times={times!r}: a whole number of times each layer's least "
            "spacing, at least 2 (once is the rule's own)"
        )
    return ""


def stated_problem(statement: Stated) -> str:
    """What is wrong with `statement` as written, whatever it is stated
    on; "" if nothing is."""
    if isinstance(statement, Spaced):
        wrong = spacing_problem(statement.a, statement.b, statement.times)
        return f"{statement}: {wrong}" if wrong else ""
    if isinstance(statement, Widened):
        wrong = width_problem(statement.nets, statement.nm, statement.layers)
        return f"{statement}: {wrong}" if wrong else ""
    if isinstance(statement, SameMetal):
        wrong = same_metal_problem(statement.members, statement.coverage)
        return f"{statement}: {wrong}" if wrong else ""
    if isinstance(statement, SingleCuts):
        if not statement.nets or any(
            not isinstance(n, str) or not n or n.isspace() for n in statement.nets
        ):
            return f"{statement}: name a net, or nets, that keep single cuts"
        if not isinstance(statement.why, str) or not statement.why.strip():
            return (
                f"{statement}: say why the nets keep single cuts (why=...), which "
                "the sign-off table names"
            )
        if any(not isinstance(v, str) or not v or v.isspace() for v in statement.at):
            return (
                f"{statement}: name each via that keeps one cut (at=...) by its "
                "routing object's name"
            )
        twice = sorted({v for v in statement.at if statement.at.count(v) > 1})
        if twice:
            return f"{statement}: names {' and '.join(twice)} twice"
        return ""
    if isinstance(statement, TwoCuts):
        if not statement.at or any(
            not isinstance(v, str) or not v or v.isspace() for v in statement.at
        ):
            return (
                f"{statement}: name each via whose cuts stand two (at=...) by its "
                "routing object's name"
            )
        if statement.along not in ("x", "y"):
            return f'{statement}: along="x" or along="y", the axis of the two cuts'
        twice = sorted({v for v in statement.at if statement.at.count(v) > 1})
        if twice:
            return f"{statement}: names {' and '.join(twice)} twice"
        return ""
    if isinstance(statement, CutChoices):
        if statement.mode not in CUT_MODES:
            return (
                f'{statement}: "auto", one cut or two along either axis, or '
                '"heuristic", one cut or two along the wires\' axis'
            )
        return ""
    if isinstance(statement, Ordered):
        if statement.relation not in RELATIONS:
            return f"{statement}: relate the two by {', '.join(map(repr, RELATIONS))}"
        if any(
            not isinstance(n, str) or not n.strip()
            for n in (statement.first, statement.second)
        ):
            return f"{statement}: name two objects of the routing"
        if statement.first == statement.second:
            return f"{statement}: names {statement.first} twice"
        return ""
    if isinstance(statement, AllowUnrelatedConductors):
        if not isinstance(statement.why, str) or not statement.why.strip():
            return (
                f"{statement}: say why the layout allows other nets' conductors "
                "over the group's gates (why=...), which the sign-off table names"
            )
        if any(not isinstance(m, str) or not m.strip() for m in statement.members):
            return f"{statement}: name valid devices"
        if len(statement.members) < 2:
            return f"{statement}: name the matched group by all its members"
        twice = sorted({m for m in statement.members if statement.members.count(m) > 1})
        if twice:
            return f"{statement}: names {' and '.join(twice)} twice"
        return ""
    if isinstance(statement, NoMatchedEnclosures):
        if not isinstance(statement.why, str) or not statement.why.strip():
            return (
                f"{statement}: say why the devices keep their cuts' least "
                "enclosures (why=...), which the sign-off table names"
            )
        if any(not isinstance(d, str) or not d.strip() for d in statement.devices):
            return f"{statement}: name valid devices"
        return ""
    if isinstance(statement, RELAXATIONS):
        if not isinstance(statement.why, str) or not statement.why.strip():
            return f"{statement}: say why the block keeps this minimum rule"
        if any(not isinstance(n, str) or not n.strip() for n in statement.nets):
            return f"{statement}: name valid nets"
        if any(
            not isinstance(layer, str) or not layer.strip()
            for layer in statement.layers
        ):
            return f"{statement}: name valid metal layers"
        return ""
    if isinstance(statement, Alike):
        if len(statement.gaps) < 2:
            return f"{statement}: name two gaps or more, each by its two rows"
        for gap in statement.gaps:
            if (
                not isinstance(gap, tuple)
                or len(gap) != 2
                or any(not isinstance(n, str) or not n.strip() for n in gap)
            ):
                return (
                    f"{statement}: {gap!r}: name a gap by the row above it and "
                    "the row below it"
                )
        twice = sorted({g for g in statement.gaps if statement.gaps.count(g) > 1})
        if twice:
            named = " and ".join(f"{upper} to {lower}" for upper, lower in twice)
            return f"{statement}: names {named} twice"
        if not isinstance(statement.why, str) or not statement.why.strip():
            return f"{statement}: say why the gaps are held equal (why=...)"
        return ""
    if isinstance(statement, Shielded):
        for what, net in (
            ("the net to shield", statement.net),
            ("the net that shields it", statement.by),
        ):
            if not isinstance(net, str) or not net or net.isspace():
                return f"{statement}: name {what}"
        if statement.net == statement.by:
            return f"{statement}: a net can't shield itself; choose a supply or ground"
        return ""
    if not statement.rows:
        return "clear(): name the rows to keep clear"
    for name in statement.rows:
        if not isinstance(name, str) or not name or name.isspace():
            return f"{statement}: {name!r} names no row"
    repeated = sorted({n for n in statement.rows if statement.rows.count(n) > 1})
    if repeated:
        return f"{statement}: names {' and '.join(repeated)} twice"
    return ""


def block_width_problem(
    tech: Tech,
    statement: Widened,
    stated: Sequence[Stated],
    nets: Collection[str],
    name: str,
) -> str:
    """Why `statement` isn't stated with `stated`, which includes it, in
    block `name`, whose nets are `nets`, on `tech`: a layer that isn't a
    metal from "m2" up (`layers_problem`), a net that isn't one of them, or
    one that another width statement sizes otherwise, as wide on other
    layers included; "" if it can be stated."""
    wrong = layers_problem(tech, statement)
    if wrong:
        return wrong
    unknown = sorted(set(statement.nets) - set(nets))
    if unknown:
        return (
            f"{statement}: {' and '.join(unknown)} "
            f"{'is not a net' if len(unknown) == 1 else 'are not nets'} of {name}"
        )
    for other in stated:
        if not isinstance(other, Widened) or (
            other.nm == statement.nm and other.layers == statement.layers
        ):
            continue
        both = sorted(set(other.nets) & set(statement.nets))
        if not both:
            continue
        are = "is" if len(both) == 1 else "are"
        if other.nm != statement.nm:
            return (
                f"{statement}: {' and '.join(both)} {are} already "
                f"{other.nm / 1000:g} um wide ({other}): a net's wires are one width"
            )
        return (
            f"{statement}: {' and '.join(both)} {are} already sized on "
            f"{', '.join(other.layers) or 'every metal from m2 up'} ({other}): "
            "one statement sizes a net's wires"
        )
    return ""


def spaced_from_shield(statement: Stated, stated: Sequence[Stated]) -> str:
    """Why `statement`, a shield or a spacing, isn't stated with `stated`,
    which includes it: a spacing of a net from its own shield, which stands
    within room for another wire of it (`unshielded_columns`). A spacing
    contradicts that once it asks for the room, from 3 times the least
    spacing on a layer whose wires are as wide as its spacing, and short of
    it only narrows it, so stating both is contradictory or close to
    redundant; "" if it can be stated."""
    for held in stated:
        if not isinstance(held, Shielded):
            continue
        for apart in stated:
            if (
                isinstance(apart, Spaced)
                and statement in (held, apart)
                and (
                    (held.net in apart.a and held.by in apart.b)
                    or (held.net in apart.b and held.by in apart.a)
                )
            ):
                return (
                    f"{apart}: {held.by} shields {held.net} ({held}) within room "
                    "for another wire of it, which a spacing of the two "
                    "contradicts once it asks for that room (from 3 times the "
                    "least spacing, where a layer's wires are as wide as its "
                    "spacing) and short of it narrows: state one or the other"
                )
    return ""
