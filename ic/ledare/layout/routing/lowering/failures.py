"""The texts of the lowering's failures, rendered here alone from what each
failure holds, so that no pass composes one (proposals/lowering.md, step
11): a constraint that can't hold without a conflict (`HELD`), a conflict's
lead (`LEADS`), what a proof lacks between two shapes (`Lacking`), why a
room's gaps couldn't be determined (`Undetermined`) or its room found
(`Unfound`). A conflict's description and a room's are their own methods
(`metric.Conflict.describe`, `metric.Room.describe`), which read their
fields alone. The lowering's refusals of a request stay their raises' text.

It imports nothing of the lowering's, which imports it."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass
from typing import Literal


def um(nm: int) -> str:
    """``nm`` in um, as the failures say a length."""
    return f"{nm / 1000:g}"


# What a ConstraintError says where it holds no conflict, by its kind: the
# solve's rows that can't all hold, where it was asked for no conflict; a
# reflection, a point its own image, or a relation, that the grid or the
# pinned points rule out, after the constraint's reason; and the graph's
# straight runs in a cycle.
Held = Literal[
    "unheld", "reflection_grid", "own_image", "off_grid", "not_where", "run_cycle"
]

HELD: Mapping[Held, str] = {
    "unheld": "the metric solve's rows can't all hold",
    "reflection_grid": "{reason}: reflection is incompatible with the grid",
    "own_image": (
        "{reason}: a point that is its own image stands on the centre, which is "
        "half a grid step off the grid"
    ),
    "off_grid": "{reason}: the relation is off the grid",
    "not_where": "{reason}: it doesn't hold where they stand",
    "run_cycle": "contradictory geometry: directed straight-run cycle",
}


def held(kind: Held, reason: str) -> str:
    """What a ConstraintError of ``kind`` with no conflict says, of the
    constraint's ``reason``."""
    return HELD[kind].format(reason=reason)


# What a conflict leads with: the default; or, where a room says that no
# gaps would let it hold, whatever the gaps between the rows, or between
# the rows and the frames (`metric.ConstraintError.whatever_the_gaps`).
Lead = Literal["conflict", "rows", "frames"]

LEADS: Mapping[Lead, str] = {
    "conflict": "contradictory geometry constraints",
    "rows": (
        "contradictory geometry constraints, whatever the gaps between the "
        "rows, every row's order and x kept"
    ),
    "frames": (
        "contradictory geometry constraints, whatever the gaps between the "
        "rows and the frames, every row's order and x within its frame kept"
    ),
}

_AFTER = (
    "add a spatial order between the relevant segments, junctions or placed objects"
)


@dataclass(frozen=True)
class Corner:
    """Two shapes of a net's metal that meet corner to corner nearer than
    their layer's least width or space, which DRC finds (proofs.rs): the
    shapes' owners, their layer and net, how far apart they meet, in nm,
    and the rule, its kind as DRC names it and its figure in nm."""

    first: str
    second: str
    layer: str
    net: str
    distance: int
    # "width" or "space", as `connectivity.cornered` gives it.
    kind: str
    figure: int

    def __str__(self) -> str:
        rule = "least width" if self.kind == "width" else "space"
        a = f"{self.first} ({self.layer}, {self.net})"
        b = f"{self.second} ({self.layer}, {self.net})"
        return (
            f"{a} and {b}: the net's metal meets itself corner to corner there "
            f"{um(self.distance)} um apart, under {self.layer}'s {rule} of "
            f"{um(self.figure)} um, which DRC finds as a {self.kind}; "
            f"{_AFTER} that keeps them apart, or change the explicit path. No "
            "detour was chosen."
        )


