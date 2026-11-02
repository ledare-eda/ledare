"""For tests of a block's pictures: the edits that the edit tools accept
leave what the block's routing says unchanged, or are pinned.

The tools check an edit against the one picture they edit (editing.py), not
against the pictures it is stacked with or overlaid on, nor against symmetry
declarations. ``edit_outcomes`` makes every edit of one line or column that
they accept, at every position of each picture constant, and every move of
a column that holds something to every place and every swap of two such
columns: in each constant, and, where the block composes several, in all of
them alike. It composes the edited constants as the block composes them, and
expands the result on the block's rows with the block's symmetry
declarations. Through the names that the edit moved, it compares:

- the routing graph but its correspondences, up to orders that the orders
  before imply;
- the order that the picture states between any two drawn objects
  (``Expansion.relate``), from which ``draw`` completes the orders that the
  lowering can't prove;
- the symmetry check's correspondences and its report.

A move or a swap of columns may change the orders, and the picture's
orders, between what went along with a moved column and what it passed
(``_Exempt``), and nothing else.

It doesn't lower the edited pictures, which would take minutes per block:
the lowering reads the graph, and ``draw`` the picture's orders. Lowering
every edit that keeps all three, of the four picture blocks on both PDKs,
drew the same geometry as before (!116).

``assert_edits_keep_routing`` asserts the result for a block's test: no edit
may change the graph or the picture's orders, and how many edits, moves and
swaps each constant takes, with which verdict, is pinned, with those that
change what the symmetry check finds and those that add an order only a
wire at its ends implies. A block whose check takes long splits it between
two test classes, which ``tools/python/sharded_unittest.py`` deals to shards
of their own where the test's ``shard_count`` gives each one, each trying
one kind of edit (``only``): the edits of lines and columns, or the moves
and swaps.
"""

from __future__ import annotations

import hashlib
import inspect
import re
import textwrap
import unittest
from bisect import bisect_left, bisect_right
from collections import Counter
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, fields, replace
from functools import cached_property
from itertools import accumulate, combinations, pairwise
from types import ModuleType
from typing import Literal

from ic.ledare.layout.routing.graph import Graph, Via
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures.editing import Edited, Operation, edited
from ic.ledare.layout.routing.pictures.expansion import (
    Expansion,
    Symmetry,
    ends_unheld,
)
from ic.ledare.layout.routing.pictures.picture import (
    Cell,
    Picture,
    PictureError,
    Run,
    overlay,
    parse,
    stack,
)
from ic.ledare.layout.routing.pictures.sources import Source, pictures

# A word of a text about an expansion that may be a name: a routing
# object's name, in a repr of the graph's objects, an order or the symmetry
# check's report. Names hold no spaces, quotes, commas or brackets.
_NAME = re.compile(r"[^\s,;()'\"=]+")

# How a block expands its composed picture on its rows, with the symmetry
# declarations given.
Expand = Callable[[Picture, Sequence[Symmetry]], Expansion]
# An object's lines and columns in the picture: first, last, first, last.
Extent = tuple[int, int, int, int]
# The picture of an outcome whose move or swap was made in every constant of
# the composition alike.
ALIKE = "all alike"
# A kind of edit that the check tries: an edit of one line or column, or a
# move or a swap of columns.
Kind = Literal["lines and columns", "moves and swaps"]


