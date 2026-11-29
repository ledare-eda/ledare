# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What draws a block's layout in a tool's or a test's process, from the
reference to it that the build gives: a block's stick diagram, drawn by the
framework's steps in the process (ledare/layout/drawers/diagram_drawer.py,
`DiagramLayout`), whose reference starts `stick:`; or a block's procedural
layout, drawn so too (ledare/layout/drawers/script_drawer.py,
`ScriptLayout`), whose reference starts `script:` (ledare/ledare.bzl,
`_drawer_reference`).

The sweep, the spec runner, a standalone golden test and the layouts of a
parent's children (child_cells.py, `child_layouts`) find their layouts
here, so that a block draws at parameters that no target declares; the
matching check finds its block's schematic generator here, and draws
nothing.
"""

from __future__ import annotations

import functools
from collections.abc import Callable
from pathlib import Path

from ledare.layout.child_cells import Drawer
from ledare.layout.drawers import diagram_drawer, script_drawer


def resolve(reference: str, locate: Callable[[str], Path] = Path) -> Drawer:
    """The layout that `reference` names, its files found by `locate`, as a
    test's runfiles find their rlocation paths: one object a reference and
    `locate`, so that two arguments that name one layout give the same, as
    `child_cells.drawn` tells children's layouts apart by their identity. A
    ValueError for a reference of neither."""
    return _resolved(reference, locate)


@functools.cache
def _resolved(reference: str, locate: Callable[[str], Path]) -> Drawer:
    if reference.startswith(diagram_drawer.PREFIX):
        return diagram_drawer.DiagramLayout.of(reference, locate)
    if reference.startswith(script_drawer.PREFIX):
        return script_drawer.ScriptLayout.of(reference, locate)
    raise ValueError(
        f"{reference} is no layout's reference: a block's layout is its stick "
        f"diagram, `{diagram_drawer.PREFIX}...`, or its procedural layout, "
        f"`{script_drawer.PREFIX}...`"
    )


def refused(reference: str, block: str, pdk: str) -> str | None:
    """Why a tool refuses to draw `block`'s layout, which `reference` names,
    on `pdk` in its process, or None: where one of Ledare's fixtures edits
    what its diagram drew by a program of its own, which only its layout
    action runs (`diagram_drawer.edited`), so that the drawing would be
    another layout. A tool that checks a layout asks before it draws any."""
    return (
        diagram_drawer.edited_refusal(block, pdk)
        if diagram_drawer.edited(reference)
        else None
    )


def resolver(locate: Callable[[str], Path] = Path) -> Callable[[str], Drawer]:
    """`resolve` with `locate`, as `child_cells.child_layouts` takes it."""
    return functools.partial(resolve, locate=locate)
