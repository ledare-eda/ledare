"""Small integer metric solve after topology and obstacle sides are selected,
but for the choices that its rows make (CHOICE), each of which holds one of
its options, as a statement of the same metal over matched devices' gates
keeps the routing off them.

All coordinates are integer grid units. Optimization fixes dimensions only;
separation proofs query the original constraints, with each choice's option
that the chosen point stands in (Constraints.settle), never the chosen
optimum.
A solve that can't meet its rows reports a conflict: some of them that can't
all hold, each of them needed (see Conflict).
"""

from __future__ import annotations

import re
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, replace
from fractions import Fraction
from functools import cached_property
from math import gcd, lcm
from typing import TYPE_CHECKING, Literal

import numpy as np

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing.lowering import _cpsat
from ic.ledare.layout.routing.lowering.failures import (
    LEADS,
    Held,
    Lead,
    Undetermined,
    Unfound,
    held,
)

if TYPE_CHECKING:
    from ic.ledare.layout.routing.lowering.results import Crossing
    from ic.ledare.layout.routing.orders import SpatialOrder


# A point's coordinate's axis, "" for a variable that is none (`point_of`).
Axis = Literal["x", "y", ""]

# The cell's edge that a variable is, "" for one that is none (`EDGES`).
Edge = Literal["top", "bottom", "left", "right", ""]

# The cell's edges as the lowering's variables (graph_rows.py), each by its
# side.
EDGES: Mapping[str, Edge] = {
    "$top": "top",
    "$bottom": "bottom",
    "$left": "left",
    "$right": "right",
}

# The prefix of a free centre's coordinates (``$centre.<name>.x``,
# graph_rows.correspondences): the one variable of the lowering's own, its
# name begun with ``$``, that is a point's coordinate.
CENTRE = "$centre."


@dataclass(frozen=True)
class Row:
    terms: tuple[tuple[str, int], ...]
    lower: int
    upper: int | None
    reason: str
    # The routing objects that ``reason`` names, as it names them, so that a
    # report can say where each is drawn (Conflict.describe).
    names: tuple[str, ...] = ()
    # What the row's bounds and coefficients count, where they aren't
    # lengths in grid units, which a report gives in um: a report then
    # gives them as they are, in this.
    unit: str = ""
    # The graph's object that the row comes from, by its name, where a
    # client reads which, as a field rather than from ``reason``: a
    # correspondence's rows carry its name, its reflections' and
    # equalities' (graph_rows.correspondences) and its reaching ends' pulls
    # (graph_rows.reach).
    source: str = ""

    def value(self, values: Mapping[str, int]) -> int:
        return sum(values[n] * c for n, c in self.terms)

    @cached_property
    def axes(self) -> tuple[Axis, ...]:
        """Of each of ``terms``, by its place, the axis of the point's
        coordinate that its variable is, "" where it is none (`point_of`),
        which a reader reads rather than the variable's name
        (`least_gaps.across_rows`): made from the terms where it is read, so
        that the solve, which makes rows by the thousand, pays nothing for
        it."""
        return tuple(point_of(n)[1] for n, _ in self.terms)

    @cached_property
    def edges(self) -> tuple[Edge, ...]:
        """Of each of ``terms``, by its place, the cell's edge that its
        variable is (`EDGES`), "" where it is none, made as ``axes`` is."""
        return tuple(EDGES.get(n, "") for n, _ in self.terms)


# The most rows that a conflict which the budget left unnarrowed lists.
_SHOWN = 30

# The prefix of the binaries of a choice that the solve makes, one for each
# of its options, 1 where the point stands in that option
# (Constraints.one_of): no tie-break is solved for them, and a report
# shows an option's row as the relation that it states there.
CHOICE = "$choice."

# The prefix of other binaries, of rows that aren't a choice's options
# (Constraints.transient): from 0 to 1, as a choice's are, but a report
# shows their rows whole, each binary a term of them.
BINARY = "$binary."


def binary(name: str) -> bool:
    """Whether ``name`` is a binary's: a choice's (CHOICE) or another's
    (BINARY)."""
    return name.startswith((CHOICE, BINARY))


@dataclass(frozen=True)
class Conflict:
    """Rows of a solve that can't all hold, in units of ``grid`` nm, with
    the origin, ``$zero``, at 0 and left out of them.

    ``factors`` show why, where adding the rows up does: a whole number for
    each row, positive where its lower bound takes part and negative where
    its upper does, such that each row times its factor adds up to no
    variable and needs 0 >= ``excess`` grid units, which is positive. They
    are None where the rows contradict only on the grid (``off_grid``: they
    could hold off it), the narrowing stopped, or telling the two apart
    took too long (``_in_the_box``). Where the rows contradict only within
    the box that the solver's coordinates stand in (cpsat.h), the bounds of
    the box that their sum needs are among them. Each row is needed
    (without any one of them, the rest can hold) unless ``stopped`` says why
    the narrowing stopped before it showed that, as where the solve's budget
    ran out. ``of`` counts the solve's rows."""

    rows: tuple[Row, ...]
    grid: int
    factors: tuple[int, ...] | None
    of: int
    stopped: str = ""
    off_grid: bool = False
    # Whether binaries are among them, of choices (Constraints.one_of),
    # each option of which another row rules out, or others (BINARY): they
    # hold with fractions of binaries, so neither a sum nor the grid shows
    # why.
    chooses: bool = False

    @property
    def excess(self) -> int:
        if self.factors is None:
            return 0
        return sum(
            f * (r.lower if f > 0 else r.upper or 0)
            for r, f in zip(self.rows, self.factors, strict=True)
        )

    @property
    def shown(self) -> int:
        """How many of its rows its text shows: only rows that the
        narrowing left unnarrowed are cut short, as a conflict's every row
        is needed for its sum."""
        return len(self.rows) if not self.stopped else _SHOWN

    def unwritable(self) -> str:
        """Why its text (`describe`) can't be written, in the order in which
        the text reads them, or "": the excess that its factors add up to
        past a float's range in um, which its head says (`_um`, where
        Python's division raises OverflowError), or a factor of more than
        `DIGITS` digits, which its row's line says (where `str` raises
        ValueError), its magnitude at least 10^`DIGITS`. A ConstraintError
        refuses such a conflict where it is made, as it writes its text
        there (`Unwritable`)."""
        if self.factors is None or self.stopped or self.chooses or self.off_grid:
            return ""
        try:
            self.excess * self.grid / 1000
        except OverflowError:
            return (
                "a conflict's factors add up to an excess past a float's range in "
                "um, in which its text says it"
            )
        past = 10**DIGITS
        for i, factor in enumerate(self.factors):
            if abs(factor) >= past:
                return (
                    f"a conflict's factor {i}: more than the {DIGITS} digits that a "
                    "factor may have"
                )
        return ""

    def describe(
        self,
        locate: Callable[[str], str] | None = None,
        lead: str = "contradictory geometry constraints",
    ) -> str:
        """The conflict as an error says it, after ``lead``: each row's
        reason, its routing objects named by ``locate`` (where a picture
        draws them), and the relation between coordinates that it states,
        in um."""
        n = len(self.rows)
        one = n == 1
        these = "this one" if one else f"these {n}"
        hold = "can't hold" if one else "can't all hold"
        if self.stopped:
            head = (
                f"{self.stopped} while narrowing them down: {these} of its "
                f"{self.of} {hold}, but not all of them may be needed"
            )
        elif self.chooses and any(
            n.startswith(CHOICE) for r in self.rows for n, _ in r.terms
        ):
            head = (
                f"{these} {hold}, whichever of its options each choice among them takes"
            )
        elif self.chooses:
            head = f"{these} {hold}, with each binary among them 0 or 1"
        elif self.off_grid:
            head = (
                f"{these} {hold} on the {self.grid} nm grid, though "
                f"{'it' if one else 'they'} could off it"
            )
        elif self.factors is None:
            head = f"{these} {hold}"
        else:
            adds = "it needs" if one else "they add up to"
            head = f"{these} {hold}, as {adds} 0 >= {_um(self.excess * self.grid)} um"
            if any(abs(f) != 1 for f in self.factors):
                head += ", each taken as many times as its number"
        lines = [f"{lead}: {head}:"]
        # Without factors, each row shows both of its bounds.
        factors = self.factors or (0,) * n
        scaled = any(abs(f) > 1 for f in factors)
        shown = self.shown
        for row, factor in list(zip(self.rows, factors, strict=True))[:shown]:
            times = f"{abs(factor)} x " if scaled else ""
            reason = _located(row.reason, row.names, locate)
            lines.append(f"  {times}{reason}: {_relation(row, factor, self.grid)}")
        if n > shown:
            lines.append(f"  and {n - shown} more")
        return "\n".join(lines)


