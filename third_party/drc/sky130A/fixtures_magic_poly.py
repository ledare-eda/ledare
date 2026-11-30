# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Field-poly spacing and drawn-gate shape fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as base


def field_gap(layer: str, gap: float, *, corner: bool = False) -> gdstk.Cell:
    """Put isolated field poly beside correctly doped active."""
    cell = gdstk.Cell("field_gap")
    base.box(cell, "poly", (0, 0, 1, 1))
    y = 1 + gap if corner else 0
    base.box(cell, layer, (1 + gap, y, 2 + gap, y + 1))
    if layer == "diff":
        base.box(cell, "nsdm", (0.875 + gap, y - 0.125, 2.125 + gap, y + 1.125))
    else:
        base.box(cell, "psdm", (0.875 + gap, y - 0.125, 2.125 + gap, y + 1.125))
        base.tap_contact(cell, 1.3 + gap, y + 0.4)
    return cell


def end_cap_gap(place: str, gap: float, *, core: bool = False) -> gdstk.Cell:
    """Put diffusion beside a gate's end cap, 0.3 um past its own diffusion.

    "end" faces another diffusion to the cap's tip; "side" faces one to
    the cap's side, 0.3 um above the gate's diffusion; "step" widens the
    gate's own diffusion beside the cap; "corner" sets another diffusion
    diagonally off the cap's corner, gap in each axis.
    """
    cell = gdstk.Cell(f"end_cap_{place}")
    base.box(cell, "diff", (0, 0, 2, 1))
    top = 1.8 if place == "side" else 1.3
    base.box(cell, "poly", (0.9, -0.3, 1.1, top))
    if place == "end":
        other = (0, 1.3 + gap, 2, 2.3 + gap)
    elif place == "side":
        other = (1.1 + gap, 1.3, 2.1 + gap, 2.3)
    elif place == "step":
        other = (1.1 + gap, 0, 2.5, 1.6)
    elif place == "corner":
        other = (1.1 + gap, 1.3 + gap, 2.1 + gap, 2.3 + gap)
    else:
        raise ValueError(place)
    base.box(cell, "diff", other)
    base.box(cell, "nsdm", (-0.125, -0.125, other[2] + 0.125, other[3] + 0.125))
    if core:
        base.box(cell, "areaid_core", (-1, -1, 4, 4))
    return cell


def gate_bend(bent: bool) -> gdstk.Cell:
    """A wide implanted diffusion crossed by one straight or bent poly."""
    cell = gdstk.Cell("gate_bend")
    base.box(cell, "diff", (0, 0, 2, 2))
    base.box(cell, "nsdm", (-0.125, -0.125, 2.125, 2.125))
    base.box(cell, "poly", (0.6, -0.4, 0.8, 2.4))
    if bent:
        base.box(cell, "poly", (0.8, 0.8, 1.5, 1.0))
    return cell


def concave_diff_straight_poly() -> gdstk.Cell:
    """A straight poly strip whose overlap with a bent diffusion is L shaped."""
    cell = gdstk.Cell("concave_diff_straight_poly")
    base.box(cell, "diff", (0, 0, 2, 1))
    base.box(cell, "diff", (0, 1, 1, 2))
    base.box(cell, "nsdm", (-0.125, -0.125, 2.125, 2.125))
    base.box(cell, "poly", (0.8, -0.4, 1.2, 2.4))
    return cell


def hvi_gate(right: float) -> gdstk.Cell:
    """Move the HVI edge across a straight gate on implanted diffusion."""
    cell = gdstk.Cell("hvi_gate")
    base.box(cell, "diff", (0, 0, 2, 2))
    base.box(cell, "nsdm", (-0.125, -0.125, 2.125, 2.125))
    base.box(cell, "poly", (0.9, -0.4, 1.4, 2.4))
    base.box(cell, "hvi", (-1, -1, right, 3))
    return cell


def gate_extension(kind: str, margin: float, *, core: bool = False) -> gdstk.Cell:
    """Keep a straight implanted gate; change only the chosen end margin."""
    cell = gdstk.Cell("gate_extension")
    left = 0.9 - margin if kind == "diff" else 0
    right = 1.1 + margin if kind == "diff" else 2
    base.box(cell, "diff", (left, 0, right, 1))
    base.box(cell, "nsdm", (left - 0.125, -0.125, right + 0.125, 1.125))
    end = margin if kind == "poly" else 0.2
    base.box(cell, "poly", (0.9, -end, 1.1, 1 + end))
    if core:
        base.box(cell, "core", (-1, -1, 3, 2))
    return cell


def one_sided_poly_overlap() -> gdstk.Cell:
    """A poly overlap at the active edge has no drain/source pair."""
    cell = gdstk.Cell("one_sided_poly_overlap")
    base.box(cell, "diff", (0.9, 0, 2, 1))
    base.box(cell, "nsdm", (0.775, -0.125, 2.125, 1.125))
    base.box(cell, "poly", (0.9, -0.2, 1.1, 1.2))
    return cell


def butting_source_gap(gap: float) -> gdstk.Cell:
    """Move a live gate beside the common edge of implanted tap and diff."""
    cell = gdstk.Cell("butting_source_gap")
    diff_left = 1
    diff_right = 3
    base.box(cell, "tap", (0, 0, 1, 1))
    base.box(cell, "diff", (diff_left, 0, diff_right, 1))
    base.box(cell, "psdm", (-0.125, -0.125, 1, 1.125))
    base.box(cell, "nsdm", (diff_left, -0.125, diff_right + 0.125, 1.125))
    base.tap_contact(cell, 0.4, 0.4)
    base.tap_contact(cell, diff_left + 0.055, 0.4)
    base.tap_contact(cell, diff_right - 0.5, 0.4)
    left = diff_left + gap
    base.box(cell, "poly", (left, -0.2, left + 0.2, 1.2))
    return cell


def core_poly_spacing(gap: float, *, notch: bool = False) -> gdstk.Cell:
    """Two ordinary core-poly edges, either separate or one notched shape."""
    cell = gdstk.Cell("core_poly_spacing")
    base.box(cell, "poly", (0, 0, 0.5, 1.5))
    base.box(cell, "poly", (0.5 + gap, 0, 1.0 + gap, 1.5))
    if notch:
        base.box(cell, "poly", (0.25, 1.5, 0.75 + gap, 2.0))
    cell.add(gdstk.rectangle((-0.5, -0.5), (2.0, 2.5), layer=81, datatype=2))
    return cell


def core_attached_poly_gap(gap: float) -> gdstk.Cell:
    """Move a second diffusion shape beside a gate-attached poly end."""
    cell = base.fet_model_bin(0.2, kind="nfet")
    cell.name = "core_attached_poly_gap"
    bottom = 1.3 + gap
    base.box(cell, "diff", (0.15, bottom, 0.65, bottom + 0.8))
    base.box(cell, "nsdm", (0.025, 0.9, 0.775, bottom + 0.925))
    cell.add(gdstk.rectangle((-0.5, -0.5), (1.5, 2.5), layer=81, datatype=2))
    return cell
