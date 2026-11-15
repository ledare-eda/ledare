"""The vias' rooms in the solve: each option's pads and footprints, the
bounds at the sites where the options of several choices meet, and the
choices as rows of the solve, with the objective's terms
(`choose_cuts`)."""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, field
from itertools import product
from math import prod

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph, Via
from ic.ledare.layout.routing.lowering import via_choices
from ic.ledare.layout.routing.lowering.constraints import (
    Constraints,
    Difference,
    in_64_bits,
    kept_row,
)
from ic.ledare.layout.routing.lowering.metric import (
    Determined,
    Row,
    UnspecifiedGeometry,
)
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint, at
from ic.ledare.layout.routing.lowering.results import CutChoice
from ic.ledare.layout.routing.lowering.sides import NearPair
from ic.ledare.layout.tech import Tech


def choice_footprints(
    via: str,
    net: str,
    options: Sequence[Sequence[Shape]],
    joint: str,
    grid: int,
) -> tuple[list[Footprint], list[str], list[list[Difference]]]:
    """The footprints of a via whose cuts the solve chooses, from its
    pads by option (``options``, each `primitives.via`'s shapes about its
    point): on each layer whose shapes the options draw alike, those
    shapes; on each other, the box of the option's shapes there, cuts'
    or pad's, each of whose edges where the options differ is a variable
    of the solve of its own (``$pad.<via>.<layer>.<edge>``), the edge
    rounded out to the grid, about the via's point by the option's offset.
    With those variables, and each option's differences, which hold its
    edges where its shapes stand (`choose_cuts` states them)."""
    fps: list[Footprint] = []
    variables: list[str] = []
    rows: list[list[Difference]] = [[] for _ in options]
    joins = frozenset((joint,))
    for layer in dict.fromkeys(s.layer for s in options[0]):
        rects = [[s.rect for s in option if s.layer == layer] for option in options]
        if all(r == rects[0] for r in rects):
            fps.extend(at(via, via, s, joins) for s in options[0] if s.layer == layer)
            continue
        boxes = [Rect.bounding(r) for r in rects]
        exprs: list[Expr] = []
        for edge in ("x0", "y0", "x1", "y1"):
            point = f"{via}.{edge[0]}"
            # Out to the grid: a low edge down, a high edge up.
            offsets = [
                (
                    getattr(b, edge) // grid
                    if edge.endswith("0")
                    else -(-getattr(b, edge) // grid)
                )
                * grid
                for b in boxes
            ]
            if all(o == offsets[0] for o in offsets):
                exprs.append(Expr(point, offsets[0]))
                continue
            variable = f"$pad.{via}.{layer}.{edge}"
            variables.append(variable)
            exprs.append(Expr(variable, 0))
            why = f"{via}: its {layer} by its cuts"
            for k, o in enumerate(offsets):
                rows[k] += [
                    (point, variable, o, why, (via,)),
                    (variable, point, -o, why, (via,)),
                ]
        x0, y0, x1, y1 = exprs
        fps.append(Footprint(via, layer, net, x0, y0, x1, y1, joins))
    return fps, variables, rows


def edge_bounds(rows: Sequence[Sequence[Difference]]) -> list[Difference]:
    """The differences that hold wherever any option of ``rows`` (each
    option's differences) holds, which the clearance proofs before the solve
    and the room read: of each pair that every option bounds, the least of
    their distances, and none of a pair that some option leaves free."""
    least: dict[tuple[str, str], Difference] = {}
    for option in rows:
        for d in option:
            if d[:2] not in least or d[2] < least[d[:2]][2]:
                least[d[:2]] = d
    shared = [{d[:2] for d in option} for option in rows]
    return [d for pair, d in least.items() if all(pair in s for s in shared)]


def pin_windows(
    terminals: Mapping[str, Shape],
    landings: Callable[[str], list[CutChoice]],
    caps: Mapping[str, Sequence[Shape]],
    exported: Collection[str],
    rails: Collection[str],
    window_of: Callable[[str, Shape, Mapping[str, int]], list[Difference]],
    option_rows: OptionRows,
    constraints: Constraints,
) -> None:
    """Each pin's window (``window_of``), by option of each choice of what
    lands on it (``landings``), where the solve chooses its cuts, a window
    being a min and a max of their pads, but jointly where several land on
    a rail, which centres them all (`site_picks`): what the option draws
    stays within the pin's window, a first via at a matched device's
    terminal within its metal by the PDK's figure, which encloses it there
    (`matched_vias`' second value, the squares that its cut keeps within the
    pin); and a via of two cuts that lands on a rail, which its pads, made
    for the two, may not fill across, as its one cut's did, stands at the
    rail's middle across it, so that the images of a picture stand alike
    there whatever the solve's tie-breaks (two tap rows' landings, which no
    correspondence pairs, at the same side of their rails would move the
    rows that the room derives off each other's images). A window that an
    option's pads don't fit rules it out; the least of the windows holds
    always, which any option does, read by the groups that the choices'
    vias form without statements, each alone (`free_groups`), but jointly
    at a rail that several centre (`free_picks`)."""
    for name, terminal in terminals.items():
        landing = landings(name)
        if name not in exported and not any(
            s.layer == terminal.layer for s in caps[name]
        ):
            raise LayoutError(
                f"{name}: terminal has no incident segment or via on its layer"
            )
        if not landing:
            for difference in window_of(name, terminal, {}):
                constraints.add(*difference)
            continue
        alone = len(landing) < 2 or name not in rails
        for picks in (
            [[{c.name: k} for k in range(len(c.options))] for c in landing]
            if alone
            else [site_picks(landing, name, kept=True)]
        ):
            for pick in picks:
                differences = window_of(name, terminal, pick)
                option_rows.of(pick).extend(differences)
                # A window that the option's pads don't fit rules it out.
                bounds_k = {(a, b): d for a, b, d, _, _ in differences}
                if any(
                    (b, a) in bounds_k and d + bounds_k[(b, a)] > 0
                    for (a, b), d in bounds_k.items()
                ):
                    taken = (
                        via_choices.way(c.options[pick[c.name]]) or "one cut"
                        for c in landing
                        if c.name in pick
                    )
                    option_rows.drop(
                        pick,
                        f"{name}'s native pin window holds no pad of {', '.join(taken)}",
                    )
        groups = [picks for _, picks in free_groups(landing, name)]
        if name in rails and len(groups) > 1:
            groups = [free_picks(landing, name)]
        for picks in groups:
            free = [window_of(name, terminal, p) for p in picks]
            for difference in edge_bounds(free):
                constraints.add(*difference)


# The most combinations of the options of the choices that meet at a site
# that a bound which couples them reads (`site_picks`): 3 x 3 at a run's two
# ends, which most sites need at most; more is refused, as a model that grows
# as 3 to the power of the choices would run into the work limit unseen.
_JOINT = 81


def site_picks(
    choices: Sequence[CutChoice], site: str, *, kept: bool = False
) -> list[dict[str, int]]:
    """The picks by which a bound at ``site`` that couples ``choices``, the
    choices whose vias' pads meet there, reads their pads: each combination
    of their options, or with ``kept`` of those that their statements and
    the kind's mode keep, so that it holds the pads that the options taken
    draw, never a baseline's, which no way's need hold: minimum area pads
    one cut's (on gf180mcuD an unlanded m2 pad is 520 by 280 nm at one cut,
    380 by 800 at two along y). Each of one choice is its option's, of
    several a joint option (`OptionRows`). A bound that is a max or a min
    of the pads reads each choice alone instead, by option
    (`graph_footprints._cell_edges`); a LayoutError where more than
    ``_JOINT`` combinations couple, naming each choice's vias and the ways
    that the bound reads, with the remedy: with ``kept``, statements of
    their rooms, which keep a way each; without, which reads every way
    whatever is stated, fewer vias' pads there."""
    ways = [
        [
            k
            for k, o in enumerate(c.options)
            if not kept or via_choices.way(o) not in c.left_out
        ]
        for c in choices
    ]
    count = prod(len(w) for w in ways)
    if count > _JOINT:
        each = "; ".join(
            f"{', '.join(v for v, _ in c.members)} "
            f"({', '.join(via_choices.way(c.options[k]) or 'one cut' for k in w)})"
            for c, w in zip(choices, ways, strict=True)
        )
        remedy = (
            "state the rooms of some of their vias (two_cuts, single_cuts), "
            "which keep one way each"
            if kept
            else "the bound reads every way of each, whatever is stated, so "
            "draw fewer vias' pads here, of fewer choices"
        )
        raise LayoutError(
            f"{site}: the pads of {len(choices)} choices' vias meet here, whose "
            f"bound couples {count} combinations of their ways, more than "
            f"{_JOINT}: {each}; {remedy}"
        )
    names = [c.name for c in choices]
    return [dict(zip(names, ks, strict=True)) for ks in product(*ways)]


def free_groups(
    choices: Sequence[CutChoice], site: str
) -> list[tuple[list[CutChoice], list[dict[str, int]]]]:
    """The groups that the vias of ``choices`` form without statements
    (``CutChoice.free``), each with its choices and its picks, by which what
    the lowering reads before the solve at ``site`` reads their pads: the
    group's choices at one way alike, every way that they all have, so that
    it is the same whether a statement splits the group or not, statements
    barring options in the solve alone (`every_way`); where the choices
    share no way, as the draw pass's may, each combination of theirs. A
    bound that is a max or a min of the pads holds each group's least, the
    groups being independent; one that couples them reads each combination
    of the groups' picks (`free_picks`)."""
    groups: dict[str, list[CutChoice]] = {}
    for c in choices:
        groups.setdefault(c.free or c.name, []).append(c)
    found: list[tuple[list[CutChoice], list[dict[str, int]]]] = []
    for members in groups.values():
        ways = [[via_choices.way(o) for o in c.options] for c in members]
        common = [w for w in ("x", "y", None) if all(w in own for own in ways)]
        found.append(
            (
                members,
                [
                    {c.name: own.index(w) for c, own in zip(members, ways, strict=True)}
                    for w in common
                ]
                or site_picks(members, site),
            )
        )
    return found


def free_picks(choices: Sequence[CutChoice], site: str) -> list[dict[str, int]]:
    """Each combination of the picks of the groups that the vias of
    ``choices`` form without statements (`free_groups`), by which a bound
    before the solve at ``site`` that couples the groups reads their pads: a
    LayoutError past ``_JOINT``, naming each group's vias and the ways read,
    which statements don't narrow."""
    groups = free_groups(choices, site)
    count = prod(len(picks) for _, picks in groups)
    if count > _JOINT:
        each = []
        for members, picks in groups:
            first = members[0]
            ways = sorted({p[first.name] for p in picks})
            each.append(
                f"{', '.join(v for c in members for v, _ in c.members)} "
                f"({', '.join(via_choices.way(first.options[k]) or 'one cut' for k in ways)})"
            )
        raise LayoutError(
            f"{site}: the pads of {len(groups)} groups' vias meet here, whose bound "
            f"before the solve couples {count} combinations of their ways, more "
            f"than {_JOINT}: {'; '.join(each)}; the bound reads every way of each "
            "group, whatever is stated, so draw fewer vias' pads here, of fewer "
            "groups"
        )
    return [
        {k: v for pick in picks for k, v in pick.items()}
        for picks in product(*(picks for _, picks in groups))
    ]


@dataclass
class OptionRows:
    """The rows that the choices of vias' cuts hold where their options are
    taken, which `choose_cuts` states: each option's differences, by
    choice (``by``); each joint option's, a pick of several choices'
    options whose pads meet at a site, which hold where each takes its
    option (``joint``, `site_picks`); and the options, and the picks, that
    native metal rules out, each with what rules it out."""

    by: dict[str, list[list[Difference]]]
    joint: list[tuple[dict[str, int], list[Difference]]] = field(default_factory=list)
    dropped: dict[str, dict[int, str]] = field(default_factory=dict)
    barred: list[tuple[dict[str, int], str]] = field(default_factory=list)

    def of(self, pick: Mapping[str, int]) -> list[Difference]:
        """The rows of ``pick``: its option's, of one choice, else a joint
        option's, new."""
        if len(pick) == 1:
            ((name, k),) = pick.items()
            return self.by[name][k]
        self.joint.append((dict(pick), []))
        return self.joint[-1][1]

    def drop(self, pick: Mapping[str, int], why: str) -> None:
        """``pick`` ruled out by native metal, ``why``."""
        if len(pick) == 1:
            ((name, k),) = pick.items()
            self.dropped.setdefault(name, {})[k] = why
        else:
            self.barred.append((dict(pick), why))


def _joint_rows(
    constraints: Constraints,
    option_rows: OptionRows,
    out: Mapping[str, Mapping[int, tuple[str, Sequence[Difference]]]],
    units_big: int,
) -> list[Row]:
    """The rows of ``option_rows``' joint options, by the binaries of the
    options that each choice keeps (``out``): each difference of a pick held
    where each of its choices takes its option, relaxed by ``units_big`` for
    each that doesn't, a choice that keeps one option taking it; none for a
    pick of an option that the solve never takes; and each pick that native
    metal rules out barred, an UnspecifiedGeometry where every choice of it
    keeps its option alone."""

    def deciding(pick: Mapping[str, int]) -> list[str] | None:
        found: list[str] = []
        for name, k in pick.items():
            options = out.get(name, {})
            if k not in options:
                return None
            if len(options) > 1:
                found.append(options[k][0])
        return found

    rows: list[Row] = []
    for pick, differences in option_rows.joint:
        found = deciding(pick)
        if found is None:
            continue
        if not found:
            for difference in differences:
                constraints.add(*difference)
            continue
        n = len(found)
        for a, b, distance, why, of in differences:
            a, b, units = constraints.unpinned(a, b, distance)
            terms = tuple((z, -units_big) for z in found)
            if a != b:
                rows.append(
                    kept_row(
                        Row(
                            ((b, 1), (a, -1), *terms),
                            units - n * units_big,
                            None,
                            why,
                            of,
                        )
                    )
                )
            elif units > 0:
                rows.append(Row(tuple((z, -1) for z in found), 1 - n, None, why, of))
    for pick, why in option_rows.barred:
        found = deciding(pick)
        if found == []:
            raise UnspecifiedGeometry(f"{', '.join(pick)}: {why}")
        if found:
            rows.append(Row(tuple((z, -1) for z in found), 1 - len(found), None, why))
    return rows


def picked(
    caps_of: Callable[[str, Mapping[str, int]], list[Shape]],
    pick: Mapping[str, int],
    node: str,
) -> list[Shape]:
    """``caps_of(node, pick)``, for a caller that asks by node alone."""
    return caps_of(node, pick)


@dataclass(frozen=True)
class Decision:
    """The open choices of vias' cuts as the solve decides them
    (`choose_cuts`): its ``levels`` before the wires' length, the fewest
    single cuts; its ``preference`` after the extent, the fewest rooms other
    than two cuts along their wires' axis; the binaries' ``ties``, in the
    graph's order, the cuts' alone, as the pads' sides break no tie in the
    decide pass, which decides none (`assembly._decide`); each
    choice's options that may hold, by index, each with its binary and the
    differences that it states, which the caller states as decided; the
    solve's rows of its own and their binaries, which the caller drops
    then (`Constraints.release`)."""

    levels: tuple[tuple[str, Mapping[str, int]], ...]
    preference: Mapping[str, int]
    ties: tuple[str, ...]
    options: Mapping[str, Mapping[int, tuple[str, list[Difference]]]]
    rows: tuple[Row, ...]
    binaries: tuple[str, ...]
    # Of each pad of ``near`` that takes a side, by its index, its sides'
    # binaries, by the side's index: left, right, below and above, those
    # that the differences rule out left out.
    sides: tuple[tuple[int, tuple[tuple[int, str], ...]], ...] = ()


@dataclass
class _Choosing:
    """What `choose_cuts` states of its choices, as it goes: its rows and
    their binaries, the variables that others determine, the cuts'
    binaries' ties, the objective's terms (the cuts that each
    option keeps single, its line ends and the preference), each choice's
    kept options with their binaries and differences (``out``), and each
    near pair's sides' binaries."""

    rows: list[Row] = field(default_factory=list)
    binaries: list[str] = field(default_factory=list)
    determined: list[Determined] = field(default_factory=list)
    ties: list[str] = field(default_factory=list)
    side_binaries: list[tuple[int, tuple[tuple[int, str], ...]]] = field(
        default_factory=list
    )
    singles: dict[str, int] = field(default_factory=dict)
    lines: dict[str, int] = field(default_factory=dict)
    preference: dict[str, int] = field(default_factory=dict)
    out: dict[str, dict[int, tuple[str, list[Difference]]]] = field(
        default_factory=dict
    )


def choose_cuts(
    constraints: Constraints,
    graph: Graph,
    choices: Sequence[CutChoice],
    option_rows: OptionRows,
    edges: Mapping[str, Sequence[str]],
    near: Sequence[NearPair],
    big: int,
) -> Decision:
    """The open choices of ``choices`` as rows of the solve: a binary for
    each option of a choice that the placed geometry doesn't rule out
    (``option_rows.dropped``), exactly one of them 1, an UnspecifiedGeometry
    naming what rules each out where it rules them all out; each difference
    of the options' (``option_rows``) as one row, its distance the sum of
    each option's times its binary, exact as the binaries are whole, an
    option without it relaxed by ``big``, and the joint options' rows
    (`_joint_rows`); the pads' edges (``edges``, by via)
    fixed once the via's point and binaries are; and for each pad of
    ``near`` whose taken way brings it near another shape, a side of the
    shape that it stands on, a binary each but for the sides that the differences rule
    out, its row relaxed by as little as the differences allow where it is
    0, one side exactly where the way is taken. A choice of one option
    states its differences. The fewest single cuts first, each option's
    binary times the cuts that it keeps single; then, after the extent,
    the fewest rooms other than two cuts along the axis that a group's
    wires all run along (``CutChoice.axis``); then, in the graph's order,
    each choice's first option that the terms before allow. A pad's side
    breaks no tie here: the decide pass decides no side, and its ties would
    otherwise hold the orders and the gaps that it decides to a side that a
    pin of the via's room or of a gap leaves open where it states or proves
    the side, so that the pin would change them; the draw pass takes each
    pad's first side, left, right, below, above (`side_choice`)."""
    grid = constraints.grid
    order = {n.name: i for i, n in enumerate(graph.nodes)}
    units_big = -(-big // grid)
    st = _Choosing()
    for c in sorted(choices, key=lambda c: sorted(order[v] for v, _ in c.members)):
        _choice_stated(constraints, c, option_rows, edges, units_big, st)
    st.rows += _joint_rows(constraints, option_rows, st.out, units_big)
    group_of = {v: c for c in choices for v, _ in c.members}
    for i, pair in enumerate(near):
        _near_stated(constraints, i, pair, group_of[pair.via], units_big, st)
    if st.rows:
        constraints.transient(st.rows, st.binaries, st.determined)
    return Decision(
        tuple(
            (name, terms)
            for name, terms in (
                ("the fewest single cuts", st.singles),
                ("the pads' line ends", st.lines),
            )
            if terms
        ),
        st.preference,
        tuple(st.ties),
        st.out,
        tuple(st.rows),
        tuple(st.binaries),
        tuple(st.side_binaries),
    )


def _choice_stated(
    constraints: Constraints,
    c: CutChoice,
    option_rows: OptionRows,
    edges: Mapping[str, Sequence[str]],
    units_big: int,
    st: _Choosing,
) -> None:
    """``c`` as rows of the solve (`choose_cuts`): its options that the
    placed geometry leaves, a binary each, one of them 1, each difference
    of theirs one row, its objective's terms and ties, and its pads' edges
    determined by its vias' points and its binaries; a choice of one option
    states its differences; an UnspecifiedGeometry where the geometry rules
    out every option."""
    dropped = option_rows.dropped.get(c.name, {})
    keep = [
        k
        for k in range(len(c.options))
        if k not in dropped and via_choices.way(c.options[k]) not in c.left_out
    ]
    if not keep:
        # An error, never an option without the bounds that rule it out
        # (decisions/authored_routing.md, "The lowering's objective is
        # lexicographic: ...").
        raise UnspecifiedGeometry(
            f"{c.name}: native metal rules out every room for its cuts: "
            + "; ".join(
                why
                for k, why in dropped.items()
                if via_choices.way(c.options[k]) not in c.left_out
            )
        )
    options = {
        k: (f"$binary.cuts.{c.name}.{k}", list(option_rows.by[c.name][k])) for k in keep
    }
    st.out[c.name] = options
    if len(keep) == 1:
        (k,) = keep
        for difference in options[k][1]:
            constraints.add(*difference)
        options[k] = (options[k][0], [])
        return
    mine = [options[k][0] for k in keep]
    st.binaries += mine
    names = tuple(v for v, _ in c.members)
    st.rows.append(
        Row(
            tuple((b, 1) for b in mine),
            1,
            1,
            f"{c.name}: one way of its cuts",
            names,
        )
    )
    by: dict[tuple[str, str], dict[int, int]] = {}
    said: dict[tuple[str, str], tuple[str, tuple[str, ...]]] = {}
    for k in keep:
        for a, b, distance, why, of in options[k][1]:
            a, b, units = constraints.unpinned(a, b, distance)
            if a == b:
                continue
            found = by.setdefault((a, b), {})
            found[k] = max(found.get(k, units), units)
            said.setdefault((a, b), (why, tuple(of)))
    for (a, b), units_by in by.items():
        terms: list[tuple[str, int]] = [(b, 1), (a, -1)]
        for k, binary in zip(keep, mine, strict=True):
            units = units_by.get(k, -units_big)
            if units:
                terms.append((binary, -units))
        why, of = said[(a, b)]
        st.rows.append(kept_row(Row(tuple(terms), 0, None, why, of)))
    _option_terms(c, keep, mine, st.singles, st.lines, st.preference)
    # The graph's order takes the first option that the terms allow,
    # each later one's binary as low as it can be, from the last.
    st.ties += mine[:0:-1]
    st.determined.append((tuple(mine[1:]), (mine[0],)))
    for v, _ in c.members:
        if edges.get(v):
            st.determined.append(((f"{v}.x", f"{v}.y", *mine), tuple(edges[v])))


def _near_stated(
    constraints: Constraints,
    i: int,
    pair: NearPair,
    c: CutChoice,
    units_big: int,
    st: _Choosing,
) -> None:
    """``pair``, the ``i``th pad that its way brings near another shape, of
    a via of ``c``, as rows of the solve (`choose_cuts`): a side of the shape
    that it stands on, a binary each but for those that the differences
    rule out, one exactly where a way that brings it near is taken; nothing
    where the differences already hold it on a side."""
    grid = constraints.grid
    options = st.out[c.name]
    single = len(options) == 1
    taking = [
        b for k, (b, _) in options.items() if via_choices.way(c.options[k]) in pair.ways
    ]
    if not taking:
        return
    sides: list[tuple[int, str]] = []
    side_rows: list[Row] = []
    held = False
    for j, (a, b, distance, why, of) in enumerate(pair.sides):
        a, b, units = constraints.unpinned(a, b, distance)
        if a == b:
            if units > 0:
                continue  # the differences rule this side out
            held = True
            break
        back = constraints.distance(b, a)
        if back is not None and back + units * grid > 0:
            continue  # the differences rule this side out
        low = constraints.distance(a, b)
        slack = units_big if low is None else min(units_big, units - low // grid)
        if slack <= 0:
            held = True
            break  # it stands on this side wherever the rows let it
        side = f"$binary.side.{i}.{j}"
        sides.append((j, side))
        side_rows.append(
            kept_row(
                Row(((b, 1), (a, -1), (side, -slack)), units - slack, None, why, of)
            )
        )
    if held:
        return
    st.rows.extend(side_rows)
    # One side where the way is taken, none where it isn't: none left
    # where the differences rule every side out, so that the way can't be
    # taken.
    total = 1 if single else 0
    st.rows.append(
        Row(
            (
                *((side, 1) for _, side in sides),
                *(() if single else ((b, -1) for b in taking)),
            ),
            total,
            total,
            pair.why,
            (pair.via,),
        )
    )
    if sides:
        # No tie: the draw pass takes the side (`choose_cuts`).
        st.binaries += [side for _, side in sides]
        st.side_binaries.append((i, tuple(sides)))


def _option_terms(
    c: CutChoice,
    keep: Sequence[int],
    binaries: Sequence[str],
    singles: dict[str, int],
    lines: dict[str, int],
    preference: dict[str, int],
) -> None:
    """The objective's terms of ``c``'s options that the placed geometry
    leaves (``keep``, each with its binary): the cuts that each keeps
    single (``singles``); the cuts of each room of two that stands across
    the line that they stand on (``lines``, the pads' line ends,
    `_line_axis`), each the end of a short line that asks for an end pad;
    and each room other than two cuts along the axis that the group's wires
    all run along (``preference``)."""
    for k, binary in zip(keep, binaries, strict=True):
        way = via_choices.way(c.options[k])
        kept = sum(
            1
            for _, cuts in c.members
            for cut, axis in c.options[k]
            if cut in cuts and axis is None
        )
        if kept:
            singles[binary] = kept
        if c.line is not None and way not in (None, c.line):
            lines[binary] = sum(len(cuts) for _, cuts in c.members)
        if c.axis is not None and way != c.axis:
            preference[binary] = 1


def chosen_footprints(
    footprints: Sequence[Footprint],
    chosen_of: Mapping[str, tuple[CutChoice, frozenset[str]]],
    chosen: Mapping[str, int],
    option_pads: Mapping[str, Sequence[Sequence[Shape]]],
    alias: Mapping[str, str],
) -> list[Footprint]:
    """``footprints`` with each via whose cuts the solve chose drawn as its
    chosen option's shapes, about its point, each joined to what its
    footprints on that layer were joined to."""
    joined: dict[tuple[str, str], frozenset[str]] = {}
    for f in footprints:
        if f.owner in chosen_of:
            key = (f.owner, f.layer)
            joined[key] = joined.get(key, frozenset()) | f.joins
    out = [f for f in footprints if f.owner not in chosen_of]
    for v, (c, _) in chosen_of.items():
        out.extend(
            at(v, v, s, joined.get((v, s.layer), frozenset((alias[v],))))
            for s in option_pads[v][chosen[c.name]]
        )
    return out


def two_cuts(
    tech: Tech,
    via: Via,
    regions: Mapping[str, Rect],
    axes: Mapping[str, str],
    around: Mapping[str, Mapping[str, int]] | None,
) -> dict[str, Rect]:
    """``regions`` (``arrays``) with a region for two cuts side by side,
    along the axis that ``axes`` gives, for each cut of ``via``'s stack that
    it names, whose region holds fewer: as wide as the two cuts, their
    space and the inset that their pads hold them by (`array_inset`), the
    PDK's figure for a matched device's first via where ``around`` gives
    it, about the via's point; refused where it is empty."""
    out = dict(regions)
    bottom = via.bottom
    for cut in tech.stack(via.bottom, via.top):
        low, high = bottom, cut.above
        bottom = cut.above
        axis = axes.get(cut.name)
        if axis is None:
            continue
        joined = [layer for layer in (low, high) if layer in tech.conductors]
        inset = primitives.array_inset(
            tech, cut.name, joined, (around or {}).get(cut.name)
        )
        size, space = cut.size_nm, cut.space_nm
        region = out.get(cut.name)
        if region is not None:
            w, h = region.width - 2 * inset, region.height - 2 * inset
            if (
                w >= size
                and h >= size
                and _cut_count(tech, via, cut.name, w)
                * _cut_count(tech, via, cut.name, h)
                >= 2
            ):
                continue
        along = 2 * size + space + 2 * inset
        across = size + 2 * inset
        # Refused where a space or an inset below 0 leaves the region empty,
        # as `Rect` raises ValueError, a request's descriptor that the
        # decoding takes.
        if along <= 0 or across <= 0:
            raise LayoutError(
                f"{via.name}: two {cut.name} cuts side by side, {size} nm wide and "
                f"{space} nm apart, and their pads' inset, {inset} nm, leave their "
                f"region {along} by {across} nm, empty"
            )
        w, h = (along, across) if axis == "x" else (across, along)
        out[cut.name] = Rect(-w // 2, -h // 2, w - w // 2, h - h // 2)
    return out


def _cut_count(tech: Tech, via: Via, cut: str, length: int) -> int:
    """How many of ``cut``'s cuts fit in a row ``length`` long at ``via``
    (`primitives.cut_count`): refused where the length passes the 64 bits in
    which the rules take it, before they take it, a value derived from the
    request that the lowering doesn't take (decisions/authored_routing.md,
    "The lowering's requests and its results ... are messages ...")."""
    if not in_64_bits(length):
        raise LayoutError(
            f"{via.name}: a row of {cut} {length} nm long, past the 64 bits in "
            "which the rules take a length"
        )
    return primitives.cut_count(tech, cut, length)


def within_two(
    tech: Tech,
    via: Via,
    terminals: Mapping[str, Shape],
    axes: Mapping[str, str],
    within: dict[str, list[Rect]],
) -> None:
    """For a via at a matched resistor's terminal, whose metal encloses its
    cut by the PDK's figure (`matched_vias`' ``within``), the two cuts
    that ``axes`` stands there, enclosed alike."""
    if via.at is None or via.at not in within or via.at not in terminals:
        return
    cut = tech.stack(via.bottom, via.top)[0]
    axis = axes.get(cut.name)
    if axis is None or terminals[via.at].layer != via.bottom:
        return
    least = tech.snap_up(tech.matched_enclosure(via.bottom, cut.name))
    if not least:
        return
    size, pitch = cut.size_nm, cut.size_nm + cut.space_nm
    w, h = (size + pitch, size) if axis == "x" else (size, size + pitch)
    within[via.at].append(Rect(-w // 2, -h // 2, w - w // 2, h - h // 2).grown(least))