@dataclass(frozen=True)
class RowGap:
    """The gap between two neighbouring native rows, from the lower one's
    top to the upper one's bottom (their envelopes'), in nm, as
    ``Layout.place_rows``'s gaps give it: as placed, and the least at which
    a lowering's constraints can hold."""

    upper: str
    lower: str
    placed: int
    least: int
    # Whether the layout lets a lowering widen it (place_rows's at_least).
    free: bool = False
    # The frame of the two rows, where frames stand side by side.
    frame: str = ""


@dataclass(frozen=True)
class FrameGap:
    """The gap between two neighbouring frames side by side, from the left
    one's envelope to the right one's, in nm, as ``Layout.place_frames``'s
    gaps give it: as placed, and the least at which a lowering's
    constraints can hold."""

    left: str
    right: str
    placed: int
    least: int
    # Whether the layout lets a lowering widen it (place_frames's at_least).
    free: bool = False


@dataclass(frozen=True)
class Room:
    """The room between native rows that a lowering's constraints need,
    where they can't hold as the rows are placed: the least gaps at which
    they can, each neighbouring pair's, top to bottom, with every row's
    order and x kept; None where no gaps can make them hold, or where the
    solve couldn't determine them (``undetermined``). Where frames
    stand side by side (``framed``), ``gaps`` are each frame's in turn, and
    ``frames`` those between the frames, left to right, each row's x within
    its frame kept."""

    gaps: tuple[RowGap, ...] | None
    # What the room is for, where it isn't the constraints that the error
    # lists, as a phrase that begins its description.
    of: str = ""
    # Where no gaps make the constraints hold: some of them that can't
    # whatever the gaps.
    conflict: Conflict | None = None
    frames: tuple[FrameGap, ...] = ()
    framed: bool = False
    # Why the solve couldn't determine the gaps, where it couldn't
    # (`failures.Undetermined`): where its least gaps depend on its box
    # (BoxDependent), or where it is unanchored (Unanchored), with what
    # nothing anchors. It gives none, neither saying that some gaps would do
    # nor that none would.
    undetermined: Undetermined | None = None

    @property
    def widens(self) -> bool:
        """Whether the room widens only gaps that the layout lets a
        lowering widen, and some."""
        every = (*(self.gaps or ()), *self.frames)
        wider = [g for g in every if g.least > g.placed]
        return bool(wider) and all(g.free for g in wider)

    def describe(self, locate: Callable[[str], str] | None = None) -> str:
        """The room as an error says it: each gap that it widens, as it
        needs it and as placed (which may be wider than stated, where the
        rules ask for more), and every gap as Layout.place_rows takes it
        (or, where frames stand side by side, Layout.place_frames and each
        frame); or, where no gaps would do, its conflict, its routing
        objects named by ``locate``; or, where the solve couldn't determine
        the gaps, why (``undetermined``)."""
        if self.undetermined is not None:
            where = "the rows and the frames" if self.framed else "the rows"
            return (
                f"The room between {where} could not be determined because "
                f"{self.undetermined}. No gaps are recommended."
            )
        if self.framed:
            return self._framed(locate)
        head = self.of or "More room between the rows"
        # Where the layout lets some gaps widen, those that it pins say so.
        pinned = any(g.free for g in self.gaps or ())
        wider = [
            f"{g.upper} to {g.lower} {g.least} nm (placed {g.placed}"
            + (", pinned)" if pinned and not g.free else ")")
            for g in self.gaps or ()
            if g.least > g.placed
        ]
        if self.gaps is None or not wider:
            if self.conflict is None:
                return f"{head} wouldn't let them all hold."
            return self.conflict.describe(
                locate,
                f"{head} wouldn't let them all hold: whatever the gaps, every "
                "row's order and x kept",
            )
        more = ", ".join(wider[:-1]) + (" and " if len(wider) > 1 else "") + wider[-1]
        stated = ", ".join(str(g.least) for g in self.gaps)
        return (
            f"{head} would let them all hold, at the least {more}: "
            f"Layout.place_rows's gaps=[{stated}] nm, top to bottom."
        )

    def _framed(self, locate: Callable[[str], str] | None) -> str:
        """``describe`` where frames stand side by side: the gaps between
        the rows of each frame and between the frames, each as
        Layout.place_frames and the frames take them."""
        rows = [g for g in self.gaps or () if g.least > g.placed]
        frames = [g for g in self.frames if g.least > g.placed]
        where = (
            "the rows and the frames"
            if rows and frames
            else ("the frames" if frames else "the rows")
        )
        head = self.of or f"More room between {where}"
        pinned = any(g.free for g in (*(self.gaps or ()), *self.frames))
        wider = [
            f"{g.upper} to {g.lower} {g.least} nm (placed {g.placed}"
            + (", pinned)" if pinned and not g.free else ")")
            for g in rows
        ] + [
            f"frames {g.left} to {g.right} {g.least} nm (placed {g.placed}"
            + (", pinned)" if pinned and not g.free else ")")
            for g in frames
        ]
        if self.gaps is None or not wider:
            if self.conflict is None:
                return f"{head} wouldn't let them all hold."
            return self.conflict.describe(
                locate,
                f"{head} wouldn't let them all hold: whatever the gaps between the "
                "rows and the frames, every row's order and x within its frame "
                "kept",
            )
        more = ", ".join(wider[:-1]) + (" and " if len(wider) > 1 else "") + wider[-1]
        between = ", ".join(str(g.least) for g in self.frames)
        frames_rows: dict[str, list[int]] = {}
        for g in self.gaps:
            frames_rows.setdefault(g.frame, []).append(g.least)
        each = "; ".join(
            f"{frame}'s gaps=[{', '.join(map(str, gaps))}]"
            for frame, gaps in frames_rows.items()
        )
        return (
            f"{head} would let them all hold, at the least {more}: "
            f"Layout.place_frames's gaps=[{between}] nm, left to right"
            + (f", and the frames' own, top to bottom: {each} nm" if each else "")
            + "."
        )