@dataclass(frozen=True)
class Unfilled:
    """Two shapes that the proof takes as one conductor, which face each
    other nearer than their layer's space with nothing to fill the gap
    (proofs.rs's `unfilled`): their owners and nets, the layer, the gap and
    the space in nm; and why no fill closes it: one of them is a fill
    (``fill``), and their common extent across the gap under the layer's
    least width (``across`` and ``least``, in nm; ``across`` None where it
    is no narrower)."""

    first: str
    first_net: str
    second: str
    second_net: str
    layer: str
    gap: int
    space: int
    fill: bool
    across: int | None
    least: int

    def __str__(self) -> str:
        whys: list[str] = []
        if self.fill:
            whys.append(
                "one of them is a fill, which isn't filled against other shapes in turn"
            )
        if self.across is not None:
            whys.append(
                f"their common extent across it, {um(self.across)} um, is under "
                f"{self.layer}'s least width, {um(self.least)} um, which a fill "
                "would be"
            )
        why = " and ".join(whys) or "no fill closes it"
        return (
            f"{self.first} ({self.layer}, {self.first_net}) and {self.second} "
            f"({self.layer}, {self.second_net}), which the proof takes as one "
            f"conductor, face each other {um(self.gap)} um apart, under "
            f"{self.layer}'s space of {um(self.space)} um, and nothing fills the "
            f"gap between them: {why}; {_AFTER} that keeps them apart, or change "
            "the explicit path. No detour was chosen."
        )


# What the gap that a proof lacks between two shapes is of (`Unseparated`).
By = Literal["", "top_plate", "bottom_plate", "spacing", "array"]


@dataclass(frozen=True)
class Unseparated:
    """Two shapes that the proof lacks a separation between
    (proofs.rs's `check_separation`): their owners, layers and nets; what the gap
    that it lacks is of (``by``): nothing more than their layers' space
    (""), a MIM capacitor's top plate (``top_plate``), its bottom plate on
    another net (``bottom_plate``), a statement of a spacing
    (``spacing``, its text ``statement``) or an array's cuts (``array``),
    with the gap in nm; and whether they are shapes of one net that the
    routing doesn't join on the first's layer (``one_net``)."""

    first: str
    first_layer: str
    first_net: str
    second: str
    second_layer: str
    second_net: str
    by: By = ""
    gap: int = 0
    statement: str = ""
    one_net: bool = False

    def __str__(self) -> str:
        by = {
            "": "",
            "top_plate": (
                " from a MIM top plate (or proven enclosure of the whole plate)"
            ),
            "bottom_plate": (
                f" of {um(self.gap)} um from a MIM capacitor's bottom plate on "
                "another net"
            ),
            "spacing": f" of {um(self.gap)} um, by {self.statement}",
            "array": f" of {um(self.gap)} um, as cuts of an array",
        }[self.by]
        if self.one_net:
            by += (
                ", as shapes of one net that the routing doesn't join on "
                f"{self.first_layer}"
            )
        return (
            f"{self.first} ({self.first_layer}, {self.first_net}) and "
            f"{self.second} ({self.second_layer}, {self.second_net}) lack a "
            f"proven separation{by}; {_AFTER}, or change the explicit path. No "
            "detour was chosen."
        )


# What a proof lacks between two shapes (`results.Unproven`).
Lacking = Corner | Unfilled | Unseparated


def unproven(lacking: Lacking, others: int) -> str:
    """What an Unproven error says: what the proof lacks of its first pair,
    and how many more pairs lack one (``others``)."""
    more = (
        f" ({others} more {'pair lacks' if others == 1 else 'pairs lack'} one too)"
        if others
        else ""
    )
    return f"{lacking}{more}"


@dataclass(frozen=True)
class Undetermined:
    """Why a room's solve couldn't determine its gaps (`metric.Room`): it
    is unanchored, nothing anchoring ``names``; or, with None, its least
    gaps depend on the metric solver's box."""

    names: tuple[str, ...] | None = None

    def __str__(self) -> str:
        if self.names is not None:
            return f"its solve is unanchored: nothing anchors {list(self.names)}"
        return (
            "its least gaps depend on the metric solver's box: at them, some "
            "coordinates stand only beyond half of it, where nothing anchors them"
        )


@dataclass(frozen=True)
class Unfound:
    """Why a ConstraintError's room couldn't be found: the failure that
    finding it raised, by its class's name and its text, or, with no
    name, what the function that finds it said (``RoomUnfound``)."""

    text: str
    kind: str = ""

    def __str__(self) -> str:
        return f"{self.kind}: {self.text}" if self.kind else self.text
