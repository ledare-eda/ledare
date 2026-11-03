"""Drawn-field and HV well assumption fixtures."""

from __future__ import annotations

import gdstk

from ic.drc.sky130A import fixtures as f


def hv_well_gap(
    gap: float, *, hl: bool = False, second_hv: bool = False, vhv: bool = False
) -> gdstk.Cell:
    """Place separated contacted wells with drawn HV identification."""
    cell = gdstk.Cell("hv_well_gap")
    f.box(cell, "well", (0, 0, 3, 4))
    f.support_tap(cell, 1, 1, True)
    f.box(cell, "well", (3 + gap, 0, 6 + gap, 4))
    f.support_tap(cell, 4 + gap, 1, True)
    if hl:
        cell.add(gdstk.rectangle((-0.1, -0.1), (3.1, 4.1), layer=81, datatype=63))
    else:
        f.box(cell, "hvi", (-0.2, -0.2, 3.2, 4.2))
    if second_hv:
        cell.add(
            gdstk.rectangle(
                (3 + gap - 0.1, -0.1), (6 + gap + 0.1, 4.1), layer=81, datatype=63
            )
        )
    if vhv:
        cell.add(gdstk.rectangle((-0.5, -0.5), (6.5 + gap, 4.5), layer=64, datatype=18))
        cell.add(gdstk.rectangle((-1, -1), (7 + gap, 5), layer=74, datatype=22))
    return cell


def field_poly_gap(gap: float, *, to_tap: bool = False) -> gdstk.Cell:
    """Put a standalone poly polygon beside DIFF or contacted TAP."""
    cell = gdstk.Cell("field_poly_gap")
    f.box(cell, "poly", (1, 1, 2, 2))
    if to_tap:
        f.box(cell, "tap", (2 + gap, 1, 3 + gap, 2))
        f.box(cell, "nsdm", (2 + gap - 0.125, 0.875, 3 + gap + 0.125, 2.125))
        f.box(cell, "well", (0, 0, 5, 4))
        f.support_tap(cell, 3.7, 1, True)
        f.tap_contact(cell, 2 + gap + 0.15, 1.15)
    else:
        f.box(cell, "diff", (2 + gap, 1, 3 + gap, 2))
        f.box(cell, "nsdm", (2 + gap - 0.125, 0.875, 3 + gap + 0.125, 2.125))
        f.support_tap(cell, 4, 1, False)
    return cell


def attached_field_poly_gap(gap: float, *, to_tap: bool = False) -> gdstk.Cell:
    """A gate's field overhang approaches an independent DIFF or TAP."""
    cell = gdstk.Cell("attached_field_poly_gap")
    f.box(cell, "diff", (0, 0, 1, 1))
    f.box(cell, "nsdm", (-0.125, -0.125, 1.125, 1.125))
    f.box(cell, "poly", (-0.2, 0.4, 1.6, 0.6))
    f.support_tap(cell, -2, -2, False)
    if to_tap:
        f.box(cell, "tap", (1.6 + gap, 0, 2.6 + gap, 1))
        f.box(cell, "psdm", (1.475 + gap, -0.125, 2.725 + gap, 1.125))
        f.tap_contact(cell, 1.9 + gap, 0.4)
    else:
        f.box(cell, "diff", (1.6 + gap, 0, 2.6 + gap, 1))
        f.box(cell, "nsdm", (1.475 + gap, -0.125, 2.725 + gap, 1.125))
    return cell
