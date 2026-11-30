# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Small drawn-mask cases for the configured SKY130 KLayout FEOL deck."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as base


def strip(layer: str, width: float) -> gdstk.Cell:
    """A long rectangle makes the requested width its only short dimension."""
    cell = gdstk.Cell("strip")
    base.box(cell, layer, (0, 0, width, 2))
    return cell


def pair(layer: str, gap: float, *, corner: bool = False) -> gdstk.Cell:
    """Two large shapes, either facing or approaching at one corner."""
    cell = gdstk.Cell("pair")
    base.box(cell, layer, (0, 0, 2, 2))
    y = 2 + gap if corner else 0
    base.box(cell, layer, (2 + gap, y, 4 + gap, y + 2))
    return cell


def notch(layer: str, gap: float) -> gdstk.Cell:
    """One connected polygon with a rectangular notch of the given width."""
    cell = gdstk.Cell("notch")
    number, purpose = base.LAYERS[layer]
    right = 5 if layer == "rpm" else 4
    cell.add(
        gdstk.Polygon(
            [
                (0, 0),
                (right, 0),
                (right, 4),
                (2 + gap, 4),
                (2 + gap, 2),
                (2, 2),
                (2, 4),
                (0, 4),
            ],
            layer=number,
            datatype=purpose,
        )
    )
    return cell


def active_notch(gap: float) -> gdstk.Cell:
    """A doped diffusion has a notch but no narrow active neck."""
    cell = notch("diff", gap)
    base.box(cell, "nsdm", (-0.125, -0.125, 4.125, 4.125))
    base.support_tap(cell, -3, -3, False)
    return cell


def contacted_well_width(width: float) -> gdstk.Cell:
    """A contacted N-well whose only narrow place is a side neck."""
    cell = gdstk.Cell("contacted_well_width")
    base.box(cell, "well", (0, 0, 2, 2))
    base.box(cell, "well", (2, 0.5, 3, 0.5 + width))
    base.support_tap(cell, 0.5, 0.5, True)
    return cell


def contacted_well_pair(gap: float, *, corner: bool = False) -> gdstk.Cell:
    """Separate contacted wells test spacing without an empty-well error."""
    cell = gdstk.Cell("contacted_well_pair")
    for x, y in ((0, 0), (2 + gap, 2 + gap if corner else 0)):
        base.box(cell, "well", (x, y, x + 2, y + 2))
        base.support_tap(cell, x + 0.5, y + 0.5, True)
    return cell


def contacted_well_notch(gap: float) -> gdstk.Cell:
    """A legal-width contacted well has one rectangular inward notch."""
    cell = gdstk.Cell("contacted_well_notch")
    cell.add(
        gdstk.Polygon(
            [
                (0, 0),
                (5, 0),
                (5, 4),
                (2 + gap, 4),
                (2 + gap, 2),
                (2, 2),
                (2, 4),
                (0, 4),
            ],
            layer=64,
            datatype=20,
        )
    )
    base.support_tap(cell, 0.5, 0.5, True)
    return cell


def active_width(layer: str, width: float) -> gdstk.Cell:
    """A contacted main body with a narrow active neck."""
    cell = gdstk.Cell("active_width")
    base.box(cell, layer, (0, 0, 1, 1))
    base.box(cell, layer, (1, 0.4, 2, 0.4 + width))
    base.box(
        cell, "nsdm" if layer == "diff" else "psdm", (-0.125, -0.125, 2.125, 1.125)
    )
    base.tap_contact(cell, 0.3, 0.3)
    if layer == "diff":
        base.support_tap(cell, -3, -3, False)
    return cell


def active_pair(
    gap: float,
    first: str = "diff",
    second: str = "diff",
    *,
    corner: bool = False,
) -> gdstk.Cell:
    """Isolated, implanted active polygons share only a measured gap."""
    cell = gdstk.Cell("active_pair")
    y2 = 2 + gap if corner else 0
    for layer, x, y in ((first, 0, 0), (second, 2 + gap, y2)):
        base.box(cell, layer, (x, y, x + 2, y + 2))
        if layer == "tap":
            base.tap_contact(cell, x + 0.5, y + 0.5)
    if first == second:
        base.box(
            cell,
            "nsdm" if first == "diff" else "psdm",
            (-0.125, -0.125, 4 + gap + 0.125, y2 + 2.125),
        )
    else:
        base.box(cell, "nsdm", (-0.125, -0.125, 2.125, 2.125))
        base.box(
            cell, "psdm", (2 + gap - 0.125, y2 - 0.125, 4 + gap + 0.125, y2 + 2.125)
        )
    base.support_tap(cell, -3, -3, False)
    return cell


def licon_size(length: float, width: float = 0.170) -> gdstk.Cell:
    """An otherwise isolated rectangular cut has independently varied sides."""
    cell = gdstk.Cell("licon_size")
    base.box(cell, "poly", (-0.2, -0.2, 0.4, 0.4))
    base.box(cell, "npc", (-0.3, -0.3, 0.5, 0.5))
    base.box(cell, "li", (-0.08, -0.08, 0.255, 0.255))
    base.box(cell, "licon", (0, 0, length, width))
    return cell


def licon_pair(gap: float) -> gdstk.Cell:
    """Ordinary periphery cuts have the minimum legal square size."""
    cell = gdstk.Cell("licon_pair")
    base.box(cell, "poly", (-0.2, -0.2, 0.17 + gap + 0.37, 0.37))
    base.box(cell, "npc", (-0.3, -0.3, 0.17 + gap + 0.47, 0.47))
    base.box(cell, "li", (-0.08, -0.08, 0.17 + gap + 0.25, 0.25))
    for x in (0, 0.17 + gap):
        base.box(cell, "licon", (x, 0, x + 0.17, 0.17))
    return cell