@dataclass(frozen=True)
class Composition:
    """How a block puts its routing picture together from its constants:
    ``stacked`` one above the other (``stack``; one constant is parsed as
    it is), and ``top``, if any, drawn over them (``overlay``): a constant,
    or several, each drawn over the composition of those before it, as
    ``overlay(overlay(below, first), second)`` draws them; each with the
    layer defaults that its ``parse`` call gives."""

    stacked: tuple[str, ...]
    top: str | tuple[str, ...] | None = None

    def __post_init__(self) -> None:
        # One form for one composition, a tuple, so that compositions that
        # print alike are equal and hash alike, as declarations by
        # composition are looked up.
        top = self.top
        overlays = () if top is None else (top,) if isinstance(top, str) else top
        object.__setattr__(self, "top", tuple(overlays))

    @property
    def overlays(self) -> tuple[str, ...]:
        """The constants drawn over the stacked ones, in the order drawn."""
        return self.top if isinstance(self.top, tuple) else ()

    @property
    def names(self) -> tuple[str, ...]:
        return self.stacked + self.overlays

    def picture(self, sources: Mapping[str, Source]) -> Picture:
        return _Parsed.of(self, sources).whole()

    def __str__(self) -> str:
        return " under ".join((" + ".join(self.stacked), *self.overlays))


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
        parsed: Mapping[str, Picture] | None = None,
    ) -> _Parsed:
        """Parsed from ``sources``, or ``known``'s but for the pictures that
        an edit changed, which its check ``parsed``."""
        parsed = parsed or {}
        own = {
            name: parsed[name]
            if name in parsed
            else known.own[name]
            if known is not None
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

    def whole(self) -> Picture:
        picture = self.below
        for name in self.composition.overlays:
            picture = overlay(picture, self.own[name])
        return picture


Verdict = Literal["same", "symmetry", "misaligned", "unchecked", "changed", "error"]
VERDICTS: tuple[Verdict, ...] = (
    "same",
    "symmetry",
    "misaligned",
    "unchecked",
    "changed",
    "error",
)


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
      refused it, as documented; or a move or a swap made in all constants
      alike made them meet in a way that composing them refuses (an
      overlay's bend on a run below), which the tools don't check;
    - ``unchecked``: a move or a swap in one constant moved what it draws
      against what another constant draws on the same lines, and the
      composition takes it but says something else: what the tools, which
      check one constant, don't check. A block's test pins these;
    - ``changed``: the graph or the picture's orders differ, as ``detail``
      says. A block's test pins these too, each with why the change is the
      picture's (a swap that changes which column a row faces on every
      layer, say), so that a new one fails it;
    - ``error``: an edit that kept its picture aligned failed to expand.

    ``tolerated`` lists the orders that the edit added which the orders
    before imply only where a wire stands at its ends, and, for a move or a
    swap, those it lost which the orders after imply only so: true of its
    centre line, but the lowering orders every footprint of a wire, its
    ends' included, so a block's test pins them. A move or a swap has
    ``to``, its other column. ``picture`` is ``ALIKE`` where the edit was
    made in every constant of the composition, a move or a swap, or in each
    where it falls, an edit of a line or a column, whose ``at`` then counts
    the composed picture's lines. ``change`` is the first difference of a
    changed or unchecked outcome without the names, which an edit may
    change where they fall back to positions: which field of the graph lost
    and gained how many, or the picture's orders.
    """

    picture: str
    operation: Operation
    at: int
    verdict: Verdict
    detail: str = ""
    tolerated: tuple[str, ...] = ()
    to: int | None = None
    change: str = ""

    @property
    def where(self) -> str:
        return f"{self.at}" if self.to is None else f"{self.at}>{self.to}"

    def __str__(self) -> str:
        where = f"{self.picture} {self.operation} at {self.where}: {self.verdict}"
        tolerated = (
            f" (tolerating {', '.join(self.tolerated)})" if self.tolerated else ""
        )
        return where + tolerated + (f": {self.detail}" if self.detail else "")


def completed_digest(orders: Iterable[SpatialOrder]) -> tuple[str, str]:
    """A digest of the orders that draw completed, sorted, which a block's
    test pins where they are too many to list; and the list, for its
    message, to re-pin from."""
    listed = sorted((o.direction, o.items, o.layers) for o in orders)
    text = "\n".join(map(repr, listed))
    return hashlib.sha256(text.encode()).hexdigest()[:16], text


def edit_outcomes(
    sources: Sequence[Source],
    composition: Composition,
    expand: Expand,
    symmetry: Sequence[Symmetry] = (),
    only: Kind | None = None,
) -> list[Outcome]:
    """What each edit of one line or column that the tools accept on a
    constant of ``composition``, at every position, and each move and swap
    of the columns that hold something (``movable_columns``), in each
    constant and in all alike (an edit of a line or a column in each
    constant where it falls, see ``_alike``), does to the expansion that
    ``expand`` gives for the composed picture with the declarations
    ``symmetry``; with ``only``, each edit of that kind alone.

    The expansion before the edit is compared with each of its names as the
    expansion after it names the element that the edit moved: most stay the
    same, but one that falls back to positions may change (see naming.py).
    An order that the edit adds is no change where the orders before it
    imply it. A
    move or a swap may also lose an order that the orders after it imply,
    and lose or add an order between what went along with a moved column
    and what it passed (``_Exempt``).
    """
    found = {source.name: source for source in sources}
    before = _Parsed.of(composition, found)
    whole = before.whole()
    expansion = expand(whole, symmetry)
    # Without the declarations, for an edit that they refuse: without them,
    # nothing holds the ends at nothing.
    plain = expansion
    if symmetry:
        with ends_unheld():
            plain = expand(whole, ())
    outcomes: list[Outcome] = []
    for names, operation, at, to, positions in _tries(composition, before, only):
        edits: dict[str, Edited] = {}
        try:
            for name in names:
                source = found[name]
                edits[name] = edited(
                    operation,
                    source.text,
                    positions[name],
                    to=to,
                    horizontal=source.horizontal,
                    vertical=source.vertical,
                )
        except PictureError:
            continue  # refused
        if not edits:
            continue
        picture_name = names[0] if len(names) == 1 else ALIKE
        changed = {
            **found,
            **{name: replace(found[name], text=e.text) for name, e in edits.items()},
        }
        after = _Parsed.of(
            composition,
            changed,
            before,
            parsed={name: e.picture for name, e in edits.items()},
        )
        lift = _Lift(composition, before, after, edits)
        refused: PictureError | None = None
        composed = False
        try:
            picture = after.whole()
            composed = True
            try:
                now = expand(picture, symmetry)
            except PictureError as error:
                if not symmetry:
                    raise
                # Do the symmetry declarations refuse it?
                with ends_unheld():
                    now, refused = expand(picture, ()), error
        except PictureError as error:
            # Composing pictures moved alike may meet what neither drew
            # alone, as an overlay's bend on a run below.
            alike = len(names) > 1 and not composed
            aligned = lift.aligned() and not alike
            verdict: Verdict = "error" if aligned else "misaligned"
            outcomes.append(
                Outcome(picture_name, operation, at, verdict, str(error), to=to)
            )
            continue
        base = expansion if refused is None else plain
        renamed = lift.renaming(whole, base, picture, now)
        exempt = None
        if to is not None:
            exempt = lift.exempt(base, now, renamed, (whole, picture))
        verdict, detail, tolerated, change = _compared(base, now, renamed, exempt)
        if refused is not None and verdict == "same":
            verdict, detail = "symmetry", str(refused)
        if verdict == "changed" and to is not None and not lift.aligned():
            verdict = "unchecked"
        outcomes.append(
            Outcome(picture_name, operation, at, verdict, detail, tolerated, to, change)
        )
    return outcomes


def movable_columns(picture: Picture) -> list[int]:
    """The columns of ``picture``, counted from 1, that hold something a move
    or a swap of columns moves: a via, a bend, a vertical run or a header
    name."""
    held = {cell[1] for cell in picture.nodes} | set(picture.header)
    held |= {
        cell[1] for run in picture.runs if not run.horizontal for cell in run.cells
    }
    return sorted(col + 1 for col in held if col >= picture.margin)


# An edit to try: the constants it edits, the operation, where it is in the
# composed picture, the other column of a move or a swap, and where it is in
# each constant.
_Try = tuple[tuple[str, ...], Operation, int, int | None, Mapping[str, int]]


def _tries(
    composition: Composition, before: _Parsed, only: Kind | None = None
) -> list[_Try]:
    """The edits to try: every edit of one line or column, and every move
    and swap of the columns that hold something, in each constant; where
    the composition has several, each of them in all of them alike. With
    ``only``, those of that kind."""
    tries: list[_Try] = []
    for name in composition.names:
        own = before.own[name]
        width, lines = own.width, len(own.lines)
        tries += [
            ((name,), operation, at, None, {name: at})
            for operation, last in (
                ("insert_columns", width + 1),
                ("delete_columns", width),
                ("insert_lines", lines),
                ("delete_lines", lines),
            )
            for at in range(1, last + 1)
        ]
        tries += _moves((name,), [own])
    if len(composition.names) > 1:
        tries += _alike(composition, before)
        tries += _moves(composition.names, list(before.own.values()))
    return [t for t in tries if only in (None, _kind(t[1]))]


def _kind(operation: Operation) -> Kind:
    moves = ("move_column", "swap_columns")
    return "moves and swaps" if operation in moves else "lines and columns"


def _alike(composition: Composition, before: _Parsed) -> list[_Try]:
    """Every edit of one line or column of the composed picture, made in
    each constant where it falls, as a block's author edits a composition
    without moving its pictures against each other: a column in every
    constant that reaches it, as they share columns; a line in the stacked
    constant that holds it, and in each overlay where its lines go on
    across it. A line inserted goes in before an overlay's first line that
    it moves, unless that is the overlay's first or comes after a gap,
    where a named line follows its name; a line deleted, with each
    overlay's line drawn on it. An overlay names only lines that the
    stacked pictures name, and the tools refuse to delete a named line, so
    no such deletion is taken. An edit that falls in one constant only is
    that constant's own, tried already."""
    own = before.own
    tries: list[_Try] = []
    width = max(picture.width for picture in own.values())
    for operation, last in (("insert_columns", width + 1), ("delete_columns", width)):
        for at in range(1, last + 1):
            positions = {
                name: at for name, picture in own.items() if at <= picture.width
            }
            if len(positions) > 1:
                tries.append((tuple(positions), operation, at, None, positions))
    starts: list[tuple[str, int]] = []
    lines = 0
    for name in composition.stacked:
        starts.append((name, lines))
        lines += len(own[name].lines)
    # Each overlay's lines are drawn on the stacked pictures' lines, an
    # overlay drawn over another's included, whose lines are theirs.
    overs = {top: _over(before.below, own[top]) or {} for top in composition.overlays}
    for operation in ("insert_lines", "delete_lines"):
        for line in range(lines):
            name, start = next(s for s in reversed(starts) if s[1] <= line)
            positions = {name: line - start + 1}
            for top, over in overs.items():
                if operation == "insert_lines":
                    moved = sorted(
                        mine for mine, below in over.items() if below >= line
                    )
                    if moved and moved[0] > 0 and over.get(moved[0] - 1) == line - 1:
                        positions[top] = moved[0] + 1
                else:
                    on = [mine for mine, below in over.items() if below == line]
                    if on:
                        positions[top] = on[0] + 1
            if len(positions) > 1:
                tries.append((tuple(positions), operation, line + 1, None, positions))
    return tries


def _moves(names: tuple[str, ...], own: Sequence[Picture]) -> list[_Try]:
    held = sorted({col for picture in own for col in movable_columns(picture)})
    width = max(picture.width for picture in own)
    moves: list[_Try] = [
        (names, "move_column", col, to, dict.fromkeys(names, col))
        for col in held
        for to in range(1, width + 2)
        if to not in (col, col + 1)
    ]
    moves += [
        (names, "swap_columns", a, b, dict.fromkeys(names, a))
        for a, b in combinations(held, 2)
    ]
    return moves


def summary(
    composition: Composition, outcomes: Sequence[Outcome], only: Kind | None = None
) -> str:
    """What a block's test pins of the outcomes on one composition: for each
    constant, and for all constants alike, how many accepted edits got each
    verdict, and how many moves and swaps did; which change what the
    symmetry check finds, which the tools don't check, and which change the
    graph or the orders, with the first thing each of the last two changes;
    and which add tolerated orders, of those that the composition takes.
    With ``only``, the outcomes of that kind of edit alone, as the first
    line says, and each constant's count is of them."""
    outcomes = [o for o in outcomes if only in (None, _kind(o.operation))]
    out = [f"{composition}" + (f" ({only} only)" if only else "") + "\n"]
    for name in (*composition.names, ALIKE):
        own = [o for o in outcomes if o.picture == name]
        moves = [o for o in own if o.to is not None]
        edits = [o for o in own if o.to is None]
        if only == "moves and swaps":
            edits, moves = moves, []
        if name != ALIKE or edits or moves:
            out.append(f"  {name}: {_tally(edits) or 'no edit accepted'}\n")
            if moves:
                out.append(f"    moves and swaps: {_tally(moves)}\n")
        for verdict in ("symmetry", "unchecked", "changed"):
            listed: dict[tuple[Operation, str], list[Outcome]] = {}
            for o in own:
                if o.verdict == verdict:
                    what = "" if verdict == "symmetry" else o.change
                    listed.setdefault((o.operation, what), []).append(o)
            if listed:
                said = ", ".join(
                    f"{op} {_listed(o)}" + (f" ({what})" if what else "")
                    for (op, what), o in listed.items()
                )
                out.append(f"    {verdict}: {said}\n")
        for o in own:
            if o.tolerated and o.verdict in ("same", "symmetry"):
                said = ", ".join(o.tolerated)
                out.append(f"    tolerated: {o.operation} {o.where}: {said}\n")
    return "".join(out)


def _listed(outcomes: Sequence[Outcome]) -> str:
    """Where outcomes of one operation were: positions, runs of consecutive
    ones as ``first-last``; for a move, each column with the places it went
    to, ``28>(27 30-37)``, and for a swap, each pair, ``29>41``."""
    if outcomes[0].operation == "swap_columns":
        return " ".join(o.where for o in outcomes)
    if outcomes[0].to is None:
        return _spans([o.at for o in outcomes])
    places: dict[int, list[int]] = {}
    for o in outcomes:
        assert o.to is not None
        places.setdefault(o.at, []).append(o.to)
    return " ".join(f"{at}>({_spans(tos)})" for at, tos in places.items())


def _tally(outcomes: Sequence[Outcome]) -> str:
    counts = Counter(o.verdict for o in outcomes)
    return ", ".join(f"{counts[v]} {v}" for v in VERDICTS if counts[v])


def assert_edits_keep_routing(
    test: unittest.TestCase,
    module: ModuleType,
    compositions: Sequence[tuple[Composition, Picture]],
    expand: Expand | Mapping[Composition, Expand],
    *,
    symmetry: Sequence[Symmetry] | Mapping[Composition, Sequence[Symmetry]] = (),
    expected: str,
    imported: Sequence[ModuleType] = (),
    only: Kind | None = None,
) -> None:
    """Assert that no edit of one line or column, and no move or swap of
    columns, that the tools accept on a picture of ``module`` fails to
    expand, and that the outcomes are the ``summary`` of each composition in
    ``expected``: which keep the graph and the picture's orders that
    ``expand`` gives with ``symmetry`` (a move or a swap but for the orders
    between what went along with a moved column and what it passed), which
    move the picture against one it is composed with, and, pinned by name,
    which change them. Each composition comes with the picture
    the block composes, which it must give, and together they must use
    every picture that the tools find in ``module``, and no other but
    pictures of ``imported``: the modules that ``module`` imports pictures
    from, as a layout in a file of its own draws over a picture of the
    default's, whose own check covers the rest of their pictures. An
    imported picture is edited in its composition as the module's own are.
    ``expand`` is the callback for every composition, or a mapping of each
    composition to its callback, so different rows, parameters or PDKs need
    no dispatch inferred from the edited picture. Like a mapping of
    ``symmetry``, it must name exactly the checked compositions.
    ``symmetry`` holds the declarations that the block expands every
    composition with, or, where it expands them with different ones, as
    two layouts in one module may, each composition's. With ``only``, it
    tries the edits of that kind alone, and ``expected`` holds their
    summary, so that two test classes, in shards of their own, can split a
    long check between them, a kind each."""
    expanders: dict[Composition, Expand]
    if isinstance(expand, Mapping):
        test.assertEqual(
            set(expand),
            {composition for composition, _ in compositions},
            "the expansion callbacks by composition must name the compositions",
        )
        expanders = dict(expand)
    else:
        expanders = {composition: expand for composition, _ in compositions}
    declarations: dict[Composition, Sequence[Symmetry]]
    if isinstance(symmetry, Mapping):
        test.assertEqual(
            set(symmetry),
            {composition for composition, _ in compositions},
            "the declarations by composition must name the compositions",
        )
        declarations = dict(symmetry)
    else:
        declarations = {composition: symmetry for composition, _ in compositions}
    own = pictures(inspect.getsource(module))
    used = {name for composition, _ in compositions for name in composition.names}
    mine = {source.name for source in own}
    borrowed = [
        source
        for other in imported
        for source in pictures(inspect.getsource(other))
        if source.name in used - mine
    ]
    found = own + borrowed
    test.assertEqual(
        {source.name for source in found},
        used,
        "the compositions must use every picture of the module, and no other "
        "but pictures of the imported modules",
    )
    by_name = {source.name: source for source in found}
    summaries: list[str] = []
    pinned: list[str] = []
    for composition, drawn in compositions:
        outcomes: list[Outcome] = []
        with test.subTest(composition=str(composition)):
            test.assertEqual(composition.picture(by_name), drawn)
            outcomes = edit_outcomes(
                found,
                composition,
                expanders[composition],
                declarations[composition],
                only,
            )
            wrong = [o for o in outcomes if o.verdict == "error"]
            test.assertEqual([str(outcome) for outcome in wrong], [])
        summaries.append(summary(composition, outcomes, only))
        pinned += [
            f"{composition}: {o}"
            for o in outcomes
            if o.verdict in ("symmetry", "unchecked", "changed") or o.tolerated
        ]
    # On a mismatch, the summary in full: where a change to the tools or to
    # the pictures moved it rightly, pinning it again is copying it.
    test.assertEqual(
        "".join(summaries),
        textwrap.dedent(expected).lstrip("\n"),
        "What each pinned edit did:\n"
        + "\n".join(pinned)
        + "\nThe summary now:\n"
        + "".join(summaries),
    )


def _passes(edit: Edited, line: int, mine: Iterable[int], theirs: set[int]) -> bool:
    """Whether ``edit`` moves a column of ``mine`` on ``line`` of the picture
    it edits past one of ``theirs``, or onto one."""
    for col in mine:
        to = edit.move((line, col))
        if to is not None and to[1] != col:
            low, high = sorted((col, to[1]))
            if any(low <= other <= high for other in theirs):
                return True
    return False


def _vertical(picture: Picture, line: int) -> set[int]:
    """The columns of ``picture``'s vias, bends and vertical runs on
    ``line``."""
    cells = picture.nodes.keys() | {
        cell for run in picture.runs if not run.horizontal for cell in run.cells
    }
    return {col for at, col in cells if at == line}


class _Lift:
    """Where an edit of some of a composition's constants moves the composed
    picture's cells."""

    def __init__(
        self,
        composition: Composition,
        before: _Parsed,
        after: _Parsed,
        edits: Mapping[str, Edited],
    ) -> None:
        self.composition = composition
        self.before = before
        self.after = after
        self.edits = edits
        # Each stacked picture, and where its lines start before and after.
        self.starts: list[tuple[str, int, int]] = []
        old = new = 0
        for stacked in composition.stacked:
            self.starts.append((stacked, old, new))
            old += len(before.own[stacked].lines)
            new += len(after.own[stacked].lines)
        # Each overlay's lines before the edit, by the stacked line each
        # stands over, and the overlay's line on each stacked line.
        self.lines: dict[str, dict[int, int]] = {}
        self.under: dict[str, dict[int, int]] = {}
        for top in composition.overlays:
            lines = _over(before.below, before.own[top])
            assert lines is not None
            self.lines[top] = lines
            self.under[top] = {below: line for line, below in lines.items()}
        # The cells where the stacked pictures draw a node or a run.
        below = before.below
        self.drawn_below = frozenset(below.nodes) | {
            cell for run in below.runs for cell in run.cells
        }

    def own(self, name: str, cell: Cell) -> Cell | None:
        edit = self.edits.get(name)
        return cell if edit is None else edit.move(cell)

    def start(self, line: int) -> tuple[str, int, int]:
        """The stacked picture that a line of the stacked pictures is drawn
        in, with where its lines start before and after the edit: the first
        for a line above them all, where an extent that reaches the top edge
        starts."""
        return next((s for s in reversed(self.starts) if s[1] <= line), self.starts[0])

    def stacked(self, cell: Cell) -> Cell | None:
        """A cell of the stacked pictures, moved with its own picture."""
        name, old, new = self.start(cell[0])
        moved = self.own(name, (cell[0] - old, cell[1]))
        return None if moved is None else (moved[0] + new, moved[1])

    @cached_property
    def lines_after(self) -> dict[str, dict[int, int] | None]:
        """Each overlay's lines after the edit, by the stacked line each
        stands over, where it can still be composed: None where the stacked
        pictures or the overlay can't be."""
        try:
            below = self.after.below
        except PictureError:
            return dict.fromkeys(self.composition.overlays)
        return {
            top: _over(below, self.after.own[top]) for top in self.composition.overlays
        }

    def in_overlay(self, cell: Cell, overlaid: bool) -> bool:
        """Whether a node at a cell of the composed picture before the edit,
        ``overlaid`` or not, is an overlay's: one that ``overlay`` stacks on
        another overlay's via, or that splits another overlay's run, is not
        ``overlaid``, but where the stacked pictures draw nothing, no edit of
        theirs moves it."""
        return overlaid or cell not in self.drawn_below

    def drawing(self, cell: Cell, run: Run | None = None) -> list[str]:
        """The overlays that draw what stands at a cell of the composed
        picture before the edit: a node there, or, given, a run of its
        direction and layer through that cell. The composed picture says
        only whether a node or a run is an overlay's (``overlaid``), not
        which overlay's, and a via that one overlay stacks on another's
        isn't even that; so each overlay's own picture is searched. Runs of
        two overlays may stand on the same cells, on different layers."""
        found: list[str] = []
        for top in self.composition.overlays:
            mine = self.under[top]
            if cell[0] not in mine:
                continue
            at = (mine[cell[0]], cell[1])
            own = self.before.own[top]
            if run is None:
                if at in own.nodes:
                    found.append(top)
            elif any(
                r.horizontal == run.horizontal
                and r.layer == run.layer
                and at in r.cells
                for r in own.runs
            ):
                found.append(top)
        return found

    def aligned(self) -> bool:
        """Whether the edit kept its pictures where they meet: each header
        name in one column wherever it is named; for an overlay, its lines
        over the same lines below and its columns on lines below that follow
        on; and, for an edit in one constant, nothing that it draws changing
        sides against what another constant draws on the same line, nor a
        via or a column on a line where it meets a stacked picture against
        the vias and columns of that picture's line next to it, which a
        column across the boundary joins; and, for a move or a swap, nothing
        that another draws on its lines in the columns it moved or passed."""
        # Stacking checks only these, so the stack composes past here.
        # Sparse headers constrain only the names that pictures share:
        # an overlay needn't name a base column it doesn't draw. The
        # drawing checks below still catch edits that move past its metal.
        columns: dict[str, set[int]] = {}
        for picture in self.after.own.values():
            for col, name in picture.header.items():
                columns.setdefault(name, set()).add(col)
        if any(len(cols) > 1 for cols in columns.values()):
            return False
        for top in self.composition.overlays:
            lines, now = self.lines[top], self.lines_after[top]
            if now is None:
                return False
            # Column -1 is left of the picture: no edit deletes it.
            for line, below in lines.items():
                moved = self.own(top, (line, -1))
                under = self.stacked((below, -1))
                if moved is None or under is None or now.get(moved[0]) != under[0]:
                    return False
            # A line that came in below between two lines that a column of
            # the overlay stands on, or one of the overlay's own that comes
            # to stand on a line with the next, which overlay() refuses.
            for run in self.after.own[top].runs:
                if not run.horizontal:
                    ends = [
                        c for c in (run.start, *run.cells, run.end) if c is not None
                    ]
                    if any(now[b[0]] != now[a[0]] + 1 for a, b in pairwise(ends)):
                        return False
        if len(self.edits) != 1:
            return True
        ((name, edit),) = self.edits.items()
        own = self.before.own[name]
        moved = edit.columns | edit.passed
        for line, text in self._others_on_lines_of(name):
            theirs = {col for col, char in enumerate(text) if not char.isspace()}
            drawn = {c for c, char in enumerate(own.lines[line]) if not char.isspace()}
            if theirs & moved or _passes(edit, line, drawn, theirs):
                return False
        return not any(
            _passes(edit, line, _vertical(own, line), theirs)
            for line, theirs in self._stacked_next_to(name)
        )

    def _stacked_next_to(self, name: str) -> list[tuple[int, set[int]]]:
        """For a stacked constant, its first line and its last, each with
        the columns of the vias and vertical runs that the picture stacked
        next to it draws on the line it meets there."""
        stacked = self.composition.stacked
        if name not in stacked:
            return []
        at, own = stacked.index(name), self.before.own
        found: list[tuple[int, set[int]]] = []
        if at > 0:
            above = own[stacked[at - 1]]
            found.append((0, _vertical(above, len(above.lines) - 1)))
        if at + 1 < len(stacked):
            found.append((len(own[name].lines) - 1, _vertical(own[stacked[at + 1]], 0)))
        return found

    def _others_on_lines_of(self, name: str) -> list[tuple[int, str]]:
        """The lines of the composition's other pictures drawn on the lines
        of constant ``name``, each with the line of ``name`` it is drawn on:
        for an overlay, the stacked pictures' lines under it and the other
        overlays' on them; for a stacked picture, every overlay's over it."""
        overlays = self.composition.overlays
        if not overlays:
            return []
        # Each overlay's lines on each stacked line.
        on: dict[int, list[str]] = {}
        for top in overlays:
            if top != name:
                for line, under in self.lines[top].items():
                    on.setdefault(under, []).append(self.before.own[top].lines[line])
        if name in overlays:
            below = self.before.below.lines
            return [
                (line, text)
                for line, under in self.lines[name].items()
                for text in (below[under], *on.get(under, ()))
            ]
        first = next(old for stacked, old, _ in self.starts if stacked == name)
        mine = range(first, first + len(self.before.own[name].lines))
        return [
            (under - first, text)
            for under, texts in sorted(on.items())
            if under in mine
            for text in texts
        ]

    def exempt(
        self,
        before: Expansion,
        after: Expansion,
        rename: Callable[[str], str],
        drawn: tuple[Picture, Picture],
    ) -> _Exempt:
        """For a move or a swap of columns: which orders, named as after the
        edit, it may lose or add, between the expansions of the composed
        pictures ``drawn`` before and after it."""
        picture = drawn[0]
        overs = self.under

        def mine(
            cell: Cell, overlaid: bool, tops: Sequence[str] | None = None
        ) -> tuple[Edited, Cell] | None:
            """The edit of the constant that a cell of the composed picture
            is drawn in, if it was edited, with the cell there: for an
            overlay's, the first of ``tops``, or of the overlays, that was
            edited and draws on the cell's line."""
            if overlaid:
                for top in self.composition.overlays if tops is None else tops:
                    edit = self.edits.get(top)
                    if edit is not None and cell[0] in overs[top]:
                        return edit, (overs[top][cell[0]], cell[1])
                return None
            name, old, _ = self.start(cell[0])
            edit = self.edits.get(name)
            return None if edit is None else (edit, (cell[0] - old, cell[1]))

        def went(cell: Cell) -> bool:
            """Whether the node at a cell of the composed picture went along
            with a moved column: in the picture below, or in an overlay that
            draws it, one stacked on a via below included."""
            node = picture.nodes[cell]
            over = self.in_overlay(cell, node.overlaid)
            found: list[tuple[Edited, Cell] | None] = []
            if not over:
                found.append(mine(cell, False))
            if over or node.stacked:
                found += [mine(cell, True, [top]) for top in self.drawing(cell)]
            return any(
                f is not None and f[0].move(f[1]) != f[0].shifted(f[1]) for f in found
            )

        def shift(line: int | None, col: int) -> int:
            """Where a column went on a line of the composed picture, or on
            an edited constant's lines if None. On an overlay's lines, what
            is drawn below shifts with an edited overlay too, which can only
            exempt more."""
            if line is None:
                found: tuple[Edited, Cell] | None = (
                    next(iter(self.edits.values())),
                    (0, col),
                )
            else:
                found = mine((line, col), False) or mine((line, col), True)
            if found is None:
                return col
            moved = found[0].shifted(found[1])
            return col if moved is None else moved[1]

        passed = frozenset(z for edit in self.edits.values() for z in edit.passed)
        return _Exempt(before, after, drawn, rename, went, shift, passed)

    def renaming(
        self, whole: Picture, before: Expansion, after: Picture, now: Expansion
    ) -> Callable[[str], str]:
        """A function that names the objects in a text about ``before``,
        ``whole``'s expansion, as ``now``, ``after``'s, names them: a point
        (a via, a bend, a run's free end or arrow, an access's landing, a
        collector's via) as the point at the cell where the edit moved its
        cell, a wire as the wire of the run that its run's cells are in
        after the edit, which may have grown or shortened, a via's pin as
        the pin of the via it became (a landing's, named in order along its
        rail), and an order by what it orders. Most names stay the same; one
        that falls back to positions may not (see naming.py). An object that
        the edit loses keeps a name that nothing has."""

        def lift(cell: Cell, overlaid: bool, top: str | None = None) -> Cell | None:
            """Where the edit moved a cell of the composed picture: one of the
            picture below, or of overlay ``top``, which draws it (the first
            overlay that draws on its line, if not given)."""
            if not overlaid:
                return self.stacked(cell)
            if top is None:
                top = next(t for t in self.under if cell[0] in self.under[t])
            over = self.lines_after[top]
            assert over is not None
            moved = self.own(top, (self.under[top][cell[0]], cell[1]))
            if moved is None or moved[0] not in over:
                return None
            return (over[moved[0]], moved[1])

        def drawn_by(cell: Cell, run: Run | None = None) -> str | None:
            """The overlay that draws an overlay's node at a cell, or its
            run through it: the first that does, so that a via that a later
            overlay stacks on an earlier one's moves with the earlier's
            edit, as the via that the later one stacks on."""
            return next(iter(self.drawing(cell, run)), None)

        names: dict[str, str] = {}

        def put(old: str, new: str | None) -> None:
            names.setdefault(old, new if new is not None else f"lost:{old}")

        for cell, node in whole.nodes.items():
            if cell in before.points:
                over = self.in_overlay(cell, node.overlaid)
                top = drawn_by(cell) if over else None
                to = lift(cell, over, top)
                put(before.points[cell], now.points.get(to) if to is not None else None)
        # Runs of an overlay and below it may share cells, on other layers.
        runs = {(r.horizontal, r.layer, c): r for r in after.runs for c in r.cells}
        for run in whole.runs:
            top = drawn_by(run.first, run) if run.overlaid else None
            cells = (lift(cell, run.overlaid, top) for cell in run.cells)
            # A run that a move of a column shortens leaves some of its cells,
            # which a run that it lengthens may take: the run is the one that
            # ends where its ends went.
            became = {
                found
                for cell in cells
                if cell is not None
                and (found := runs.get((run.horizontal, run.layer, cell))) is not None
            }
            if len(became) > 1:
                start = run.start and lift(run.start, run.overlaid, top)
                end = run.end and lift(run.end, run.overlaid, top)
                became = {
                    r
                    for r in became
                    if (start is None or r.start == start)
                    and (end is None or r.end == end)
                }
            now_run = became.pop() if len(became) == 1 else None
            # A free end, or an arrow, is where its run ends now.
            ends = (
                (now_run.first, now_run.last) if now_run is not None else (None, None)
            )
            for end, cell, moved in zip(
                (run.start, run.end), (run.first, run.last), ends, strict=True
            ):
                if end is None and cell in before.points:
                    found = now.points.get(moved) if moved is not None else None
                    put(before.points[cell], found)
            name = before.wires.get(run.index)
            if name is not None:
                put(name, now.wires.get(now_run.index) if now_run is not None else None)
        old_nodes = {node.name: node for node in before.graph.nodes}
        new_nodes = {node.name: node for node in now.graph.nodes}
        for old, new in list(names.items()):
            a, b = old_nodes.get(old), new_nodes.get(new)
            if isinstance(a, Via) and isinstance(b, Via) and a.at and b.at:
                put(a.at, b.at)
        for order in before.graph.orders:
            if len(order.items) != 2:
                continue
            a, b = order.items
            stem = f"order.{a}.{b}"
            if order.name == stem or order.name.startswith(stem + "."):
                suffix = order.name[len(stem) :]
                put(order.name, f"order.{names.get(a, a)}.{names.get(b, b)}{suffix}")

        def rename(text: str) -> str:
            return _NAME.sub(lambda match: names.get(match[0], match[0]), text)

        return rename


class _Exempt:
    """Which orders a move or a swap of columns may lose or add, named as
    after the edit: those between an item that went along with a moved
    column and an item that it passed.

    - An item went along if its extent after the edit isn't where the
      columns that don't move put its extent before, or if it is the via
      that the expansion orders in place of its track (a track faces another
      through its first column via, ``_Expander._against``) and a node of
      that track went along.
    - An item was passed if a passed column is one of its ends, before or
      after the edit: the first or last column of its extent, or, for a
      point, of its track's. A row and its rail stand in their band, between
      its brackets: by what moved on the band's lines they are passed only
      by a move within the brackets or one past both of them (one that
      crosses a bracket there enters or leaves the row), and by anything
      else where a bracket was passed.
    - The expansion orders an item against every item that it faces on the
      nearest line above where one does. So an item that went along may lose
      or gain an order with an item on a line where it faces an item it
      passed; and two items may lose or gain their order where an item that
      went along faces one of them on a line between theirs, before or after
      the edit.
    """

    def __init__(
        self,
        before: Expansion,
        after: Expansion,
        drawn: tuple[Picture, Picture],
        rename: Callable[[str], str],
        went: Callable[[Cell], bool],
        shift: Callable[[int | None, int], int],
        passed: frozenset[int],
    ) -> None:
        self.before, self.after = before, after
        self.went_cell, self.shift = went, shift
        self.passed = passed
        self.shifted = {shift(None, z) for z in passed}
        self.named: dict[str, str] = {}
        for name in before.extents:
            self.named.setdefault(rename(name), name)
        self.bands = (_band_extents(drawn[0]), _band_extents(drawn[1]))
        for name in self.bands[0]:
            self.named.setdefault(name, name)
        self.tracks = (_tracks(drawn[0]), _tracks(drawn[1]))
        self.columns = _first_columns(before, drawn[0])
        self.orders = [
            SpatialOrder(o.direction, tuple(map(rename, o.items)), rename(o.name))
            for o in before.graph.orders
        ] + list(after.graph.orders)

    def extents(self, name: str) -> tuple[Extent | None, Extent | None]:
        old = self.named.get(name)
        found = None
        if old is not None:
            found = self.before.extents.get(old) or self.bands[0].get(old)
        return found, self.after.extents.get(name) or self.bands[1].get(name)

    def went(self, name: str) -> bool:
        old, new = self.extents(name)
        if old is None or new is None:
            return False
        l0, l1, c0, c1 = old
        if (l0, l1, self.shift(l0, c0), self.shift(l1, c1)) != new:
            return True
        # The first column via of a track whose node went along.
        track = self.columns.get((l0, c0)) if (l0, c0) == (l1, c1) else None
        return track is not None and any(self.went_cell(cell) for cell in track)

    def was_passed(self, name: str, by: str = "") -> bool:
        """Whether ``name`` was passed, by the move of ``by`` if given."""
        old, new = self.extents(name)
        if old is not None and self.named.get(name) in self.bands[0]:
            brackets = (old[2], old[3])
            # A row or its rail, by what moved on its own lines: passed only
            # by a move within its brackets, or by one carried across the
            # whole row, past both. Crossing one bracket there enters or
            # leaves the row, which is more than an order.
            if self.lines(by) & set(range(old[0], old[1] + 1)):
                within = all(brackets[0] < z < brackets[1] for z in self.passed)
                across = set(brackets) <= self.passed
                return bool(self.passed) and (within or across)
            # By anything else, where a bracket was passed.
            return any(z in brackets for z in self.passed)
        for extent, cols, tracks in (
            (old, self.passed, self.tracks[0]),
            (new, self.shifted, self.tracks[1]),
        ):
            if extent is None:
                continue
            # Where one of its ends was passed: its own column, or its
            # track's ends.
            ends = {extent[2], extent[3]}
            track = tracks.get((extent[0], extent[2]), frozenset())
            if extent[0] == extent[1] and extent[2] == extent[3] and track:
                ends |= {min(c for _, c in track), max(c for _, c in track)}
            if ends & set(cols):
                return True
        return False

    def lines(self, name: str) -> set[int]:
        return {
            line
            for extent in self.extents(name)
            if extent is not None
            for line in range(extent[0], extent[1] + 1)
        }

    def facing(self, moved: str, other: str) -> bool:
        """Whether, between lines, ``moved`` faces an item it passed on a
        line of ``other``, before or after the edit."""
        lines = self.lines(other)
        return any(
            o.axis == "y"
            and moved in o.items
            and (c := next(i for i in o.items if i != moved)) != other
            and self.lines(c) & lines
            and self.was_passed(c, moved)
            for o in self.orders
            if len(set(o.items)) == 2
        )

    def pair(self, a: str, b: str) -> bool:
        """Whether one of two items went along and the other was passed."""
        return (self.went(a) and self.was_passed(b, a)) or (
            self.went(b) and self.was_passed(a, b)
        )

    def between(self, a: str, b: str) -> bool:
        """Whether an item that went along faces ``a`` or ``b`` on a line
        between theirs, before or after the edit, so that one of them faces
        it instead of the other."""
        lines = self.lines(a) | self.lines(b)
        if not lines:
            return False
        low, high = min(lines), max(lines)
        return any(
            o.axis == "y"
            and (a in o.items or b in o.items)
            and any(
                z not in (a, b)
                and self.went(z)
                and all(low <= line <= high for line in self.lines(z))
                for z in o.items
            )
            for o in self.orders
        )

    def __call__(self, order: SpatialOrder) -> bool:
        def allowed(a: str, b: str) -> bool:
            if self.pair(a, b):
                return True
            return order.axis == "y" and (
                (self.went(a) and self.facing(a, b))
                or (self.went(b) and self.facing(b, a))
                or self.between(a, b)
            )

        return all(allowed(a, b) for a, b in order.edges())


def _tracks(picture: Picture) -> dict[Cell, frozenset[Cell]]:
    """Each cell of a horizontal run or a node at its end, with the cells of
    its track: the runs joined through nodes along one line, as the
    expansion takes them."""
    parent: dict[Cell, Cell] = {}

    def find(cell: Cell) -> Cell:
        while parent.setdefault(cell, cell) != cell:
            cell = parent[cell]
        return cell

    for run in picture.runs:
        if not run.horizontal:
            continue
        ends = [n for n in (run.start, run.end) if n is not None]
        for cell in [*run.cells, *ends]:
            parent[find(cell)] = find(run.first)
    groups: dict[Cell, set[Cell]] = {}
    for cell in parent:
        groups.setdefault(find(cell), set()).add(cell)
    return {cell: frozenset(groups[find(cell)]) for cell in parent}


def _first_columns(
    expansion: Expansion, picture: Picture
) -> dict[Cell, frozenset[Cell]]:
    """The first column via of each of ``picture``'s tracks, left to right,
    with the nodes of its track: a via whose lowest layer is above m1, as
    ``expansion`` made it, which it orders in place of the track
    (``_Expander._against``)."""
    vias = {node.name: node for node in expansion.graph.nodes if isinstance(node, Via)}
    found: dict[Cell, frozenset[Cell]] = {}
    seen: set[frozenset[Cell]] = set()
    for track in _tracks(picture).values():
        if track in seen:
            continue
        seen.add(track)
        columns = sorted(
            cell
            for cell in track
            if (via := vias.get(expansion.points.get(cell, ""))) is not None
            and via.bottom != "m1"
        )
        if columns:
            found[columns[0]] = frozenset(c for c in track if c in picture.nodes)
    return found


def _band_extents(picture: Picture) -> dict[str, Extent]:
    """The extent of each row's and each tap's rail's obstacle: its band,
    between its brackets."""
    found: dict[str, Extent] = {}
    for band in picture.bands:
        extent = (band.lines[0], band.lines[-1], band.left, band.right)
        found[f"row.{band.name}"] = extent
        found[f"native.{band.name}.rail"] = extent
    return found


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
    before: Expansion,
    after: Expansion,
    rename: Callable[[str], str],
    exempt: _Exempt | None = None,
) -> tuple[Verdict, str, tuple[str, ...], str]:
    """The verdict on an expansion after an edit, against the one before
    it with its names renamed, with the detail, the tolerated orders and,
    if changed, the first change without names (``Outcome.change``). For a
    move or a swap of columns, ``exempt`` says which orders may change."""
    changes, tolerated = _differences(
        replace(before.graph, correspondences=()),
        replace(after.graph, correspondences=()),
        rename,
        exempt,
    )
    changes += _relations(before, after, rename, exempt)
    if changes:
        detail = "; ".join(said for _, said in changes)
        return "changed", detail, tolerated, changes[0][0]
    found = _correspondences(before.graph, after.graph, rename)
    old = Counter(rename(problem) for problem in before.asymmetric)
    new = Counter(after.asymmetric)
    if old != new:
        lost, gained = sorted((old - new).elements()), sorted((new - old).elements())
        found.append(f"asymmetric: lost {lost}, gained {gained}")
    return ("symmetry" if found else "same"), "; ".join(found), tolerated, ""


