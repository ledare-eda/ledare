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
from collections import deque
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, replace
from fractions import Fraction
from math import gcd, lcm
from time import monotonic, process_time
from typing import TYPE_CHECKING

import highspy
import numpy as np
from scipy import sparse

from ic.ledare.layout.layout import LayoutError

if TYPE_CHECKING:
    from ic.ledare.layout.routing.lowering import _Made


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

    def value(self, values: Mapping[str, int]) -> int:
        return sum(values[n] * c for n, c in self.terms)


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
    could hold off it), or the narrowing stopped. Each row is needed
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
        # Only rows that the narrowing left unnarrowed are cut short: a
        # conflict's every row is needed for its sum.
        shown = n if not self.stopped else _SHOWN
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
    order and x kept; None where no gaps can make them hold. Where frames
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
        objects named by ``locate``."""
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


class ConstraintError(LayoutError):
    """Selected metric constraints contradict each other: ``conflict``, where
    the solve found one, is some of them that can't all hold, and ``room``,
    for a lowering on native rows, what room between the rows they need,
    which the message ends with.

    The room may be given as a function that finds it, called once, when
    it is first asked for (by ``room`` or the message): finding it is a
    solve, which a caller that recovers from the error, as ``draw`` does by
    turning orders, needn't pay for."""

    def __init__(
        self,
        message: str,
        conflict: Conflict | None = None,
        room: Room | Callable[[], Room | None] | None = None,
    ) -> None:
        super().__init__(message)
        self.conflict = conflict
        self._room = room
        # Why the room couldn't be found, where finding it failed.
        self._unfound = ""
        # What names the routing objects in the room's conflict too.
        self._locate: Callable[[str], str] | None = None
        # Whether it is a second cut's conflict that wider rows would mend,
        # raised on rows whose gaps are all pinned for ``draw`` to turn
        # orders (`lowering._lower_doubled`), which lowers them again
        # keeping its cuts itself where no turn holds.
        self.second_cut = False
        # The failed lowering's constraints, where it failed after making
        # them: the trial's data that the lowering's loops read to find the
        # room that they need and to order the conflict, set by the
        # lowering that raised it, and kept by the errors made from this
        # one (`_copy`, `whatever_the_gaps`, the lowering's on native rows).
        self.made: _Made | None = None

    @property
    def room(self) -> Room | None:
        found = self._room
        if found is None or isinstance(found, Room):
            return found
        try:
            self._room = found()
        except RoomUnfound as error:
            self._room = None
            self._unfound = str(error)
        except Exception as error:  # noqa: BLE001 - the conflict comes first.
            # The error says what can't hold whether or not the room is
            # found; a fault in finding it mustn't hide that.
            self._room = None
            self._unfound = f"{type(error).__name__}: {error}"
        return self._room

    @property
    def unfound(self) -> str:
        """Why the room couldn't be found, once it was asked for and finding
        it failed; else empty."""
        return self._unfound

    def _copy(self, message: str) -> ConstraintError:
        """This error's conflict and room, found or not, with ``message``."""
        copy = ConstraintError(message, self.conflict, self._room)
        copy._unfound = self._unfound
        copy._locate = self._locate
        copy.made = self.made
        return copy.with_traceback(self.__traceback__)

    def __str__(self) -> str:
        message = super().__str__()
        room = self.room
        if self._unfound:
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
        lead = (
            "contradictory geometry constraints, whatever the gaps between the "
            "rows, every row's order and x kept"
        )
        if room.framed:
            lead = (
                "contradictory geometry constraints, whatever the gaps between the "
                "rows and the frames, every row's order and x within its frame kept"
            )
        led = ConstraintError(room.conflict.describe(self._locate, lead), room.conflict)
        led.made = self.made
        return led.with_traceback(self.__traceback__)

    def noted(self, note: str) -> ConstraintError:
        """The same error, its conflict and room, with ``note`` after the
        conflict."""
        return self._copy(f"{super().__str__()}\n{note}")

    @classmethod
    def of(
        cls, conflict: Conflict, room: Room | Callable[[], Room | None] | None = None
    ) -> ConstraintError:
        return cls(conflict.describe(), conflict, room)

    def located(self, locate: Callable[[str], str]) -> ConstraintError:
        """The same error, with its conflict's routing objects named by
        ``locate``, as a picture locates its elements."""
        if self.conflict is None:
            return self
        located = self._copy(self.conflict.describe(locate))
        located._locate = locate
        return located


