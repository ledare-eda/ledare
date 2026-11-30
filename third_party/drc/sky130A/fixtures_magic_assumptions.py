# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Drawn-field and HV well assumption fixtures."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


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


def field_poly_gap(
    gap: float,
    *,
    to_tap: bool = False,
    above: float | None = None,
    resistor: bool = False,
) -> gdstk.Cell:
    """Put a standalone poly polygon beside DIFF or contacted TAP.

    The DIFF is gap past the poly's side, facing it, or with above, also
    that far above its top, so that only corners face; resistor marks
    the poly a resistor's.
    """
    cell = gdstk.Cell("field_poly_gap")
    f.box(cell, "poly", (1, 1, 2, 2))
    if resistor:
        f.box(cell, "res", (1, 1, 2, 2))
    if to_tap:
        f.box(cell, "tap", (2 + gap, 1, 3 + gap, 2))
        f.box(cell, "nsdm", (2 + gap - 0.125, 0.875, 3 + gap + 0.125, 2.125))
        f.box(cell, "well", (0, 0, 5, 4))
        f.support_tap(cell, 3.7, 1, True)
        f.tap_contact(cell, 2 + gap + 0.15, 1.15)
    else:
        bottom = 1 if above is None else 2 + above
        f.box(cell, "diff", (2 + gap, bottom, 3 + gap, bottom + 1))
        f.box(
            cell,
            "nsdm",
            (2 + gap - 0.125, bottom - 0.125, 3 + gap + 0.125, bottom + 1.125),
        )
        f.support_tap(cell, 4, 1, False)
    return cell


def attached_field_poly_gap(
    gap: float,
    *,
    to_tap: bool = False,
    above: float | None = None,
    core: bool = False,
    chamfer: bool = False,
) -> gdstk.Cell:
    """A gate's field overhang approaches an independent DIFF or TAP.

    The other active is gap past the overhang's tip, facing it, or with
    above, also that far above its side, so that only corners face.
    With chamfer, the overhang is 0.4 um wide, its tip's lower corner cut
    at 45 degrees from (1.6, 0.3) to (1.8, 0.5), and the other active's
    edge, below y = 0.5, faces only that diagonal edge, gap past its top
    end; the tip's vertical edge above it projects onto it in no length.
    """
    cell = gdstk.Cell("attached_field_poly_gap")
    f.box(cell, "diff", (0, 0, 1, 1))
    f.box(cell, "nsdm", (-0.125, -0.125, 1.125, 1.125))
    if chamfer:
        outline = [(-0.2, 0.3), (1.6, 0.3), (1.8, 0.5), (1.8, 0.7), (-0.2, 0.7)]
        cell.add(gdstk.Polygon(outline, *f.LAYERS["poly"]))
    else:
        f.box(cell, "poly", (-0.2, 0.4, 1.6, 0.6))
    f.support_tap(cell, -2, -2, False)
    left = (1.8 if chamfer else 1.6) + gap
    bottom = -0.5 if chamfer else 0 if above is None else 0.6 + above
    if to_tap:
        f.box(cell, "tap", (left, bottom, left + 1, bottom + 1))
        f.box(
            cell, "psdm", (left - 0.125, bottom - 0.125, left + 1.125, bottom + 1.125)
        )
        f.tap_contact(cell, left + 0.3, bottom + 0.4)
    else:
        f.box(cell, "diff", (left, bottom, left + 1, bottom + 1))
        f.box(
            cell, "nsdm", (left - 0.125, bottom - 0.125, left + 1.125, bottom + 1.125)
        )
    if core:
        f.box(cell, "areaid_core", (-3, -3, 4, 3))
    return cell