class RoomUnfound(Exception):
    """Raised by a function that finds an error's room (ConstraintError) for
    a room that couldn't be found, as said, which the error says."""


class Unwritable(LayoutError):
    """A conflict whose text can't be written (`Conflict.unwritable`),
    refused where its ConstraintError is made, in its words: a refusal of
    the request that ends the lowering there, as the bare ValueError or
    OverflowError that its text raised did, which no handler of the
    lowering's that goes on from a refusal caught
    (proposals/lowering_in_rust.md, "Exactness"). So each of them, as a
    room's search (``except LayoutError``), raises it again, as it raises a
    WorkLimit again; and the lowering's entries raise it as the LayoutError
    in its words (`passes._refusing`), which a request's result holds
    (lowering.proto's `Refused`, of kind REQUEST) and its caller reads."""


class ConstraintError(LayoutError):
    """Selected metric constraints contradict each other: ``conflict``, where
    the solve found one, is some of them that can't all hold, and ``room``,
    for a lowering on native rows, what room between the rows they need,
    which the message ends with.

    It holds what it says, and its text is rendered from that alone
    (`failures`): its conflict, described after its lead (``lead``, the
    default or whatever the gaps), its routing objects named by ``locate``,
    a client's (``located``); or, with no conflict, its ``kind`` and the
    constraint's ``reason`` (`failures.HELD`); then a client's ``notes``
    (``noted``), and its room, or why it couldn't be found.

    The lowering's passes raise it with plain values: its conflict, and what
    the room's request reads of their failure (``orders``, ``crossings``).
    ``lowered.lower``, their caller, raises one of the same class with the
    room as a function of that request (``passes.room_of``), called once,
    when it is first asked for (by ``room`` or the message), as finding it
    builds the failed lowering's constraints again and solves them. The
    solve's own errors hold no room either.

    Made of a conflict whose text can't be written (`Conflict.unwritable`),
    it raises an Unwritable in its words instead, a refusal of the request
    that ends the lowering, where its text raised a bare ValueError or
    OverflowError (proposals/lowering_in_rust.md, "Exactness")."""

    def __init__(
        self,
        kind: Held | None = None,
        conflict: Conflict | None = None,
        room: Room | Callable[[], Room | None] | None = None,
        *,
        reason: str = "",
        lead: Lead = "conflict",
        locate: Callable[[str], str] | None = None,
        notes: tuple[str, ...] = (),
    ) -> None:
        if kind is None and conflict is not None:
            unwritable = conflict.unwritable()
            if unwritable:
                raise Unwritable(unwritable)
        self.kind = kind
        self.conflict = conflict
        self.reason = reason
        self.lead: Lead = lead
        self.notes = notes
        # What names the routing objects in the conflict and its room's.
        self._locate = locate
        super().__init__(self._message())
        self._room = room
        # Why the room couldn't be found, where finding it failed.
        self._unfound: Unfound | None = None
        # What the room's request reads of the failed lowering
        # (``passes.room_of``), set by the lowering that raised it and kept
        # by the errors made from this one (`_copy`, `whatever_the_gaps`,
        # ``lowered.lower``'s): the orders that it stated of those that a
        # picture leaves open, which the room of frames side by side holds,
        # and the shapes that its discovery found to cross a matched band
        # (`keep_off.kept_off`), None where it failed before it made its
        # constraints.
        self.orders: tuple[SpatialOrder, ...] = ()
        self.crossings: frozenset[Crossing] | None = None

    def _message(self) -> str:
        """What it says but its room: its conflict after its lead, or its
        kind's text, then its notes."""
        if self.kind is not None:
            said = held(self.kind, self.reason)
        else:
            assert self.conflict is not None, "a conflict's error without one"
            said = self.conflict.describe(self._locate, LEADS[self.lead])
        return "\n".join((said, *self.notes))

    @property
    def plain(self) -> bool:
        """Whether it holds the plain values alone that the lowering raises
        it with, as a request's result holds it (messages.py): no room,
        found or to be found, and nothing that names its routing objects,
        which its caller adds."""
        return self._room is None and self._unfound is None and self._locate is None

    @property
    def room(self) -> Room | None:
        found = self._room
        if found is None or isinstance(found, Room):
            return found
        try:
            self._room = found()
        except RoomUnfound as error:
            self._room = None
            # One that says nothing says no more than that there is no
            # room, as the message then says nothing of it.
            said = str(error)
            self._unfound = Unfound(said) if said else None
        except WorkLimit:
            # A limit on the work propagates (decisions/authored_routing.md,
            # "Budget the metric solve's work in CP-SAT's deterministic
            # time, ..."), where finding the room runs into it too.
            raise
        except Exception as error:  # noqa: BLE001 - the conflict comes first.
            # The error says what can't hold whether or not the room is
            # found; a fault in finding it mustn't hide that.
            self._room = None
            self._unfound = Unfound(str(error), type(error).__name__)
        return self._room

    def _copy(
        self,
        *,
        lead: Lead | None = None,
        locate: Callable[[str], str] | None = None,
        notes: tuple[str, ...] | None = None,
    ) -> ConstraintError:
        """This error, its conflict and room, found or not, with ``lead``,
        ``locate`` and ``notes`` where given."""
        copy = ConstraintError(
            self.kind,
            self.conflict,
            self._room,
            reason=self.reason,
            lead=self.lead if lead is None else lead,
            locate=self._locate if locate is None else locate,
            notes=self.notes if notes is None else notes,
        )
        copy._unfound = self._unfound
        return self._carried(copy)

    def _carried(self, other: ConstraintError) -> ConstraintError:
        """``other``, with what the room's request reads of this error
        (``orders``, ``crossings``) and its traceback."""
        other.orders = self.orders
        other.crossings = self.crossings
        return other.with_traceback(self.__traceback__)

    def __str__(self) -> str:
        message = super().__str__()
        room = self.room
        if self._unfound is not None:
            return (
                f"{message}\nThe room between the rows that they need couldn't be "
                f"found: {self._unfound}"
            )
        if room is None:
            return message
        return f"{message}\n{room.describe(self._locate)}"

    def whatever_the_gaps(self) -> ConstraintError:
        """This error, or, where its room says that no gaps between the rows
        would let its constraints hold, one that leads with those of them
        that can't hold whatever the gaps: where the rows' gaps may widen,
        the conflict as placed, at their least, is moot."""
        room = self.room
        if room is None or room.gaps is not None or room.conflict is None:
            return self
        led = ConstraintError(
            None,
            room.conflict,
            lead="frames" if room.framed else "rows",
            locate=self._locate,
        )
        return self._carried(led)

    def noted(self, note: str) -> ConstraintError:
        """The same error, its conflict and room, with ``note`` after the
        conflict."""
        return self._copy(notes=(*self.notes, note))

    @classmethod
    def of(
        cls, conflict: Conflict, room: Room | Callable[[], Room | None] | None = None
    ) -> ConstraintError:
        return cls(None, conflict, room)

    def located(self, locate: Callable[[str], str]) -> ConstraintError:
        """The same error, with its conflict's routing objects named by
        ``locate``, as a picture locates its elements, after its own lead,
        its notes gone."""
        if self.conflict is None:
            return self
        return self._copy(locate=locate, notes=())


