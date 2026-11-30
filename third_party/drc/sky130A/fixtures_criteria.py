# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn-mask boundary fixtures for the remaining SKY130 criteria."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def core_tap(width: float) -> gdstk.Cell:
    """A contacted P+ TAP spur wholly inside the core marker."""
    cell = gdstk.Cell("core_tap")
    f.box(cell, "areaid_core", (-2, -2, 3, 3))
    f.box(cell, "tap", (0, 0, 1, 1))
    f.box(cell, "tap", (1, 0.4, 2, 0.4 + width))
    f.box(cell, "psdm", (-0.125, -0.125, 2.125, 1.125))
    f.tap_contact(cell, 0.4, 0.4)
    return cell


def crossing_tap(width: float) -> gdstk.Cell:
    """A rectangular TAP spur crossing the core boundary."""
    cell = gdstk.Cell("crossing_tap")
    f.box(cell, "tap", (0, 0, 1, width))
    f.box(cell, "psdm", (-0.125, -0.125, 1.125, width + 0.125))
    f.box(cell, "areaid_core", (-1, -1, 0.5, 1))
    # This uncontacted TAP would also break licon.16 outside UHVI.
    # Exempt it so the fixture isolates KLayout's difftap.1_b width.
    f.box(cell, "uhvi", (-1, -1, 2, 1))
    return cell


def periphery_tap(width: float) -> gdstk.Cell:
    """The narrow TAP spur without a core marker."""
    cell = gdstk.Cell("periphery_tap")
    f.box(cell, "tap", (0, 0, 1, 1))
    f.box(cell, "tap", (1, 0.4, 2, 0.4 + width))
    f.box(cell, "psdm", (-0.125, -0.125, 2.125, 1.125))
    f.tap_contact(cell, 0.4, 0.4)
    return cell


def l_diff_crossing_core(width: float) -> gdstk.Cell:
    """An L-shaped DIFF with its narrow arm straddling areaid.ce."""
    cell = gdstk.Cell("l_diff_crossing_core")
    f.box(cell, "diff", (0, 0, 1, 1))
    f.box(cell, "diff", (1, 0.4, 2, 0.4 + width))
    f.box(cell, "nsdm", (-0.125, -0.125, 2.125, 1.125))
    f.box(cell, "areaid_core", (-0.5, -0.5, 1.5, 1.5))
    f.support_tap(cell, -3, -3, False)
    return cell


def large_mim(length: float) -> gdstk.Cell:
    """A 30 um wide MiM with an adjustable length and supported plate."""
    cell = gdstk.Cell("large_mim")
    f.box(cell, "cap", (0, 0, 30, length))
    f.box(cell, "m3", (-0.2, -0.2, 30.2, length + 0.2))
    return cell


def sdm3_sandwiched_tap(width: float) -> gdstk.Cell:
    """A contacted P+ TAP strip bounded by two P+ DIFFs in UHVI."""
    cell = gdstk.Cell("sandwiched_tap")
    f.box(cell, "diff", (0, 0, 1, 1))
    f.box(cell, "tap", (1, 0, 1 + width, 1))
    f.box(cell, "diff", (1 + width, 0, 2 + width, 1))
    f.box(cell, "psdm", (-0.125, -0.125, 2 + width + 0.125, 1.125))
    f.box(cell, "uhvi", (-0.5, -0.5, 2 + width + 0.5, 1.5))
    f.tap_contact(cell, 0.4, 0.4)
    f.tap_contact(cell, 1.08, 0.4)
    f.tap_contact(cell, 1 + width + 0.4, 0.4)
    return cell


def active_near_well(
    gap: float, *, kind: str = "p_tap", uhvi: bool = False
) -> gdstk.Cell:
    """N+ diffusion or P+ tap near a contacted N-well."""
    cell = gdstk.Cell("active_near_well")
    f.box(cell, "well", (0, 0, 10, 10))
    f.support_tap(cell, 7, 7, True)
    mask = "tap" if kind == "p_tap" else "diff"
    implant = "nsdm" if kind == "n_diff" else "psdm"
    f.box(cell, mask, (-1 - gap, 2, -gap, 3))
    f.box(cell, implant, (-1.125 - gap, 1.875, 0.125 - gap, 3.125))
    if kind == "p_tap":
        f.tap_contact(cell, -0.8 - gap, 2.4)
    else:
        f.support_tap(cell, -3, 2, False)
    if uhvi:
        f.box(cell, "uhvi", (-1.5 - gap, 1.5, 0.2 - gap, 3.5))
    return cell


def p_tap_crossing_well(overlap: float) -> gdstk.Cell:
    """A P+ tap whose east edge enters the N-well by overlap."""
    cell = gdstk.Cell("p_tap_crossing_well")
    f.box(cell, "well", (0, 0, 10, 10))
    f.support_tap(cell, 7, 7, True)
    f.box(cell, "tap", (-1 + overlap, 2, overlap, 3))
    f.box(cell, "psdm", (-1.125 + overlap, 1.875, overlap + 0.125, 3.125))
    f.tap_contact(cell, -0.7 + overlap, 2.4)
    return cell


def pwell_hole(width: float) -> gdstk.Cell:
    """A P-well pocket fully surrounded by contacted N-well."""
    cell = gdstk.Cell("pwell_hole")
    outer = gdstk.rectangle((0, 0), (10, 10))
    inner = gdstk.rectangle((4, 4), (4 + width, 6))
    polygons = gdstk.boolean([outer], [inner], "not", layer=64, datatype=20)
    assert polygons is not None
    cell.add(*polygons)
    f.box(cell, "well", (10, 0, 12, 10))
    f.box(cell, "well", (0, 10, 12, 12))
    f.box(cell, "dnwell", (1, 1, 9, 9))
    f.support_tap(cell, 7, 7, True)
    return cell


def uhvi_n_tap_enclosure(enclosure: float) -> gdstk.Cell:
    """A contacted N+ tap near the boundary of an UHVI N-well."""
    cell = f.well_active_distance("difftap.10", enclosure)
    f.box(cell, "uhvi", (-1, -1, 4, 4))
    return cell
