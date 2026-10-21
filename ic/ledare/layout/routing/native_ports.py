"""Compatibility for native binding utilities now shared with row placement."""

from collections.abc import Sequence

from ic.ledare.layout.cell import CellError, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.native_ports import vertical_window as _vertical_window
from ic.ledare.layout.tech import Tech


def vertical_window(
    name: str, strap: Shape, shapes: Sequence[Shape], tech: Tech
) -> tuple[Shape, Rect]:
    """A fixed-x window covered by real native metal and its supporting rectangle."""
    try:
        return _vertical_window(name, strap, shapes, tech)
    except CellError as error:
        raise LayoutError(str(error)) from error