class UnspecifiedGeometry(LayoutError):
    """A coordinate or separation choice is not determined structurally."""


class Unanchored(UnspecifiedGeometry):
    """Coordinates that no relation bounds from below, through others, by
    anything placed: ``names``, each a variable of the solve, a point's
    coordinate named by the point and its axis (``end.C27.load+2.x``); and
    ``points``, each of them split into its point and its axis, "x" or "y",
    or whole with no axis (`point_of`), which a client reads in place of
    the names. A point is the graph's object or a correspondence's free
    centre (``$centre.<name>``), by the name that the lowering gives its
    variables; a variable of the lowering's own, a row's offset among them
    whatever the row's name, is whole."""

    def __init__(self, names: Sequence[str]) -> None:
        self.names = tuple(sorted(names))
        self.points = tuple(point_of(n) for n in self.names)
        super().__init__(
            f"no lower anchor for {list(self.names)}; add a spatial relation to "
            "a terminal or placed object"
        )


def point_of(variable: str) -> tuple[str, Axis]:
    """``variable`` split into its point and its axis, by the suffix that
    the lowering gives a point's coordinates, ``<point>.x`` and
    ``<point>.y`` (`placing.at`): the graph's object, or a free centre
    (``$centre.<name>.x``, `CENTRE`); ``variable`` itself, whole and with
    no axis, where it is no point's coordinate: one of the lowering's own
    others, whose names begin with ``$`` as no graph object's may (a row's
    offset, ``$row.<name>``, whatever the row's name, x or y among them),
    or one with neither suffix or nothing before it (a bare ``y``)."""
    if variable.startswith("$") and not variable.startswith(CENTRE):
        return variable, ""
    name, _, axis = variable.rpartition(".")
    if name and axis == "x":
        return name, "x"
    if name and axis == "y":
        return name, "y"
    return variable, ""


class BoxDependent(UnspecifiedGeometry):
    """Values of ``names`` that a solve found, which hold only with other
    coordinates beyond half the box that the solver's coordinates stand in
    (cpsat.h), where nothing anchors them: the box decides them, not the
    relations (``IntegerMetric.anchored``)."""

    def __init__(self, names: Sequence[str]) -> None:
        self.names = tuple(names)
        super().__init__(
            f"the values that the metric solve found for {list(self.names)} hold "
            "only with other coordinates beyond half its box, which nothing "
            "anchors: the box decides them"
        )


def _um(nm: int) -> str:
    text = f"{nm / 1000:.3f}".rstrip("0").rstrip(".")
    return "0" if text in ("", "-0") else text


def _located(
    reason: str, names: Sequence[str], locate: Callable[[str], str] | None
) -> str:
    """``reason`` with each of ``names`` that it names, as a whole word,
    replaced by what ``locate`` says of it."""
    if locate is None or not names:
        return reason
    alternatives = "|".join(
        re.escape(n) for n in sorted(set(names), key=lambda n: (-len(n), n))
    )
    word = r"[\w.+\-$]"
    return re.sub(
        rf"(?<!{word})(?:{alternatives})(?!{word})", lambda m: locate(m[0]), reason
    )


def _relation(row: Row, factor: int, grid: int) -> str:
    """What ``row`` states, on the side that ``factor`` takes, or on both
    where it is 0, in um: ``p >= q + 0.28 um`` for a difference, ``p <= 1.23
    um`` for a bound, ``a + b = 4.156 um`` for a sum; a choice's option's
    row as the relation that it states there; and a row of other binaries,
    or of another unit, whole (``_whole_row``)."""
    chosen = [(n, k) for n, k in row.terms if n.startswith(CHOICE)]
    if chosen and len(chosen) == len(row.terms):
        # A choice's sum of its binaries: one of its options holds, each
        # numbered as its rows are.
        first, last = _option(chosen[0][0]), _option(chosen[-1][0])
        return f"one of its options {first} to {last} holds"
    if len(chosen) == 1:
        # A row of an option of a choice: the relation that it states there.
        ((name, k),) = chosen
        rest = tuple(t for t in row.terms if not t[0].startswith(CHOICE))
        side = Row(rest, row.lower - k, None, row.reason, row.names)
        return f"{_relation(side, max(factor, 1), grid)} (option {_option(name)})"
    if row.unit or any(binary(n) for n, _ in row.terms):
        return _whole_row(row, grid)
    equal = row.upper is not None and row.lower == row.upper
    if factor == 0 and row.upper is not None and not equal:
        return (
            f"{_um(row.lower * grid)} um <= {_expression(row.terms)} <= "
            f"{_um(row.upper * grid)} um"
        )
    op = "=" if equal else "<=" if factor < 0 else ">="
    bound = row.upper if op == "<=" and row.upper is not None else row.lower
    terms = list(row.terms)
    flip = {">=": "<=", "<=": ">=", "=": "="}
    if len(terms) == 1 and abs(terms[0][1]) == 1:
        ((name, k),) = terms
        return f"{name} {op if k > 0 else flip[op]} {_um(k * bound * grid)} um"
    if len(terms) == 2 and sorted(k for _, k in terms) == [-1, 1]:
        (p, _), (q, _) = sorted(terms, key=lambda t: -t[1])
        c = bound * grid
        rest = f" + {_um(c)} um" if c > 0 else f" - {_um(-c)} um" if c < 0 else ""
        return f"{p} {op} {q}{rest}"
    return f"{_expression(row.terms)} {op} {_um(bound * grid)} um"


def _whole_row(row: Row, grid: int) -> str:
    """``row`` with both of its bounds, each binary a term: in um, a
    binary's coefficient a length, where its bounds are lengths; as they
    are, followed by its unit, where they aren't; and as they are where
    its terms are all binaries, a count of those that hold."""
    lengths = not row.unit and not all(binary(n) for n, _ in row.terms)
    words = []
    for i, (name, k) in enumerate(row.terms):
        sign = ("-" if k < 0 else "") if i == 0 else (" - " if k < 0 else " + ")
        if lengths and binary(name):
            factor = f"{_um(abs(k) * grid)} um "
        else:
            factor = "" if abs(k) == 1 else f"{abs(k)} "
        words.append(f"{sign}{factor}{name}")
    expression = "".join(words) or "0"
    unit = f" ({row.unit})" if row.unit else ""

    def bound(value: int) -> str:
        return f"{_um(value * grid)} um" if lengths else str(value)

    if row.upper is None:
        return f"{expression} >= {bound(row.lower)}{unit}"
    if row.upper == row.lower:
        return f"{expression} = {bound(row.lower)}{unit}"
    return f"{bound(row.lower)} <= {expression} <= {bound(row.upper)}{unit}"


def option_number(name: str) -> int | None:
    """The number of the option, from 0, that a choice's binary ``name`` ends
    with, its last part, read as Constraints.one_of writes it, ASCII digits
    alone; None where it ends with none, or with one that `int()` can't read
    or whose number from 1 `str()` can't write, which the decoding of a
    failure refuses (messages.py): more than `DIGITS` digit characters,
    leading zeros among them, or `DIGITS` nines."""
    last = name.rsplit(".", 1)[-1]
    if not _OPTION.fullmatch(last) or len(last) > DIGITS or last == _NINES:
        return None
    return int(last)


