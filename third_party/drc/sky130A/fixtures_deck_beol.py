# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Small, isolated GDS cells for the configured SKY130 KLayout back end."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as base

LAYERS = {
    "li": (67, 20),
    "licon": (66, 44),
    "mcon": (67, 44),
    "m1": (68, 20),
    "via": (68, 44),
    "m2": (69, 20),
    "via2": (69, 44),
    "m3": (70, 20),
    "via3": (70, 44),
    "m4": (71, 20),
    "via4": (71, 44),
    "m5": (72, 20),
    "capm": (89, 44),
    "areaid.mt": (81, 10),
}

CUT_STACK = {
    "mcon": ("li", "m1", 0.17),
    "via": ("m1", "m2", 0.15),
    "via2": ("m2", "m3", 0.20),
    "via3": ("m3", "m4", 0.20),
    "via4": ("m4", "m5", 0.80),
}


def box(cell: gdstk.Cell, layer: str, rect: tuple[float, float, float, float]) -> None:
    """Draw one rectangle on a mask drawing purpose."""
    number, datatype = LAYERS[layer]
    cell.add(gdstk.rectangle(rect[:2], rect[2:], layer=number, datatype=datatype))


def width(layer: str, value: float) -> gdstk.Cell:
    cell = gdstk.Cell("case")
    box(cell, layer, (0, 0, value, 2))
    if layer == "capm":
        box(cell, "m3", (-0.2, -0.2, value + 0.2, 2.2))
    return cell


def spacing(layer: str, gap: float, *, size: float = 1) -> gdstk.Cell:
    cell = gdstk.Cell("case")
    box(cell, layer, (0, 0, size, 2))
    box(cell, layer, (size + gap, 0, 2 * size + gap, 2))
    if layer == "capm":
        # One shared M3 polygon is both bottom plates. This isolates the
        # capm mask spacing from the separate bottom-plate spacing rule.
        box(cell, "m3", (-0.2, -0.2, 2 * size + gap + 0.2, 2.2))
    return cell


def corner_spacing(layer: str, gap: float) -> gdstk.Cell:
    """The nearest corners are ``sqrt(2) * gap`` apart."""
    cell = gdstk.Cell("case")
    box(cell, layer, (0, 0, 1, 1))
    box(cell, layer, (1 + gap, 1 + gap, 2 + gap, 2 + gap))
    return cell


def notch(layer: str, gap: float) -> gdstk.Cell:
    """One U polygon tests same-polygon spacing rather than two islands."""
    cell = gdstk.Cell("case")
    width_at = 0.4
    box(cell, layer, (0, 0, 2 * width_at + gap, width_at))
    box(cell, layer, (0, width_at, width_at, 2))
    box(cell, layer, (width_at + gap, width_at, 2 * width_at + gap, 2))
    return cell


def area(layer: str, width_at: float, length: float) -> gdstk.Cell:
    cell = gdstk.Cell("case")
    box(cell, layer, (0, 0, width_at, length))
    return cell


def hole(layer: str, hole_width: float, hole_length: float) -> gdstk.Cell:
    """Four touching bars make one ring with an exact inner-hole area."""
    cell = gdstk.Cell("case")
    x0, x1 = 1.0, 1.0 + hole_width
    y0, y1 = 1.0, 1.0 + hole_length
    for rect in (
        (0, 0, 3, y0),
        (0, y1, 3, 3),
        (0, y0, x0, y1),
        (x1, y0, 3, y1),
    ):
        box(cell, layer, rect)
    return cell


def huge(layer: str, gap: float, *, plate_width: float = 3.005) -> gdstk.Cell:
    """A >3 um square beside a legal narrow island isolates huge spacing."""
    cell = gdstk.Cell("case")
    box(cell, layer, (-plate_width, 0, 0, plate_width))
    box(cell, layer, (gap, 1, gap + 1, 2))
    return cell


def cut_size(cut: str, width_at: float, length: float | None = None) -> gdstk.Cell:
    """Support a cut on both metals, keeping all other enclosures generous."""
    lower, upper, _ = CUT_STACK[cut]
    cell = gdstk.Cell("case")
    end_y = width_at if length is None else length
    box(cell, lower, (-0.4, -0.4, width_at + 0.4, end_y + 0.4))
    box(cell, upper, (-0.4, -0.4, width_at + 0.4, end_y + 0.4))
    box(cell, cut, (0, 0, width_at, end_y))
    return cell


def cut_nonrectangle(cut: str) -> gdstk.Cell:
    """A supported L cut isolates non-rectangular detection on each level."""
    lower, upper, size = CUT_STACK[cut]
    cell = gdstk.Cell("case")
    for metal in (lower, upper):
        box(cell, metal, (-0.4, -0.4, size + 0.4, size + 0.4))
    half = size / 2
    number, datatype = LAYERS[cut]
    cell.add(
        gdstk.Polygon(
            [(0, 0), (size, 0), (size, half), (half, half), (half, size), (0, size)],
            layer=number,
            datatype=datatype,
        )
    )
    return cell


def cut_angle(cut: str, *, slanted: bool) -> gdstk.Cell:
    """One grid step of slant crosses the Manhattan cut boundary."""
    lower, upper, size = CUT_STACK[cut]
    cell = gdstk.Cell("case")
    margin = 1.0 if cut == "via4" else 0.4
    for metal in (lower, upper):
        box(cell, metal, (-margin, -margin, size + margin, size + margin))
    number, datatype = LAYERS[cut]
    cell.add(
        gdstk.Polygon(
            [(0, 0), (size, 0), (size, size), (0.005 if slanted else 0, size)],
            layer=number,
            datatype=datatype,
        )
    )
    return cell


