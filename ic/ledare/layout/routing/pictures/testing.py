"""For tests of a block's pictures: the edits that the edit tools accept
leave what the block's routing says unchanged, or are pinned.

The tools check an edit against the one picture they edit (editing.py), not
against the pictures it is stacked with or overlaid on, nor against symmetry
declarations. ``edit_outcomes`` makes every edit of one line or column that
they accept, at every position of each picture constant, composes the edited
constant as the block composes it, and expands it on the block's rows with
the block's symmetry declarations. Through the names that the edit moved, it
compares:

- the routing graph but its correspondences, up to orders that the orders
  before imply;
- the order that the picture states between any two drawn objects
  (``Expansion.relate``), from which ``draw`` completes the orders that the
  lowering can't prove;
- the symmetry check's correspondences and its report.

It doesn't lower the edited pictures, which would take minutes per block:
the lowering reads the graph, and ``draw`` the picture's orders. Lowering
every edit that keeps all three, of the four picture blocks on both PDKs,
drew the same geometry as before (!116).

``assert_edits_keep_routing`` asserts the result for a block's test: no edit
may change the graph or the picture's orders, and how many edits each
constant takes, with which verdict, is pinned, with the edits that change
what the symmetry check finds and those that add an order only a wire at
its ends implies.
"""

from __future__ import annotations

import inspect
import re
import textwrap
import unittest
from bisect import bisect_left, bisect_right
from collections import Counter
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, fields, replace
from functools import cached_property
from itertools import accumulate, combinations, pairwise
from types import ModuleType
from typing import Literal

from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures.editing import Edited, Operation, edited
from ic.ledare.layout.routing.pictures.expansion import Expansion, Symmetry
from ic.ledare.layout.routing.pictures.picture import (
    Cell,
    Picture,
    PictureError,
    overlay,
    parse,
    stack,
)
from ic.ledare.layout.routing.pictures.sources import Source, pictures

# A generated name that carries a position, as the expansion writes it
# (via.L8C46): a wire by its first cell, the end of a wire that ends at no
# node by that end's cell (an arrow's too), the others by their node's cell.
_POSITIONED = re.compile(r"\b(?:via|bend|landing|wire|end|edge)\.L\d+C\d+(?![0-9])")
# A position on its own, as the symmetry check's report places an element.
_PLACED = re.compile(r"(?<![\w.])L\d+C\d+(?![0-9])")

# How a block expands its composed picture on its rows, with the symmetry
# declarations given.
Expand = Callable[[Picture, Sequence[Symmetry]], Expansion]
# An object's lines and columns in the picture: first, last, first, last.
Extent = tuple[int, int, int, int]


@dataclass(frozen=True)
class Composition:
    """How a block puts its routing picture together from its constants:
    ``stacked`` one above the other (``stack``; one constant is parsed as
    it is), and ``top``, if any, drawn over them (``overlay``), each with
    the layer defaults that its ``parse`` call gives."""

    stacked: tuple[str, ...]
    top: str | None = None

    @property
    def names(self) -> tuple[str, ...]:
        return self.stacked + ((self.top,) if self.top is not None else ())

    def picture(self, sources: Mapping[str, Source]) -> Picture:
        return _Parsed.of(self, sources).whole()

    def __str__(self) -> str:
        stacked = " + ".join(self.stacked)
        return stacked if self.top is None else f"{stacked} under {self.top}"


@dataclass(frozen=True)
class _Parsed:
    """A composition's pictures: each constant's own, and, composed when
    asked for, the stacked picture and the whole."""

    composition: Composition
    sources: Mapping[str, Source]
    own: Mapping[str, Picture]

    @staticmethod
    def of(
        composition: Composition,
        sources: Mapping[str, Source],
        known: _Parsed | None = None,
        changed: str = "",
    ) -> _Parsed:
        """Parsed from ``sources``, or, but for ``changed``, ``known``'s."""
        own = {
            name: known.own[name]
            if known is not None and name != changed
            else sources[name].parsed()
            for name in composition.names
        }
        return _Parsed(composition, sources, own)

    @cached_property
    def below(self) -> Picture:
        stacked = self.composition.stacked
        if len(stacked) == 1:
            return self.own[stacked[0]]
        first = self.sources[stacked[0]]
        return parse(
            stack(*(self.sources[name].text for name in stacked)),
            horizontal=first.horizontal,
            vertical=first.vertical,
        )

    @property
    def top(self) -> Picture | None:
        top = self.composition.top
        return self.own[top] if top is not None else None

    def whole(self) -> Picture:
        return self.below if self.top is None else overlay(self.below, self.top)


