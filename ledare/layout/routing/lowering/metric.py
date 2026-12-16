# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The metric solve's records and their text: its rows (`Row`), a conflict
among them (`Conflict`), the room between native rows that a failed
lowering needs (`Room`, `RowGap`, `FrameGap`), and the errors that a
lowering's failure raises again in its caller (`ConstraintError`,
`Unanchored`, `BoxDependent`, `Fault`, `WorkLimit`, `OutOfBudget`,
`Unwritable`), each with its text rendered from its fields, and the limits
that a failure's request was solved at, which an error made of it keeps
(`limits_of`, `named_like`).

The solve itself is the Rust program's (metric.rs, which calls CP-SAT
through the crate `cpsat`): all coordinates are integer grid units, but for
the binaries of the choices that its rows make (CHOICE), each of which holds
one of its options, as a statement of the same metal over matched devices'
gates keeps the routing off them. A solve that can't meet its rows reports
a conflict: some of them that can't all hold, each of them needed (see
Conflict).
"""

from __future__ import annotations

import re
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from functools import cached_property
from typing import TYPE_CHECKING, Literal

from ledare.layout.errors import LayoutError
from ledare.layout.routing.lowering.failures import (
    LEADS,
    Held,
    Lead,
    Limit,
    OpenChoices,
    Pass,
    Spent,
    Undetermined,
    Unfound,
    held,
    work_limit,
)

if TYPE_CHECKING:
    from ledare.layout.routing.lowering.results import Crossing, Limits
    from ledare.layout.routing.orders import SpatialOrder


# A point's coordinate's axis, "" for a variable that is none (`point_of`).
Axis = Literal["x", "y", ""]

# The cell's edge that a variable is, "" for one that is none (`EDGES`).
Edge = Literal["top", "bottom", "left", "right", ""]

# The cell's edges as the lowering's variables (graph_rows.rs), each by its
# side.
EDGES: Mapping[str, Edge] = {
    "$top": "top",
    "$bottom": "bottom",
    "$left": "left",
    "$right": "right",
}

# The prefix of a free centre's coordinates (``$centre.<name>.x``,
# graph_rows.rs's `correspondences`): the one variable of the lowering's own,
# its name begun with ``$``, that is a point's coordinate.
CENTRE = "$centre."

# The prefixes of a native row's offset and of a frame's, each followed by
# the row's or the frame's name as the placed rows name it (``$row.tail``,
# ``$frame.first``; assembly.rs's and row_places.rs's): variables of the
# lowering's own, which a client that knows its rows' and frames' names
# finds by them, never by taking a variable apart.
ROW = "$row."
FRAME = "$frame."

# The prefix of a construction site's alternatives' binaries
# (``$site.<site>.<k>``, conflicts.rs's `SITE`), each its site's point
# (`point_of`).
SITE = "$site."

# The source of a site's row that rules out an alternative whose own geometry
# contradicted itself before the joint solve (conflicts.rs's `SITE_GEOMETRY`).
SITE_GEOMETRY = "$site geometry"


def site_of(variable: str) -> str | None:
    """The site whose alternative's binary ``variable`` is
    (``$site.<site>.<k>``, ``k`` in ASCII digits), or None (conflicts.rs's
    `site_of`)."""
    if not variable.startswith(SITE):
        return None
    site, dot, k = variable[len(SITE) :].rpartition(".")
    numbered = bool(k) and all("0" <= c <= "9" for c in k)
    if dot and numbered and site and not site.startswith("$"):
        return site
    return None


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
    # equalities' (graph_rows.rs's `correspondences`) and its reaching ends'
    # pulls (graph_rows.rs's `reach`), and an order's its name
    # (graph_rows.rs's `graph_orders`).
    source: str = ""

    @cached_property
    def axes(self) -> tuple[Axis, ...]:
        """Of each of ``terms``, by its place, the axis of the point's
        coordinate that its variable is, "" where it is none (`point_of`),
        which a reader reads rather than the variable's name
        (least_gaps.rs's `across_rows`): made from the terms where it is
        first read, so that a row pays nothing for it until then."""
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
# (constraints.rs's `one_of`): no tie-break is solved for them, and a report
# shows an option's row as the relation that it states there.
CHOICE = "$choice."

# The prefix of other binaries, of rows that aren't a choice's options
# (constraints.rs's `transient`): from 0 to 1, as a choice's are, but a report
# shows their rows whole, each binary a term of them.
BINARY = "$binary."


def binary(name: str) -> bool:
    """Whether ``name`` is a binary's: a choice's (CHOICE) or another's
    (BINARY)."""
    return name.startswith((CHOICE, BINARY))


def _and_listed(said: Sequence[str]) -> str:
    """``said`` as words list them, the last after "and", the rest
    between commas (failure_words.rs's `listed`)."""
    if len(said) <= 1:
        return "".join(said)
    return ", ".join(said[:-1]) + f" and {said[-1]}"


@dataclass(frozen=True)
class AlternativeConflict:
    """Why one alternative of a site fails alone (lowering.proto's
    ``AlternativeConflict``): ruled out before the joint solve, with why
    (``excluded``), or the conflict of the rows that hold where it is
    taken."""

    alternative: str
    excluded: str = ""
    conflict: Conflict | None = None


@dataclass(frozen=True)
class SiteConflict:
    """The construction sites that a conflict implicates (lowering.proto's
    ``SiteConflict``): of one site, ``site``, each of its alternatives and
    why it fails alone; else the sites alone, ``site`` empty."""

    site: str = ""
    sites: tuple[str, ...] = ()
    alternatives: tuple[AlternativeConflict, ...] = ()

    def lines(self, locate: Callable[[str], str] | None = None) -> list[str]:
        """The lines that a conflict's text says of its sites after its
        rows (failure_words.rs's `site_lines`)."""
        if not self.alternatives:
            sites = "site" if len(self.sites) == 1 else "sites"
            return [
                f"They rule out the alternatives of {sites} "
                f"{_and_listed(list(self.sites))} together."
            ]
        lines = [f"Site {self.site} can't take any of its alternatives alone:"]
        for a in self.alternatives:
            if a.conflict is None:
                lines.append(
                    f"  {a.alternative}: ruled out before the solve: {a.excluded}"
                )
                continue
            said = a.conflict.describe(locate, "its constraints")
            lines.append(f"  {a.alternative}: " + said.replace("\n", "\n  "))
        return lines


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
    took too long (certificates.rs's `in_the_box`). Where the rows
    contradict only within the box that the solver's coordinates stand in
    (cpsat.h), the bounds of the box that their sum needs are among them.
    Each row is needed (without any one of them, the rest can hold) unless
    ``stopped`` says why the narrowing stopped before it showed that, as
    where the solve's budget ran out. ``of`` counts the solve's rows."""

    rows: tuple[Row, ...]
    grid: int
    factors: tuple[int, ...] | None
    of: int
    stopped: str = ""
    off_grid: bool = False
    # Whether binaries are among them, of choices (constraints.rs's `one_of`),
    # each option of which another row rules out, or others (BINARY): they
    # hold with fractions of binaries, so neither a sum nor the grid shows
    # why.
    chooses: bool = False
    # The construction sites whose alternatives its rows rule out together,
    # and why each alternative of one of them fails alone (`SiteConflict`);
    # None where no site's row is among them.
    sites: SiteConflict | None = None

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
        own = self._own_unwritable()
        if own or self.sites is None:
            return own
        for alternative in self.sites.alternatives:
            if alternative.conflict is not None:
                found = alternative.conflict.unwritable()
                if found:
                    return found
        return ""

    def _own_unwritable(self) -> str:
        """`unwritable` of its own rows and factors, not its
        alternatives'."""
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
        if self.sites is not None:
            lines.extend(self.sites.lines(locate))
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
        rules ask for more), and every gap as the rows' gaps take it
        (or, where frames stand side by side, the frames' gaps and each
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
        if self.gaps is None:
            if self.conflict is None:
                return f"{head} wouldn't let them all hold."
            return self.conflict.describe(
                locate,
                f"{head} wouldn't let them all hold: whatever the gaps, every "
                "row's order and x kept",
            )
        if not wider:
            return (
                f"{head} may still help, but the room's solve already holds "
                "at the gaps as placed, so no least widening was found."
            )
        more = ", ".join(wider[:-1]) + (" and " if len(wider) > 1 else "") + wider[-1]
        stated = ", ".join(str(g.least) for g in self.gaps)
        return (
            f"{head} would let them all hold, at the least {more}: "
            f"rows' gaps=[{stated}] nm, top to bottom."
        )

    def _framed(self, locate: Callable[[str], str] | None) -> str:
        """``describe`` where frames stand side by side: the gaps between
        the rows of each frame and between the frames, each as the frames'
        gaps and each frame take them."""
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
        if self.gaps is None:
            if self.conflict is None:
                return f"{head} wouldn't let them all hold."
            return self.conflict.describe(
                locate,
                f"{head} wouldn't let them all hold: whatever the gaps between the "
                "rows and the frames, every row's order and x within its frame "
                "kept",
            )
        if not wider:
            head = self.of or "More room between the rows and the frames"
            return (
                f"{head} may still help, but the room's solve already holds "
                "at the gaps as placed, so no least widening was found."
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
            f"frames' gaps=[{between}] nm, left to right"
            + (f", and the frames' own, top to bottom: {each} nm" if each else "")
            + "."
        )


# The attribute of a failure of the lowering's that holds the limits that the
# request that raised it was solved at, which its result names: an attribute
# of its own, as the failures are of several classes, LayoutError and the
# cell's and the PDK descriptor's among them, which hold no field for them.
_LIMITS = "_ledare_lowering_limits"


def limits_of(error: BaseException) -> Limits | None:
    """The limits that the request of the lowering's that raised ``error``,
    or the error that it was made of, was solved at (`name_limits`), so that
    a report can say them; None for an error that no request raised."""
    return getattr(error, _LIMITS, None)


def name_limits(error: BaseException, limits: Limits | None) -> None:
    """``error``, a failure that a request raised, made to name the
    ``limits`` that its result named (`limits_of`); nothing for None."""
    if limits is not None:
        setattr(error, _LIMITS, limits)


def named_like[E: BaseException](error: E, source: BaseException) -> E:
    """``error``, which its raiser made of ``source`` in its place, naming
    the limits that ``source`` names, so that no copy or replacement of a
    failure loses them."""
    name_limits(error, limits_of(source))
    return error


class RoomUnfound(Exception):
    """Raised by a function that finds an error's room (ConstraintError) for
    a room that couldn't be found, as said, which the error says."""


class Unwritable(LayoutError):
    """A conflict whose text can't be written (`Conflict.unwritable`),
    refused where its ConstraintError is made, in its words: a refusal of
    the request that ends the lowering there
    (proposals/done/lowering_in_rust.md, "Exactness"). The Rust program
    refuses it alike, where its error is made (metric.rs's `Error::of`), as
    it refuses any other value of the request that it can't hold, and no
    room's search or build goes on past a refusal (least_gaps.rs's
    `unsolved`, passes.rs's `room_failed`); the lowering's entries give it
    as the LayoutError in its words (passes.rs's `failed`), which a
    request's result holds (lowering.proto's `Refused`, of kind REQUEST) and
    its caller reads."""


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
    (``noted``), and its room, or why it couldn't be found: in a client's
    words where it gives them (``room_words``, which gives None for a room
    that it doesn't say), as a stick diagram says the room by its gap
    statements, else as the room describes itself (`Room.describe`). Where
    finding the room meets a work limit, which ``room`` raises, the text is
    the limit's in the conflict's place, located where a client located the
    error, as the limit met finding the room at once is raised in its place.

    A failed request's result is raised again as one, with plain values
    (`messages.error_of_message`): its conflict, and what the room's request
    reads of the failure (``orders``, ``crossings``). ``lowered.lower``, the
    requests' caller, raises one of the same class with the room as a
    function of that request (``lowered.room_of``), called once, when it is
    first asked for (by ``room`` or the message), as finding it builds the
    failed lowering's constraints again and solves them. The solve's own
    errors hold no room either.

    Made of a conflict whose text can't be written (`Conflict.unwritable`),
    it raises an Unwritable in its words instead, a refusal of the request
    that ends the lowering, rather than the bare ValueError or OverflowError
    that writing its text would raise (proposals/done/lowering_in_rust.md,
    "Exactness")."""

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
        room_words: Callable[[Room], str | None] | None = None,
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
        # What says the room in a client's words, where it does.
        self._room_words = room_words
        super().__init__(self._message())
        self._room = room
        # Why the room couldn't be found, where finding it failed.
        self._unfound: Unfound | None = None
        # The words of a work limit met finding the room, once its message
        # has said them, so that saying it again asks for no room again.
        self._limit_said: str | None = None
        # What the room's request reads of the failed lowering
        # (passes.rs's `room_of`), set from the failure that raised it and kept
        # by the errors made from this one (`_copy`, `whatever_the_gaps`,
        # ``lowered.lower``'s): the orders that it stated of those that a
        # picture leaves open, which the room of frames side by side holds,
        # and the shapes that its discovery found to cross a matched band
        # (keep_off.rs's `kept_off`), None where it failed before it made its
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
        return (
            self._room is None
            and self._unfound is None
            and self._locate is None
            and self._room_words is None
        )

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
            # A limit on the work propagates (decisions/routing.md,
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
        room_words: Callable[[Room], str | None] | None = None,
    ) -> ConstraintError:
        """This error, its conflict and room, found or not, with ``lead``,
        ``locate``, ``notes`` and ``room_words`` where given."""
        copy = ConstraintError(
            self.kind,
            self.conflict,
            self._room,
            reason=self.reason,
            lead=self.lead if lead is None else lead,
            locate=self._locate if locate is None else locate,
            notes=self.notes if notes is None else notes,
            room_words=self._room_words if room_words is None else room_words,
        )
        copy._unfound = self._unfound
        return self._carried(copy)

    def _carried(self, other: ConstraintError) -> ConstraintError:
        """``other``, with what the room's request reads of this error
        (``orders``, ``crossings``), the limits that it names (`named_like`)
        and its traceback."""
        other.orders = self.orders
        other.crossings = self.crossings
        return named_like(other, self).with_traceback(self.__traceback__)

    def __str__(self) -> str:
        if self._limit_said is not None:
            return self._limit_said
        message = super().__str__()
        try:
            room = self.room
        except WorkLimit as limit:
            # A work limit met finding the room, which the room's request
            # raises as it is asked for, said in the conflict's place, as
            # where the room is found at once the limit is raised in its
            # place (`lowered._failed`), located where a client located this
            # error (`located`'s and `limited`'s `limit`): its message gives
            # the limit's words rather than raising them, kept, so that the
            # room is asked for once however often the message is said;
            # ``room`` asks again each time.
            self._limit_said = str(limit)
            return self._limit_said
        if self._unfound is not None:
            return (
                f"{message}\nThe room between the rows that they need couldn't be "
                f"found: {self._unfound}"
            )
        if room is None:
            return message
        said = self._room_words(room) if self._room_words is not None else None
        if said is None:
            said = room.describe(self._locate)
        return f"{message}\n{said}"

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

    def located(
        self,
        locate: Callable[[str], str],
        room_words: Callable[[Room], str | None] | None = None,
        limit: Callable[[WorkLimit], Exception] | None = None,
    ) -> ConstraintError:
        """The same error, with its conflict's routing objects named by
        ``locate``, as a picture locates its elements, after its own lead,
        its notes gone; its room said by ``room_words`` where given, where
        they say it; and a work limit met finding its room, where the room
        is found when first asked for, raised as ``limit`` makes it where
        given, as a client locates the same limit met where the room is
        found at once (`lowered._failed`), so that the error's message says
        the limit in the client's words (``__str__``)."""
        if self.conflict is None:
            return self
        copy = self._copy(locate=locate, notes=(), room_words=room_words)
        return copy if limit is None else copy._limiting(limit)

    def limited(self, limit: Callable[[WorkLimit], Exception]) -> ConstraintError:
        """The same error, its conflict, notes and room, with a work limit
        met finding its room, where the room is found when first asked for,
        raised as ``limit`` makes it, as `located` takes it: for a client
        that names nothing of the conflict's but may name what the limit
        names."""
        return self._copy()._limiting(limit)

    def _limiting(self, limit: Callable[[WorkLimit], Exception]) -> ConstraintError:
        """This error, a copy of its own, its room's function, where its
        room is found when first asked for, raising a work limit that it
        meets as ``limit`` makes it."""
        found = self._room
        if found is None or isinstance(found, Room):
            return self
        ask: Callable[[], Room | None] = found
        said: Callable[[WorkLimit], Exception] = limit

        def room() -> Room | None:
            try:
                return ask()
            except WorkLimit as met:
                raise said(met) from None

        self._room = room
        return self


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
    whatever the row's name, is whole. Its text names each variable by
    ``locate``, a client's, where given, and ends with a client's
    ``notes``, as a conflict's does (`ConstraintError`): what a client adds,
    which the lowering never raises (``plain``, `located`)."""

    def __init__(
        self,
        names: Sequence[str],
        *,
        locate: Callable[[str], str] | None = None,
        notes: Sequence[str] = (),
    ) -> None:
        self.names = tuple(sorted(names))
        self.points = tuple(point_of(n) for n in self.names)
        self.notes = tuple(notes)
        self._locate = locate
        said = (
            f"no lower anchor for {_names(self.names, locate)}; add a spatial "
            "relation to a terminal or placed object"
        )
        super().__init__("\n".join((said, *self.notes)))

    @property
    def plain(self) -> bool:
        """Whether it holds what the lowering raises it with alone: nothing
        that names its variables, nor notes, which a client adds."""
        return self._locate is None and not self.notes

    def located(
        self, locate: Callable[[str], str], notes: Sequence[str] = ()
    ) -> Unanchored:
        """The same failure, and the limits that it names (`named_like`),
        with each variable named by ``locate``, as a client places it, and
        ``notes`` after its text."""
        found = Unanchored(self.names, locate=locate, notes=notes)
        return named_like(found, self).with_traceback(self.__traceback__)


def point_of(variable: str) -> tuple[str, Axis]:
    """``variable`` split into its point and its axis, by the suffix that
    the lowering gives a point's coordinates, ``<point>.x`` and
    ``<point>.y`` (placing.rs's `at`): the graph's object, or a free centre
    (``$centre.<name>.x``, `CENTRE`); ``variable`` itself, whole and with
    no axis, where it is no point's coordinate: one of the lowering's own
    others, whose names begin with ``$`` as no graph object's may (a row's
    offset, ``$row.<name>``, whatever the row's name, x or y among them),
    or one with neither suffix or nothing before it (a bare ``y``). A
    site's alternative's binary is its site's point, with no axis
    (`site_of`)."""
    site = site_of(variable)
    if site is not None:
        return site, ""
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
    relations (metric.rs's `anchored`). Each name is a variable of the
    solve, a point's coordinate as `point_of` splits it. Its text names each
    by ``locate``, a client's, where given, and ends with a client's
    ``notes``, as `Unanchored`'s does."""

    def __init__(
        self,
        names: Sequence[str],
        *,
        locate: Callable[[str], str] | None = None,
        notes: Sequence[str] = (),
    ) -> None:
        self.names = tuple(names)
        self.notes = tuple(notes)
        self._locate = locate
        said = (
            f"the values that the metric solve found for "
            f"{_names(self.names, locate)} hold only with other coordinates "
            "beyond half its box, which nothing anchors: the box decides them"
        )
        super().__init__("\n".join((said, *self.notes)))

    @property
    def plain(self) -> bool:
        """Whether it holds what the lowering raises it with alone: nothing
        that names its variables, nor notes, which a client adds."""
        return self._locate is None and not self.notes

    def located(
        self, locate: Callable[[str], str], notes: Sequence[str] = ()
    ) -> BoxDependent:
        """The same failure, and the limits that it names (`named_like`),
        with each variable named by ``locate``, as a client places it, and
        ``notes`` after its text."""
        found = BoxDependent(self.names, locate=locate, notes=notes)
        return named_like(found, self).with_traceback(self.__traceback__)


def _names(names: Sequence[str], locate: Callable[[str], str] | None) -> str:
    """``names`` as a failure's text lists them: as Python writes a list of
    them, or, named by ``locate``, a client's, each as it says, between
    brackets."""
    if locate is None:
        return str(list(names))
    return "[" + ", ".join(locate(n) for n in names) + "]"


def _um(nm: int) -> str:
    text = f"{nm / 1000:.3f}".rstrip("0").rstrip(".")
    return "0" if text in ("", "-0") else text


def _located(
    reason: str, names: Sequence[str], locate: Callable[[str], str] | None
) -> str:
    """``reason`` with each of ``names`` that it names, as a whole word,
    replaced by what ``locate`` says of it; but a name that a quote opens,
    as a statement that the reason quotes writes it (``no_end_pads(...,
    at='v')``), keeps its words, which the statement takes as written
    (decisions/routing.md, "A lowering's failure holds as records ..."),
    where a name before a possessive's ``'s`` is located."""
    if locate is None or not names:
        return reason
    alternatives = "|".join(
        re.escape(n) for n in sorted(set(names), key=lambda n: (-len(n), n))
    )
    word = r"[\w.+\-$]"
    return re.sub(
        rf"(?<!{word})(?<!['\"])(?:{alternatives})(?!{word})",
        lambda m: locate(m[0]),
        reason,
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
    with, its last part, read as constraints.rs's `one_of` writes it, ASCII digits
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
# though `int()` reads others too (decisions/routing.md, "The
# lowering's requests and its results ... are messages ..."); and the one of
# `DIGITS` digits whose number from 1 has more.
_OPTION = re.compile(r"[0-9]+")
_NINES = "9" * DIGITS


def _option(name: str) -> str:
    """The number of the option of a choice's binary ``name``, from 1, as a
    report numbers it: its last part, from 0 (constraints.rs's `one_of`)."""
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


class Fault(LayoutError):
    """A fault of the metric solver's or of the lowering's own, not of the
    request, which the lowering finds by checking what they return: an
    error that the solver reports; a point of its that breaks a row, stands
    in none of a choice's options, misses an optimum that it reported or
    lies beyond its bounds; an infeasible verdict that a point found before
    refutes; or cuts that the lowering drew other than its solve chose them
    or the arrays' rule held them. Its text, composed where it is raised,
    says which, and a request's result tells it apart from a refusal of the
    request (decisions/routing.md, "A lowering's failure holds as
    records ...")."""


class WorkLimit(LayoutError):
    """The metric solve reached a limit on its work, a solve's work limit or
    its conflict limit, or, an OutOfBudget, its budget: it proves nothing of
    the layouts that the routing states, and no loop that recovers from a
    failure recovers from it (decisions/routing.md, "Budget the
    metric solve's work in CP-SAT's deterministic time and its conflicts,
    ..."). It holds the pass whose metric met it (``pass_``), the level or
    the query whose solve met a solve's limit (``what``, "" for the budget,
    which no one solve meets alone), the limit at its value (``limit``) and
    what each kind of the metric's calls of CP-SAT had spent, the stopped
    call's and what the metric carried in from those before it among it
    (``spent``), and, where its pass's solve or its proof met it, what the
    pass left open (``open_``, None elsewhere), from which its text is
    rendered (`failures.work_limit`), and then a client's ``notes``, as a
    conflict's (`ConstraintError`): what a client adds, as where the
    choices that the pass left open stand in its own words, which the
    lowering never raises (``plain``, `noted`). Its class is the limit's: a
    TypeError where it isn't (`of`)."""

    def __init__(
        self,
        pass_: Pass,
        what: str,
        limit: Limit,
        spent: Sequence[Spent],
        open_: OpenChoices | None = None,
        *,
        notes: Sequence[str] = (),
    ) -> None:
        if (limit.met == "budget") != isinstance(self, OutOfBudget):
            raise TypeError(
                f"a {type(self).__name__} of a {limit.met} limit: the budget's is "
                "an OutOfBudget, a solve's a WorkLimit"
            )
        self.pass_ = pass_
        self.what = what
        self.limit = limit
        self.spent = tuple(spent)
        self.open_ = open_
        self.notes = tuple(notes)
        said = work_limit(pass_, what, limit, self.spent, open_)
        super().__init__("\n".join((said, *self.notes)))

    @staticmethod
    def of(
        pass_: Pass,
        what: str,
        limit: Limit,
        spent: Sequence[Spent],
        open_: OpenChoices | None = None,
        *,
        notes: Sequence[str] = (),
    ) -> WorkLimit:
        """The error of a metric solve of ``pass_`` that met ``limit``, of
        its class: an OutOfBudget where it is the budget, else a
        WorkLimit."""
        kind = OutOfBudget if limit.met == "budget" else WorkLimit
        return kind(pass_, what, limit, spent, open_, notes=notes)

    @property
    def plain(self) -> bool:
        """Whether it holds what the lowering raises it with alone: no
        notes, which a client adds."""
        return not self.notes

    def noted(self, note: str) -> WorkLimit:
        """The same failure, of its class, its records and the limits that
        it names (`named_like`), with ``note`` after its text."""
        found = WorkLimit.of(
            self.pass_,
            self.what,
            self.limit,
            self.spent,
            self.open_,
            notes=(*self.notes, note),
        )
        return named_like(found, self).with_traceback(self.__traceback__)


class OutOfBudget(WorkLimit):
    """The metric solve's budget of deterministic time ran out, which a
    request's result tells apart from a solve's limit, as the solve's
    narrowing does."""
