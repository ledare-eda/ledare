"""Primitives drawn from a PDK's rules: arrays of contacts and vias, the
metal around them, and stacks of vias from one conductor up to another.

Each function returns shapes; it adds nothing to a cell itself.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech, TechError


def cut_count(tech: Tech, cut: str, length: int) -> int:
    """How many cuts fit in a row `length` long (at least one)."""
    c = tech.cut(cut)
    return max(1, (length + c.space_nm) // (c.size_nm + c.space_nm))


def ring_space(tech: Tech, contact_rows: int) -> int | None:
    """The space that a guard ring's column of `contact_rows` rows of
    contacts keeps between its contacts and from its tap rows', both ways:
    the array's, where the PDK has an array rule (GF180MCU's CO.2b) and the
    rows are as many as an array counts, as the column's contacts and its
    tap rows' may form one array as the PDK's deck reads one; else None,
    the contacts' own space."""
    c = tech.cut("contact")
    if c.array_space_nm and contact_rows >= c.array_cuts:
        return c.array_space_nm
    return None


def ring_gap(tech: Tech, contact_rows: int) -> int:
    """The space that a guard ring's column of `contact_rows` rows of
    contacts keeps from its tap rows' contacts: the array's
    (`ring_space`) or the contacts' own; or, where the PDK says how its
    decks read contacts as one array (`Cut.array_reach_nm`), a grid step
    past that reach, which keeps the column's contacts and the tap rows'
    apart as two (GF180MCU's CO.2b)."""
    space = ring_space(tech, contact_rows) or tech.cut("contact").space_nm
    if reach := tech.cut("contact").array_reach_nm:
        space = max(space, reach + tech.grid)
    return space


