"""Native binding utilities, independent of routing topology or a particular block."""

from collections.abc import Sequence

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.tech import Tech


def vertical_window(
    name: str, strap: Shape, shapes: Sequence[Shape], tech: Tech
) -> tuple[Shape, Rect]:
    """A fixed-x window covered by real native metal, plus its supporting rectangle.

    A primitive's nominal escape strap may extend into empty space. This binds
    only the portion covered by a same-net native rectangle. No routing layer,
    access direction, obstacle side or transistor-specific rule is chosen here.
    """
    width = -(-tech.width(strap.layer) // (2 * tech.grid)) * 2 * tech.grid
    x = tech.snap_down(abs(strap.rect.cx)) * (-1 if strap.rect.cx < 0 else 1)
    candidates = [
        s.rect
        for s in shapes
        if s.layer == strap.layer
        and s.net == strap.net
        and s.rect.x0 <= x - width // 2
        and s.rect.x1 >= x + width // 2
        and min(s.rect.y1, strap.rect.y1) - max(s.rect.y0, strap.rect.y0) >= width
    ]
    if not candidates:
        raise LayoutError(f"{name}: no covered native landing window")
    native = max(candidates, key=lambda r: (r.area, r.x0, r.y0, r.x1, r.y1))
    window = Rect(
        x - width // 2,
        max(strap.rect.y0, native.y0),
        x + width // 2,
        min(strap.rect.y1, native.y1),
    )
    return Shape(strap.layer, window, strap.net), native
