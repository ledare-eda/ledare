"""What draws a block's layout in a tool's or a test's process, from the
reference to it that the build gives: a layout generator of Python's,
"module:attribute"; a block's stick diagram, drawn by the framework's
steps in the process (ledare/layout/stick/diagram.py, `DiagramLayout`),
whose reference starts `stick:`; or a block's procedural layout, drawn so
too (ledare/layout/procedural/script_layout.py, `ScriptLayout`), whose
reference starts `script:` (ledare/ledare.bzl, `_drawer_reference`).

The sweep, the spec runner, a standalone golden test and the layouts of a
parent's children (child_cells.py, `child_layouts`) find their layouts
here, so that a block drawn from its diagram or its script, or such a
child of a Python parent, draws at parameters that no target declares as
one of Python's does; the matching check finds its block's schematic
generator here, and draws nothing.
"""

from __future__ import annotations

import functools
import importlib
from collections.abc import Callable
from pathlib import Path
from typing import Any

from ledare.layout.child_cells import Drawer
from ledare.layout.layout import LayoutGenerator
from ledare.layout.procedural import script_layout
from ledare.layout.stick import diagram


def resolve(reference: str, locate: Callable[[str], Path] = Path) -> Drawer:
    """The layout that `reference` names, its files found by `locate`, as a
    test's runfiles find their rlocation paths: one object a reference and
    `locate`, so that two arguments that name one layout give the same, as
    `child_cells.drawn` tells children's layouts apart by their identity. A TypeError
    where "module:attribute" names no layout generator."""
    return _resolved(reference, locate)


@functools.cache
def _resolved(reference: str, locate: Callable[[str], Path]) -> Drawer:
    if reference.startswith(diagram.PREFIX):
        return diagram.DiagramLayout.of(reference, locate)
    if reference.startswith(script_layout.PREFIX):
        return script_layout.ScriptLayout.of(reference, locate)
    module, _, attribute = reference.partition(":")
    imported: Any = getattr(importlib.import_module(module), attribute)
    if not isinstance(imported, LayoutGenerator):
        raise TypeError(f"{reference} is not a layout generator")
    found: LayoutGenerator[Any] = imported
    return found


def refused(reference: str, block: str, pdk: str) -> str | None:
    """Why a tool refuses to draw `block`'s layout, which `reference` names,
    on `pdk` in its process, or None: where one of Ledare's fixtures edits
    what its diagram drew by a program of its own, which only its layout
    action runs (`diagram.edited`), so that the drawing would be another
    layout. A tool that checks a layout asks before it draws any."""
    return diagram.edited_refusal(block, pdk) if diagram.edited(reference) else None


def resolver(locate: Callable[[str], Path] = Path) -> Callable[[str], Drawer]:
    """`resolve` with `locate`, as `child_cells.child_layouts` takes it."""
    return functools.partial(resolve, locate=locate)