def module_cut_octagon(cut: str) -> gdstk.Cell:
    """An all-obtuse non-Manhattan cut inside areaid.mt."""
    lower, upper, size = CUT_STACK[cut]
    cell = gdstk.Cell("case")
    margin = 1.0 if cut == "via4" else 0.4
    for metal in (lower, upper):
        box(cell, metal, (-margin, -margin, size + margin, size + margin))
    box(cell, "areaid.mt", (-2, -2, size + 2, size + 2))
    number, datatype = LAYERS[cut]
    corner = 0.005
    cell.add(
        gdstk.Polygon(
            [
                (corner, 0),
                (size - corner, 0),
                (size, corner),
                (size, size - corner),
                (size - corner, size),
                (corner, size),
                (0, size - corner),
                (0, corner),
            ],
            layer=number,
            datatype=datatype,
        )
    )
    return cell


def cut_spacing(cut: str, gap: float) -> gdstk.Cell:
    lower, upper, size = CUT_STACK[cut]
    cell = gdstk.Cell("case")
    box(cell, cut, (0, 0, size, size))
    box(cell, cut, (size + gap, 0, 2 * size + gap, size))
    for metal in (lower, upper):
        box(cell, metal, (-0.4, -0.4, 2 * size + gap + 0.4, size + 0.4))
    return cell


def enclosure(
    cut: str,
    metal: str,
    margin: float,
    *,
    corner: bool = False,
    adjacent: float | None = None,
    far_x: bool = False,
    far_y: bool = False,
) -> gdstk.Cell:
    """One edge tests a base enclosure; two adjacent edges test its corner."""
    lower, upper, size = CUT_STACK[cut]
    cell = gdstk.Cell("case")
    for layer in (lower, upper):
        if layer == metal:
            other = margin if adjacent is None else adjacent
            left = -0.4 if far_x or not corner else -margin
            right = size + margin if far_x or not corner else size + 0.4
            bottom = -0.4 if far_y or not corner else -other
            top = size + other if far_y else size + 0.4
            box(cell, layer, (left, bottom, right, top))
        else:
            box(cell, layer, (-0.4, -0.4, size + 0.4, size + 0.4))
    box(cell, cut, (0, 0, size, size))
    return cell


def li_corner(
    margin: float, adjacent: float, *, far_x: bool = False, far_y: bool = False
) -> gdstk.Cell:
    """A supported field licon with independently set LI corner margins."""
    cell = base.contact(0.110)
    cell.remove(*(p for p in cell.polygons if (p.layer, p.datatype) == LAYERS["li"]))
    left = -0.4 if far_x else -margin
    right = 0.17 + margin if far_x else 0.57
    bottom = -0.4 if far_y else -adjacent
    top = 0.17 + adjacent if far_y else 0.57
    box(cell, "li", (left, bottom, right, top))
    return cell


def offgrid(layer: str, offset: float) -> gdstk.Cell:
    """Move only the measured mask; supporting metals stay on grid."""
    cell = (
        cut_size(layer, CUT_STACK[layer][2]) if layer in CUT_STACK else width(layer, 2)
    )
    number, datatype = LAYERS[layer]
    for polygon in cell.polygons:
        if (polygon.layer, polygon.datatype) == (number, datatype):
            polygon.translate(offset, 0)
    return cell


def capm_bottom_plate(gap: float, *, other_plate: bool) -> gdstk.Cell:
    """A second bottom plate or unrelated M3 edge approaches a MiM plate."""
    cell = gdstk.Cell("case")
    box(cell, "capm", (0, 0, 2, 2))
    box(cell, "m3", (-0.2, -0.2, 2.2, 2.2))
    # The 140 nm expansion on each capm edge leaves exactly ``gap``
    # between the deck's derived bottom plates.
    x = (2.08 if other_plate else 2.14) + gap
    box(cell, "m3", (x, -0.2, x + 2.4, 2.2))
    if other_plate:
        box(cell, "capm", (x + 0.2, 0, x + 2.2, 2))
    return cell


def capm_via3(gap: float, *, inside: bool) -> gdstk.Cell:
    cell = gdstk.Cell("case")
    box(cell, "capm", (0, 0, 2, 2))
    x = 2 - gap - 0.2 if inside else 2 + gap
    box(cell, "m3", (-0.2, -0.2, max(2.2, x + 0.4), 2.2))
    box(cell, "via3", (x, 0.8, x + 0.2, 1.0))
    box(cell, "m4", (x - 0.2, 0.6, x + 0.4, 1.2))
    return cell


def capm_m3(gap: float) -> gdstk.Cell:
    cell = gdstk.Cell("case")
    box(cell, "capm", (0, 0, 2, 2))
    box(cell, "m3", (-0.14, -0.14, 2.14, 2.14))
    box(cell, "m3", (2 + gap, 0, 3 + gap, 2))
    return cell


def capm_m3_enclosure(margin: float) -> gdstk.Cell:
    cell = gdstk.Cell("case")
    box(cell, "capm", (0, 0, 2, 2))
    box(cell, "m3", (-0.2, -0.2, 2 + margin, 2.2))
    return cell
