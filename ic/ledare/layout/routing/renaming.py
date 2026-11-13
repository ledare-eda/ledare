"""Names reversed: for tests that a layout is the same whatever its objects
are called. Ties in the metric solve's objective were once broken in the
names' order, which moved the StrongARM's outputs' steps when a column was
renamed.

`reversing` renames a graph's objects and keeps its order, which tests the
lowering; `relabelled` renames a picture's columns and lines in its text,
which the expansion then names its objects after, so that a test of it
also catches a graph whose order follows the names. A block's statements
of the vias that keep one cut (`single_cuts`'s `at`) name them as the
graph does, so both rename those too (`fingerprints`,
`relabelled_statements`), which the lowering would otherwise not find."""

from __future__ import annotations

import dataclasses
import textwrap
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from functools import partial

from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.graph import (
    Boundary,
    Graph,
    Junction,
    Pin,
    Via,
)
from ic.ledare.layout.routing.lowered import lower
from ic.ledare.layout.routing.lowering import Relations, order_options
from ic.ledare.layout.routing.pictures import Expansion, Symmetry, draw, parse
from ic.ledare.layout.techniques import SingleCuts, Stated, TwoCuts


def reversing(
    graph: Graph,
    objects: Mapping[str, Rect],
    object_layers: Mapping[str, Sequence[str]] | None = None,
    object_spaces: Mapping[str, Mapping[str, int]] | None = None,
) -> tuple[
    Graph, dict[str, Rect], dict[str, Sequence[str]], dict[str, Mapping[str, int]]
]:
    """``graph``, ``objects``, the layers of those that stand for some
    (``object_layers``) and the spaces of those that keep their own
    (``object_spaces``), with every name of a node, a segment, an object, a
    correspondence, an access, a spacing, a width and a statement of the
    same metal renamed so that the names sort in reverse (`_reversed`); pins
    keep their native sources."""
    new = _reversed(graph, objects)

    def node(n: Pin | Junction | Via | Boundary) -> Pin | Junction | Via | Boundary:
        if isinstance(n, Via):
            return replace(
                n,
                name=new[n.name],
                at=new[n.at] if n.at else None,
                on=(new[n.on[0]], new[n.on[1]]) if n.on else None,
            )
        return replace(n, name=new[n.name])

    renamed = Graph(
        nodes=tuple(node(n) for n in graph.nodes),
        segments=tuple(
            replace(s, name=new[s.name], start=new[s.start], end=new[s.end])
            for s in graph.segments
        ),
        orders=tuple(
            replace(o, items=tuple(new[i] for i in o.items)) for o in graph.orders
        ),
        exports=tuple(replace(e, segment=new[e.segment]) for e in graph.exports),
        correspondences=tuple(
            replace(
                c,
                name=new[c.name],
                pairs=tuple((new[a], new[b]) for a, b in c.pairs),
                about=(new[c.about[0]], new[c.about[1]]),
            )
            for c in graph.correspondences
        ),
        accesses=tuple(
            replace(
                a,
                name=new[a.name],
                pin=new[a.pin],
                landing=new[a.landing],
                envelope=tuple(new[e] for e in a.envelope),
            )
            for a in graph.accesses
        ),
        spacings=tuple(replace(s, name=new[s.name]) for s in graph.spacings),
        widths=tuple(replace(w, name=new[w.name]) for w in graph.widths),
        same_metals=tuple(replace(m, name=new[m.name]) for m in graph.same_metals),
    )
    layers = {new[k]: v for k, v in (object_layers or {}).items()}
    spaces = {new[k]: v for k, v in (object_spaces or {}).items()}
    return renamed, {new[k]: v for k, v in objects.items()}, layers, spaces


def _reversed(graph: Graph, objects: Mapping[str, Rect]) -> dict[str, str]:
    """The names that `reversing` gives ``graph``'s objects and ``objects``,
    by their names, sorting in reverse."""
    names = {n.name for n in graph.nodes} | {s.name for s in graph.segments}
    names |= set(objects) | {c.name for c in graph.correspondences}
    names |= {a.name for a in graph.accesses} | {s.name for s in graph.spacings}
    names |= {w.name for w in graph.widths} | {m.name for m in graph.same_metals}
    for order in graph.orders:
        names |= set(order.items)
    ordered = sorted(names)
    return {name: f"n{len(ordered) - k:06d}" for k, name in enumerate(ordered)}


def _restated(layout: Layout, names: Callable[[str], str]) -> None:
    """``layout``'s statements of the vias that keep one cut
    (`single_cuts`'s `at`) and of those of two (`two_cuts`) with each via
    renamed by ``names``, as the graph that it lowers next names them
    (`renamed_statements`)."""
    layout._stated = list(renamed_statements(layout._stated, names))


