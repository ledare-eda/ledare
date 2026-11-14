"""Native binding utilities, independent of routing topology or a particular block.

A pin's landing window is the crate `placed`'s (rows/window.rs), which
`vertical_window` calls through ic.ledare.layout._core, with `CellError`
for a strap that no native metal covers.
"""

from collections.abc import Sequence

from ic.ledare.layout import _core
from ic.ledare.layout.cell import CellError, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech


def vertical_window(
    name: str, strap: Shape, shapes: Sequence[Shape], tech: Tech
) -> tuple[Shape, Rect]:
    """A fixed-x window covered by real native metal, plus its supporting rectangle.

    A primitive's nominal escape strap may extend into empty space. This binds
    only the portion covered by a same-net native rectangle, the largest
    that holds a via's width across the strap at its middle. No routing
    layer, access direction, obstacle side or transistor-specific rule is
    chosen here.
    """
    window, native = _core.vertical_window(tech._core, name, strap, shapes, CellError)
    return Shape(strap.layer, Rect(*window), strap.net), Rect(*native)
