# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn licon enclosure and core-overlap fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as base


def diff_margin(margin: float) -> gdstk.Cell:
    """An implanted diffusion cut with a movable left margin."""
    cell = gdstk.Cell("diff_margin")
    base.box(cell, "diff", (0, 0, 1, 1))
    base.box(cell, "nsdm", (-0.125, -0.125, 1.125, 1.125))
    base.box(cell, "licon", (margin, 0.4, margin + 0.17, 0.57))
    base.box(cell, "li", (margin - 0.08, 0.32, margin + 0.25, 0.65))
    return cell


def corner_margin(kind: str, x_margin: float, y_margin: float) -> gdstk.Cell:
    """Move a legal square licon near two adjacent conductor edges."""
    cell = gdstk.Cell("corner_margin")
    base.box(cell, kind, (0, 0, 1, 1))
    if kind == "diff":
        base.box(cell, "nsdm", (-0.125, -0.125, 1.125, 1.125))
    elif kind == "tap":
        base.box(cell, "psdm", (-0.125, -0.125, 1.125, 1.125))
    elif kind == "poly":
        base.box(cell, "npc", (-0.1, -0.1, 1.1, 1.1))
    else:
        raise ValueError(kind)
    base.box(cell, "licon", (x_margin, y_margin, x_margin + 0.17, y_margin + 0.17))
    base.box(
        cell, "li", (x_margin - 0.08, y_margin - 0.08, x_margin + 0.25, y_margin + 0.25)
    )
    return cell


def tap_butt_margin(space: float) -> gdstk.Cell:
    """An implanted tap and diffusion sharing one edge, both contacted."""
    cell = gdstk.Cell("tap_butt_margin")
    base.box(cell, "tap", (0, 0, 1, 1))
    base.box(cell, "diff", (1, 0, 2, 1))
    base.box(cell, "psdm", (-0.125, -0.125, 1, 1.125))
    base.box(cell, "nsdm", (1, -0.125, 2.125, 1.125))
    right = 1 - space
    base.box(cell, "licon", (right - 0.17, 0.4, right, 0.57))
    base.box(cell, "li", (right - 0.25, 0.32, right + 0.08, 0.65))
    base.tap_contact(cell, 1.4, 0.4)
    return cell


def tap_straddle(right: float) -> gdstk.Cell:
    """Move a cut across a P+ tap edge while keeping its LI support."""
    cell = gdstk.Cell("tap_straddle")
    base.box(cell, "tap", (0, 0, 1, 1))
    base.box(cell, "psdm", (-0.125, -0.125, 1.125, 1.125))
    base.box(cell, "licon", (right - 0.17, 0.4, right, 0.57))
    base.box(cell, "li", (right - 0.25, 0.32, right + 0.08, 0.65))
    return cell


def poly_margin(margin: float) -> gdstk.Cell:
    """A poly cut with ample NPC and a movable left poly edge."""
    cell = gdstk.Cell("poly_margin")
    base.box(cell, "poly", (-margin, -0.08, 0.25, 0.5))
    base.box(cell, "npc", (-0.18, -0.18, 0.35, 0.6))
    base.box(cell, "licon", (0, 0, 0.17, 0.17))
    base.box(cell, "li", (-0.08, -0.08, 0.25, 0.5))
    return cell


def core_psdm_overlap(space: float, *, core: bool = True) -> gdstk.Cell:
    """A core poly cut in RPM with a drawn PSDM edge beside it."""
    cell = base.contact(space, rpm=True)
    cell.name = "core_psdm_overlap"
    if core:
        cell.add(gdstk.rectangle((-1, -1), (2, 2), layer=81, datatype=2))
    return cell