Verdict = Literal["same", "symmetry", "misaligned", "changed", "error"]
VERDICTS: tuple[Verdict, ...] = ("same", "symmetry", "misaligned", "changed", "error")


@dataclass(frozen=True)
class Outcome:
    """What one accepted edit did to the block's expansion:

    - ``same``: the graph is the one before, its names moved with the edit,
      up to orders that the orders before imply, and so are the orders that
      the picture states between drawn objects, the correspondences and the
      symmetry check's report;
    - ``symmetry``: as ``same``, but the correspondences or the symmetry
      check's report differ, or the symmetry declarations refuse the edited
      picture, as ``detail`` says: a line or a column inserted inside a
      symmetric region can move its axis. The tools don't check edits
      against the declarations, so a block's test pins these edits;
    - ``misaligned``: the edit moved its picture against a picture that it
      is stacked with or overlaid on, and the composition or the expansion
      refused it, as documented;
    - ``changed``: the graph or the picture's orders differ, as ``detail``
      says;
    - ``error``: an edit that kept its picture aligned failed to expand.

    ``tolerated`` lists the orders that the edit added which the orders
    before imply only where a wire stands at its ends: true of its centre
    line, but the lowering orders every footprint of a wire, its ends'
    included, so a block's test pins them.
    """

    picture: str
    operation: Operation
    at: int
    verdict: Verdict
    detail: str = ""
    tolerated: tuple[str, ...] = ()

    def __str__(self) -> str:
        where = f"{self.picture} {self.operation} at {self.at}: {self.verdict}"
        tolerated = (
            f" (tolerating {', '.join(self.tolerated)})" if self.tolerated else ""
        )
        return where + tolerated + (f": {self.detail}" if self.detail else "")


def edit_outcomes(
    sources: Sequence[Source],
    composition: Composition,
    expand: Expand,
    symmetry: Sequence[Symmetry] = (),
) -> list[Outcome]:
    """What each edit of one line or column that the tools accept on a
    constant of ``composition``, at every position, does to the expansion
    that ``expand`` gives for the composed picture with the declarations
    ``symmetry``.

    Generated names carry positions, so the expansion before the edit is
    compared with each name moved as the edit moved its element. An order
    that the edit adds is no change where the orders before it imply it.
    """
    found = {source.name: source for source in sources}
    before = _Parsed.of(composition, found)
    whole = before.whole()
    expansion = expand(whole, symmetry)
    # Without the declarations, for an edit that they refuse.
    plain = expand(whole, ()) if symmetry else expansion
    outcomes: list[Outcome] = []
    for name in composition.names:
        source = found[name]
        width = max(len(line) for line in before.own[name].lines)
        lines = len(before.own[name].lines)
        positions: list[tuple[Operation, int]] = [
            *(("insert_columns", at) for at in range(1, width + 2)),
            *(("delete_columns", at) for at in range(1, width + 1)),
            *(("insert_lines", at) for at in range(1, lines + 1)),
            *(("delete_lines", at) for at in range(1, lines + 1)),
        ]
        for operation, at in positions:
            try:
                edit = edited(
                    operation,
                    source.text,
                    at,
                    horizontal=source.horizontal,
                    vertical=source.vertical,
                )
            except PictureError:
                continue  # refused
            changed = {**found, name: replace(source, text=edit.text)}
            after = _Parsed.of(composition, changed, before, name)
            lift = _Lift(composition, before, after, name, edit)
            refused: PictureError | None = None
            try:
                picture = after.whole()
                try:
                    now = expand(picture, symmetry)
                except PictureError as error:
                    if not symmetry:
                        raise
                    # Do the symmetry declarations refuse it?
                    now, refused = expand(picture, ()), error
            except PictureError as error:
                verdict: Verdict = "error" if lift.aligned() else "misaligned"
                outcomes.append(Outcome(name, operation, at, verdict, str(error)))
                continue
            renamed = lift.renaming(whole, picture)
            compared: tuple[Verdict, str, tuple[str, ...]]
            if refused is None:
                compared = _compared(expansion, now, renamed)
            else:
                compared = _compared(plain, now, renamed)
                if compared[0] == "same":
                    compared = ("symmetry", str(refused), compared[2])
            outcomes.append(Outcome(name, operation, at, *compared))
    return outcomes