def cuts(
    tech: Tech, cut: str, region: Rect, net: str, space: int | None = None
) -> list[Shape]:
    """The largest array of cuts that fits in `region`, centred in it. At
    least one cut, centred, even if `region` is smaller than a cut. An
    array as long both ways as the cut's `array_cuts` keeps its cuts its
    `array_space_nm` apart, where the PDK has that rule (GF180MCU's V*.2b),
    which may fit fewer. Given `space`, the cuts keep it both ways, however
    many fit: a guard ring's column keeps an array's space where its cuts
    may join its tap rows' in one (`mos.tap_row`'s `array_across`)."""
    c = tech.cut(cut)
    size = c.size_nm
    if space is not None:
        columns = max(1, (region.width + space) // (size + space))
        rows = max(1, (region.height + space) // (size + space))
        return _grid(cut, region, net, size, space, columns, rows, tech)
    space = c.space_nm
    columns = cut_count(tech, cut, region.width)
    rows = cut_count(tech, cut, region.height)
    if c.array_space_nm and min(columns, rows) >= c.array_cuts:
        space = c.array_space_nm
        columns = max(1, (region.width + space) // (size + space))
        rows = max(1, (region.height + space) // (size + space))
    return _grid(cut, region, net, size, space, columns, rows, tech)


def _grid(
    cut: str,
    region: Rect,
    net: str,
    size: int,
    space: int,
    columns: int,
    rows: int,
    tech: Tech,
) -> list[Shape]:
    """`columns` by `rows` cuts `space` apart, centred in `region`."""
    pitch = size + space
    span_x = columns * size + (columns - 1) * space
    span_y = rows * size + (rows - 1) * space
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
    regions: Mapping[str, Rect] | None = None,
    around: Mapping[str, Mapping[str, int]] | None = None,
    centers: Mapping[str, tuple[int, int]] | None = None,
) -> list[Shape]:
    """A stack of cuts at (x, y) from conductor `bottom` up to `top`, with a
    pad on every conductor from `bottom` to `top`. If `bottom` is diffusion
    or poly, it has no pad: the caller draws it. Each cut is single, but
    for those that `regions` gives, by the cut's name, a region about
    (x, y) that its pads may fill on both its layers: there it is the
    largest array (`cuts`) whose pads, enclosing it as the rules require
    and as `around` asks, stay within the region (`array_inset`), or one
    cut where none bigger does. `around` gives, by a cut's name and a
    conductor's, how far that conductor's pad encloses the cut on every
    side at least, on the grid, as the PDK asks for a matched device's cuts
    (`Tech.matched_enclosure`).

    `horizontal` says, by conductor, whether its pad's long side (its end
    enclosure) runs along x; by default along y on odd metals ("m1", "m3")
    and along x on even ones, as wires usually run. Pads on the conductors
    in `landed` are on larger shapes of the net (wires), so they needn't
    have the conductor's minimum area themselves.
    """
    cuts_: list[Shape] = []
    pads: dict[str, Rect] = {}
    for cut in tech.stack(bottom, top):
        cx, cy = (centers or {}).get(cut.name, (x, y))
        size = cut.size_nm
        below = bottom if bottom in cut.below else cut.below[0]
        layers = [layer for layer in (below, cut.above) if layer in tech.conductors]
        region = (regions or {}).get(cut.name)
        squares = [Shape(cut.name, Rect.centered(cx, cy, size, size), net)]
        if region is not None:
            inset = array_inset(tech, cut.name, layers, (around or {}).get(cut.name))
            inner = region.moved(cx, cy).grown(-inset)
            if inner.width >= size and inner.height >= size:
                squares = cuts(tech, cut.name, inner, net)
        cuts_ += squares
        for layer in layers:
            along_x = (horizontal or {}).get(layer, _default_horizontal(tech, layer))
            pad = enclose(tech, layer, squares, along_x, layer not in landed)
            least = (around or {}).get(cut.name, {}).get(layer, 0)
            if least:
                box = Rect.bounding(square.rect for square in squares)
                pad = pad.union(box.grown(tech.snap_up(least)))
            pads[layer] = pads[layer].union(pad) if layer in pads else pad
        bottom = cut.above
    return cuts_ + [Shape(layer, rect, net) for layer, rect in pads.items()]


def row_regions(
    tech: Tech,
    bottom: str,
    top: str,
    cuts: int,
    along: str = "x",
    around: Mapping[str, Mapping[str, int]] | None = None,
) -> dict[str, Rect]:
    """For `via`'s `regions`: each cut of the stack from `bottom` up to
    `top` as `cuts` cuts in a row about the via's point, along `along`, "x"
    or "y", the region that their pads hold them in by `array_inset`. Empty
    for one cut."""
    if cuts < 2:
        return {}
    if along not in ("x", "y"):
        raise TechError(f"cuts stand along x or y, not {along!r}")
    regions: dict[str, Rect] = {}
    below = bottom
    for cut in tech.stack(bottom, top):
        layers = [
            layer
            for layer in ((below if below in cut.below else cut.below[0]), cut.above)
            if layer in tech.conductors
        ]
        inset = array_inset(tech, cut.name, layers, (around or {}).get(cut.name))
        long = cuts * cut.size_nm + (cuts - 1) * cut.space_nm + 2 * inset
        short = cut.size_nm + 2 * inset
        w, h = (long, short) if along == "x" else (short, long)
        regions[cut.name] = Rect(-w // 2, -h // 2, w - w // 2, h - h // 2)
        below = cut.above
    return regions


def array_inset(
    tech: Tech,
    cut: str,
    layers: Sequence[str],
    around: Mapping[str, int] | None = None,
) -> int:
    """How far an array of `cut`'s cuts stands within the region that its
    pads may fill (`via`'s `regions`): the most, over the conductors
    `layers` that it joins, of their end enclosure of it, or of the figure
    that `around` gives by conductor, on the grid, where that is more, as
    the PDK asks for a matched device's cuts (`Tech.matched_enclosure`)."""
    return max(
        (
            max(
                tech.enclosure(layer, cut).ends,
                tech.snap_up((around or {}).get(layer, 0)),
            )
            for layer in layers
        ),
        default=0,
    )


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
