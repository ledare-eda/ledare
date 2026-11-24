"""The lowering at a tool's limits (decisions/routing.md, "Budget
the metric solve's work in CP-SAT's deterministic time and its conflicts,
..."): a tool that a designer runs, as the search for a better track order
draws its candidates (framework_tests/stick_layouts.py), lowers at other
limits than a build's through this module alone, which gives the lowering's
program them as its flags (lower.rs). Everything else of the caller's side
(routing/lowered.py) hands the program a request alone, at a build's limits.

Its Bazel target is visible to that tool's package alone, so that no build,
and no block's code, can depend on it, and so none raises a limit: the
boundary is the build's, not a convention. A test in framework_tests
holds it (`tool_limits_visibility_test`)."""

from __future__ import annotations

import subprocess
from collections.abc import Mapping
from functools import partial

from ledare.layout.cell import Shape
from ledare.layout.layout import Layout
from ledare.layout.routing import lowered
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.routing.lowering.rows import Object


def flags(limits: Limits) -> list[str]:
    """The program's flags of ``limits``, each number as Python writes it,
    which the program reads back as it (lower.rs)."""
    found = [
        f"--work-limit={limits.work!r}",
        f"--conflict-limit={limits.conflicts}",
        f"--budget={limits.budget!r}",
    ]
    if limits.workers != 1:
        found.append(f"--workers={limits.workers}")
    return found


def result_at(
    request: lowering_pb2.LoweringRequest, limits: Limits
) -> lowering_pb2.Result:
    """The program's result of ``request`` at ``limits``, run as
    `lowered.result_of` runs it, but with ``limits`` as its flags, and read
    as it reads it (`lowered.result_of_ran`): a limit that the program
    refuses is a wrong command line, a ProgramError."""
    ran = subprocess.run(
        [lowered.program(), *flags(limits), "-", "-"],
        input=request.SerializeToString(),
        capture_output=True,
        check=False,
    )
    return lowered.result_of_ran(ran)


def apply_lowering(
    layout: Layout,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object] | None = None,
    *,
    limits: Limits,
    widen: bool = True,
) -> DrawnGraph:
    """`lowered.apply_lowering`, each request, the room's among them, solved
    at ``limits`` (`result_at`), which what it draws names
    (``DrawnGraph.limits``), and so does a failure that it raises
    (`lowered.limits_of`)."""
    drawn = lowered.lower_with(
        layout.snapshot(),
        graph,
        pins,
        objects,
        widen=widen,
        run=partial(result_at, limits=limits),
    )
    layout.apply(drawn.routed)
    return drawn