def summary(composition: Composition, outcomes: Sequence[Outcome]) -> str:
    """What a block's test pins of the outcomes on one composition: for each
    constant, how many accepted edits got each verdict, which edits change
    what the symmetry check finds, and which add tolerated orders."""
    out = [f"{composition}\n"]
    for name in composition.names:
        own = [o for o in outcomes if o.picture == name]
        counts = Counter(o.verdict for o in own)
        tally = ", ".join(f"{counts[v]} {v}" for v in VERDICTS if counts[v])
        out.append(f"  {name}: {tally or 'no edit accepted'}\n")
        edits: dict[Operation, list[int]] = {}
        for o in own:
            if o.verdict == "symmetry":
                edits.setdefault(o.operation, []).append(o.at)
        if edits:
            listed = ", ".join(f"{op} {_spans(ats)}" for op, ats in edits.items())
            out.append(f"    symmetry: {listed}\n")
        for o in own:
            if o.tolerated:
                said = ", ".join(o.tolerated)
                out.append(f"    tolerated: {o.operation} {o.at}: {said}\n")
    return "".join(out)


def assert_edits_keep_routing(
    test: unittest.TestCase,
    module: ModuleType,
    compositions: Sequence[tuple[Composition, Picture]],
    expand: Expand,
    *,
    symmetry: Sequence[Symmetry] = (),
    expected: str,
) -> None:
    """Assert that every edit of one line or column that the tools accept on
    a picture of ``module`` keeps the graph and the picture's orders that
    ``expand`` gives with ``symmetry``, or moves the picture against one it
    is composed with and is refused when they are composed or expanded; and
    that the outcomes are the ``summary`` of each composition in
    ``expected``. Each composition comes with the picture the block
    composes, which it must give, and together they must use every picture
    that the tools find in ``module``."""
    found = pictures(inspect.getsource(module))
    test.assertEqual(
        {source.name for source in found},
        {name for composition, _ in compositions for name in composition.names},
    )
    by_name = {source.name: source for source in found}
    summaries: list[str] = []
    pinned: list[str] = []
    for composition, drawn in compositions:
        outcomes: list[Outcome] = []
        with test.subTest(composition=str(composition)):
            test.assertEqual(composition.picture(by_name), drawn)
            outcomes = edit_outcomes(found, composition, expand, symmetry)
            wrong = [o for o in outcomes if o.verdict in ("changed", "error")]
            test.assertEqual([str(outcome) for outcome in wrong], [])
        summaries.append(summary(composition, outcomes))
        pinned += [
            f"{composition}: {o}"
            for o in outcomes
            if o.verdict == "symmetry" or o.tolerated
        ]
    test.assertEqual(
        "".join(summaries),
        textwrap.dedent(expected).lstrip("\n"),
        "What each pinned edit did:\n" + "\n".join(pinned),
    )