def _differences(
    before: Graph,
    after: Graph,
    rename: Callable[[str], str],
    exempt: _Exempt | None = None,
) -> tuple[list[tuple[str, str]], tuple[str, ...]]:
    """How graph ``after`` differs from ``before`` with its names renamed,
    field by field, each without names and in full (``Outcome.change`` and
    ``Outcome.detail``), and the orders it adds that the orders before imply
    only where a wire stands at its ends. An added order that they imply is
    no difference. For a move or a swap, nor is a lost order that ``exempt``
    allows or that the orders after imply, and one they imply only where a
    wire stands at its ends (a column's wires meeting at its vias) is
    tolerated too."""
    problems: list[tuple[str, str]] = []
    tolerated: list[str] = []
    for field in fields(before):
        old = Counter(rename(repr(v)) for v in getattr(before, field.name))
        new = Counter(repr(v) for v in getattr(after, field.name))
        lost, gained = sorted((old - new).elements()), sorted((new - old).elements())
        if field.name == "orders" and (gained or lost):
            # Renamed as the edit moved them, layers kept, so that they
            # compare with the lost ones as written.
            orders = [
                SpatialOrder(
                    o.direction, tuple(map(rename, o.items)), rename(o.name), o.layers
                )
                for o in before.orders
            ]
            added = [o for o in after.orders if repr(o) in gained]
            added = [o for o in added if not _implied(after, orders, o, ends=False)]
            if exempt is not None:
                added = [o for o in added if not exempt(o)]
                gone = [o for o in orders if repr(o) in lost and not exempt(o)]
                gone = [
                    o for o in gone if not _implied(after, after.orders, o, ends=False)
                ]
                implied = [o for o in gone if _implied(after, after.orders, o)]
                tolerated += [f"lost {_said(o)}" for o in implied]
                lost = [repr(o) for o in gone if o not in implied]
            tolerated += [_said(o) for o in added if _implied(after, orders, o)]
            gained = [repr(o) for o in added if not _implied(after, orders, o)]
        if lost or gained:
            problems.append(
                (
                    f"{field.name} lost {len(lost)}, gained {len(gained)}",
                    f"{field.name}: lost {len(lost)} {lost[:2]}, "
                    f"gained {len(gained)} {gained[:2]}",
                )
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
    theirs, transitively along its axis, on each of its layers, and, with
    ``ends``, where a wire is at its ends: a vertical wire at their x, a
    horizontal one at their y. A step counts on a layer if it names the
    layer or has none; one on every layer, which also keeps apart shapes on
    different layers, follows only from steps on every layer."""
    same: dict[str, str] = {}

    def find(name: str) -> str:
        while same.get(name, name) != name:
            name = same[name]
        return name

    for segment in graph.segments if ends else ():
        if segment.horizontal == (order.axis == "y"):
            for end in (segment.start, segment.end):
                same[find(end)] = find(segment.name)

    def reaches(a: str, b: str, layer: str | None) -> bool:
        after: dict[str, set[str]] = {}
        for o in orders:
            if o.axis == order.axis and (not o.layers or layer in o.layers):
                for c, d in o.edges():
                    after.setdefault(find(c), set()).add(find(d))
        seen, todo = {a}, [a]
        while todo:
            for c in after.get(todo.pop(), ()):
                if c == b:
                    return True
                if c not in seen:
                    seen.add(c)
                    todo.append(c)
        return False

    layers: tuple[str | None, ...] = order.layers or (None,)
    return all(
        reaches(find(a), find(b), layer) for layer in layers for a, b in order.edges()
    )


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
    before: Expansion,
    after: Expansion,
    rename: Callable[[str], str],
    exempt: _Exempt | None = None,
) -> list[tuple[str, str]]:
    """Two drawn objects between which the picture states another order
    after the edit (``Expansion.relate``), if any, as ``_differences`` gives
    its differences. For a move or a swap of columns, the objects that
    didn't go along with a column keep their orders, as the columns that
    don't move keep theirs, and those between one that went along and one
    it passed may change."""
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
    if exempt is None:
        pairs = list(combinations(both, 2))
    else:
        went = [x for x in both if exempt.went(rename(x[0]))]
        pairs = [(x, y) for x in went for y in both if y is not x]
    for (a, _, _), (b, _, _) in pairs:
        was, now = before.relate(a, b), after.relate(rename(a), rename(b))
        old = rename(_said(was)) if was is not None else None
        new = _said(now) if now is not None else None
        if old != new:
            if exempt is not None and exempt.pair(rename(a), rename(b)):
                continue
            old = old or f"nothing between {rename(a)} and {rename(b)}"
            said = f"the picture orders {old}, now {new or 'nothing'}"
            return [("the picture's orders", said)]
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
