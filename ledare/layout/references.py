"""What draws a block's layout in a tool's or a test's process, from the
reference to it that the build gives: a layout generator of Python's,
"module:attribute", or a block's stick diagram, drawn by the framework's
steps in the process (ledare/layout/stick/diagram.py, `DiagramLayout`),
whose reference starts `stick:` (ledare/ledare.bzl, `_drawer_reference`).

The sweep, the spec runner, a standalone golden test and the layouts of a
parent's children (child_cells.py, `child_layouts`) find their layouts
here, so that a block drawn from its diagram, or a diagram child of a
Python parent, draws at parameters that no target declares as one of
Python's does; the matching check finds its block's schematic generator
here, and draws nothing.
"""

from __future__ import annotations

import functools
import importlib
from collections.abc import Callable
from pathlib import Path
from typing import Any

from ledare.layout.child_cells import Drawer
from ledare.layout.layout import LayoutGenerator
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
    module, _, attribute = reference.partition(":")
    imported: Any = getattr(importlib.import_module(module), attribute)
    if not isinstance(imported, LayoutGenerator):
        raise TypeError(f"{reference} is not a layout generator")
    found: LayoutGenerator[Any] = imported
    return found


def resolver(locate: Callable[[str], Path] = Path) -> Callable[[str], Drawer]:
    """`resolve` with `locate`, as `child_cells.child_layouts` takes it."""
    return functools.partial(resolve, locate=locate)