class _Lift:
    """Where an edit of one constant moves the composed picture's cells."""

    def __init__(
        self,
        composition: Composition,
        before: _Parsed,
        after: _Parsed,
        name: str,
        edit: Edited,
    ) -> None:
        self.composition = composition
        self.before = before
        self.after = after
        self.edited = name
        self.edit = edit
        # Each stacked picture, and where its lines start before and after.
        self.starts: list[tuple[str, int, int]] = []
        old = new = 0
        for stacked in composition.stacked:
            self.starts.append((stacked, old, new))
            old += len(before.own[stacked].lines)
            new += len(after.own[stacked].lines)

    def own(self, name: str, cell: Cell) -> Cell | None:
        return self.edit.move(cell) if name == self.edited else cell

    def stacked(self, cell: Cell) -> Cell | None:
        """A cell of the stacked pictures, moved with its own picture."""
        name, old, new = next(s for s in reversed(self.starts) if s[1] <= cell[0])
        moved = self.own(name, (cell[0] - old, cell[1]))
        return None if moved is None else (moved[0] + new, moved[1])

    def overlaid(self) -> tuple[dict[int, int], dict[int, int] | None]:
        """The overlay's lines, by the stacked line each stands over, before
        the edit and, if it can still be composed, after."""
        before = _over(self.before.below, self.before.top)
        assert before is not None
        return before, _over(self.after.below, self.after.top)

    def aligned(self) -> bool:
        """Whether the edit kept its picture where the others meet it: in
        the columns that another picture of the composition names, and,
        for an overlay, its lines over the same lines below and its columns
        on lines below that follow on."""
        others = {
            name
            for other, picture in self.before.own.items()
            if other != self.edited
            for name in picture.header.values()
        }

        def shared(parsed: _Parsed) -> dict[str, int]:
            header = parsed.own[self.edited].header
            return {name: col for col, name in header.items() if name in others}

        # Stacking checks only these, so the stack composes past here.
        if shared(self.before) != shared(self.after):
            return False
        if self.composition.top is None:
            return True
        lines, now = self.overlaid()
        if now is None:
            return False
        # Column -1 is left of the picture: no edit deletes it.
        for line, below in lines.items():
            moved = self.own(self.composition.top, (line, -1))
            under = self.stacked((below, -1))
            if moved is None or under is None or now.get(moved[0]) != under[0]:
                return False
        # A line that came in below between two lines that a column of the
        # overlay stands on, or one of the overlay's own that comes to stand
        # on a line with the next, which overlay() refuses.
        top = self.after.top
        assert top is not None
        for run in top.runs:
            if not run.horizontal:
                ends = [c for c in (run.start, *run.cells, run.end) if c is not None]
                if any(now[b[0]] != now[a[0]] + 1 for a, b in pairwise(ends)):
                    return False
        return True

    def renaming(self, whole: Picture, after: Picture) -> Callable[[str], str]:
        """The names of ``whole``'s expansion, moved as the edit moved their
        elements in ``after``: a node to where the edit moved its cell, a
        run's first and last cells to those of the run its cells are in
        after the edit, which it may have grown or shortened. The positions
        that the symmetry check's report gives on their own, of nodes, free
        ends and ports, move with them."""
        lines, now = self.overlaid()
        top_line = {below: line for line, below in lines.items()}

        def lift(cell: Cell, overlaid: bool) -> Cell | None:
            if not overlaid:
                return self.stacked(cell)
            assert self.composition.top is not None and now is not None
            moved = self.own(self.composition.top, (top_line[cell[0]], cell[1]))
            if moved is None or moved[0] not in now:
                return None
            return (now[moved[0]], moved[1])

        moved: dict[str, str] = {}

        def put(kind: str, cell: Cell, to: Cell | None) -> None:
            # Two elements at one position that go different ways can't be
            # told apart by name: no name that uses it can be the same.
            key = f"{kind}.{_at(cell)}" if kind else _at(cell)
            value = _at(to) if to is not None else "deleted"
            value = f"{kind}.{value}" if kind else value
            if moved.setdefault(key, value) != value:
                moved[key] = f"{kind}.ambiguous" if kind else "ambiguous"

        for cell, node in whole.nodes.items():
            for kind in ("via", "bend", "landing", ""):
                put(kind, cell, lift(cell, node.overlaid))
        for label in whole.labels:
            if label.kind == "port":
                cell = (label.line, label.start)
                put("", cell, lift(cell, label.overlaid))
        # Runs of an overlay and below it may share cells, on other layers.
        runs = {(r.horizontal, r.layer, c): r for r in after.runs for c in r.cells}
        for run in whole.runs:
            cells = (lift(cell, run.overlaid) for cell in run.cells)
            became = {
                runs.get((run.horizontal, run.layer, cell))
                for cell in cells
                if cell is not None
            }
            now_run = became.pop() if len(became) == 1 else None
            first = now_run.first if now_run is not None else None
            last = now_run.last if now_run is not None else None
            put("wire", run.first, first)
            for kind in ("end", "edge", ""):
                if run.start is None:
                    put(kind, run.first, first)
                if run.end is None:
                    put(kind, run.last, last)

        def rename(text: str) -> str:
            text = _POSITIONED.sub(lambda match: moved[match.group(0)], text)
            return _PLACED.sub(lambda match: moved[match.group(0)], text)

        return rename


