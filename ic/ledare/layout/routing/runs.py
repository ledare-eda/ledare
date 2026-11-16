"""The routing graph's straight runs (`straight_runs`), which the pictures'
expansion reads of the graph that it builds: the crate `straight_runs`'s
(straight_runs.rs), through ic.ledare.layout._core, which the lowering's
program reads too."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import replace
from typing import cast

from ic.ledare.layout import _core
from ic.ledare.layout.routing.graph import Direction, Segment
from ic.ledare.layout.routing.lowering.metric import ConstraintError


def straight_runs(
    segments: Sequence[Segment], alias: Mapping[str, str]
) -> tuple[tuple[Segment, ...], ...]:
    """Partition explicit, monotone, same-layer chains; never infer connectivity.

    A perpendicular branch or via may use an interior point. Ambiguous forks
    along the same direction stop a run. Endpoint spelling does not determine
    physical direction: left/down segments are turned before finding chains,
    their ends swapped. Names and intermediate coordinates remain in the
    authored graph. In the graph's order of each run's first segment. The
    crate `straight_runs` finds them (routing/straight_runs.rs), through
    ic.ledare.layout._core; a KeyError of a point that `alias` doesn't name.
    """
    found = _core.straight_runs(segments, alias)
    if found is None:
        raise ConstraintError("run_cycle")
    return tuple(
        tuple(
            replace(
                segments[i],
                start=segments[i].end,
                end=segments[i].start,
                direction=cast(Direction, turned),
            )
            if turned
            else segments[i]
            for i, turned in run
        )
        for run in found
    )