class UnspecifiedGeometry(LayoutError):
    """A coordinate or separation choice is not determined structurally."""


class Unanchored(UnspecifiedGeometry):
    """Coordinates that no relation bounds from below, through others, by
    anything placed: ``names``, each an object's name and its axis
    (``end.C27.load+2.x``)."""

    def __init__(self, names: Sequence[str]) -> None:
        self.names = tuple(sorted(names))
        super().__init__(
            f"no lower anchor for {list(self.names)}; add a spatial relation to "
            "a terminal or placed object"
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


def _option(name: str) -> str:
    """The number of the option of a choice's binary ``name``, from 1, as a
    report numbers it: its last part, from 0 (Constraints.one_of)."""
    return str(int(name.rsplit(".", 1)[1]) + 1)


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


# HiGHS's options for every solve (_highs): no log; one thread, so that the
# CPU budget counts one CPU (its default takes half of the machine's, most
# of them waiting); an optimum, not one within a gap; and no feasibility
# jump, a heuristic for a first point, which costs HiGHS 1.11.0 2 to 3 ms
# a solve on tie-breaks that take 1 to 6 ms without it (6.5 ms on a model
# of two variables), and which a solve after the first doesn't need, as it
# starts from the point before it (IntegerMetric._optimize's ``start``).
_OPTIONS: tuple[tuple[str, bool | int | float], ...] = (
    ("output_flag", False),
    ("threads", 1),
    ("mip_rel_gap", 0.0),
    ("mip_heuristic_run_feasibility_jump", False),
)


@dataclass(frozen=True)
class _Verdict:
    """What HiGHS made of a model (``_highs``): ``status``, "optimal",
    "infeasible", "unbounded", "either" (unbounded or infeasible, which
    presolve can't tell apart), or else HiGHS's words for a solve that
    didn't finish; where optimal, its point, its objective, whether its
    dual bound leaves no whole number below the objective (``proven``),
    and for a linear program each row's dual."""

    status: str
    x: np.ndarray | None = None
    objective: float = 0.0
    proven: bool = False
    duals: np.ndarray | None = None


_STATUS = {
    highspy.HighsModelStatus.kOptimal: "optimal",
    highspy.HighsModelStatus.kInfeasible: "infeasible",
    highspy.HighsModelStatus.kUnbounded: "unbounded",
    highspy.HighsModelStatus.kUnboundedOrInfeasible: "either",
}


def _columns(names: Sequence[str]) -> tuple[np.ndarray, np.ndarray]:
    """Each of ``names``' least and greatest values: unbounded, but a
    binary, from 0 to 1."""
    chosen = np.array([binary(n) for n in names], dtype=bool)
    return np.where(chosen, 0.0, -np.inf), np.where(chosen, 1.0, np.inf)


def _accepted(status: highspy.HighsStatus, what: str) -> None:
    """Raises LayoutError unless HiGHS accepted ``what`` (``status``)."""
    if status != highspy.HighsStatus.kOk:
        raise LayoutError(f"HiGHS refused {what}: {status.name}")


def _highs(
    cost: np.ndarray,
    rows: sparse.csr_array,
    lower: np.ndarray,
    upper: np.ndarray,
    columns: tuple[np.ndarray, np.ndarray],
    *,
    presolve: bool,
    time_limit: float,
    integral: bool = True,
    start: np.ndarray | None = None,
) -> _Verdict:
    """HiGHS's verdict on minimizing ``cost`` over ``rows`` between
    ``lower`` and ``upper`` (infinite where a row has no bound), each
    variable within ``columns``, in integers unless ``integral`` is False,
    with or without its presolve, within ``time_limit`` seconds, from the
    point ``start`` where given, which meets them. Raises LayoutError
    where HiGHS refuses an option, the model or the point, as a version
    that renamed an option would, rather than solve otherwise."""
    highs = highspy.Highs()
    options = (
        *_OPTIONS,
        ("presolve", "on" if presolve else "off"),
        ("time_limit", float(time_limit)),
    )
    for option, value in options:
        _accepted(highs.setOptionValue(option, value), f"the option {option}")
    by_column = sparse.csc_array(rows)
    kind = (
        highspy.HighsVarType.kInteger if integral else highspy.HighsVarType.kContinuous
    )
    passed = highs.passModel(
        rows.shape[1],
        rows.shape[0],
        by_column.nnz,
        int(highspy.MatrixFormat.kColwise),
        int(highspy.ObjSense.kMinimize),
        0.0,
        cost.astype(np.float64),
        columns[0].astype(np.float64),
        columns[1].astype(np.float64),
        lower.astype(np.float64),
        upper.astype(np.float64),
        by_column.indptr.astype(np.int32),
        by_column.indices.astype(np.int32),
        by_column.data.astype(np.float64),
        np.full(rows.shape[1], int(kind), dtype=np.int32),
    )
    _accepted(passed, "the model")
    if start is not None:
        point = highspy.HighsSolution()
        point.col_value = start.astype(np.float64).tolist()
        point.value_valid = True
        _accepted(highs.setSolution(point), "the point to start from")
    highs.run()
    model = highs.getModelStatus()
    status = _STATUS.get(model, highs.modelStatusToString(model))
    if status != "optimal":
        return _Verdict(status)
    info = highs.getInfo()
    solution = highs.getSolution()
    objective = info.objective_function_value
    return _Verdict(
        status,
        np.asarray(solution.col_value, dtype=np.float64),
        objective,
        # The objective is a whole number at an integer point, so a bound
        # above it less a half leaves none below it. This catches HiGHS
        # 1.8.0 calling a start optimal with no bound (-inf) where its
        # presolve had wrongly found the rows infeasible, on !324's rows;
        # not a solver that wrongly rules out every better point and
        # reports the start with a bound at its objective, as 1.8.0 does on
        # metric_cases.txtpb's rows (decisions/authored_routing.md, "The
        # metric solve runs HiGHS 1.11.0, ...").
        not integral or info.mip_dual_bound > objective - 0.5,
        np.asarray(solution.row_dual, dtype=np.float64) if not integral else None,
    )


class _OutOfBudget(LayoutError):
    """The metric solve's CPU or wall-clock budget ran out."""


class _Unsettled(Exception):
    """A narrowing solve that didn't settle whether its rows can hold."""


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


def _components(rows: Sequence[Row]) -> list[list[Row]]:
    """``rows`` in groups that share no variable, each in their order."""
    parent: dict[str, str] = {}

    def find(name: str) -> str:
        while parent.setdefault(name, name) != name:
            parent[name] = parent[parent[name]]
            name = parent[name]
        return name

    for row in rows:
        first = find(row.terms[0][0])
        for name, _ in row.terms[1:]:
            parent[find(name)] = first
    groups: dict[str, list[Row]] = {}
    for row in rows:
        groups.setdefault(find(row.terms[0][0]), []).append(row)
    return list(groups.values())


def _matrix(
    rows: Sequence[Row],
) -> tuple[list[str], sparse.csr_array, np.ndarray, np.ndarray]:
    """The variables of ``rows``, and the rows as a matrix with their lower
    and upper bounds (infinite where a row has none)."""
    names = sorted({n for row in rows for n, _ in row.terms})
    index = {n: i for i, n in enumerate(names)}
    entries = [(i, index[n], k) for i, row in enumerate(rows) for n, k in row.terms]
    matrix = sparse.csr_array(
        (
            np.array([e[2] for e in entries], dtype=float),
            (
                np.array([e[0] for e in entries], dtype=np.int64),
                np.array([e[1] for e in entries], dtype=np.int64),
            ),
        ),
        shape=(len(rows), len(names)),
    )
    lower = np.array([row.lower for row in rows], dtype=float)
    upper = np.array(
        [np.inf if row.upper is None else row.upper for row in rows], dtype=float
    )
    return names, matrix, lower, upper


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


class _Settled:
    """Which variables a metric solve's rows and the rows that it has fixed
    so far settle, for its tie-breaks (``IntegerMetric.solve``): those that
    equalities fix, once all but one of an equality's variables are fixed,
    the origin first, and those that others determine, once those are
    (``determined``); and, of any other, the lower bound that paths of
    differences from fixed variables give, through any others."""

    def __init__(
        self,
        rows: Sequence[Row],
        fixed: Sequence[Row],
        determined: Sequence[Determined] = (),
    ) -> None:
        # The variables of each equality: a row whose bounds are equal, or
        # two differences b - a >= d and a - b >= -d.
        equalities: list[set[str]] = []
        differences: dict[tuple[str, str], int] = {}
        # The differences that each variable bounds others from below by:
        # b >= a + d, as (b, d) by a; a row d <= b - a <= e gives a >= b -
        # e too.
        self._above: dict[str, list[tuple[str, int]]] = {}
        for row in (*rows, *fixed):
            # A row's variables are those whose coefficients don't add up to
            # nothing: the wire length keeps a node between two collinear
            # segments at 0, and the row neither fixes it nor bounds it.
            summed: dict[str, int] = {}
            for name, k in row.terms:
                summed[name] = summed.get(name, 0) + k
            terms = [(n, k) for n, k in summed.items() if k]
            two = sorted(k for _, k in terms) == [-1, 1]
            if two:
                (b, _), (a, _) = sorted(terms, key=lambda t: -t[1])
                self._above.setdefault(a, []).append((b, row.lower))
                if row.upper is not None:
                    self._above.setdefault(b, []).append((a, -row.upper))
            if row.upper is not None and row.lower == row.upper:
                equalities.append({n for n, _ in terms})
            elif row.upper is None and two:
                (b, _), (a, _) = sorted(terms, key=lambda t: -t[1])
                differences[(b, a)] = row.lower
        for (b, a), d in differences.items():
            if b < a and differences.get((a, b)) == -d:
                equalities.append({a, b})
        self._equalities = equalities
        self._of: dict[str, list[int]] = {}
        for i, names in enumerate(equalities):
            for name in names:
                self._of.setdefault(name, []).append(i)
        # How many variables of each equality aren't fixed yet.
        self._open = [len(names) for names in equalities]
        # The variables that others determine, as a point stands
        # (IntegerMetric's ``determined``), and how many of those aren't
        # fixed yet.
        self._determined = [tuple(after) for _, after in determined]
        self._by: dict[str, list[int]] = {}
        for i, (before, _) in enumerate(determined):
            for name in before:
                self._by.setdefault(name, []).append(i)
        self._unfixed = [len(set(before)) for before, _ in determined]
        self._fixed: set[str] = set()
        # The fixed variables in the order fixed, and how many of them the
        # lower bounds (``_least``) have been carried from so far.
        self._order: list[str] = []
        self._carried = 0
        self._least: dict[str, int] = {}
        for i, names in enumerate(equalities):
            if len(names) == 1:
                self.fix(next(iter(names)))
        for i, count in enumerate(self._unfixed):
            if count == 0:
                for name in self._determined[i]:
                    self.fix(name)

    def fixes(self, name: str) -> bool:
        return name in self._fixed

    def fix(self, name: str) -> None:
        """``name`` is fixed, and so is the last open variable of each
        equality that it closes, in turn."""
        pending = [name]
        while pending:
            found = pending.pop()
            if found in self._fixed:
                continue
            self._fixed.add(found)
            self._order.append(found)
            for i in self._of.get(found, ()):
                self._open[i] -= 1
                if self._open[i] == 1:
                    pending.extend(self._equalities[i] - self._fixed)
            for i in self._by.get(found, ()):
                self._unfixed[i] -= 1
                if self._unfixed[i] == 0:
                    pending.extend(self._determined[i])

    def values(self, values: Mapping[str, int]) -> dict[str, int]:
        """The fixed variables' ``values``, as a point that meets every row
        gives them."""
        return {name: values[name] for name in self._fixed if name in values}

    def least(self, name: str, values: Mapping[str, int]) -> int | None:
        """The largest lower bound of ``name`` that a path of differences
        from a fixed variable gives, through any variables not fixed, by
        the fixed variables' ``values``, which a point that meets every row
        gives them; None where none does. Wherever the rows hold, ``name``
        is at least that, so a point at it has its least. The bounds are
        carried from each variable once, when first asked for after it is
        fixed: they only grow as more are fixed."""
        queue: deque[str] = deque()
        for found in self._order[self._carried :]:
            if found in values:
                self._least[found] = values[found]
                queue.append(found)
        self._carried = len(self._order)
        queued = set(queue)
        while queue:
            a = queue.popleft()
            queued.discard(a)
            base = self._least[a]
            for b, d in self._above.get(a, ()):
                if b in self._fixed:
                    continue
                bound = base + d
                if self._least.get(b, bound - 1) < bound:
                    self._least[b] = bound
                    if b not in queued:
                        queued.add(b)
                        queue.append(b)
        return None if name in self._fixed else self._least.get(name)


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
        # While narrowing a conflict, the rows that can't all hold so far.
        self._narrowed: list[Row] = []
        # Large block checks share CPUs with Bazel simulations. Bound actual
        # solver work separately so descheduling does not exhaust that budget.
        self.cpu_deadline = process_time() + 60
        self.deadline = monotonic() + 300
        self._bounds: dict[tuple[tuple[str, int], ...], int | None] = {}
        # The rows as a sparse integer matrix, built once: every solve shares
        # them, and the solver's result is checked against them exactly.
        self._index = {n: i for i, n in enumerate(self.names)}
        self._matrix, self._lower, self._upper, self._bounded = self._arrays(self.rows)

    def _arrays(
        self, rows: Sequence[Row]
    ) -> tuple[sparse.csr_array, np.ndarray, np.ndarray, np.ndarray]:
        entries = [
            (i, self._index[n], c) for i, row in enumerate(rows) for n, c in row.terms
        ]
        r = np.array([e[0] for e in entries], dtype=np.int64)
        c = np.array([e[1] for e in entries], dtype=np.int64)
        v = np.array([e[2] for e in entries], dtype=np.int64)
        matrix = sparse.csr_array((v, (r, c)), shape=(len(rows), len(self._index)))
        lower = np.array([row.lower for row in rows], dtype=np.int64)
        upper = np.array([row.upper or 0 for row in rows], dtype=np.int64)
        bounded = np.array([row.upper is not None for row in rows], dtype=bool)
        return matrix, lower, upper, bounded

    def _remaining(self) -> float:
        cpu = self.cpu_deadline - process_time()
        wall = self.deadline - monotonic()
        if cpu <= 0:
            raise _OutOfBudget("metric solve exceeded its 60 CPU-second budget")
        if wall <= 0:
            raise _OutOfBudget("metric solve exceeded its 300 wall-second budget")
        return min(cpu, wall)

    def _optimize(
        self,
        objective: Mapping[str, int],
        fixed: Sequence[Row] = (),
        given: Mapping[str, int] | None = None,
        start: Mapping[str, int] | None = None,
    ) -> dict[str, int] | None:
        """The values that minimize ``objective`` subject to the rows and
        ``fixed``; None where it is unbounded. With ``given``, the values of
        variables that the rows and ``fixed`` fix, which a point that meets
        them gives, the solve is over the other variables, those stand at
        them, and the rows that they leave constant are left out: the rows
        then allow what they allowed of the others, with the same optima, in
        a smaller solve, as a tie-break late in a large picture's solve has
        most variables fixed. With ``start``, a point that meets the rows
        and ``fixed``, the solver starts from it: it has then only to prove
        an optimum that it often already is, and its result is no worse."""
        remaining = self._remaining()
        rows = (*self.rows, *fixed)
        matrix, lower, upper, bounded = (
            self._matrix,
            self._lower,
            self._upper,
            self._bounded,
        )
        if fixed:
            extra = self._arrays(fixed)
            matrix = sparse.vstack([matrix, extra[0]], format="csr")
            lower = np.concatenate([lower, extra[1]])
            upper = np.concatenate([upper, extra[2]])
            bounded = np.concatenate([bounded, extra[3]])
        known = np.zeros(len(self.names), dtype=np.int64)
        free = np.arange(len(self.names))
        solved, low, high, within = matrix, lower, upper, bounded
        if given:
            held = np.zeros(len(self.names), dtype=bool)
            for name, value in given.items():
                held[self._index[name]] = True
                known[self._index[name]] = value
            free = np.flatnonzero(~held)
            columns = matrix.tocsc()
            shift = columns[:, np.flatnonzero(held)] @ known[held]
            reduced = columns[:, free].tocsr()
            live = np.flatnonzero(np.diff(reduced.indptr))
            solved = reduced[live]
            low, high = lower[live] - shift[live], upper[live] - shift[live]
            within = bounded[live]
        model = (
            sparse.csr_array(solved),
            low.astype(np.float64),
            np.where(within, high.astype(np.float64), np.inf),
            _columns([self.names[i] for i in free]),
        )
        cost = np.array([objective.get(self.names[i], 0) for i in free], dtype=float)
        begin = (
            None
            if start is None
            else np.array([start[self.names[i]] for i in free], dtype=np.int64)
        )
        result = _highs(cost, *model, presolve=True, time_limit=remaining, start=begin)
        if result.status in ("infeasible", "unbounded", "either") or (
            result.status == "optimal" and not result.proven
        ):
            # Presolve can conflate the first three. A clearance query over
            # the original feasible set may legitimately be unbounded;
            # distinguish it without adding artificial bounds or accepting a
            # chosen optimum. Presolve can also call feasible rows
            # infeasible, depending on the objective: HiGHS 1.8 did so for
            # one of the SKY130 bank's tie-breaks with layered orders, and
            # for some of the folded cascode's, though the point before met
            # every row; given that point, it called it optimal, with no
            # bound to prove it. So only the solver without presolve may
            # call the constraints contradictory, or a query unbounded,
            # which would leave a clearance unproven and have draw() add an
            # order.
            result = _highs(
                cost, *model, presolve=False, time_limit=self._remaining(), start=begin
            )
            if result.status == "either":
                # Still ambiguous: a feasible set means the query is unbounded.
                feasible = _highs(
                    np.zeros(len(free)),
                    *model,
                    presolve=False,
                    time_limit=self._remaining(),
                )
                if feasible.status == "optimal":
                    return None
                result = feasible
        if result.status == "infeasible":
            # solve() reports the first solve's conflict; a later solve's or
            # a clearance query's verdict is the solver's fault.
            raise ConstraintError("the metric solve's rows can't all hold")
        if result.status == "unbounded":
            return None
        if result.status == "optimal" and not result.proven:
            raise LayoutError(
                "metric solve did not finish: the solver's optimum has no bound "
                "that proves it, without presolve too"
            )
        if result.status != "optimal" or result.x is None:
            raise LayoutError(f"metric solve did not finish: {result.status}")
        x = known.copy()
        x[free] = np.rint(result.x).astype(np.int64)
        values = {n: int(v) for n, v in zip(self.names, x, strict=True)}
        # Floating solver output is only accepted after exact integer checking.
        got = matrix @ x
        invalid = np.flatnonzero((got < lower) | (bounded & (got > upper)))
        if invalid.size:
            raise LayoutError(
                f"metric solver returned invalid geometry: {rows[invalid[0]].reason}"
            )
        optimum = sum(c * values[n] for n, c in objective.items())
        if abs(result.objective - optimum) > 1e-6:
            raise LayoutError("metric solver returned a nonintegral objective")
        if start is not None and optimum > sum(
            c * start[n] for n, c in objective.items()
        ):
            raise LayoutError(
                "the metric solver returned an optimum worse than the point that it "
                "started from, which meets every row: a fault of the solver"
            )
        return values

    def minimum(self, terms: Mapping[str, int]) -> int | None:
        key = tuple(sorted((n, c) for n, c in terms.items() if c))
        if key not in self._bounds:
            values = self._optimize(dict(key))
            self._bounds[key] = (
                None if values is None else sum(c * values[n] for n, c in key)
            )
        return self._bounds[key]

    def _later(
        self,
        what: str,
        objective: Mapping[str, int],
        fixed: Sequence[Row],
        point: Mapping[str, int],
        given: Mapping[str, int] | None = None,
    ) -> dict[str, int] | None:
        """A solve after the first, from ``point``, the one before it, which
        meets its rows, the fixed ones included: the solver can't rightly
        call them infeasible, and where it does, that is its fault."""
        try:
            return self._optimize(objective, fixed, given, point)
        except ConstraintError as error:
            raise LayoutError(
                f"the metric solver called {what} infeasible, though the point "
                "before it met every row: a fault of the solver, not "
                "contradictory geometry"
            ) from error

    def solve(
        self,
        objective: Mapping[str, int],
        extent: Mapping[str, int] | None = None,
        ties: Sequence[str] = (),
        *,
        rest: bool = True,
        narrow: bool = True,
    ) -> dict[str, int]:
        """The values that minimize ``objective``; among those, ``extent``
        (the cell's, by its edges' variables); then each variable in turn at
        its least, those in ``ties`` first, in their order, and then, unless
        ``rest`` is False, the rest by name, each by a solve of its own but
        where the rows settle it (``_Settled``). Where no values meet the rows,
        raises ConstraintError with a conflict among them (see
        ``conflict``), or, if ``narrow`` is False, without one."""
        try:
            values = self._optimize(objective)
        except ConstraintError:
            if not narrow:
                raise
            raise ConstraintError.of(self.conflict()) from None
        if values is None:
            raise UnspecifiedGeometry("metric compaction objective is unbounded")
        optimum = sum(c * values[n] for n, c in objective.items())
        fixed = [Row(tuple(sorted(objective.items())), optimum, optimum, "wire length")]
        if extent:
            # A tie in the objective, such as a via's escape against the pin
            # below it while the pin's minimum area sets the cell's edge, goes
            # to the smaller cell, on every side alike.
            values = self._later("the cell's extent", extent, fixed, values)
            if values is None:
                raise UnspecifiedGeometry("the cell's extent is unbounded")
            least = sum(c * values[n] for n, c in extent.items())
            fixed.append(Row(tuple(sorted(extent.items())), least, least, "extent"))
        # A mathematical tie-break, independent of solver enumeration order:
        # in the order given, which the lowering takes from its graph, so
        # that renaming an object moves nothing. The rest follow by name:
        # the free centres of reflections ($centre.*), which the coordinates
        # of their pairs, broken before them, already fix.
        names = set(self.names)
        given = [n for n in dict.fromkeys(ties) if n in names]
        others = sorted(names - set(given) - self.choices) if rest else []
        # A tie-break that the rows already settle isn't solved: where they
        # fix its variable, given those broken before it, or the point is at
        # a lower bound of it that differences from fixed variables give,
        # which is then its least. Either way every coordinate is what
        # solving it gives, at a solve's cost saved: most of a large
        # picture's, whose equalities (a via at its pin, a wire's alignment,
        # a mirror image) fix most coordinates once one is broken.
        settled = _Settled(self.rows, fixed, self.determined)
        for name in (*given, *others):
            if name == "$zero" or settled.fixes(name):
                continue
            least = settled.least(name, values)
            if least is None or least != values[name]:
                selected = self._later(
                    f"the tie-break for {name}",
                    {name: 1},
                    fixed,
                    values,
                    settled.values(values),
                )
                if selected is None:
                    raise Unanchored([name])
                values = selected
            fixed.append(Row(((name, 1),), values[name], values[name], "tie-break"))
            settled.fix(name)
        return values

    def conflict(self) -> Conflict:
        """Rows that can't all hold, each of them needed, of rows that the
        solver without presolve called infeasible: an irreducible infeasible
        subset, by a deletion filter, which drops rows and keeps each drop
        where the rest still can't hold. Rows that share no variable are
        independent, so it starts from the smallest group of rows that
        can't hold by itself. Where the rows' linear relaxation can't hold,
        it narrows them with linear programs, from the rows that the duals
        of a relaxation with an elastic slack in each row single out, and
        then with integer programs, which each have few rows by then; where
        the relaxation can hold, as for a centre that the grid puts between
        two points, with integer programs on all of them. An equality's two
        differences of one reason, such as an alignment's, are one unit,
        kept or dropped together. Within the solve's budget: where it runs
        out, the conflict says so, with the rows left so far. The rows are
        listed along their chain (``_chain``)."""
        rows: list[Row] = []
        for row in _constraints([_at_origin(r) for r in self.rows]):
            if row.terms:
                rows.append(row)
            elif not _holds_without_terms(row):
                factor = 1 if row.lower > 0 else -1
                return Conflict((row,), self.grid, (factor,), len(self.rows))
        self._narrowed = rows
        try:
            core = self._narrow(rows)
            chooses = any(binary(n) for r in core for n, _ in r.terms)
            # A sum through a choice's rows would show its relaxation, not
            # the geometry.
            factors = None if chooses else _certificate(core)
            off_grid = False
            if factors is None:
                # Without a sum, only the solver says that the rows can't
                # hold, and its point is checked: confirm it.
                if self._holds(core, integral=True):
                    raise LayoutError(
                        "the metric solver called the rows infeasible, but finds "
                        "the conflict it narrowed them to feasible: a fault of "
                        "the solver, not contradictory geometry"
                    )
                off_grid = not chooses and self._holds(core, integral=False)
        except _OutOfBudget:
            stopped = "the metric solve's budget ran out"
        except _Unsettled as error:
            stopped = f"the solver stopped ({error})"
        else:
            shown, factors = _chain(core, factors)
            return Conflict(
                shown,
                self.grid,
                factors,
                len(self.rows),
                off_grid=off_grid,
                chooses=chooses,
            )
        return Conflict(tuple(self._narrowed), self.grid, None, len(self.rows), stopped)

    def _narrow(self, rows: list[Row]) -> list[Row]:
        groups = sorted(_components(rows), key=len)
        start = next((g for g in groups if not self._holds(g, integral=False)), None)
        if start is not None:
            self._narrowed = start
            support = self._elastic_support(start)
            if support is not None and not self._holds(support, integral=False):
                start = support
                self._narrowed = start
            start = self._filter(start, integral=False)
        else:
            start = next((g for g in groups if not self._holds(g, integral=True)), None)
            if start is None:
                raise LayoutError(
                    "the metric solver called the rows infeasible, but each group "
                    "of them that shares variables holds when asked again: a fault "
                    "of the solver, not contradictory geometry"
                )
            self._narrowed = start
        return self._filter(start, integral=True)

    def _filter(self, rows: list[Row], *, integral: bool) -> list[Row]:
        """A deletion filter: drop rows, and keep each drop where the rest
        still can't hold, a chunk at a time, halving the chunk where the rest
        could, down to one row, which is then needed. Rows found needed stay
        needed as others are dropped."""
        current = list(rows)
        needed = 0  # current[:needed] are each needed
        chunk = len(current)
        while needed < len(current):
            chunk = min(chunk, len(current) - needed)
            trial = current[:needed] + current[needed + chunk :]
            if not self._holds(trial, integral=integral):
                current = trial
                self._narrowed = current
            elif chunk > 1:
                chunk = (chunk + 1) // 2
            else:
                needed += 1
                chunk = len(current) - needed
        return current

    def _holds(self, rows: Sequence[Row], *, integral: bool) -> bool:
        """Whether some point meets ``rows``, by the solver without
        presolve, in integers or not; raises _Unsettled where it can't say."""
        if not rows:
            return True
        names, matrix, lower, upper = _matrix(rows)
        result = _highs(
            np.zeros(len(names)),
            matrix,
            lower,
            upper,
            _columns(names),
            presolve=False,
            time_limit=self._remaining(),
            integral=integral,
        )
        if result.status == "optimal" and result.x is not None:
            if not integral:
                return True
            # A point in integers is checked exactly, as a solve's is.
            x = np.rint(result.x).astype(np.int64)
            got = {n: int(v) for n, v in zip(names, x, strict=True)}
            if all(
                row.lower <= row.value(got)
                and (row.upper is None or row.value(got) <= row.upper)
                for row in rows
            ):
                return True
            raise _Unsettled("its point breaks a row")
        if result.status == "infeasible":
            return False
        raise _Unsettled(result.status)

    def _elastic_support(self, rows: Sequence[Row]) -> list[Row] | None:
        """The rows that a relaxation singles out: with a slack at least
        zero in each bound of each row, whose sum it minimizes, the rows
        whose bounds have duals other than zero can't hold together, up to
        the solver's tolerance."""
        names, matrix, lower, upper = _matrix(rows)
        n, k = len(names), len(rows)
        bounded = np.flatnonzero(np.isfinite(upper))
        b = len(bounded)
        # The variables, then a slack for each row's lower bound and one for
        # each upper bound: -a.x - s <= -lower, and a.x - t <= upper.
        picked = sparse.csr_array(
            (np.ones(b), (np.arange(b), bounded)), shape=(b, k)
        ).tocsr()
        inequalities = sparse.block_array(
            [
                [-matrix, -sparse.eye_array(k), None],
                [picked @ matrix, None, -sparse.eye_array(b)],
            ]
            if b
            else [[-matrix, -sparse.eye_array(k)]],
            format="csr",
        )
        slack = np.full(k + b, np.inf)
        free = _columns(names)
        result = _highs(
            np.concatenate([np.zeros(n), np.ones(k + b)]),
            inequalities,
            np.full(k + b, -np.inf),
            np.concatenate([-lower, upper[bounded]]),
            (
                np.concatenate([free[0], np.zeros(k + b)]),
                np.concatenate([free[1], slack]),
            ),
            presolve=True,
            time_limit=self._remaining(),
            integral=False,
        )
        if result.status != "optimal" or result.objective <= 0 or result.duals is None:
            return None
        duals = np.abs(result.duals) > 1e-9
        chosen = set(np.flatnonzero(duals[:k]).tolist())
        chosen.update(int(bounded[j]) for j in np.flatnonzero(duals[k:]))
        return [rows[i] for i in sorted(chosen)]
