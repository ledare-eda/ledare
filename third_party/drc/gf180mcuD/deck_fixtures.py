# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Small GDS inputs for checking the configured GF180MCU KLayout deck."""

from __future__ import annotations

import datetime
import math
from pathlib import Path

import gdstk

METALS = {1: 34, 2: 36, 3: 42, 4: 46}
COMP = 22
POLY = 30
PPLUS = 31
NPLUS = 32
CONTACT = 33
TOP_METAL = 81
VIAS = {1: 35, 2: 38, 3: 40, 4: 41}
DUMMY_COMP = (22, 4)
DUMMY_POLY = (30, 4)
DUMMY_M1 = (34, 4)
NWELL = 21
DUALGATE = 55
SAB = 49
FUSETOP = 75
CAP_MK = (117, 5)
MIM_L_MK = (117, 10)


def geometry(path: Path, kind: str, bad: bool) -> None:
    """Exercise the geometry helper on layers used by block layouts."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "offgrid":
        _box(cell, METALS[1], 0, 0, 2.001 if bad else 2, 1)
    elif kind == "angle":
        top = 1.995 if bad else 2
        cell.add(gdstk.Polygon([(0, 0), (2, 0), (2, top)], layer=110, datatype=5))
    else:
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def poly_bend(path: Path, bad: bool) -> None:
    """Put a Poly2 bend or straight gate across implanted active."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    _box(cell, COMP, 0, 0, 10, 10)
    _box(cell, NPLUS, -0.3, -0.3, 10.3, 10.3)
    _box(cell, COMP, 15, 0, 17, 2)
    _box(cell, PPLUS, 14.75, -0.25, 17.25, 2.25)
    if bad:
        cell.add(
            gdstk.Polygon(
                [(-1, 4.7), (5, 4.7), (5, 11), (4.7, 11), (4.7, 5), (-1, 5)],
                layer=POLY,
            )
        )
    else:
        _box(cell, POLY, 4.7, -1, 5, 11)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def antenna_poly(path: Path, length: float) -> None:
    """Long gate-connected Poly2 with a nearby unconnected substrate tap."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    _box(cell, COMP, 0, 0, 2, 2)
    _box(cell, NPLUS, -0.25, -0.25, 2.25, 2.25)
    _box(cell, POLY, 1, -0.3, 1.3, length)
    _box(cell, COMP, 10, 0, 12, 2)
    _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def antenna_metal1(path: Path, metal_end: float) -> None:
    """Connect an M1 rectangle to a 0.54 um2 gate via a field contact."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    _box(cell, COMP, 0, 0, 2, 1.8)
    _box(cell, NPLUS, -0.25, -0.25, 2.25, 2.05)
    _box(cell, POLY, 1, -0.3, 1.3, 3.3)
    _box(cell, POLY, 0.93, 2.4, 1.37, 3.3)
    _box(cell, CONTACT, 1.04, 2.7, 1.26, 2.92)
    _box(cell, METALS[1], 0.9, 2.4, 1.5, metal_end)
    _box(cell, COMP, 10, 0, 12, 2)
    _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def antenna_contacts(path: Path, bad: bool) -> None:
    """Join one hundred legal Poly2 contacts to a small gate."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    height = 1.205 if bad else 1.21
    _box(cell, COMP, 0, 0, 2, height)
    _box(cell, NPLUS, -0.25, -0.25, 2.25, height + 0.25)
    _box(cell, POLY, 1, -0.3, 1.4, 1.8)
    _box(cell, POLY, 0, 1.61, 5, 6.65)
    _box(cell, METALS[1], 0, 1.61, 5, 6.65)
    for i in range(10):
        for j in range(10):
            x, y = 0.13 + i * 0.5, 1.74 + j * 0.5
            _box(cell, CONTACT, x, y, x + 0.22, y + 0.22)
    _box(cell, COMP, 10, 0, 12, 2)
    _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def antenna_vias(path: Path, level: int, channel_height: float) -> None:
    """Connect one hundred cuts at a selected via level to a gate."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    _box(cell, COMP, 0, 0, 2, channel_height)
    _box(cell, NPLUS, -0.25, -0.25, 2.25, channel_height + 0.25)
    _box(cell, POLY, 1, -0.3, 1.325, 2.6)
    _box(cell, POLY, 0.9, 1.5, 1.425, 2.6)
    _box(cell, CONTACT, 1.04, 1.8, 1.26, 2.02)
    for metal_level in range(1, level + 2):
        metal_layer = METALS.get(metal_level, TOP_METAL)
        _box(cell, metal_layer, 0, 1.5, 7, 8)
    for lower_level in range(1, level):
        _box(cell, VIAS[lower_level], 0.4, 2, 0.66, 2.26)
    for i in range(10):
        for j in range(10):
            x, y = 0.4 + i * 0.62, 2 + j * 0.62
            _box(cell, VIAS[level], x, y, x + 0.26, y + 0.26)
    _box(cell, COMP, 10, 0, 12, 2)
    _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def antenna_upper_metal(path: Path, level: int, end: float) -> None:
    """Connect a selected long metal level to a small thin gate."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    thick_target = level == 5
    gate_width = 0.35 if thick_target else 0.3
    active_height = 1.7 if thick_target else 1.8
    _box(cell, COMP, 0, 0, 2, active_height)
    _box(cell, NPLUS, -0.25, -0.25, 2.25, active_height + 0.25)
    _box(cell, POLY, 1, -0.3, 1 + gate_width, 3.3)
    _box(cell, POLY, 0.93, 2.4, 1.42, 3.3)
    _box(cell, CONTACT, 1.04, 2.7, 1.26, 2.92)
    metal_layers = [METALS[1], METALS[2], METALS[3], METALS[4], TOP_METAL]
    for lower_level in range(1, level):
        _box(cell, metal_layers[lower_level - 1], 0.9, 2.4, 1.5, 4.5)
        _box(cell, VIAS[lower_level], 1.04, 3.5, 1.3, 3.76)
    _box(cell, metal_layers[level - 1], 0.9, 2.4, 1.5, end)
    _box(cell, COMP, 10, 0, 12, 2)
    _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def _box(
    cell: gdstk.Cell,
    layer: int,
    x0: float,
    y0: float,
    x1: float,
    y1: float,
    datatype: int = 0,
) -> None:
    cell.add(gdstk.rectangle((x0, y0), (x1, y1), layer=layer, datatype=datatype))


def _plate(cell: gdstk.Cell, x0: float, y0: float, x1: float, y1: float) -> None:
    """A MIM top plate with MIM_L_MK along its bottom edge, as the PDK's
    generator draws it, so that MIMTM.12 holds."""
    _box(cell, FUSETOP, x0, y0, x1, y1)
    _box(cell, MIM_L_MK[0], x0, y0, x1, y0 + 0.1, MIM_L_MK[1])


def _ncomp_context(cell: gdstk.Cell, rect: tuple[float, float, float, float]) -> None:
    """Cover COMP with Nplus and place a nearby substrate tap."""
    x0, y0, x1, y1 = rect
    _box(cell, NPLUS, x0 - 0.25, y0 - 0.25, x1 + 0.25, y1 + 0.25)
    tap = x1 + 5
    _box(cell, COMP, tap, 0, tap + 2, 2)
    _box(cell, PPLUS, tap - 0.25, -0.25, tap + 2.25, 2.25)


def metal(path: Path, kind: str, bad: bool) -> None:
    """Put one metal level per 100 um interval for unambiguous markers."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    for level, layer in METALS.items():
        x = level * 100.0
        width = 0.23 if level == 1 else 0.28
        if kind == "width":
            _box(cell, layer, x, 0, x + 1, width - (0.005 if bad else 0))
        elif kind == "space":
            gap = width - (0.005 if bad else 0)
            _box(cell, layer, x, 0, x + 1, 1)
            _box(cell, layer, x + 1 + gap, 0, x + 2 + gap, 1)
        elif kind == "corner_space":
            gap = (0.160 if bad else 0.165) if level == 1 else (0.195 if bad else 0.200)
            _box(cell, layer, x, 0, x + 1, 1)
            _box(cell, layer, x + 1 + gap, 1 + gap, x + 2 + gap, 2 + gap)
        elif kind == "notch_space":
            gap = width - (0.005 if bad else 0)
            _box(cell, layer, x, 0, x + 3, 0.4)
            _box(cell, layer, x, 0.4, x + 0.4, 2)
            _box(cell, layer, x + 0.4 + gap, 0.4, x + 0.8 + gap, 2)
        elif kind == "wide_space":
            gap = 0.30 - (0.005 if bad else 0)
            _box(cell, layer, x, 0, x + 12, 12)
            _box(cell, layer, x + 12 + gap, 5, x + 13 + gap, 6)
        elif kind == "area":
            _box(cell, layer, x, 0, x + 0.38, 0.38 - (0.005 if bad else 0))
        else:
            raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def contact(path: Path, kind: str, bad: bool) -> None:
    """Draw a legal surround so the selected contact check stands alone."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind != "poly_overlap":
        # Ordinary NCOMP requires a nearby substrate tap (DF.14).
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    if kind in ("size", "space", "corner_space", "array"):
        _box(cell, COMP, 0, 0, 5, 5)
        _box(cell, NPLUS, -0.25, -0.25, 5.25, 5.25)
        _box(cell, METALS[1], 0, 0, 5, 5)
        if kind == "size":
            side = 0.215 if bad else 0.22
            _box(cell, CONTACT, 1, 1, 1 + side, 1 + side)
        elif kind == "space":
            gap = 0.245 if bad else 0.25
            _box(cell, CONTACT, 1, 1, 1.22, 1.22)
            _box(cell, CONTACT, 1.22 + gap, 1, 1.44 + gap, 1.22)
        elif kind == "corner_space":
            gap = 0.175 if bad else 0.18
            _box(cell, CONTACT, 1, 1, 1.22, 1.22)
            _box(cell, CONTACT, 1.22 + gap, 1.22 + gap, 1.44 + gap, 1.44 + gap)
        else:
            gap = 0.275 if bad else 0.28
            for i in range(4):
                for j in range(4):
                    x, y = 1 + i * (0.22 + gap), 1 + j * (0.22 + gap)
                    _box(cell, CONTACT, x, y, x + 0.22, y + 0.22)
    elif kind in ("metal_eol", "metal_adjacent"):
        gap = 0.055 if bad else 0.06
        _box(cell, COMP, 0, 0, 3, 3)
        _box(cell, NPLUS, -0.25, -0.25, 3.25, 3.25)
        bottom_y, top_y = (0.95, 1.285) if kind == "metal_eol" else (0.965, 1.365)
        _box(cell, METALS[1], 0.5, bottom_y, 1.22 + gap, top_y)
        _box(cell, CONTACT, 1, 1, 1.22, 1.22)
    elif kind in ("comp_overlap", "poly_overlap"):
        layer = COMP if kind == "comp_overlap" else POLY
        overlap = 0.065 if bad else 0.07
        _box(cell, layer, 1 - overlap, 0, 3, 3)
        if layer == COMP:
            _box(cell, NPLUS, 0.7 - overlap, -0.25, 3.25, 3.25)
        _box(cell, METALS[1], 0, 0, 3, 3)
        _box(cell, CONTACT, 1, 1, 1.22, 1.22)
    elif kind == "metal_overlap":
        _box(cell, COMP, 0, 0, 3, 3)
        _box(cell, NPLUS, -0.25, -0.25, 3.25, 3.25)
        _box(cell, METALS[1], 1 - (0 if bad else 0.005), 0, 1.4, 3)
        _box(cell, CONTACT, 1, 1, 1.22, 1.22)
    else:
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def poly_contact_to_comp(path: Path, bad: bool) -> None:
    """Contact a gate's field-poly end just above its active body."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    gap = 0.165 if bad else 0.17
    _box(cell, COMP, 0, 0, 3, 2)
    _box(cell, NPLUS, -0.3, -0.3, 3.3, 2.3)
    _box(cell, POLY, 0.9, -0.3, 1.5, 2.6)
    _box(cell, POLY, 1, 2.5, 1.4, 3)
    y = 2 + gap
    _box(cell, CONTACT, 1.09, y, 1.31, y + 0.22)
    _box(cell, METALS[1], 0.9, y - 0.1, 1.5, y + 0.32)
    _box(cell, COMP, 10, 0, 12, 2)
    _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def top_metal(path: Path, kind: str, bad: bool) -> None:
    """Use the D variant's 11K top metal and keep other rules satisfied."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "width":
        _box(cell, TOP_METAL, 0, 0, 2, 0.435 if bad else 0.44)
    elif kind == "space":
        gap = 0.455 if bad else 0.46
        _box(cell, TOP_METAL, 0, 0, 1, 1)
        _box(cell, TOP_METAL, 1 + gap, 0, 2 + gap, 1)
    elif kind == "wide_space":
        gap = 0.595 if bad else 0.60
        _box(cell, TOP_METAL, 0, 0, 12, 12)
        _box(cell, TOP_METAL, 12 + gap, 5, 13 + gap, 6)
    elif kind == "area":
        _box(cell, TOP_METAL, 0, 0, 0.75, 0.745 if bad else 0.75)
    else:
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def via(path: Path, kind: str, bad: bool) -> None:
    """Give each via level broad lower/upper metal pads and a distant place."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    metals = [METALS[1], METALS[2], METALS[3], METALS[4], TOP_METAL]
    for level, layer in VIAS.items():
        x = level * 100.0
        if kind == "upper_eol":
            if level == 4:
                continue  # MetalTop must be at least 440 nm wide in variant D.
            gap = 0.055 if bad else 0.06
            upper_y = 1.295 if bad else 1.3
            _box(cell, metals[level - 1], x, 0, x + 5, 5)
            _box(cell, metals[level], x + 0.5, 0.96, x + 1.26 + gap, upper_y)
            _box(cell, layer, x + 1, 1, x + 1.26, 1.26)
            continue
        if kind == "upper_adjacent":
            gap = 0.055 if bad else 0.06
            upper_y = 1.405 if level == 4 else 1.365
            _box(cell, metals[level - 1], x, 0, x + 5, 5)
            left_x = x - 0.5 if level == 4 else x + 0.5
            _box(cell, metals[level], left_x, 0.965, x + 1.26 + gap, upper_y)
            _box(cell, layer, x + 1, 1, x + 1.26, 1.26)
            continue
        if kind == "lower_eol":
            gap = 0.055 if bad else 0.06
            upper_y = 1.295 if bad else 1.3
            _box(cell, metals[level - 1], x + 0.5, 0.96, x + 1.26 + gap, upper_y)
            _box(cell, metals[level], x, 0, x + 5, 5)
            _box(cell, layer, x + 1, 1, x + 1.26, 1.26)
            continue
        if kind == "lower_adjacent":
            gap = 0.055 if bad else 0.06
            _box(
                cell,
                metals[level - 1],
                x + 0.5,
                0.965,
                x + 1.26 + gap,
                1.365,
            )
            _box(cell, metals[level], x, 0, x + 5, 5)
            _box(cell, layer, x + 1, 1, x + 1.26, 1.26)
            continue
        lower_x0 = x
        upper_x0 = x
        if kind == "lower_overlap":
            if level == 1:
                lower_x0 = x + 1 + (0.005 if bad else 0)
            else:
                lower_x0 = x + 1 - (0.005 if bad else 0.01)
        if kind == "upper_overlap":
            upper_x0 = x + 1 - (0.005 if bad else 0.01)
        _box(cell, metals[level - 1], lower_x0, 0, x + 5, 5)
        _box(cell, metals[level], upper_x0, 0, x + 5, 5)
        if kind == "size":
            _box(cell, layer, x + 1, 1, x + 1 + (0.255 if bad else 0.26), 1.26)
        elif kind == "space":
            gap = 0.255 if bad else 0.26
            _box(cell, layer, x + 1, 1, x + 1.26, 1.26)
            _box(cell, layer, x + 1.26 + gap, 1, x + 1.52 + gap, 1.26)
        elif kind == "corner_space":
            gap = 0.18 if bad else 0.185
            _box(cell, layer, x + 1, 1, x + 1.26, 1.26)
            _box(
                cell,
                layer,
                x + 1.26 + gap,
                1.26 + gap,
                x + 1.52 + gap,
                1.52 + gap,
            )
        elif kind == "array":
            gap = 0.355 if bad else 0.36
            for i in range(4):
                for j in range(4):
                    px, py = x + 1 + i * (0.26 + gap), 1 + j * (0.26 + gap)
                    _box(cell, layer, px, py, px + 0.26, py + 0.26)
        elif kind in ("lower_overlap", "upper_overlap"):
            _box(cell, layer, x + 1, 1, x + 1.26, 1.26)
        else:
            raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def dummy(path: Path, kind: str, relation: str) -> None:
    """Containment probes and separated controls for four dummy checks."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "ndmy":
        _box(cell, DUMMY_COMP[0], 0, 0, 1, 1, DUMMY_COMP[1])
        marker = (111, 5)
        gap = 3.5
    elif kind == "ind":
        _box(cell, DUMMY_COMP[0], 0, 0, 1, 1, DUMMY_COMP[1])
        _box(cell, DUMMY_POLY[0], 0, 0, 1, 1, DUMMY_POLY[1])
        marker = (151, 5)
        gap = 3.0
    elif kind in ("metal", "pmndmy"):
        _box(cell, DUMMY_M1[0], 0, 0, 1, 1, DUMMY_M1[1])
        marker = (METALS[1], 0) if kind == "metal" else (152, 5)
        gap = 2.0 if kind == "metal" else 6.0
    else:
        raise ValueError(kind)
    if relation == "inside":
        _box(cell, marker[0], -1, -1, 2, 2, marker[1])
    elif relation in ("breaking", "meeting"):
        left = 1 + gap - (0.005 if relation == "breaking" else 0)
        _box(cell, marker[0], left, 0, left + 1, 1, marker[1])
    else:
        raise ValueError(relation)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def dummy_exclude(
    path: Path,
    kind: str,
    bad: bool,
    area_width: float | None = None,
    area_height: float | None = None,
    corner_gap: float = 0,
) -> None:
    """Isolate the NDMY width, area and mutual-spacing checks."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "width":
        _box(cell, 111, 0, 0, 1, 0.795 if bad else 0.8, 5)
    elif kind == "space":
        gap = 19.995 if bad else 20
        _box(cell, 111, 0, 0, 1, 1, 5)
        _box(cell, 111, 1 + gap, 0, 2 + gap, 1, 5)
    elif kind == "notch":
        # Three rectangles merge into one U, its mouth a notch.
        gap = 19.995 if bad else 20
        _box(cell, 111, 0, 0, 2 + gap, 1, 5)
        _box(cell, 111, 0, 1, 1, 5, 5)
        _box(cell, 111, 1 + gap, 1, 2 + gap, 5, 5)
    elif kind == "notch_outline":
        # One boundary draws the U, turned to open along x.
        gap = 19.995 if bad else 20
        outline = [(0, 0), (5, 0), (5, 2 + gap), (0, 2 + gap)]
        outline += [(0, 1 + gap), (4, 1 + gap), (4, 1), (0, 1)]
        cell.add(gdstk.Polygon(outline, layer=111, datatype=5))
    elif kind == "area":
        _box(
            cell,
            111,
            0,
            0,
            area_width if area_width is not None else 100,
            area_height if area_height is not None else (150.005 if bad else 150),
            5,
        )
    elif kind == "area_corner":
        width = area_width if area_width is not None else 100
        height = area_height if area_height is not None else (75.005 if bad else 75)
        _box(cell, 111, 0, 0, width, 75, 5)
        _box(cell, 111, width + corner_gap, 75, 2 * width + corner_gap, 75 + height, 5)
    else:
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def mim(path: Path, kind: str, bad: bool) -> None:
    """Use the configured MIM option B with Metal4 under FuseTop."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "space":
        gap = 0.595 if bad else 0.6
        _plate(cell, 0, 0, 5, 5)
        _plate(cell, 5 + gap, 0, 10 + gap, 5)
        _box(cell, CAP_MK[0], -0.5, -0.5, 10.5 + gap, 5.5, CAP_MK[1])
        _box(cell, METALS[4], -1, -1, 11 + gap, 6)
    elif kind == "via_space":
        gap = 0.495 if bad else 0.5
        _plate(cell, 0, 0, 5, 5)
        _box(cell, CAP_MK[0], -0.5, -0.5, 5.5, 5.5, CAP_MK[1])
        _box(cell, METALS[4], -1, -1, 6, 6)
        _box(cell, TOP_METAL, -1, -1, 6, 6)
        _box(cell, VIAS[4], 1, 1, 1.26, 1.26)
        _box(cell, VIAS[4], 1.26 + gap, 1, 1.52 + gap, 1.26)
    elif kind == "top_to_bottom_via":
        gap = 0.395 if bad else 0.4
        _plate(cell, 0, 0, 5, 5)
        _box(cell, CAP_MK[0], -0.5, -0.5, 5.5, 5.5, CAP_MK[1])
        _box(cell, METALS[4], -1, -1, 7, 6)
        _box(cell, TOP_METAL, 5, 1, 7, 3)
        _box(cell, VIAS[4], 5 + gap, 1.5, 5.26 + gap, 1.76)
    elif kind == "bottom_overlap":
        overlap = 0.595 if bad else 0.6
        _plate(cell, 0, 0, 5, 5)
        _box(cell, CAP_MK[0], -0.5, -0.5, 5.5, 5.5, CAP_MK[1])
        _box(cell, METALS[4], -overlap, -1, 6, 6)
    elif kind == "top_via_overlap":
        overlap = 0.395 if bad else 0.4
        _plate(cell, 0, 0, 5, 5)
        _box(cell, CAP_MK[0], -0.5, -0.5, 5.5, 5.5, CAP_MK[1])
        _box(cell, METALS[4], -1, -1, 6, 6)
        _box(cell, TOP_METAL, -1, -1, 6, 6)
        _box(cell, VIAS[4], overlap, 1, overlap + 0.26, 1.26)
    elif kind == "bottom_via_overlap":
        overlap = 0.395 if bad else 0.4
        _plate(cell, 0, 0, 5, 5)
        _box(cell, CAP_MK[0], -0.5, -0.5, 5.5, 5.5, CAP_MK[1])
        _box(cell, METALS[4], -1, -1, 5.66 + overlap, 6)
        _box(cell, TOP_METAL, 5, 1, 7, 3)
        _box(cell, VIAS[4], 5.4, 1.5, 5.66, 1.76)
    elif kind == "bottom_to_routing":
        gap = 1.195 if bad else 1.2
        _plate(cell, 0, 0, 5, 5)
        _box(cell, CAP_MK[0], -0.5, -0.5, 5.5, 5.5, CAP_MK[1])
        _box(cell, METALS[4], -1, -1, 6, 6)
        _box(cell, METALS[4], 6 + gap, 1, 7 + gap, 2)
    elif kind == "lower_via_under_top":
        _plate(cell, 0, 0, 5, 5)
        _box(cell, CAP_MK[0], -0.5, -0.5, 5.5, 5.5, CAP_MK[1])
        _box(cell, METALS[4], -1, -1, 6, 6)
        if bad:
            _box(cell, METALS[3], 1, 1, 3, 3)
            _box(cell, VIAS[3], 1.5, 1.5, 1.76, 1.76)
    elif kind == "shared_bottom_area":
        height = 50.005 if bad else 50
        for x in (0, 101):
            _plate(cell, x, 0, x + 100, height)
        _box(cell, CAP_MK[0], -0.5, -0.5, 201.5, height + 0.5, CAP_MK[1])
        _box(cell, METALS[4], -1, -1, 202, height + 1)
        _box(cell, 111, -2, -2, 203, height + 2, 5)
    else:
        side = 5
        if kind == "min_area":
            side = 4.995 if bad else 5
        elif kind == "max_area":
            side = 100.005 if bad else 100
        elif kind != "mark":
            raise ValueError(kind)
        _plate(cell, 0, 0, side, 5 if kind != "max_area" else 100)
        _box(cell, METALS[4], -1, -1, side + 1, 6 if kind != "max_area" else 101)
        margin = 0.005 if kind == "mark" and bad else -0.5
        _box(
            cell,
            CAP_MK[0],
            margin,
            -0.5,
            side + 0.5,
            5.5 if kind != "max_area" else 100.5,
            CAP_MK[1],
        )
        if kind == "max_area":
            # Large empty layouts also activate the chip-interior dummy check.
            _box(cell, 111, -2, -2, side + 2, 102, 5)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def low_resistor(path: Path, kind: str, bad: bool) -> None:
    """Nplus Poly2 resistor with matched SAB and RES_MK body extents."""
    poly_resistor(path, kind, bad, NPLUS)


def plus_resistor(path: Path, kind: str, bad: bool) -> None:
    """Pplus Poly2 resistor with matched SAB and RES_MK body extents."""
    poly_resistor(path, kind, bad, PPLUS)


def poly_resistor(path: Path, kind: str, bad: bool, implant: int) -> None:
    """Construct either low or Pplus resistor with legal shared context."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    width = (0.795 if bad else 0.8) if kind == "width" else 1.0
    left_implant = (0.295 if bad else 0.3) if kind == "implant_overlap" else 0.3
    left_sab = (0.275 if bad else 0.28) if kind == "sab_overlap" else 0.28
    # SAB flush with the Poly2's long edges, one or both (SB.9's zero case).
    if kind in ("sab_flush", "sab_flush_both"):
        left_sab = 0
    right_sab = 0 if kind == "sab_flush_both" else 0.28
    right = width
    _box(cell, POLY, 0, 0, width, 5)
    if kind == "space":
        gap = 0.395 if bad else 0.4
        _box(cell, POLY, width + gap, 0, 2 * width + gap, 5)
        right = 2 * width + gap
    _box(cell, implant, -left_implant, -0.3, right + 0.3, 5.3)
    _box(cell, SAB, -left_sab, 1, right + right_sab, 4)
    mark_start = 1.005 if kind == "mark_alignment" and bad else 1
    _box(cell, 110, -left_sab, mark_start, right + right_sab, 4, 5)
    if kind == "to_comp":
        gap = 0.595 if bad else 0.6
        x = right + gap
        _box(cell, COMP, x, 1, x + 1, 3)
        comp_implant = PPLUS if implant == NPLUS else NPLUS
        _box(cell, comp_implant, x - 0.2, 0.8, x + 1.2, 3.2)
        if comp_implant == NPLUS:
            _box(cell, COMP, x + 5, 1, x + 6, 3)
            _box(cell, PPLUS, x + 4.8, 0.8, x + 6.2, 3.2)
    elif kind == "to_poly":
        gap = 0.595 if bad else 0.6
        x = right + gap
        _box(cell, POLY, x, 0, x + 1, 5)
    elif kind == "contact_space":
        gap = 0.215 if bad else 0.22
        y = 4 + gap
        _box(cell, CONTACT, 0.3, y, 0.52, y + 0.22)
        _box(cell, METALS[1], 0.1, y - 0.2, 0.9, y + 0.42)
    elif kind not in (
        "width",
        "space",
        "implant_overlap",
        "sab_overlap",
        "sab_flush",
        "sab_flush_both",
        "mark_alignment",
    ):
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def large_res_mark(path: Path, width: float, height: float, gap: float) -> None:
    """Place a variable-area RES_MK beside a small mark at the given gap."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    _box(cell, 110, 0, 0, width, height, 5)
    _box(cell, 110, width + gap, 0, width + gap + 1, 1, 5)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def high_resistor(path: Path, kind: str, bad: bool) -> None:
    """Pplus head contacts and a RESISTOR-covered unsalicided body."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    width = (0.995 if bad else 1) if kind == "width" else 1.2
    sab_margin = (0.275 if bad else 0.28) if kind == "sab_overlap" else 0.28
    if kind in ("sab_flush", "sab_flush_both"):
        sab_margin = 0
    right_sab = 0 if kind == "sab_flush_both" else 0.28
    mark_start = 1.105 if kind == "mark_alignment" and bad else 1.1
    upper_implant_start = 3.895 if kind == "pplus_sab_overlap" and bad else 3.9
    mark_end = upper_implant_start
    resistor_margin = (0.395 if bad else 0.4) if kind == "resistor_overlap" else 0.4
    _box(cell, POLY, 0, 0, width, 5)
    _box(cell, PPLUS, -0.3, -0.3, width + 0.3, 1.1)
    upper_top = (
        4.52 + (0.195 if bad else 0.2) if kind == "pplus_contact_overlap" else 5.3
    )
    _box(cell, PPLUS, -0.3, upper_implant_start, width + 0.3, upper_top)
    _box(cell, SAB, -sab_margin, 1, width + right_sab, 4)
    _box(cell, 110, -sab_margin, mark_start, width + right_sab, mark_end, 5)
    _box(cell, 62, -resistor_margin, -0.4, width + 0.4, 5.4)
    if kind == "to_poly":
        gap = 0.295 if bad else 0.3
        x = width + 0.4 + gap
        _box(cell, POLY, x, 0, x + 1, 5)
    elif kind == "to_comp":
        gap = 0.295 if bad else 0.3
        x = width + 0.4 + gap
        _box(cell, COMP, x, 1, x + 1, 3)
        _box(cell, NPLUS, x - 0.2, 0.8, x + 1.2, 3.2)
        _box(cell, COMP, x + 5, 1, x + 6, 3)
        _box(cell, PPLUS, x + 4.8, 0.8, x + 6.2, 3.2)
    elif kind in ("pplus_contact_overlap", "contact_space"):
        gap = (0.215 if bad else 0.22) if kind == "contact_space" else 0.3
        y = 4 + gap
        _box(cell, CONTACT, 0.4, y, 0.62, y + 0.22)
        _box(cell, METALS[1], 0.2, y - 0.2, 0.82, y + 0.42)
    elif kind not in (
        "width",
        "resistor_overlap",
        "sab_overlap",
        "sab_flush",
        "sab_flush_both",
        "pplus_sab_overlap",
        "mark_alignment",
    ):
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def high_resistor_pair(path: Path, kind: str, bad: bool) -> None:
    """Separate resistor markers or separate Poly2 inside one marker."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    gap = 0.395 if bad else 0.4
    if kind == "marker_space":
        starts = (0, 2 + gap)
        for x in starts:
            _box(cell, POLY, x, 0, x + 1.2, 5)
            _box(cell, PPLUS, x - 0.3, -0.3, x + 1.5, 1.1)
            _box(cell, PPLUS, x - 0.3, 3.9, x + 1.5, 5.3)
            _box(cell, SAB, x - 0.28, 1, x + 1.48, 4)
            _box(cell, 110, x - 0.28, 1.1, x + 1.48, 3.9, 5)
            _box(cell, 62, x - 0.4, -0.4, x + 1.6, 5.4)
    elif kind == "poly_space":
        right = 2.4 + gap
        for x in (0, 1.2 + gap):
            _box(cell, POLY, x, 0, x + 1.2, 5)
        _box(cell, PPLUS, -0.3, -0.3, right + 0.3, 1.1)
        _box(cell, PPLUS, -0.3, 3.9, right + 0.3, 5.3)
        _box(cell, SAB, -0.28, 1, right + 0.28, 4)
        _box(cell, 110, -0.28, 1.1, right + 0.28, 3.9, 5)
        _box(cell, 62, -0.4, -0.4, right + 0.4, 5.4)
    else:
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def transistor(
    path: Path,
    kind: str,
    bad: bool,
    p_channel: bool = False,
    medium_voltage: bool = False,
) -> None:
    """Ordinary N or P gate with legal active, implant and tap context."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if p_channel:
        _box(cell, NWELL, -1, -1, 15, 4)
    comp_left = 0.0
    comp_height = (
        (0.295 if bad else 0.3)
        if kind == "channel_width" and medium_voltage
        else (0.215 if bad else 0.22)
        if kind == "channel_width"
        else 2
    )
    if kind == "comp_gate_extension":
        limit = 0.4 if medium_voltage else 0.24
        comp_left = 1 - limit + (0.005 if bad else 0)
    _box(cell, COMP, comp_left, 0, 3, comp_height)
    implant = PPLUS if p_channel else NPLUS
    overlap = (0.225 if bad else 0.23) if kind == "implant_gate_overlap" else 0.3
    implant_left = (
        comp_left - (0.155 if bad else 0.16)
        if kind == "implant_comp_extension"
        else comp_left - 0.3
    )
    _box(cell, implant, implant_left, -overlap, 3.3, comp_height + 0.3)
    if p_channel:
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, NPLUS, 9.75, -0.25, 12.25, 2.25)
    else:
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    if kind == "gate_length":
        length = (0.695 if bad else 0.7) if medium_voltage else (0.275 if bad else 0.28)
    else:
        length = 0.7 if medium_voltage else 0.3
    end = (0.215 if bad else 0.22) if kind == "poly_endcap" else 0.3
    _box(cell, POLY, 1, -end, 1 + length, comp_height + end)
    if medium_voltage:
        _box(cell, DUALGATE, -1, -1, 4, 3)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def transistor_marker_boundary(
    path: Path,
    kind: str,
    bad: bool,
    *,
    marker: tuple[int, int] | None,
    medium_voltage: bool,
) -> None:
    """Put an ordinary end cap or S/D edge far from a Poly2 marker boundary."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "poly_endcap":
        comp_left = 0.0
        end = 0.215 if bad else 0.22
    elif kind == "comp_gate_extension":
        comp_left = 1 - (0.395 if bad else 0.4)
        end = 0.3
    else:
        raise ValueError(kind)
    _box(cell, COMP, comp_left, 0, 3, 2)
    _box(cell, NPLUS, comp_left - 0.3, -0.3, 3.3, 2.3)
    _box(cell, COMP, 10, 0, 12, 2)
    _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    length = 0.7 if medium_voltage else 0.3
    _box(cell, POLY, 1, -end, 1 + length, 10)
    if marker is not None:
        # Edge contact avoids the separate prohibition of MV interconnect
        # inside YMTP; all other markers cross the remote Poly2 end.
        left = 1 + length if medium_voltage and marker == (86, 17) else 0
        _box(cell, marker[0], left, 8, 5, 12, marker[1])
    if medium_voltage:
        _box(cell, DUALGATE, -1, -1, 4, 13)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def unsalicided_poly_implant(path: Path, implant: int, bad: bool) -> None:
    """Keep SAB legal around Poly2 while varying implant overlap."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    overlap = 0.175 if bad else 0.18
    _box(cell, POLY, 0, 0, 1, 5)
    _box(cell, SAB, -0.28, 1, 1.28, 4)
    _box(cell, implant, -overlap, -0.3, 1.3, 5.3)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def unsalicided_poly_to_implant(path: Path, implant: int, bad: bool) -> None:
    """Put unrelated implant next to a SAB-covered Poly2 body."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    gap = 0.175 if bad else 0.18
    _box(cell, POLY, 0, 0, 1, 5)
    _box(cell, SAB, -0.28, 1, 1.28, 4)
    _box(cell, implant, 1 + gap, 1.5, 2 + gap, 2.5)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def unsalicided_comp_implant(
    path: Path,
    implant: int,
    bad: bool,
    outside: bool = False,
    opposite: bool = False,
) -> None:
    """Enclose or expose one edge of a SAB-covered active body."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    overlap = 0.175 if bad else 0.18
    _box(cell, COMP, 0, 0, 3, 3)
    _box(cell, SAB, -0.3, -0.3, 3.3, 3.3)
    _box(
        cell,
        implant,
        0.3 if opposite else (0.1 if outside else -overlap),
        -0.3,
        3.3,
        3.3,
    )
    if opposite:
        other = PPLUS if implant == NPLUS else NPLUS
        _box(cell, other, -0.3, -0.3, 0.3, 3.3)
    if implant == NPLUS:
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def field_poly_comp(path: Path, bad: bool) -> None:
    """Keep ordinary active and field Poly2 at the PL.5 separation."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    gap = 0.095 if bad else 0.1
    _box(cell, COMP, 0, 0, 2, 2)
    _ncomp_context(cell, (0, 0, 2, 2))
    _box(cell, POLY, 2 + gap, 0, 3 + gap, 2)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def field_poly_marker_boundary(
    path: Path,
    bad: bool,
    *,
    marker: tuple[int, int] | None,
    medium_voltage: bool,
) -> None:
    """Keep the COMP gap outside a marker touching the same Poly2 polygon."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    limit = 0.3 if medium_voltage else 0.1
    gap = limit - 0.005 if bad else limit
    _box(cell, COMP, 0, 0, 2, 2)
    _ncomp_context(cell, (0, 0, 2, 2))
    _box(cell, POLY, 2 + gap, 0, 3 + gap, 10)
    if marker is not None:
        # MV interconnect inside YMTP is separately prohibited. An edge
        # touch reproduces the same whole-polygon loss without that error.
        left = 3 + gap if medium_voltage and marker == (86, 17) else 1
        _box(cell, marker[0], left, 8, 5, 12, marker[1])
    if medium_voltage:
        _box(cell, DUALGATE, -1, -1, 10, 13)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def implant_to_opposite_active(path: Path, pcomp: bool, bad: bool) -> None:
    """Place a free implant edge near opposite-polarity active."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    gap = 0.155 if bad else 0.16
    if pcomp:
        _box(cell, NWELL, -1, -1, 15, 4)
        _box(cell, COMP, 0, 0, 2, 2)
        _box(cell, PPLUS, -0.25, -0.25, 2.25, 2.25)
        _box(cell, NPLUS, 2 + gap, 0, 3 + gap, 2)
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, NPLUS, 9.75, -0.25, 12.25, 2.25)
    else:
        _box(cell, COMP, 0, 0, 2, 2)
        _box(cell, NPLUS, -0.25, -0.25, 2.25, 2.25)
        _box(cell, PPLUS, 2 + gap, 0, 3 + gap, 2)
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def implant_near_well_active(path: Path, kind: str, bad: bool) -> None:
    """Select a split implant-to-active check by its Nwell context."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "nplus_to_outside_pcomp":
        gap = 0.075 if bad else 0.08
        _box(cell, COMP, 0, 0, 2, 2)
        _box(cell, PPLUS, -0.25, -0.25, 2.25, 2.25)
        _box(cell, NPLUS, 2 + gap, 0, 3 + gap, 2)
    elif kind == "pplus_to_nwell_ncomp":
        gap = 0.075 if bad else 0.08
        _box(cell, NWELL, -1, -1, 4, 4)
        _box(cell, COMP, 0, 0, 2, 2)
        _box(cell, NPLUS, -0.25, -0.25, 2.25, 2.25)
        _box(cell, PPLUS, 2 + gap, 0, 3 + gap, 2)
    elif kind == "pplus_to_well_edge_ncomp":
        gap = 0.155 if bad else 0.16
        _box(cell, NWELL, -1, -1, 2.4, 4)
        _box(cell, COMP, 0, 0, 2, 2)
        _box(cell, NPLUS, -0.16, -0.16, 2.16, 2.16)
        _box(cell, PPLUS, 2 + gap, 0, 3 + gap, 2)
    else:
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def implant_comp_extension_well(path: Path, kind: str, bad: bool) -> None:
    """Select the edge of an active implant under the Nwell split rules."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "nplus_near_well_edge":
        margin = 0.155 if bad else 0.16
        _box(cell, NWELL, -0.3, -1, 5, 4)
        implant = NPLUS
    elif kind == "nplus_inside_well":
        margin = 0.015 if bad else 0.02
        _box(cell, NWELL, -1, -1, 5, 4)
        implant = NPLUS
    elif kind == "pplus_far_from_well":
        margin = 0.015 if bad else 0.02
        implant = PPLUS
    else:
        raise ValueError(kind)
    _box(cell, COMP, 0, 0, 2, 2)
    _box(cell, implant, -margin, -0.25, 2.25, 2.25)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def basic_layer(path: Path, kind: str, bad: bool, medium_voltage: bool = False) -> None:
    """Draw single-purpose wells, implants or poly with legal surroundings."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "nwell_width":
        width = 0.855 if bad else 0.86
        _box(cell, NWELL, 1, 1, 1 + width, 4)
        if medium_voltage:
            _box(cell, DUALGATE, 0, 0, 4, 5)
    elif kind == "nwell_different_potential_space":
        gap = (1.695 if bad else 1.7) if medium_voltage else (1.395 if bad else 1.4)
        _box(cell, NWELL, 0, 0, 2, 2)
        _box(cell, NWELL, 2 + gap, 0, 4 + gap, 2)
        if medium_voltage:
            _box(cell, DUALGATE, -1, -1, 5 + gap, 3)
    elif kind == "nwell_same_potential_space":
        gap = (0.735 if bad else 0.74) if medium_voltage else (0.595 if bad else 0.6)
        starts = (0, 2 + gap)
        for x in starts:
            _box(cell, NWELL, x, 0, x + 2, 2)
            _box(cell, COMP, x + 0.3, 0.3, x + 1.3, 1.3)
            _box(cell, NPLUS, x + 0.1, 0.1, x + 1.5, 1.5)
            _box(cell, CONTACT, x + 0.6, 0.6, x + 0.82, 0.82)
        _box(cell, METALS[1], 0.4, 0.4, 3.42 + gap, 1.02)
        if medium_voltage:
            _box(cell, DUALGATE, -1, -1, 5 + gap, 3)
    elif kind == "nwell_resistor_width":
        width = 1.995 if bad else 2
        _box(cell, NWELL, 0, 0, width, 4)
        _box(cell, 110, -0.1, 1, width + 0.1, 3, 5)
        if medium_voltage:
            _box(cell, DUALGATE, -1, -1, width + 1, 5)
    elif kind == "comp_width":
        width = (0.295 if bad else 0.3) if medium_voltage else (0.215 if bad else 0.22)
        _box(cell, COMP, 1, 1, 1 + width, 5)
        _ncomp_context(cell, (1, 1, 1 + width, 5))
        if medium_voltage:
            _box(cell, DUALGATE, 0, 0, 4, 6)
    elif kind == "comp_space":
        gap = (0.355 if bad else 0.36) if medium_voltage else (0.275 if bad else 0.28)
        _box(cell, COMP, 1, 1, 2, 2)
        _box(cell, COMP, 2 + gap, 1, 3 + gap, 2)
        _ncomp_context(cell, (1, 1, 3 + gap, 2))
        if medium_voltage:
            _box(cell, DUALGATE, 0, 0, 5, 4)
    elif kind == "comp_corner_space":
        gap = (0.25 if bad else 0.255) if medium_voltage else (0.195 if bad else 0.2)
        _box(cell, COMP, 1, 1, 2, 2)
        _box(cell, COMP, 2 + gap, 2 + gap, 3 + gap, 3 + gap)
        _ncomp_context(cell, (1, 1, 3 + gap, 3 + gap))
        if medium_voltage:
            _box(cell, DUALGATE, 0, 0, 5, 5)
    elif kind == "comp_max_width":
        width = 100.005 if bad else 100
        _box(cell, COMP, 0, 0, width, width)
        _ncomp_context(cell, (0, 0, width, width))
    elif kind == "comp_area":
        height = 0.445 if bad else 0.45
        _box(cell, COMP, 1, 1, 1.45, 1 + height)
        _ncomp_context(cell, (1, 1, 1.45, 1 + height))
    elif kind == "comp_hole_area":
        height = 0.515 if bad else 0.52
        _box(cell, COMP, 0, 0, 2, 0.5)
        _box(cell, COMP, 0, 0.5, 0.5, 0.5 + height)
        _box(cell, COMP, 1, 0.5, 2, 0.5 + height)
        _box(cell, COMP, 0, 0.5 + height, 2, 2)
        _ncomp_context(cell, (0, 0, 2, 2))
    elif kind == "comp_uncovered":
        _box(cell, COMP, 0, 0, 2, 2)
        if not bad:
            _ncomp_context(cell, (0, 0, 2, 2))
    elif kind == "comp_butt_width":
        height = 0.295 if bad else 0.3
        _box(cell, COMP, 0, 0, 2, height)
        _box(cell, NPLUS, -0.2, -0.2, 1, height + 0.2)
        _box(cell, PPLUS, 1, -0.2, 2.2, height + 0.2)
    elif kind in ("nwell_to_ncomp", "nwell_to_pcomp"):
        gap = (
            (0.425 if bad else 0.43)
            if kind == "nwell_to_ncomp"
            else (0.115 if bad else 0.12)
        )
        _box(cell, NWELL, 0, 0, 5, 5)
        x = 5 + gap
        _box(cell, COMP, x, 1, x + 2, 3)
        if kind == "nwell_to_ncomp":
            _ncomp_context(cell, (x, 1, x + 2, 3))
        else:
            _box(cell, PPLUS, x - 0.25, 0.75, x + 2.25, 3.25)
    elif kind == "substrate_tap_distance":
        limit = 15 if medium_voltage else 20
        gap = limit + (0.005 if bad else 0)
        _box(cell, COMP, 0, 0, 1, 1)
        _box(cell, NPLUS, -0.25, -0.25, 1.25, 1.25)
        x = 1 + gap
        _box(cell, COMP, x, 0, x + 1, 1)
        _box(cell, PPLUS, x - 0.25, -0.25, x + 1.25, 1.25)
        if medium_voltage:
            _box(cell, DUALGATE, -1, -1, x + 2, 2)
    elif kind == "nwell_tap_distance":
        limit = 15 if medium_voltage else 20
        gap = limit + (0.005 if bad else 0)
        x = 1 + gap
        _box(cell, NWELL, -1, -1, x + 2, 2)
        _box(cell, COMP, 0, 0, 1, 1)
        _box(cell, NPLUS, -0.25, -0.25, 1.25, 1.25)
        _box(cell, COMP, x, 0, x + 1, 1)
        _box(cell, PPLUS, x - 0.25, -0.25, x + 1.25, 1.25)
        if medium_voltage:
            _box(cell, DUALGATE, -1.5, -1.5, x + 2.5, 2.5)
    elif kind in ("nwell_pcomp_overlap", "nwell_ncomp_overlap"):
        pcomp = kind == "nwell_pcomp_overlap"
        limit = (
            (0.6 if medium_voltage else 0.43)
            if pcomp
            else (0.16 if medium_voltage else 0.12)
        )
        margin = limit - (0.005 if bad else 0)
        _box(cell, NWELL, -margin, -1, 5, 3)
        _box(cell, COMP, 0, 0, 2, 2)
        _box(cell, PPLUS if pcomp else NPLUS, -0.3, -0.3, 2.3, 2.3)
        if pcomp:
            _box(cell, COMP, 3, 0, 4, 1)
            _box(cell, NPLUS, 2.75, -0.25, 4.25, 1.25)
        if medium_voltage:
            _box(cell, DUALGATE, -1.5, -1.5, 6, 4)
    elif kind == "poly_width":
        width = (0.195 if bad else 0.20) if medium_voltage else (0.175 if bad else 0.18)
        _box(cell, POLY, 1, 1, 1 + width, 5)
        if medium_voltage:
            _box(cell, DUALGATE, 0, 0, 4, 6)
    elif kind == "poly_space":
        gap = 0.235 if bad else 0.24
        _box(cell, POLY, 1, 1, 2, 2)
        _box(cell, POLY, 2 + gap, 1, 3 + gap, 2)
    elif kind == "poly_corner_space":
        gap = 0.165 if bad else 0.17
        _box(cell, POLY, 1, 1, 2, 2)
        _box(cell, POLY, 2 + gap, 2 + gap, 3 + gap, 3 + gap)
    elif kind in ("nplus_width", "pplus_width"):
        layer = NPLUS if kind == "nplus_width" else PPLUS
        _box(cell, layer, 0, 0, 2, 0.395 if bad else 0.4)
    elif kind in ("nplus_space", "pplus_space"):
        layer = NPLUS if kind == "nplus_space" else PPLUS
        gap = 0.395 if bad else 0.4
        _box(cell, layer, 0, 0, 1, 1)
        _box(cell, layer, 1 + gap, 0, 2 + gap, 1)
    elif kind in ("nplus_corner_space", "pplus_corner_space"):
        layer = NPLUS if kind == "nplus_corner_space" else PPLUS
        gap = 0.28 if bad else 0.285
        _box(cell, layer, 0, 0, 1, 1)
        _box(cell, layer, 1 + gap, 1 + gap, 2 + gap, 2 + gap)
    elif kind in ("nplus_area", "pplus_area"):
        layer = NPLUS if kind == "nplus_area" else PPLUS
        _box(cell, layer, 0, 0, 0.5, 0.695 if bad else 0.7)
    elif kind in ("nplus_hole_area", "pplus_hole_area"):
        layer = NPLUS if kind == "nplus_hole_area" else PPLUS
        height = 0.695 if bad else 0.7
        _box(cell, layer, 0, 0, 2, 0.5)
        _box(cell, layer, 0, 0.5, 0.5, 0.5 + height)
        _box(cell, layer, 1, 0.5, 2, 0.5 + height)
        _box(cell, layer, 0, 0.5 + height, 2, 2)
    else:
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def sab(path: Path, kind: str, bad: bool) -> None:
    """Isolate SAB's standalone width, spacing and area checks."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "width":
        _box(cell, SAB, 0, 0, 6, 0.415 if bad else 0.42)
    elif kind == "space":
        gap = 0.415 if bad else 0.42
        _box(cell, SAB, 0, 0, 2, 2)
        _box(cell, SAB, 2 + gap, 0, 4 + gap, 2)
    elif kind == "corner_space":
        gap = 0.295 if bad else 0.3
        _box(cell, SAB, 0, 0, 2, 2)
        _box(cell, SAB, 2 + gap, 2 + gap, 4 + gap, 4 + gap)
    elif kind == "area":
        _box(cell, SAB, 0, 0, 1, 1.995 if bad else 2)
    elif kind == "to_comp":
        gap = 0.215 if bad else 0.22
        _box(cell, SAB, 0, 0, 2, 2)
        _box(cell, COMP, 2 + gap, 0, 3 + gap, 1)
        _ncomp_context(cell, (2 + gap, 0, 3 + gap, 1))
    elif kind == "to_field_poly":
        gap = 0.295 if bad else 0.3
        _box(cell, SAB, 0, 0, 2, 2)
        _box(cell, POLY, 2 + gap, 0, 3 + gap, 1)
    elif kind == "to_contact":
        gap = 0.145 if bad else 0.15
        _box(cell, SAB, 0, 0, 2, 2)
        _box(cell, COMP, -0.5, -0.5, 4, 3)
        _box(cell, NPLUS, -0.75, -0.75, 4.25, 3.25)
        _box(cell, METALS[1], 2 + gap - 0.1, -0.5, 4, 3)
        _box(cell, CONTACT, 2 + gap, 0.5, 2 + gap + 0.22, 0.72)
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    elif kind == "contact_inside":
        _box(cell, SAB, 0, 0, 2, 2)
        _box(cell, COMP, -0.5, -0.5, 4, 3)
        _box(cell, NPLUS, -0.75, -0.75, 4.25, 3.25)
        _box(cell, METALS[1], -0.5, -0.5, 4, 3)
        x = 1 if bad else 2.15
        _box(cell, CONTACT, x, 0.5, x + 0.22, 0.72)
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    elif kind == "poly_extension":
        overlap = 0.215 if bad else 0.22
        _box(cell, POLY, 0, 0, 2, 3)
        _box(cell, SAB, -0.3, overlap, 2.3, 2.7)
    elif kind == "poly_overlap":
        overlap = 0.215 if bad else 0.22
        _box(cell, POLY, 0, 0, 2, 3)
        _box(cell, SAB, -overlap, 1, 2.3, 2)
    elif kind in ("comp_sab_extension", "comp_extension"):
        edge = 0.215 if bad else 0.22
        if kind == "comp_sab_extension":
            _box(cell, COMP, 0, 0, 3, 3)
            _box(cell, SAB, -edge, -0.3, 3.3, 3.3)
        elif kind == "comp_extension":
            _box(cell, COMP, -edge, -0.3, 3.3, 3.3)
            _box(cell, SAB, 0, 0, 3, 3)
        _ncomp_context(cell, (-0.3, -0.3, 3.3, 3.3))
    elif kind == "to_comp_poly":
        gap = 0.275 if bad else 0.28
        _box(cell, SAB, 0, 0, 2, 2)
        _box(cell, COMP, -0.5, -0.5, 4, 3)
        _box(cell, NPLUS, -0.75, -0.75, 4.25, 3.25)
        _box(cell, POLY, 2 + gap, -0.8, 2 + gap + 0.5, 3.3)
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
    else:
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def metal_hierarchy(path: Path, bad: bool) -> None:
    """Space two instances of one cell, rotating one by 180 degrees."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    piece = library.new_cell("metal_piece")
    _box(piece, METALS[1], 0, 0, 1, 1)
    top = library.new_cell("fixture")
    top.add(gdstk.Reference(piece))
    gap = 0.225 if bad else 0.23
    top.add(gdstk.Reference(piece, origin=(2 + gap, 1), rotation=math.pi))
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def forbidden_contact(
    path: Path, kind: str, bad: bool, comp_enclosure: float = 0.8
) -> None:
    """Keep contact size and M1 enclosure legal around the forbidden place."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    _box(cell, METALS[1], 0, 0, 4, 3)
    if kind in ("gate", "gate_space"):
        _box(cell, COMP, 0, 0, 3, 2)
        _box(cell, NPLUS, -0.25, -0.25, 3.25, 2.25)
        _box(cell, POLY, 1, -0.5, 1.5, 2.5)
        _box(cell, COMP, 10, 0, 12, 2)
        _box(cell, PPLUS, 9.75, -0.25, 12.25, 2.25)
        if kind == "gate_space":
            x = 1.5 + (0.145 if bad else 0.15)
        else:
            x = 1.15 if bad else 2
    elif kind == "field":
        if not bad:
            _box(cell, POLY, 0, 0, 3, 3)
        x = 1
    elif kind == "butted_edge":
        _box(cell, COMP, 0, 0, 3, 2)
        _box(cell, NPLUS, -0.25, -0.25, 1.5, 2.25)
        _box(cell, PPLUS, 1.5, -0.25, 3.25, 2.25)
        x = 1.39 if bad else 0.5
    elif kind == "nplus_overlap":
        _box(cell, COMP, 0, 0, 3, 2)
        _box(cell, NPLUS, -0.25, -0.25, 1.5, 2.25)
        _box(cell, PPLUS, 1.5, -0.25, 3.25, 2.25)
        x = 1.5 - 0.22 - (0.095 if bad else 0.1)
    elif kind == "pplus_overlap":
        _box(cell, COMP, 0, 0, 3, 2)
        _box(cell, NPLUS, -0.25, -0.25, 1.5, 2.25)
        _box(cell, PPLUS, 1.5, -0.25, 3.25, 2.25)
        x = 1.5 + (0.095 if bad else 0.1)
    else:
        raise ValueError(kind)
    _box(cell, CONTACT, x, comp_enclosure, x + 0.22, comp_enclosure + 0.22)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def dualgate(path: Path, kind: str, bad: bool) -> None:
    """Isolate Dualgate spacing, enclosure, crossing and shared-well rules."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    if kind == "comp_space":
        gap = 0.235 if bad else 0.24
        _box(cell, DUALGATE, 0, 0, 2, 2)
        _box(cell, COMP, 2 + gap, 0, 4 + gap, 2)
        _ncomp_context(cell, (2 + gap, 0, 4 + gap, 2))
    elif kind == "comp_enclosure":
        enclosure = 0.235 if bad else 0.24
        _box(cell, COMP, 0, 0, 2, 2)
        _ncomp_context(cell, (0, 0, 2, 2))
        _box(cell, DUALGATE, -enclosure, -0.5, 2.5, 2.5)
    elif kind == "comp_crossing":
        _box(cell, COMP, 0, 0, 2, 2)
        _ncomp_context(cell, (0, 0, 2, 2))
        left = 1.0 if bad else -0.24
        _box(cell, DUALGATE, left, -0.5, 3, 2.5)
    elif kind == "substrate_tap_crossing":
        _box(cell, COMP, 0, 0, 2, 2)
        _box(cell, PPLUS, -0.25, -0.25, 2.25, 2.25)
        left = 1.0 if bad else -0.1
        _box(cell, DUALGATE, left, -0.5, 3, 2.5)
    elif kind == "poly_enclosure":
        enclosure = 0.395 if bad else 0.4
        _box(cell, POLY, 0, 0, 2, 2)
        _box(cell, DUALGATE, -enclosure, -0.5, 2.5, 2.5)
    elif kind == "shared_nwell":
        if bad:
            _box(cell, NWELL, -1, -1, 15, 4)
        else:
            _box(cell, NWELL, -1, -1, 6, 4)
            _box(cell, NWELL, 8, -1, 15, 4)
        # 6 V PMOS gate and its Nwell tap under Dualgate.
        _box(cell, COMP, 0, 0, 3, 2)
        _box(cell, PPLUS, -0.3, -0.3, 3.3, 2.3)
        _box(cell, POLY, 1, -0.3, 1.7, 2.3)
        _box(cell, COMP, 4, 0, 5, 1)
        _box(cell, NPLUS, 3.75, -0.25, 5.25, 1.25)
        _box(cell, DUALGATE, -0.5, -0.8, 5.5, 2.8)
        # 3.3 V PMOS gate and its Nwell tap outside Dualgate.
        _box(cell, COMP, 9, 0, 12, 2)
        _box(cell, PPLUS, 8.7, -0.3, 12.3, 2.3)
        _box(cell, POLY, 10, -0.3, 10.4, 2.3)
        _box(cell, COMP, 13, 0, 14, 1)
        _box(cell, NPLUS, 12.75, -0.25, 14.25, 1.25)
    else:
        raise ValueError(kind)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def dualgate_poly_bridge(path: Path, relation: str) -> None:
    """Place field Poly2 across, 5 nm into, touching, outside or split around Dualgate."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    _box(cell, DUALGATE, 0, 0, 3, 3)
    if relation == "crossing":
        _box(cell, POLY, 1, 1, 5, 2)
    elif relation == "overlap_5nm":
        _box(cell, POLY, 2.995, 1, 5, 2)
    elif relation == "touching":
        _box(cell, POLY, 3, 1, 5, 2)
    elif relation == "outside":
        _box(cell, POLY, 3.005, 1, 5.005, 2)
    elif relation == "split":
        _box(cell, POLY, 0.4, 1, 2.6, 2)
        _box(cell, POLY, 3.5, 1, 5.5, 2)
    else:
        raise ValueError(relation)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def field_poly_comp_dualgate(path: Path, *, poly_in_dualgate: bool, gap: float) -> None:
    """Put field Poly2 and COMP on opposite sides of a Dualgate boundary."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    _box(cell, COMP, 0, 0, 2, 2)
    _box(cell, NPLUS, -0.25, -0.25, 2.25, 2.25)
    _box(cell, COMP, -8, 0, -6, 2)
    _box(cell, PPLUS, -8.25, -0.25, -5.75, 2.25)
    _box(cell, POLY, 2 + gap, 0, 3 + gap, 2)
    if poly_in_dualgate:
        # Hold COMP at DV.3's exact 240 nm space from Dualgate.
        _box(cell, DUALGATE, 2.24, -1, 5 + gap, 3)
    else:
        # Keep Dualgate clear of field Poly2 outside it; meet DV.6 when room allows.
        right = 2.24 if gap >= 0.245 else 2.05
        _box(cell, DUALGATE, -1, -1, right, 3)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def nwell_mixed_dualgate(
    path: Path, *, same_net: bool, gap: float, band_extension: float
) -> None:
    """Space one Dualgate Nwell beside an Nwell outside Dualgate."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    for x in (0.0, 2 + gap):
        _box(cell, NWELL, x, 0, x + 2, 2)
        if same_net:
            _box(cell, COMP, x + 0.3, 0.3, x + 1.3, 1.3)
            _box(cell, NPLUS, x + 0.1, 0.1, x + 1.5, 1.5)
            _box(cell, CONTACT, x + 0.6, 0.6, x + 0.82, 0.82)
    if same_net:
        _box(cell, METALS[1], 0.4, 0.4, 3.42 + gap, 1.02)
    _box(cell, DUALGATE, -1, -1, 2 + band_extension, 3)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def nwell_comp_dualgate(
    path: Path, *, pcomp: bool, dualgate_on: str, gap: float
) -> None:
    """Space an Nwell and outside NCOMP/PCOMP across or within Dualgate columns."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    cell = library.new_cell("fixture")
    _box(cell, NWELL, 0, 0, 5, 5)
    x = 5 + gap
    _box(cell, COMP, x, 1, x + 2, 3)
    if pcomp:
        _box(cell, PPLUS, x - 0.25, 0.75, x + 2.25, 3.25)
    else:
        _ncomp_context(cell, (x, 1, x + 2, 3))
    if dualgate_on == "both":
        _box(cell, DUALGATE, -1, -1, x + 3, 6)
    elif dualgate_on == "nwell":
        # Keep Dualgate clear of outside COMP by DV.3 while overlapping Nwell.
        right = 4.5 if pcomp else 5.0
        _box(cell, DUALGATE, -1, -1, right, 6)
    elif dualgate_on == "nwell_flush":
        _box(cell, DUALGATE, -1, -1, 5.0, 6)
    elif dualgate_on == "comp":
        left = x if pcomp else x - 0.24
        _box(cell, DUALGATE, left, 0, x + 3, 4)
    else:
        raise ValueError(dualgate_on)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))
