"""routing/derived_gaps.py for the pictures' tests, whose lowerings a
picture's `draw` makes through `expansion.lower`: its recordings of what
each lowering drew (`lowerings`) and found (`discovered`) record those too,
and everything else is routing/derived_gaps.py's own. 7h deletes it with
the pictures (proposals/stick_blocks.md)."""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager

from ledare.layout.routing import derived_gaps as _routing
from ledare.layout.routing.derived_gaps import (
    CHOSEN,
    Compared,
    Gaps,
    candidates_found,
    chosen,
    compared,
    levels_unlike,
    orders_taken,
    pinned_gaps,
    placed,
    points_decided,
    points_unlike,
    stated,
    unlike,
    vias_held,
    ways_taken,
)
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.routing.pictures import expansion

__all__ = [
    "CHOSEN",
    "Compared",
    "Gaps",
    "candidates_found",
    "chosen",
    "compared",
    "discovered",
    "levels_unlike",
    "lowerings",
    "orders_taken",
    "pinned_gaps",
    "placed",
    "points_decided",
    "points_unlike",
    "stated",
    "unlike",
    "vias_held",
    "ways_taken",
]


@contextmanager
def lowerings() -> Iterator[list[DrawnGraph]]:
    """`routing.derived_gaps.lowerings`, a picture's lowerings too."""
    with _routing.lowerings((expansion, "lower")) as found:
        yield found


@contextmanager
def discovered() -> Iterator[list[tuple[str, object]]]:
    """`routing.derived_gaps.discovered`, a picture's lowerings too."""
    with _routing.discovered((expansion, "lower")) as said:
        yield said