def renamed_statements(
    statements: Sequence[Stated], names: Callable[[str], str]
) -> tuple[Stated, ...]:
    """``statements``, each of the vias that keep one cut (`single_cuts`'s
    `at`) or two (`two_cuts`) with its vias renamed by ``names``, written as
    the statements write them, sorted; the others as they are."""
    return tuple(
        replace(s, at=tuple(sorted(names(v) for v in s.at)))
        if isinstance(s, SingleCuts | TwoCuts) and s.at
        else s
        for s in statements
    )


@dataclass(frozen=True)
class Drawn(Graph):
    """A graph that draw() lowered last, with the gaps between the rows
    that it lowered it on, top to bottom, and between their frames, left
    to right, where it placed them again wider (`Layout._widened`), so that
    `fingerprints` lowers it on rows placed so too: a second cut that a
    lowering makes room for may widen them; and the expansion's runs that
    join two vias, by their names (``joined``), which the order completion
    reads (`order_options`), so that `fingerprints` completes its orders as
    draw() does."""

    gaps: tuple[int, ...] | None = None
    apart: tuple[int, ...] = ()
    joined: Mapping[frozenset[str], frozenset[str]] = field(default_factory=dict)


@dataclass(frozen=True)
class _Joined:
    """What the order completion reads of an expansion (`order_options`)."""

    joined: Mapping[frozenset[str], frozenset[str]]


def drawn(layout: Layout, expansion: Expansion, native: NativeRows) -> Graph:
    """The graph that draw() lowers: the expansion's, with the gaps of the
    rows that it lowers it on, where it placed them again, and what its
    order completion reads of the expansion (`Drawn`). Its completed orders
    aren't the graph's: `fingerprints` completes them as draw() does, as an
    order that a pass completed holds, stated, more than the open order
    that the pass that decides nothing left it."""
    draw(layout, expansion, native)
    final = layout.native_rows
    fields = {
        f.name: getattr(expansion.graph, f.name) for f in dataclasses.fields(Graph)
    }
    joined = dict(expansion.joined)
    if final is None or final is native:
        return Drawn(**fields, joined=joined)
    return Drawn(**fields, gaps=_gaps(final), apart=_apart(final), joined=joined)


def _gaps(native: NativeRows) -> tuple[int, ...]:
    return tuple(
        native.rows[i].envelope.y0 - native.rows[j].envelope.y1
        for i, j in native.adjacent
    )


def _apart(native: NativeRows) -> tuple[int, ...]:
    return tuple(
        native.frames[k].envelope.x0 - native.frames[k - 1].envelope.x1
        for k in range(1, len(native.frames))
    )


def fingerprints(
    placed: Callable[[], tuple[Layout, NativeRows]], graph: Graph
) -> tuple[str, str]:
    """The fingerprints of ``graph`` lowered on rows that ``placed`` places
    afresh: with its names, and with their order reversed, the vias that
    the layout's statements name (`single_cuts`'s `at`) with them; a graph
    that draw() lowered (`Drawn`) with its orders completed as draw()
    completes them, the expansion's joined runs renamed with it. An
    AssertionError where the renamed lowering finds other vias of the
    statements than the first, renamed: a via that can't take a second cut
    draws the same whether it is named or not, so the fingerprints alone
    wouldn't show a name left behind."""
    found: list[str] = []
    named: set[str] = set()
    for rename in (False, True):
        layout, native = placed()
        if isinstance(graph, Drawn) and graph.gaps is not None:
            native = layout._widened(graph.gaps, graph.apart)
        objects: Mapping[str, Rect] = native.objects
        layers: Mapping[str, Sequence[str]] = native.object_layers
        spaces: Mapping[str, Mapping[str, int]] = native.object_spaces
        lowered = graph
        joined = graph.joined if isinstance(graph, Drawn) else {}
        if rename:
            new = _reversed(graph, objects)
            _restated(layout, lambda name: new.get(name, name))
            lowered, objects, layers, spaces = reversing(graph, objects, layers, spaces)
            named = {new.get(via, via) for via in named}
            joined = {
                frozenset(new.get(n, n) for n in pair): layers_of
                for pair, layers_of in joined.items()
            }
        relations: Relations | None = (
            partial(order_options, layout.tech, _Joined(joined))
            if isinstance(graph, Drawn)
            else None
        )
        result = lower(
            layout.snapshot(),
            lowered,
            native.pins,
            objects,
            layers,
            spaces,
            relations=relations,
        )
        layout.apply(result.routed)
        if rename and layout._vias_found != named:
            raise AssertionError(
                f"the renamed lowering found {sorted(layout._vias_found)} of the "
                f"vias that the statements name, not {sorted(named)}"
            )
        named = set(layout._vias_found)
        found.append(layout.cell.fingerprint())
    return found[0], found[1]


# The lines that `relabelling` can rename: two letters, the first from "q"
# down to "a".
_LINES = 17 * 26


