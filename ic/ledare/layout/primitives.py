"""Primitives drawn from a PDK's rules: arrays of contacts and vias, the
metal around them, and stacks of vias from one conductor up to another.

Each function returns shapes; it adds nothing to a cell itself.
"""

from __future__ import annotations

from collections.abc import Collection

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech


def cut_count(tech: Tech, cut: str, length: int) -> int:
    """How many cuts fit in a row `length` long (at least one)."""
    c = tech.cut(cut)
    return max(1, (length + c.space_nm) // (c.size_nm + c.space_nm))


def cuts(tech: Tech, cut: str, region: Rect, net: str) -> list[Shape]:
    """The largest array of cuts that fits in `region`, centred in it. At
    least one cut, centred, even if `region` is smaller than a cut."""
    c = tech.cut(cut)
    size, pitch = c.size_nm, c.size_nm + c.space_nm
    columns = cut_count(tech, cut, region.width)
    rows = cut_count(tech, cut, region.height)
    span_x = columns * size + (columns - 1) * c.space_nm
    span_y = rows * size + (rows - 1) * c.space_nm
    x0 = tech.snap_down(region.cx - span_x // 2)
    y0 = tech.snap_down(region.cy - span_y // 2)
    return [
        Shape(
            cut,
            Rect(
                x0 + i * pitch,
                y0 + j * pitch,
                x0 + i * pitch + size,
                y0 + j * pitch + size,
            ),
            net,
        )
        for i in range(columns)
        for j in range(rows)
    ]


def enclose(
    tech: Tech,
    layer: str,
    inner: list[Shape],
    horizontal: bool | None = None,
    area: bool = True,
) -> Rect:
    """The smallest rectangle on `layer` that encloses `inner` (cuts) as the
    rules require, and is at least `layer`'s minimum width and, if `area`,
    its minimum area.

    The larger "end" enclosure is on the left and right if `horizontal`, at
    the top and bottom if not; by default, at the ends of the longer side.
    """
    box = Rect.bounding(shape.rect for shape in inner)
    enclosure = tech.enclosure(layer, inner[0].layer)
    if horizontal is None:
        horizontal = box.width >= box.height
    rect = (
        box.grown(enclosure.ends, enclosure.sides)
        if horizontal
        else box.grown(enclosure.sides, enclosure.ends)
    )
    return at_least(tech, layer, rect, horizontal, area)


def at_least(
    tech: Tech, layer: str, rect: Rect, horizontal: bool = True, area: bool = True
) -> Rect:
    """`rect`, grown about its centre to `layer`'s minimum width and (if
    `area`) area: the area by lengthening it along x if `horizontal`, along
    y if not."""
    width = tech.width(layer)
    grid = tech.grid
    # Grow symmetrically by whole grid steps on each side.
    if rect.width < width:
        rect = rect.grown(_half(width - rect.width, grid), 0)
    if rect.height < width:
        rect = rect.grown(0, _half(width - rect.height, grid))
    least = tech.area(layer) if area else 0
    if least and rect.area < least:
        if horizontal:
            need = -(-least // rect.height) - rect.width
            rect = rect.grown(_half(need, grid), 0)
        else:
            need = -(-least // rect.width) - rect.height
            rect = rect.grown(0, _half(need, grid))
    return rect


def _half(amount: int, grid: int) -> int:
    """Half of `amount`, rounded up to the grid."""
    return -(-amount // (2 * grid)) * grid


def via(
    tech: Tech,
    bottom: str,
    top: str,
    x: int,
    y: int,
    net: str,
    horizontal: dict[str, bool] | None = None,
    landed: Collection[str] = (),
) -> list[Shape]:
    """A stack of single cuts at (x, y) from conductor `bottom` up to `top`,
    with a pad on every conductor from `bottom` to `top`. If `bottom` is
    diffusion or poly, it has no pad: the caller draws it.

    `horizontal` says, by conductor, whether its pad's long side (its end
    enclosure) runs along x; by default along y on odd metals ("m1", "m3")
    and along x on even ones, as wires usually run. Pads on the conductors
    in `landed` are on larger shapes of the net (wires), so they needn't
    have the conductor's minimum area themselves.
    """
    cuts_: list[Shape] = []
    pads: dict[str, Rect] = {}
    for cut in tech.stack(bottom, top):
        size = cut.size_nm
        square = Shape(cut.name, Rect.centered(x, y, size, size), net)
        cuts_.append(square)
        below = bottom if bottom in cut.below else cut.below[0]
        for layer in (below, cut.above):
            if layer not in tech.conductors:
                continue
            along_x = (horizontal or {}).get(layer, _default_horizontal(tech, layer))
            pad = enclose(tech, layer, [square], along_x, layer not in landed)
            pads[layer] = pads[layer].union(pad) if layer in pads else pad
        bottom = cut.above
    return cuts_ + [Shape(layer, rect, net) for layer, rect in pads.items()]


def _default_horizontal(tech: Tech, layer: str) -> bool:
    if layer in tech.metals:
        return tech.metals.index(layer) % 2 == 1
    return False


def via_pad(tech: Tech, layer: str, cut: str, horizontal: bool) -> Rect:
    """The pad on conductor `layer` around one `cut` in a wire, centred on
    the origin."""
    size = tech.cut(cut).size_nm
    square = Shape(cut, Rect.centered(0, 0, size, size))
    return enclose(tech, layer, [square], horizontal, area=False)