def core_gate_contact(gap: float, *, hvtp: bool = False) -> gdstk.Cell:
    """A core FET with one diffusion contact beside the drawn gate."""
    cell = gdstk.Cell("core_gate_contact")
    base.box(cell, "diff", (0, 0, 2, 1))
    base.box(cell, "psdm" if hvtp else "nsdm", (-0.125, -0.125, 2.125, 1.125))
    if hvtp:
        base.box(cell, "well", (-0.5, -0.5, 4.5, 2.5))
        base.box(cell, "hvtp", (0.5, -0.4, 1.3, 1.4))
        base.support_tap(cell, 3, 1.2, well=True)
    base.box(cell, "poly", (0.8, -0.2, 0.95 if hvtp else 1.0, 1.2))
    base.box(cell, "core", (-0.5, -0.5, 2.5, 1.5))
    x = 0.8 - gap - 0.17
    base.box(cell, "licon", (x, 0.4, x + 0.17, 0.57))
    base.box(cell, "li", (x - 0.08, 0.32, x + 0.25, 0.65))
    return cell


def varactor_contact(gap: float) -> gdstk.Cell:
    """Put a legal N-well tap cut beside a POLY/TAP varactor channel."""
    cell = gdstk.Cell("varactor_contact")
    base.box(cell, "well", (-0.5, -0.5, 2.5, 1.5))
    base.box(cell, "tap", (0, 0, 2, 1))
    base.box(cell, "nsdm", (-0.125, -0.125, 2.125, 1.125))
    base.box(cell, "poly", (1.1, -0.3, 1.3, 1.3))
    right = 1.1 - gap
    base.box(cell, "licon", (right - 0.17, 0.4, right, 0.57))
    base.box(cell, "li", (right - 0.25, 0.32, right + 0.08, 0.65))
    return cell


def periphery_gate_contact(
    gap: float, *, name: str = "periphery_gate_contact"
) -> gdstk.Cell:
    """Keep a straight implanted periphery gate and move one diff cut."""
    cell = gdstk.Cell(name)
    base.box(cell, "diff", (0, 0, 2, 1))
    base.box(cell, "nsdm", (-0.125, -0.125, 2.125, 1.125))
    base.box(cell, "poly", (0.8, -0.3, 1.0, 1.3))
    right = 0.8 - gap
    base.box(cell, "licon", (right - 0.17, 0.4, right, 0.57))
    base.box(cell, "li", (right - 0.25, 0.32, right + 0.08, 0.65))
    return cell


def core_poly_licon_active(gap: float) -> gdstk.Cell:
    """A poly cut beside N+ DIFF, wholly inside areaid.ce."""
    cell = base.poly_licon_active(gap)
    cell.name = "core_poly_licon_active"
    cell.add(gdstk.rectangle((-2, -2), (3, 2), layer=81, datatype=2))
    return cell


def named_gate_contact(gap: float, *, phv: bool) -> gdstk.Cell:
    """A named decoder or HV switch child with its selected gate marker."""
    name = "s8fs_gwdlvx4" if phv else "s8fs_rdecdrv"
    cell = gdstk.Cell(name)
    base.box(cell, "diff", (0, 0, 2, 1))
    base.box(cell, "psdm" if phv else "nsdm", (-0.125, -0.125, 2.125, 1.125))
    if phv:
        base.box(cell, "well", (-0.5, -0.5, 4.5, 2.5))
        base.box(cell, "hvi", (-1.0, -1.0, 5.0, 3.0))
        base.support_tap(cell, 3, 1.2, well=True)
    base.box(cell, "poly", (0.8, -0.3, 1.3 if phv else 0.95, 1.3))
    right = 0.8 - gap
    base.box(cell, "licon", (right - 0.17, 0.4, right, 0.57))
    base.box(cell, "li", (right - 0.25, 0.32, right + 0.08, 0.65))
    return cell


def core_cut_spacing(gap: float) -> gdstk.Cell:
    """Two square licon cuts share legal LI and N+ diffusion support."""
    cell = gdstk.Cell("core_cut_spacing")
    base.box(cell, "diff", (0, 0, 1, 1))
    base.box(cell, "nsdm", (-0.125, -0.125, 1.125, 1.125))
    base.box(cell, "li", (0.05, 0.3, 0.95, 0.7))
    base.box(cell, "licon", (0.2, 0.4, 0.37, 0.57))
    left = 0.37 + gap
    base.box(cell, "licon", (left, 0.4, left + 0.17, 0.57))
    cell.add(gdstk.rectangle((-0.5, -0.5), (1.5, 1.5), layer=81, datatype=2))
    return cell