def relabelling(*pictures: str) -> dict[str, str]:
    """New names for the header letters and the line names of ``pictures``,
    which a block composes, so that each kind sorts the other way round:
    the letters among themselves, and the lines' names, each as long as
    before, so that the margin keeps its width. Rows keep theirs: they name
    the placed rows."""
    letters: set[str] = set()
    lines: set[str] = set()
    rows: set[str] = set()
    for text in pictures:
        picture = parse(text)
        letters |= set(picture.header.values())
        lines |= set(picture.line_names.values())
        rows |= {band.name for band in picture.bands}
    ordered = sorted(letters)
    names = dict(zip(ordered, reversed(ordered), strict=True))
    # An overlay names the line that it draws on as the picture below does,
    # where that may be a row's. The new names' first two letters count
    # down from "qz" to "aa", which the rest, x's, doesn't reorder.
    renamed = sorted(lines - rows)
    if len(renamed) > _LINES:
        raise ValueError(
            f"relabelling renames at most {_LINES} lines, not {len(renamed)}"
        )
    for k, name in enumerate(renamed):
        if len(name) < 2:
            raise ValueError(
                f"relabelling can't rename line {name!r}: it renames a line "
                "with two letters or more, keeping its length"
            )
        first, second = divmod(k, 26)
        new = (chr(ord("q") - first) + chr(ord("z") - second)).ljust(len(name), "x")
        if new in rows:
            raise ValueError(f"relabelling would rename line {name!r} as row {new!r}")
        names[name] = new
    return names


def relabelled(text: str, names: Mapping[str, str]) -> str:
    """The picture ``text`` with its header letters and line names renamed
    by ``names``: what an author gets by relabelling columns and lines."""
    lines = textwrap.dedent(text).strip("\n").splitlines()
    picture = parse(text)
    out: list[str] = []
    for i, line in enumerate(lines):
        code, mark, comment = line.partition("#")
        if i == 0 and picture.header:
            code = "".join(
                names.get(ch, ch) if col >= picture.margin else ch
                for col, ch in enumerate(code)
            )
        elif code and not code[0].isspace():
            word = code.split()[0]
            new = names.get(word, word)
            assert len(new) == len(word), (word, new)
            code = new + code[len(word) :]
        out.append(code + mark + comment)
    return "\n" + "\n".join(out) + "\n"


def relabelled_symmetry(symmetry: Symmetry, names: Mapping[str, str]) -> Symmetry:
    """``symmetry`` declared over the columns and lines that ``names``
    renames: its pairs, its centre and its lines (rows and nets keep their
    names)."""
    within = symmetry.within
    return replace(
        symmetry,
        pairs={names.get(a, a): names.get(b, b) for a, b in symmetry.pairs.items()},
        center=names.get(symmetry.center, symmetry.center)
        if symmetry.center is not None
        else None,
        within=(names.get(within[0], within[0]), names.get(within[1], within[1]))
        if within is not None
        else None,
    )


def relabelled_name(name: str, names: Mapping[str, str]) -> str:
    """The name of a picture's element, as the expansion names it
    (ic/ledare/docs/pictures.md, "How elements are named"), once ``names``
    relabels the picture's columns and lines: a via's, a bend's or a
    landing's cell, its column and its line, each a name and how far from
    it (`via.E.sink1+3`, `landing.A.tail+1`); any other keeps its name, as
    one after a row and a bundle does (`sink1.f1.sd.access.5.via`)."""
    kind, *parts = name.split(".")
    if kind not in ("via", "bend", "landing") or len(parts) < 2:
        return name

    def renamed(part: str) -> str:
        base, plus, rest = part.partition("+")
        return names.get(base, base) + plus + rest

    return ".".join([kind, renamed(parts[0]), renamed(parts[1]), *parts[2:]])


def relabelled_statements(
    statements: Sequence[Stated], names: Mapping[str, str]
) -> tuple[Stated, ...]:
    """``statements`` with the vias that they name (`single_cuts`'s `at`)
    named as the picture relabelled by ``names`` names them
    (`relabelled_name`)."""
    return renamed_statements(statements, lambda via: relabelled_name(via, names))


def relabelled_fingerprints(
    draws: Callable[[Sequence[str], Sequence[Symmetry], Mapping[str, str]], str],
    pictures: Sequence[str],
    symmetry: Sequence[Symmetry],
    names: Mapping[str, str],
) -> tuple[str, str]:
    """The fingerprints of what ``draws`` draws from a block's ``pictures``
    and ``symmetry``, and from them relabelled by ``names``: ``draws`` is
    given the relabelling too, none for the first, so that it states the
    vias that keep one cut as the picture names them
    (`relabelled_statements`)."""
    return draws(pictures, symmetry, {}), draws(
        [relabelled(text, names) for text in pictures],
        [relabelled_symmetry(s, names) for s in symmetry],
        names,
    )