# The most digits that an integer's decimal may have, a factor's
# (messages.py) and a choice's binary's option: CPython's default limit of
# the conversion between an int and its decimal, past which `int()` and
# `str()` raise, as of 3.12. Fixed here rather than read from the
# interpreter, whose limit PYTHONINTMAXSTRDIGITS or `sys.set_int_max_str_digits`
# changes, so that what the decoding takes doesn't depend on its environment.
DIGITS = 4300

# A choice's binary's option, ASCII digits alone, as the lowering writes it,
# though `int()` reads others too (decisions/authored_routing.md, "The
# lowering's requests and its results ... are messages ..."); and the one of
# `DIGITS` digits whose number from 1 has more.
_OPTION = re.compile(r"[0-9]+")
_NINES = "9" * DIGITS


def _option(name: str) -> str:
    """The number of the option of a choice's binary ``name``, from 1, as a
    report numbers it: its last part, from 0 (Constraints.one_of)."""
    number = option_number(name)
    assert number is not None, f"{name}: a choice's binary without its option"
    return str(number + 1)


def _expression(terms: Sequence[tuple[str, int]]) -> str:
    """``a + b - 2 c``; 0 for no terms."""
    words = []
    for i, (name, k) in enumerate(terms):
        sign = ("-" if k < 0 else "") if i == 0 else (" - " if k < 0 else " + ")
        words.append(f"{sign}{'' if abs(k) == 1 else f'{abs(k)} '}{name}")
    return "".join(words) or "0"


# Variables that others determine, wherever a point meets the rows: the
# others, and these. Where the point could stand otherwise with the others
# where they are, it doesn't change what the rows allow the rest.
Determined = tuple[tuple[str, ...], tuple[str, ...]]


# The deterministic time, in CP-SAT's units, that a metric's solves may take
# in all, and a Constraints' metrics in turn (Constraints.settle), each solve
# within _cpsat.WORK_LIMIT of it (decisions/authored_routing.md, "Budget the
# metric solve's work in CP-SAT's deterministic time, ..."): about twice the
# most that the 59 layouts measured, the current DAC's 53.2 on gf180mcuD.
BUDGET = 110.0


@dataclass(frozen=True)
class _Arrays:
    """Rows in compressed sparse rows, their bounds and their columns', as
    the native solver (_cpsat) takes them: each row's terms with a name's
    coefficients added up and those of 0 left out, NO_UPPER where a row has
    no upper bound, and a binary's column from 0 to 1, any other's free."""

    starts: np.ndarray
    columns: np.ndarray
    coefficients: np.ndarray
    lower: np.ndarray
    upper: np.ndarray
    column_lower: np.ndarray
    column_upper: np.ndarray

    @staticmethod
    def of(rows: Sequence[Row], names: Sequence[str]) -> _Arrays:
        index = {n: i for i, n in enumerate(names)}
        starts = [0]
        columns: list[int] = []
        coefficients: list[int] = []
        for row in rows:
            summed: dict[int, int] = {}
            for name, k in row.terms:
                summed[index[name]] = summed.get(index[name], 0) + k
            for column, k in summed.items():
                if k:
                    columns.append(column)
                    coefficients.append(k)
            starts.append(len(columns))
        chosen = np.array([binary(n) for n in names], dtype=bool)
        return _Arrays(
            np.array(starts, dtype=np.int64),
            np.array(columns, dtype=np.int32),
            np.array(coefficients, dtype=np.int64),
            np.array([row.lower for row in rows], dtype=np.int64),
            np.array(
                [_cpsat.NO_UPPER if row.upper is None else row.upper for row in rows],
                dtype=np.int64,
            ),
            np.where(chosen, 0, _cpsat.NO_LOWER).astype(np.int64),
            np.where(chosen, 1, _cpsat.NO_UPPER).astype(np.int64),
        )

    def rows(
        self,
    ) -> tuple[
        np.ndarray,
        np.ndarray,
        np.ndarray,
        np.ndarray,
        np.ndarray,
        np.ndarray,
        np.ndarray,
    ]:
        return (
            self.starts,
            self.columns,
            self.coefficients,
            self.lower,
            self.upper,
            self.column_lower,
            self.column_upper,
        )

    def broken(self, point: np.ndarray) -> int | None:
        """The first row that ``point``, one value per column, breaks, in
        exact integers; None where it meets every row. Within the box no
        row's terms can add up past int64 (cpsat.h), which the solver
        refuses to model otherwise."""
        lengths = np.diff(self.starts)
        values = np.zeros(len(lengths), dtype=np.int64)
        np.add.at(
            values,
            np.repeat(np.arange(len(lengths)), lengths),
            self.coefficients * point[self.columns],
        )
        bad = np.flatnonzero((values < self.lower) | (values > self.upper))
        return int(bad[0]) if bad.size else None


def _terms(
    terms: Mapping[str, int], index: Mapping[str, int]
) -> tuple[np.ndarray, np.ndarray]:
    """An objective's columns and costs, those of 0 left out."""
    kept = [(index[n], c) for n, c in terms.items() if c]
    return (
        np.array([i for i, _ in kept], dtype=np.int32),
        np.array([c for _, c in kept], dtype=np.int64),
    )


def _csr(
    groups: Sequence[Sequence[int]], dtype: type = np.int32
) -> tuple[np.ndarray, np.ndarray]:
    """``groups`` as starts and values, as _cpsat takes groups."""
    starts = np.cumsum([0, *(len(g) for g in groups)]).astype(np.int64)
    values = np.array([v for g in groups for v in g], dtype=dtype)
    return starts, values


class Fault(LayoutError):
    """A fault of the metric solver's or of the lowering's own, not of the
    request, which the lowering finds by checking what they return: an
    error that the solver reports; a point of its that breaks a row, stands
    in none of a choice's options, misses an optimum that it reported or
    lies beyond its bounds; an infeasible verdict that a point found before
    refutes; or cuts that the lowering drew other than its solve chose them
    or the arrays' rule held them. Its text, composed where it is raised,
    says which, and a request's result tells it apart from a refusal of the
    request (decisions/authored_routing.md, "A lowering's failure holds as
    records ...")."""


def _solver_fault(message: str) -> Fault:
    return Fault(
        f"the metric solver failed: {message}: a fault of the solver, not "
        "contradictory geometry"
    )


class WorkLimit(LayoutError):
    """The metric solve reached a limit on its work, its budget or a solve's
    work limit: it proves nothing of the layouts that the routing states,
    and no loop that recovers from a failure recovers from it
    (decisions/authored_routing.md, "Budget the metric solve's work in
    CP-SAT's deterministic time and its conflicts, ...")."""


class OutOfBudget(WorkLimit):
    """The metric solve's budget of deterministic time ran out, which a
    request's result tells apart from a solve's work limit, as the solve's
    narrowing does."""


def _out_of_budget() -> OutOfBudget:
    return OutOfBudget(
        f"the metric solve exceeded its budget of {BUDGET:g} of CP-SAT's "
        "deterministic units"
    )


def _work_limit(what: str) -> WorkLimit:
    return WorkLimit(
        f"the metric solve of {what} reached its work limit, "
        f"{_cpsat.WORK_LIMIT:g} of CP-SAT's deterministic units: it proves "
        "nothing of the layouts that the routing states; state some of the "
        "lowering's open choices"
    )