def _over(below: Picture, top: Picture | None) -> dict[int, int] | None:
    """The line below each of ``top``'s lines, matched as ``overlay`` matches
    them: by name, and the lines after a named one following it; None where
    ``overlay`` can't match them."""
    if top is None:
        return {}
    named = {name: line for line, name in below.line_names.items()}
    named.update({band.name: band.lines[0] for band in below.bands})
    lines: dict[int, int] = {}
    anchor: tuple[int, int] | None = None
    for line in range(len(top.lines)):
        name = top.line_names.get(line)
        if name is not None:
            if name not in named:
                return None
            anchor = (line, named[name])
        if anchor is None:
            return None
        lines[line] = anchor[1] + line - anchor[0]
    return lines


def _at(cell: Cell) -> str:
    return f"L{cell[0] + 1}C{cell[1] + 1}"


def _spans(numbers: Sequence[int]) -> str:
    """Ascending numbers, runs of consecutive ones as ``first-last``."""
    runs: list[list[int]] = []
    for n in numbers:
        if runs and n == runs[-1][-1] + 1:
            runs[-1].append(n)
        else:
            runs.append([n])
    return " ".join(
        f"{run[0]}-{run[-1]}" if len(run) > 2 else " ".join(map(str, run))
        for run in runs
    )


def _compared(
    before: Expansion, after: Expansion, rename: Callable[[str], str]
) -> tuple[Verdict, str, tuple[str, ...]]:
    """The verdict on an expansion after an edit, against the one before
    it with its names renamed, with the detail and the tolerated orders."""
    changes, tolerated = _differences(
        replace(before.graph, correspondences=()),
        replace(after.graph, correspondences=()),
        rename,
    )
    changes += _relations(before, after, rename)
    if changes:
        return "changed", "; ".join(changes), tolerated
    found = _correspondences(before.graph, after.graph, rename)
    old = Counter(rename(problem) for problem in before.asymmetric)
    new = Counter(after.asymmetric)
    if old != new:
        lost, gained = sorted((old - new).elements()), sorted((new - old).elements())
        found.append(f"asymmetric: lost {lost}, gained {gained}")
    return ("symmetry" if found else "same"), "; ".join(found), tolerated


def _differences(
    before: Graph, after: Graph, rename: Callable[[str], str]
) -> tuple[list[str], tuple[str, ...]]:
    """How graph ``after`` differs from ``before`` with its names renamed,
    field by field, and the orders it adds that the orders before imply only
    where a wire stands at its ends. An added order that they imply is no
    difference."""
    problems: list[str] = []
    tolerated: list[str] = []
    for field in fields(before):
        old = Counter(rename(repr(v)) for v in getattr(before, field.name))
        new = Counter(repr(v) for v in getattr(after, field.name))
        lost, gained = sorted((old - new).elements()), sorted((new - old).elements())
        if field.name == "orders" and gained:
            orders = [
                SpatialOrder(o.direction, tuple(map(rename, o.items)), rename(o.name))
                for o in before.orders
            ]
            added = [o for o in after.orders if repr(o) in gained]
            added = [o for o in added if not _implied(after, orders, o, ends=False)]
            tolerated += [_said(o) for o in added if _implied(after, orders, o)]
            gained = [repr(o) for o in added if not _implied(after, orders, o)]
        if lost or gained:
            problems.append(
                f"{field.name}: lost {len(lost)} {lost[:2]}, "
                f"gained {len(gained)} {gained[:2]}"
            )
    return problems, tuple(tolerated)