def active_licon_npc(gap: float) -> gdstk.Cell:
    """A contacted diffusion and a free NPC mask at a measured gap."""
    cell = gdstk.Cell("active_licon_npc")
    base.box(cell, "diff", (-0.5, -0.5, 1.5, 1.5))
    base.box(cell, "nsdm", (-0.625, -0.625, 1.625, 1.625))
    base.box(cell, "licon", (0, 0, 0.17, 0.17))
    base.box(cell, "li", (-0.08, -0.08, 0.25, 0.25))
    base.box(cell, "npc", (0.17 + gap, -0.3, 1.17 + gap, 0.7))
    base.support_tap(cell, -3, -3, False)
    return cell


def offgrid_mask(layer: str, offset: float) -> gdstk.Cell:
    """A generous mask box has just its left vertices off grid."""
    cell = gdstk.Cell("offgrid_mask")
    base.box(cell, layer, (offset, 0, 2 + offset, 2))
    return cell


def offgrid_contextual(layer: str, offset: float) -> gdstk.Cell:
    """Keep required contact, doping, and well support on grid."""
    if layer == "well":
        cell = base.well_contacted(True)
        number, purpose = base.LAYERS["well"]
        for polygon in cell.polygons:
            if (polygon.layer, polygon.datatype) == (number, purpose):
                polygon.translate(offset, 0)
        return cell
    if layer == "licon":
        cell = base.licon_support()
        number, purpose = base.LAYERS["licon"]
        npc_number, npc_purpose = base.LAYERS["npc"]
        cell.remove(
            *(
                polygon
                for polygon in cell.polygons
                if (polygon.layer, polygon.datatype) == (npc_number, npc_purpose)
            )
        )
        base.box(cell, "npc", (-0.2, -0.2, 0.37, 0.37))
        for polygon in cell.polygons:
            if (polygon.layer, polygon.datatype) == (number, purpose):
                polygon.translate(offset, 0)
        return cell
    cell = gdstk.Cell("offgrid_contextual")
    base.box(cell, layer, (offset, 0, 2 + offset, 2))
    base.box(cell, "nsdm" if layer == "diff" else "psdm", (-0.2, -0.2, 2.2, 2.2))
    if layer == "diff":
        base.support_tap(cell, -3, -3, False)
    else:
        base.tap_contact(cell, 0.5, 0.5)
    return cell


def licon_plus(plus: bool) -> gdstk.Cell:
    """A supported orthogonal plus cut has 170 nm edges in every direction."""
    cell = gdstk.Cell("licon_plus")
    base.box(cell, "poly", (-0.2, -0.2, 0.71, 0.71))
    base.box(cell, "npc", (-0.3, -0.3, 0.81, 0.81))
    base.box(cell, "li", (-0.08, -0.08, 0.59, 0.59))
    if plus:
        a = 0.17
        cell.add(
            gdstk.Polygon(
                [
                    (a, 0),
                    (2 * a, 0),
                    (2 * a, a),
                    (3 * a, a),
                    (3 * a, 2 * a),
                    (2 * a, 2 * a),
                    (2 * a, 3 * a),
                    (a, 3 * a),
                    (a, 2 * a),
                    (0, 2 * a),
                    (0, a),
                    (a, a),
                ],
                layer=66,
                datatype=44,
            )
        )
    else:
        base.box(cell, "licon", (0, 0, 0.17, 0.17))
    return cell


def licon_poly_tap(gap: float) -> gdstk.Cell:
    """A well-supported tap is placed relative to a broad poly licon."""
    cell = gdstk.Cell("licon_poly_tap")
    x = 0.170 + gap
    separated = gap >= 0.190
    base.box(cell, "poly", (-0.2, -0.2, 0.25 if separated else 1.2, 1.2))
    base.box(cell, "li", (-0.2, -0.2, 0.37, 0.37))
    base.box(cell, "licon", (0, 0, 0.17, 0.17))
    base.box(cell, "well", (-0.5, -1, 1.8, 1.5))
    base.box(cell, "tap", (x, -0.5, x + 1, 0.7))
    base.box(cell, "nsdm", (x - 0.125, -0.625, x + 1.125, 0.825))
    if separated:
        base.box(cell, "npc", (-0.2, -0.2, 0.27, 0.27))
        base.box(cell, "licon", (x + 0.4, 0, x + 0.57, 0.17))
        base.box(cell, "li", (x + 0.32, -0.08, x + 0.65, 0.25))
    return cell


def tap_straddled_by_licon(right: float) -> gdstk.Cell:
    """Move a square cut across a tap edge with constant LI support."""
    cell = gdstk.Cell("tap_straddled_by_licon")
    base.box(cell, "tap", (0, 0, 1, 1))
    base.box(cell, "psdm", (-0.125, -0.125, 1.125, 1.125))
    base.box(cell, "licon", (right - 0.17, 0.4, right, 0.57))
    base.box(cell, "li", (right - 0.25, 0.32, right + 0.08, 0.65))
    return cell


def opposite_implant_on_diff(positive: bool, overlapping: bool) -> gdstk.Cell:
    """One diffusion has its full implant and an optional opposite patch."""
    cell = gdstk.Cell("opposite_implant_on_diff")
    base.box(cell, "diff", (0, 0, 1, 1))
    base.box(cell, "psdm" if positive else "nsdm", (-0.125, -0.125, 1.125, 1.125))
    if overlapping:
        base.box(cell, "nsdm" if positive else "psdm", (0.2, 0.2, 0.8, 0.8))
    if positive:
        base.box(cell, "well", (-1, -1, 2, 2))
        base.support_tap(cell, -0.8, -0.8, True, size=0.5)
    else:
        base.support_tap(cell, -3, -3, False)
    return cell