def _at_origin(row: Row) -> Row:
    """``row`` with the origin, ``$zero``, at 0."""
    return replace(row, terms=tuple((n, k) for n, k in row.terms if n != "$zero"))


_Half = tuple[tuple[tuple[str, int], ...], int, str]


def _half(terms: Sequence[tuple[str, int]], lower: int, reason: str) -> _Half:
    return tuple(sorted(terms)), lower, reason


def _constraints(rows: Sequence[Row]) -> list[Row]:
    """``rows``, with each pair of opposite differences of one reason (an
    alignment's, an equality's) as the one equality that they state, where
    the first of them was: the unit that a conflict keeps or drops, so that
    it shows no more than it uses."""
    halves = {_half(r.terms, r.lower, r.reason) for r in rows if r.upper is None}
    merged: list[Row] = []
    seen: set[_Half] = set()
    for row in rows:
        if row.upper is None:
            opposite = _half([(n, -k) for n, k in row.terms], -row.lower, row.reason)
            if opposite in seen:
                continue
            if opposite in halves:
                seen.add(_half(row.terms, row.lower, row.reason))
                row = replace(row, upper=row.lower)
        merged.append(row)
    return merged


def _chain(
    rows: Sequence[Row], factors: Sequence[int] | None
) -> tuple[tuple[Row, ...], tuple[int, ...] | None]:
    """``rows`` and their ``factors`` in the order that reads along them:
    from a bound, each next row one that shares a variable with the last,
    as a cycle of differences reads."""
    left = list(range(len(rows)))
    order: list[int] = []
    names: set[str] = set()
    while left:
        last = {n for n, _ in rows[order[-1]].terms} if order else set()
        follows = [i for i in left if last & {n for n, _ in rows[i].terms}]
        joined = [i for i in left if names & {n for n, _ in rows[i].terms}]
        bounds = [i for i in left if len(rows[i].terms) == 1]
        i = (follows or joined or bounds or left)[0]
        left.remove(i)
        order.append(i)
        names.update(n for n, _ in rows[i].terms)
    chained = tuple(rows[i] for i in order)
    return chained, (tuple(factors[i] for i in order) if factors else None)


def _holds_without_terms(row: Row) -> bool:
    return row.lower <= 0 and (row.upper is None or row.upper >= 0)


def _proves(rows: Sequence[Row], factors: Sequence[int]) -> bool:
    """Whether adding up ``rows``, each times its factor, leaves no variable
    and needs 0 >= a positive number, in exact arithmetic."""
    total: dict[str, int] = {}
    excess = 0
    for row, f in zip(rows, factors, strict=True):
        if f == 0 or (f < 0 and row.upper is None):
            return False
        excess += f * (row.lower if f > 0 else row.upper or 0)
        for name, k in row.terms:
            total[name] = total.get(name, 0) + f * k
    return excess > 0 and not any(total.values())