def _implied(
    graph: Graph,
    orders: Sequence[SpatialOrder],
    order: SpatialOrder,
    *,
    ends: bool = True,
) -> bool:
    """Whether ``orders`` imply ``order``: each of its steps follows from
    theirs, transitively along its axis, and, with ``ends``, where a wire is
    at its ends: a vertical wire at their x, a horizontal one at their y."""
    same: dict[str, str] = {}

    def find(name: str) -> str:
        while same.get(name, name) != name:
            name = same[name]
        return name

    for segment in graph.segments if ends else ():
        if segment.horizontal == (order.axis == "y"):
            for end in (segment.start, segment.end):
                same[find(end)] = find(segment.name)
    after: dict[str, set[str]] = {}
    for o in orders:
        if o.axis == order.axis:
            for a, b in o.edges():
                after.setdefault(find(a), set()).add(find(b))

    def reaches(a: str, b: str) -> bool:
        seen, todo = {a}, [a]
        while todo:
            for c in after.get(todo.pop(), ()):
                if c == b:
                    return True
                if c not in seen:
                    seen.add(c)
                    todo.append(c)
        return False

    return all(reaches(find(a), find(b)) for a, b in order.edges())


def _said(order: SpatialOrder) -> str:
    """An order as explain says it: ``a below b``, ``a left of b``."""
    word = " left of " if order.axis == "x" else " below "
    return ", ".join(a + word + b for a, b in order.edges())


def _correspondences(
    before: Graph, after: Graph, rename: Callable[[str], str]
) -> list[str]:
    """How each correspondence after the edit differs from the one of its
    name before, renamed: the pairs it lost and gained, its centre or its
    transform."""
    old = {c.name: c for c in before.correspondences}
    new = {c.name: c for c in after.correspondences}
    found: list[str] = []
    for name in sorted(old.keys() | new.keys()):
        was, now = old.get(name), new.get(name)
        pairs = {tuple(map(rename, p)) for p in was.pairs} if was else set()
        kept = set(now.pairs) if now else set()
        lost, gained = sorted(pairs - kept), sorted(kept - pairs)
        if lost or gained:
            found.append(
                f"{name}: {len(pairs)} pairs, now {len(kept)}: "
                f"lost {lost[:2]}, gained {gained[:2]}"
            )
        elif was and now:
            if (tuple(map(rename, was.about)), was.transform) != (
                now.about,
                now.transform,
            ):
                found.append(f"{name}: about {was.about}, now {now.about}")
    return found


def _relations(
    before: Expansion, after: Expansion, rename: Callable[[str], str]
) -> list[str]:
    """Two drawn objects between which the picture states another order
    after the edit (``Expansion.relate``), if any."""
    both: list[tuple[str, Extent, Extent]] = []
    for name, extent in before.extents.items():
        now = after.extents.get(rename(name))
        if now is not None:
            both.append((name, extent, now))
    # Quick: no object ends before another begins, along lines or along
    # columns, after the edit but not before or before but not after.
    if _kept(both, 0, 1) and _kept(both, 2, 3):
        return []
    # Relate compares columns only where lines overlap: compare each pair.
    for (a, _, _), (b, _, _) in combinations(both, 2):
        was, now = before.relate(a, b), after.relate(rename(a), rename(b))
        old = rename(_said(was)) if was is not None else None
        new = _said(now) if now is not None else None
        if old != new:
            old = old or f"nothing between {rename(a)} and {rename(b)}"
            return [f"the picture orders {old}, now {new or 'nothing'}"]
    return []


def _kept(both: Sequence[tuple[str, Extent, Extent]], first: int, last: int) -> bool:
    """Whether the objects of which one ends (at ``last``) before the other
    begins (at ``first``) are the same before and after the edit."""
    # Those that end before another begins, before the edit, still do.
    ends = sorted((old[last], new[last]) for _, old, new in both)
    keys = [old for old, _ in ends]
    highest = list(accumulate((new for _, new in ends), max))
    for _, old, new in both:
        k = bisect_left(keys, old[first])
        if k and highest[k - 1] >= new[first]:
            return False
    # Those that don't, still don't.
    begins = sorted((old[first], new[first]) for _, old, new in both)
    keys = [old for old, _ in begins]
    highest = list(accumulate((new for _, new in begins), max))
    for _, old, new in both:
        k = bisect_right(keys, old[last])
        if k and highest[k - 1] > new[last]:
            return False
    return True