def _whole(vector: Sequence[Fraction]) -> tuple[int, ...]:
    scale = lcm(*(v.denominator for v in vector))
    whole = [int(v * scale) for v in vector]
    common = gcd(*whole) or 1
    return tuple(v // common for v in whole)


def _null_space(columns: list[list[Fraction]], width: int) -> list[list[Fraction]]:
    """A basis of the vectors y with sum(c[i] * y[i]) = 0 for each of
    ``columns``' rows c, which have ``width`` entries each, exactly."""
    matrix = [list(row) for row in columns]
    pivots: list[int] = []
    r = 0
    for c in range(width):
        pivot = next((i for i in range(r, len(matrix)) if matrix[i][c]), None)
        if pivot is None:
            continue
        matrix[r], matrix[pivot] = matrix[pivot], matrix[r]
        head = matrix[r][c]
        matrix[r] = [v / head for v in matrix[r]]
        for i in range(len(matrix)):
            if i != r and matrix[i][c]:
                k = matrix[i][c]
                matrix[i] = [a - k * b for a, b in zip(matrix[i], matrix[r])]
        pivots.append(c)
        r += 1
    basis = []
    for free in (c for c in range(width) if c not in pivots):
        y = [Fraction(0)] * width
        y[free] = Fraction(1)
        for i, c in enumerate(pivots):
            y[c] = -matrix[i][free]
        basis.append(y)
    return basis


def _certificate(rows: Sequence[Row]) -> tuple[int, ...] | None:
    """Factors that prove ``rows`` contradictory by adding them up (see
    Conflict), exactly; None if there are none, as where the rows
    contradict only on the grid, or none of their one way to add up to
    nothing, as where some row isn't needed."""
    names = sorted({n for row in rows for n, _ in row.terms})
    index = {n: i for i, n in enumerate(names)}
    columns = [[Fraction(0)] * len(rows) for _ in names]
    for i, row in enumerate(rows):
        for name, k in row.terms:
            columns[index[name]][i] += k
    basis = _null_space(columns, len(rows))
    if len(basis) != 1:
        return None
    # The rows of a linear conflict whose every row is needed add up to
    # nothing in one way only, but for its scale and sign.
    y = _whole(basis[0])
    return next((f for f in (y, tuple(-v for v in y)) if _proves(rows, f)), None)


# The reason of a bound of the box that the solver's coordinates stand in
# (cpsat.h), where a conflict needs it (_in_the_box).
_BOX = "the box that the metric solver's coordinates stand in"

# The most inequalities that _in_the_box builds as it eliminates a
# variable, beyond which it gives up before building them: a conflict's rows
# are few, and they rarely need it.
_MOST_KEPT = 4096

# An inequality of _in_the_box's: its terms, with no coefficient of 0, its
# bound, terms >= bound, and how many times it takes each of its rows: the
# lower bound for a positive count, the upper for a negative.
_Inequality = tuple[dict[str, Fraction], Fraction, dict[int, Fraction]]


def _eliminated(inequalities: Sequence[_Inequality], name: str) -> list[_Inequality]:
    """``inequalities`` with ``name`` eliminated: those without it, and each
    one with it positive added to each one with it negative, scaled so that
    it adds up to nothing (Fourier-Motzkin)."""
    kept = [q for q in inequalities if name not in q[0]]
    above = [q for q in inequalities if q[0].get(name, 0) > 0]
    below = [q for q in inequalities if q[0].get(name, 0) < 0]
    for terms, bound, times in above:
        for other, other_bound, other_times in below:
            a, b = terms[name], -other[name]
            summed = {n: b * k for n, k in terms.items()}
            for n, k in other.items():
                summed[n] = summed.get(n, 0) + a * k
            counts = {i: b * k for i, k in times.items()}
            for i, k in other_times.items():
                counts[i] = counts.get(i, 0) + a * k
            kept.append(
                (
                    {n: k for n, k in summed.items() if k},
                    b * bound + a * other_bound,
                    counts,
                )
            )
    return kept


def _in_the_box(
    rows: Sequence[Row],
) -> tuple[tuple[Row, ...], tuple[int, ...]] | Literal[True] | None:
    """Whether ``rows``, which can't hold on the grid, each of them needed,
    could hold off it within the box that every coordinate stands in
    (cpsat.h): True where they could; else, where they can't over the
    rationals either, they and the bounds of the box that their sum needs,
    and its factors (see Conflict), as a row x >= the box's top and the
    box's bound need each other; None where eliminating a variable would
    build more than _MOST_KEPT inequalities, which it counts before it
    builds them, or the sum leaves out one of ``rows``. Exact, by
    eliminating the variables one at a time (Fourier-Motzkin), each
    inequality counting the rows that it adds up."""
    names = sorted({n for row in rows for n, _ in row.terms})
    every = (*rows, *(Row(((n, 1),), -_cpsat.BOX, _cpsat.BOX, _BOX) for n in names))
    inequalities: list[_Inequality] = []
    for i, row in enumerate(every):
        terms: dict[str, Fraction] = {}
        for name, k in row.terms:
            terms[name] = terms.get(name, Fraction(0)) + k
        terms = {n: k for n, k in terms.items() if k}
        inequalities.append((terms, Fraction(row.lower), {i: Fraction(1)}))
        if row.upper is not None:
            negated = {n: -k for n, k in terms.items()}
            inequalities.append((negated, Fraction(-row.upper), {i: Fraction(-1)}))
    left = set(names)
    while True:
        for terms, bound, times in inequalities:
            if not terms and bound > 0:
                if not all(times.get(i) for i in range(len(rows))):
                    return None
                used = [i for i in range(len(every)) if times.get(i)]
                shown = tuple(every[i] for i in used)
                factors = _whole([times[i] for i in used])
                return (shown, factors) if _proves(shown, factors) else None
        if not left:
            return True
        # Of each variable, how many inequalities have it positive and how
        # many negative: eliminating it keeps the rest and builds one for
        # each pair of those.
        signs = {n: [0, 0] for n in left}
        for terms, _, _ in inequalities:
            for n, k in terms.items():
                signs[n][k < 0] += 1
        name = min(sorted(left), key=lambda n: signs[n][0] * signs[n][1])
        above, below = signs[name]
        if len(inequalities) - above - below + above * below > _MOST_KEPT:
            return None
        left.remove(name)
        inequalities = [q for q in _eliminated(inequalities, name) if q[0] or q[1] > 0]


class IntegerMetric:
    def __init__(
        self,
        names: Sequence[str],
        rows: Sequence[Row],
        *,
        grid: int = 1,
        choices: Collection[str] = (),
        determined: Sequence[Determined] = (),
    ) -> None:
        self.names = tuple(sorted(names))
        self.rows = tuple(rows)
        # The binaries of the choices that the rows make, which follow from
        # the coordinates and break no tie (Constraints.one_of).
        self.choices = frozenset(choices)
        # Variables that others determine, as a point stands: once those
        # are fixed, the tie-breaks fix these where the point has them
        # (Constraints.transient).
        self.determined = tuple(determined)
        # The size of a unit, in nm, for reports.
        self.grid = grid
        # The deterministic time that its solves have taken, of BUDGET, and
        # how many they were; a Constraints carries the time on to its next
        # metric (Constraints.settle).
        self.work = 0.0
        self.solves = 0
        self._bounds: dict[tuple[tuple[str, int], ...], int] = {}
        self._index = {n: i for i, n in enumerate(self.names)}
        # The rows as the solver takes them, built once: every solve shares
        # them, and its result is checked against them exactly.
        self._arrays = _Arrays.of(self.rows, self.names)

    def _left(self) -> float:
        """The budget that the solves may still take."""
        left = BUDGET - self.work
        if left <= 0:
            raise _out_of_budget()
        return left

    def _point(self, point: np.ndarray) -> dict[str, int]:
        """``point`` by name, after checking it against every row in exact
        integers, apart from the solver's own check."""
        broken = self._arrays.broken(point)
        if broken is not None:
            raise Fault(
                f"metric solver returned invalid geometry: {self.rows[broken].reason}"
            )
        return {n: int(v) for n, v in zip(self.names, point.tolist(), strict=True)}

    def minimum(self, terms: Mapping[str, int]) -> int:
        """The least that ``terms`` add up to where the rows hold, over the
        box that every solve's free coordinates stand in (cpsat.h), and so
        a bound for every drawing, whatever its sign, as every point that a
        solve gives lies in the box. Where nothing else bounds it, it is
        near the box's edge; where the box binds a variable through
        another, it may be anywhere. Raises ConstraintError where the solver
        calls the rows infeasible."""
        key = tuple(sorted((n, c) for n, c in terms.items() if c))
        if key not in self._bounds:
            columns, costs = _terms(dict(key), self._index)
            error, solution = _cpsat.minimize(
                *self._arrays.rows(),
                columns,
                costs,
                np.zeros(0, dtype=np.int64),
                self._left(),
            )
            if error:
                raise _solver_fault(error)
            self.work += solution.work
            self.solves += 1
            outcome = solution.outcome
            if outcome == _cpsat.Outcome.INFEASIBLE:
                raise ConstraintError("unheld")
            if outcome == _cpsat.Outcome.BUDGET:
                raise _out_of_budget()
            if outcome == _cpsat.Outcome.WORK_LIMIT:
                raise _work_limit(f"the minimum of {_expression(key)}")
            values = self._point(solution.point)
            self._bounds[key] = sum(c * values[n] for n, c in key)
        return self._bounds[key]

    def anchored(self, values: Mapping[str, int]) -> bool:
        """Whether a point that meets the rows has ``values``, with every
        other coordinate within half the box: a witness that values which a
        solve found don't depend on the box (cpsat.h). A solve that leaves
        the rest anywhere (``solve``'s ``rest`` False) may find its results
        only by taking an untied coordinate to the box's edge, where no
        drawing stands, as a room's solve between native rows can. It shows
        that such a point exists, not that a solve whose objectives and
        tie-breaks choose its point chooses one."""
        half = _cpsat.BOX // 2
        if any(abs(v) > half for v in values.values()):
            return False
        arrays = self._arrays
        lower = np.where(
            arrays.column_lower == _cpsat.NO_LOWER, -half, arrays.column_lower
        )
        upper = np.where(
            arrays.column_upper == _cpsat.NO_UPPER, half, arrays.column_upper
        )
        for name, value in values.items():
            lower[self._index[name]] = upper[self._index[name]] = value
        error, solution = _cpsat.minimize(
            *arrays.rows()[:5],
            lower.astype(np.int64),
            upper.astype(np.int64),
            np.zeros(0, dtype=np.int32),
            np.zeros(0, dtype=np.int64),
            np.zeros(0, dtype=np.int64),
            self._left(),
        )
        if error:
            raise _solver_fault(error)
        self.work += solution.work
        self.solves += 1
        outcome = solution.outcome
        if outcome == _cpsat.Outcome.INFEASIBLE:
            return False
        if outcome == _cpsat.Outcome.BUDGET:
            raise _out_of_budget()
        if outcome == _cpsat.Outcome.WORK_LIMIT:
            raise _work_limit(f"a point within half the box at {sorted(values)}")
        self._point(solution.point)
        if np.any((solution.point < lower) | (solution.point > upper)):
            raise _solver_fault("its point within half the box lies beyond it")
        return True

    def solve(
        self,
        objective: Mapping[str, int],
        extent: Mapping[str, int] | None = None,
        ties: Sequence[str] = (),
        *,
        rest: bool = True,
        narrow: bool = True,
        levels: Sequence[tuple[str, Mapping[str, int]]] = (),
        preference: Mapping[str, int] | None = None,
    ) -> dict[str, int]:
        """The values that minimize each of ``levels`` in turn, as many
        objectives before ``objective``, each named for a report (the
        fewest single cuts, the rows' span); among those, those that
        minimize ``objective``; among those, ``extent`` (the cell's, by its
        edges' variables); among those, ``preference``; then each variable
        in turn at its least, those in ``ties`` first, in their order, and
        then, unless ``rest`` is False, the rest by name, each by a solve of
        its own but where the rows settle it: where they fix it, given those
        broken before it, or the point is at a lower bound of it that
        differences from fixed variables give, which is then its least. All
        of them are one call of the native solver (_cpsat.solve), each solve
        after the first from the point before it. Where no values meet the
        rows, raises ConstraintError with a conflict among them (see
        ``conflict``), or, if ``narrow`` is False, without one."""
        leads = [dict(terms) for _, terms in levels if terms]
        what = [name for name, terms in levels if terms]
        leads.append(dict(objective))
        what.append("the wire length")
        if extent:
            # A tie in the objective, such as a via's escape against the pin
            # below it while the pin's minimum area sets the cell's edge, goes
            # to the smaller cell, on every side alike.
            leads.append(dict(extent))
            what.append("the cell's extent")
        if preference:
            leads.append(dict(preference))
            what.append("the preference")
        # A mathematical tie-break, independent of solver enumeration order:
        # in the order given, which the lowering takes from its graph, so
        # that renaming an object moves nothing. The rest follow by name:
        # the free centres of reflections ($centre.*), which the coordinates
        # of their pairs, broken before them, already fix.
        names = set(self.names)
        given = [n for n in dict.fromkeys(ties) if n in names]
        others = sorted(names - set(given) - self.choices) if rest else []
        order = [n for n in (*given, *others) if n != "$zero"]
        objectives = [_terms(lead, self._index) for lead in leads]
        lead_starts = np.cumsum([0, *(len(c) for c, _ in objectives)])
        before = _csr([[self._index[n] for n in b] for b, _ in self.determined])
        after = _csr([[self._index[n] for n in a] for _, a in self.determined])
        error, solved = _cpsat.solve(
            *self._arrays.rows(),
            lead_starts.astype(np.int64),
            np.concatenate([c for c, _ in objectives]).astype(np.int32),
            np.concatenate([k for _, k in objectives]).astype(np.int64),
            np.array([self._index[n] for n in order], dtype=np.int32),
            *before,
            *after,
            self._left(),
        )
        if error:
            raise _solver_fault(error)
        self.work += solved.work
        self.solves += solved.solves
        level = solved.level
        what += [f"the tie-break for {n}" for n in order]
        outcome = solved.outcome
        if outcome == _cpsat.Outcome.OPTIMAL:
            values = self._point(solved.point)
            for lead, optimum, name in zip(leads, solved.optima, what, strict=False):
                if sum(c * values[n] for n, c in lead.items()) != optimum:
                    raise Fault(
                        f"the metric solver's point doesn't hold {name} at its "
                        "optimum: a fault of the solver"
                    )
            return values
        if outcome == _cpsat.Outcome.INFEASIBLE:
            if level:
                raise Fault(
                    f"the metric solver called {what[level]} infeasible, though "
                    "the point before it met every row: a fault of the solver, "
                    "not contradictory geometry"
                )
            if not narrow:
                raise ConstraintError("unheld")
            raise ConstraintError.of(self.conflict()) from None
        if outcome == _cpsat.Outcome.UNANCHORED:
            # Results of the solve, its ties and its objectives' variables,
            # beyond half the box, which no layout comes near: nothing
            # anchors them.
            point = dict(zip(self.names, solved.point.tolist(), strict=True))
            results = dict.fromkeys([*order, *(n for lead in leads for n in lead)])
            raise Unanchored(
                [
                    n
                    for n in results
                    if not binary(n) and abs(point[n]) > _cpsat.BOX // 2
                ]
            )
        if outcome == _cpsat.Outcome.BUDGET:
            raise _out_of_budget()
        raise _work_limit(what[level])

    def conflict(self) -> Conflict:
        """Rows that can't all hold, each of them needed, of rows that the
        solver called infeasible: of the groups of rows that share
        variables, the smallest that can't hold by itself, then the rows
        that CP-SAT's assumptions single out of it, then a deletion filter,
        which drops rows and keeps each drop where the rest still can't
        hold, keeping what it can't drop in the order that it tries them,
        all in one call of the native solver (_cpsat.narrow). An equality's
        two differences of one reason, such as an alignment's, are one
        unit, kept or dropped together. Within the solve's budget: where it
        runs out, the conflict says so, with the rows left so far. Without
        binaries, a sum of the rows shows why, found and checked in exact
        integers: rows that can't hold in integers, each needed, and can't
        in rationals either, have one sum but for its scale. Where there is
        none, the rows could hold over the rationals, but whether within the
        box that every coordinate stands in, off the grid, or only beyond
        it, an exact elimination tells (``_in_the_box``), which in the
        second case adds the box's bounds that the sum needs to the rows.
        The rows are listed along their chain (``_chain``)."""
        rows: list[Row] = []
        for row in _constraints([_at_origin(r) for r in self.rows]):
            summed: dict[str, int] = {}
            for name, k in row.terms:
                summed[name] = summed.get(name, 0) + k
            if any(summed.values()):
                rows.append(row)
            elif not _holds_without_terms(row):
                factor = 1 if row.lower > 0 else -1
                return Conflict((row,), self.grid, (factor,), len(self.rows))
        names = sorted({n for row in rows for n, _ in row.terms})
        stopped = ""
        try:
            error, narrowed = _cpsat.narrow(
                *_Arrays.of(rows, names).rows(), self._left()
            )
        except OutOfBudget:
            return Conflict(
                tuple(rows),
                self.grid,
                None,
                len(self.rows),
                "the metric solve's budget ran out",
            )
        if error:
            raise _solver_fault(error)
        self.work += narrowed.work
        self.solves += narrowed.solves
        outcome = narrowed.outcome
        if outcome == _cpsat.Outcome.OPTIMAL:
            raise Fault(
                "the metric solver called the rows infeasible, but each group "
                "of them that shares variables holds when asked again: a fault "
                "of the solver, not contradictory geometry"
            )
        core = [rows[i] for i in narrowed.rows.tolist()]
        if outcome == _cpsat.Outcome.BUDGET:
            stopped = "the metric solve's budget ran out"
        elif outcome == _cpsat.Outcome.WORK_LIMIT:
            stopped = "the solver stopped at its work limit"
        if stopped:
            return Conflict(tuple(core), self.grid, None, len(self.rows), stopped)
        chooses = any(binary(n) for r in core for n, _ in r.terms)
        # A sum through a choice's rows would show its relaxation, not the
        # geometry.
        factors = None if chooses else _certificate(core)
        off_grid = False
        if not chooses and factors is None:
            boxed = _in_the_box(core)
            if isinstance(boxed, tuple):
                core, factors = list(boxed[0]), boxed[1]
            else:
                off_grid = boxed is True
        shown, factors = _chain(core, factors)
        return Conflict(
            shown,
            self.grid,
            factors,
            len(self.rows),
            off_grid=off_grid,
            chooses=chooses,
        )
