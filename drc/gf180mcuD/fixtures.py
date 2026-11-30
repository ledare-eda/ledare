# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Small GF180MCU GDS cells drawn independently of any device library."""

from __future__ import annotations

import datetime
import math
from pathlib import Path

import gdstk

LAYERS: dict[str, tuple[int, int]] = {
    "nwell": (21, 0),
    "comp": (22, 0),
    "poly": (30, 0),
    "pplus": (31, 0),
    "nplus": (32, 0),
    "contact": (33, 0),
    "dualgate": (55, 0),
    "v5_xtor": (112, 1),
    "drc_bjt": (127, 5),
    "m1": (34, 0),
    "via1": (35, 0),
    "m2": (36, 0),
    "m3": (42, 0),
    "via2": (38, 0),
    "via3": (40, 0),
    "via4": (41, 0),
    "m4": (46, 0),
    "sab": (49, 0),
    "resistor": (62, 0),
    "fusetop": (75, 0),
    "m5": (81, 0),
    "fusewindow_d": (96, 1),
    "ubm_peri": (183, 0),
    "ubm_array": (184, 0),
    "ubm_plate": (185, 0),
    "res_mk": (110, 5),
    "ndmy": (111, 5),
    "cap_mk": (117, 5),
    "mim_l_mk": (117, 10),
    "plfuse": (125, 5),
    "dummy_comp": (22, 4),
    "m1_dummy": (34, 4),
    "m2_dummy": (36, 4),
    "m1_slot": (34, 3),
    "m2_slot": (36, 3),
    "m3_slot": (42, 3),
    "m4_slot": (46, 3),
    "m5_slot": (81, 3),
    "gmcell": (108, 5),
    "otp_mk": (173, 5),
    "mtpmark": (122, 5),
    "neo_ee_mk": (88, 17),
    "efuse_mk": (80, 5),
    "ymtp_mk": (86, 17),
    "mcell_feol_mk": (11, 17),
    "pad": (37, 0),
    "esd_mk": (24, 5),
    "ind_mk": (151, 5),
    "lvpwell": (204, 0),
    "dnwell": (12, 0),
    "schottky_diode": (241, 0),
}


def box(cell: gdstk.Cell, layer: str, rect: tuple[float, float, float, float]) -> None:
    x0, y0, x1, y1 = rect
    number, datatype = LAYERS[layer]
    cell.add(gdstk.rectangle((x0, y0), (x1, y1), layer=number, datatype=datatype))


def wide_metal_via(
    level: int, width: float, via: bool = True, jog: bool = False
) -> gdstk.Cell:
    """A 40 um line whose via keepout splits the PDK's width core."""
    cell = gdstk.Cell("wide_metal_via")
    metal = f"m{level}"
    box(cell, metal, (0, 0, 40, width))
    if jog:
        box(cell, metal, (40, 10, 41, 20))
    if via:
        cut = f"via{level if level < 5 else 4}"
        other = f"m{level + 1 if level < 5 else 4}"
        y = 15.0
        box(cell, cut, (19.87, y - 0.13, 20.13, y + 0.13))
        box(cell, other, (19.45, y - 0.55, 20.55, y + 0.55))
    return cell


def wide_metal_via_rows(
    level: int, width: float, shape: str, clear: bool = False
) -> gdstk.Cell:
    """An L or U of arms ``width`` wide and 100 um long, under via rows.

    The rows, none crossing another, leave no 30 um square of any arm
    outside their keepouts; with ``clear``, the L's bottom arm has none.
    NDMY over it all keeps DCF.1a's dummy COMP out.
    """
    cell = gdstk.Cell("wide_metal_via_rows")
    metal = f"m{level}"
    cut = f"via{level if level < 5 else 4}"
    other = f"m{level + 1 if level < 5 else 4}"
    box(cell, "ndmy", (-1, -1, 101, 101))
    box(cell, metal, (0, 0, 100, width))
    box(cell, metal, (0, 0, width, 100))
    if shape == "u":
        box(cell, metal, (100 - width, 0, 100, 100))
    elif shape != "l":
        raise ValueError(shape)
    # (x0, y0, x1, y1) of each row's cuts, along x or along y.
    rows: list[tuple[float, float, float, float]] = []
    if not clear:
        rows += [(x, 0, x, width) for x in ((40, 62) if shape == "u" else (40, 62, 85))]
    rows += [(0, y, width, y) for y in (25, 50, 75)]
    if shape == "u":
        rows += [(100 - width, y, 100, y) for y in (25, 50, 75)]
    for x0, y0, x1, y1 in rows:
        if x0 == x1:
            box(cell, other, (x0 - 0.55, y0, x0 + 0.55, y1))
            y = y0 + 0.4
            while y + 0.26 <= y1 - 0.4:
                box(cell, cut, (x0 - 0.13, y, x0 + 0.13, y + 0.26))
                y += 0.62
        else:
            box(cell, other, (x0, y0 - 0.55, x1, y0 + 0.55))
            x = x0 + 0.4
            while x + 0.26 <= x1 - 0.4:
                box(cell, cut, (x, y0 - 0.13, x + 0.26, y0 + 0.13))
                x += 0.62
    return cell


def diagonal_wide_metal(level: int) -> gdstk.Cell:
    """A 45 degree line 35 um wide and 70.7 um long, under NDMY.

    Its vertices are on the 5 nm grid; no axis-aligned 30 um square fits
    in it, as one does only from 42.4 um wide.
    """
    cell = gdstk.Cell("diagonal_wide_metal")
    number, datatype = LAYERS[f"m{level}"]
    cell.add(
        gdstk.Polygon(
            [(0, 0), (24.75, -24.75), (74.75, 25.25), (50, 50)],
            layer=number,
            datatype=datatype,
        )
    )
    box(cell, "ndmy", (-1, -26, 76, 51))
    return cell


def wide_metal_exempt(kind: str, partial: bool = False) -> gdstk.Cell:
    """A via-hidden wide plate under one PDK slot exemption."""
    level = 4 if kind == "fusetop" else 5
    cell = wide_metal_via(level, 30.005)
    cell.name = "wide_metal_exempt"
    if kind == "fusetop":
        box(cell, kind, (1, 1, 39, 29))
        box(cell, "cap_mk", (1, 1, 39, 29))
        box(cell, "mim_l_mk", (1, 1, 39, 1.1))
    else:
        box(cell, kind, (0, 0, 2 if partial else 40, 30.005))
    return cell


def wide_metal_below(level: int, width: float) -> gdstk.Cell:
    """The cut below each metal level hides its 30 um core."""
    cell = gdstk.Cell("wide_metal_below")
    box(cell, f"m{level}", (0, 0, 40, width))
    cut = "contact" if level == 1 else f"via{level - 1}"
    lower = "poly" if level == 1 else f"m{level - 1}"
    half_cut = 0.11 if level == 1 else 0.13
    box(cell, cut, (20 - half_cut, 15 - half_cut, 20 + half_cut, 15 + half_cut))
    box(cell, lower, (19.45, 14.45, 20.55, 15.55))
    return cell


def slotted_wide_metal(level: int) -> gdstk.Cell:
    """A legal slot splits each metal core that a via otherwise hides."""
    cell = gdstk.Cell("slotted_wide_metal")
    box(cell, f"m{level}", (0, 0, 40, 30.005))
    box(cell, f"m{level}_slot", (14, 10, 16, 20))
    cut = f"via{level if level < 5 else 4}"
    other = f"m{level + 1 if level < 5 else 4}"
    box(cell, cut, (20.87, 14.87, 21.13, 15.13))
    box(cell, other, (20.45, 14.45, 21.55, 15.55))
    return cell


def poly_end_inside(extension: float, medium_voltage: bool = False) -> gdstk.Cell:
    """One gate end meets the inner corner of a compound COMP outline."""
    cell = gdstk.Cell("poly_end_inside")
    box(cell, "comp", (0, 0, 3, 2))
    box(cell, "comp", (2.5, 2, 3, 3))
    box(cell, "nplus", (-0.25, -0.25, 3.25, 3.25))
    box(cell, "poly", (1.50, -0.30, 2.20, 2 + extension))
    box(cell, "comp", (5, 0, 6, 1))
    box(cell, "pplus", (4.75, -0.25, 6.25, 1.25))
    if medium_voltage:
        box(cell, "dualgate", (-1, -1, 4, 4))
    return cell


def omitted_geometry(layer: str, defect: str) -> gdstk.Cell:
    """The five purposes missed by the PDK geometry helper."""
    cell = gdstk.Cell("omitted_geometry")
    if defect == "offgrid":
        if "slot" in layer:
            box(cell, layer, (0.001, 0, 2.001, 10))
        else:
            box(cell, layer, (0.001, 0, 1.001, 1))
    elif defect == "angle":
        number, datatype = LAYERS[layer]
        cell.add(
            gdstk.Polygon(
                [(0, 0), (1, 0), (1.5, 0.5), (0, 1)],
                layer=number,
                datatype=datatype,
            )
        )
    else:
        box(cell, layer, (0, 0, 2, 10) if "slot" in layer else (0, 0, 1, 1))
    return cell


def write(
    path: Path, child: gdstk.Cell, rotation: int = 0, mirror: bool = False
) -> None:
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    library.add(*child.dependencies(True), child)
    library.new_cell("fixture").add(
        gdstk.Reference(child, rotation=math.radians(rotation), x_reflection=mirror)
    )
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def antenna_well_gate(
    level: int,
    cut: bool,
    broken: bool,
    thick: bool = False,
    junction: bool = False,
    resistive_tap: bool = False,
    schottky: bool = False,
) -> gdstk.Cell:
    """A gate and contacted Nwell on one net straddle one antenna limit.

    With ``schottky``, a Metal1 stub reaches the contacted anode of a
    Schottky diode as the PDK's pcell draws it: 0.62 by 3 um of COMP
    under neither implant, between Nplus cathodes, in DNWELL, which a
    PCOMP ring surrounds (DN.3).
    """
    cell = gdstk.Cell("antenna_well_gate")
    gate_height = 1.035 if cut else (1.7 if level == 5 else 1.8)
    gate_width = 0.7 if thick else 0.325 if cut else (0.35 if level == 5 else 0.3)
    box(cell, "comp", (0, 0, 2.2 if thick else 2, gate_height))
    box(cell, "nplus", (-0.25, -0.25, 2.45 if thick else 2.25, gate_height + 0.25))
    box(cell, "poly", (1, -0.3, 1 + gate_width, 3.3))
    box(cell, "poly", (0.93, 2.4, 1.42, 3.3))
    if thick:
        box(cell, "dualgate", (-1, -1, 4, 3.7))
    box(cell, "contact", (1.04, 2.7, 1.26, 2.92))
    # The NCOMP tap supplies only a small COMP area; its Nwell is much
    # larger. It meets the same M1 branch as the gate, below the first via.
    box(cell, "nwell", (0, 3.7, 3, 6.7))
    box(cell, "comp", (0.9, 4, 1.5, 4.4))
    box(cell, "nplus", (0.65, 3.75, 1.75, 4.65))
    box(cell, "contact", (1.04, 4.1, 1.26, 4.32))
    if resistive_tap:
        box(cell, "res_mk", (0.8, 3.9, 1.6, 4.5))
    if schottky:
        x, y = 6.0, 20.0
        box(cell, "comp", (x, y, x + 0.36, y + 3))
        box(cell, "comp", (x + 0.64, y, x + 1.26, y + 3))
        box(cell, "comp", (x + 1.54, y, x + 1.9, y + 3))
        box(cell, "nplus", (x - 0.03, y - 0.03, x + 0.39, y + 3.03))
        box(cell, "nplus", (x + 1.51, y - 0.03, x + 1.93, y + 3.03))
        box(cell, "schottky_diode", (x - 0.19, y - 0.19, x + 2.09, y + 3.19))
        box(cell, "dnwell", (x - 1.43, y - 1.4, x + 3.33, y + 4.4))
        # The pcell's guard ring, 2.5 um outside DNWELL and 0.36 wide.
        x0, y0, x1, y1 = x - 3.93, y - 3.9, x + 5.83, y + 6.9
        for layer, out in (("comp", 0.0), ("pplus", 0.16)):
            a0, b0, a1, b1 = (
                x0 - 0.36 - out,
                y0 - 0.36 - out,
                x1 + 0.36 + out,
                y1 + 0.36 + out,
            )
            c0, d0, c1, d1 = x0 + out, y0 + out, x1 - out, y1 - out
            box(cell, layer, (a0, b0, a1, d0))
            box(cell, layer, (a0, d1, a1, b1))
            box(cell, layer, (a0, d0, c0, d1))
            box(cell, layer, (c1, d0, a1, d1))
        box(cell, "contact", (x + 0.84, y + 1.39, x + 1.06, y + 1.61))
        # The stub adds 11.26 um to the Metal1 strip's perimeter.
        box(cell, "m1", (1.5, y + 1.2, x + 1.13, y + 1.8))
    if thick or junction:
        box(cell, "comp", (0.9, 5.5, 1.5, 5.9))
        box(cell, "pplus", (0.65, 5.25, 1.75, 6.15))
        box(cell, "contact", (1.04, 5.6, 1.26, 5.82))
    metals = ("m1", "m2", "m3", "m4", "m5")
    if cut:
        for metal_level in range(1, level + 2):
            if metal_level <= level:
                box(cell, metals[metal_level - 1], (0.9, 2.4, 1.5, 5))
            if metal_level >= level:
                box(cell, metals[metal_level - 1], (0, 4.5, 11, 16))
        for via_level in range(1, level):
            box(cell, f"via{via_level}", (1.04, 3.5, 1.3, 3.76))
            box(cell, f"via{via_level}", (1.04, 4.1, 1.3, 4.36))
        for i in range(242 if broken else 241):
            x, y = 0.4 + (i % 16) * 0.62, 5 + (i // 16) * 0.62
            box(cell, f"via{level}", (x, y, x + 0.26, y + 0.26))
    else:
        for metal_level in range(1, level):
            box(cell, metals[metal_level - 1], (0.9, 2.4, 1.5, 4.5))
            box(cell, f"via{metal_level}", (1.04, 3.5, 1.3, 3.76))
            box(cell, f"via{metal_level}", (1.04, 4.1, 1.3, 4.36))
        if junction:
            end = 557.36 if broken else 557.35
        elif schottky:
            end = 1751.730 if broken else 1751.725
        elif thick:
            end = 3135.135 if broken else 3135.130
        else:
            end = (
                (182.475 if broken else 182.470)
                if level == 5
                else (379.580 if broken else 379.575)
            )
        box(cell, metals[level - 1], (0.9, 2.4, 1.5, end))
    box(cell, "comp", (10, 0, 12, 2))
    box(cell, "pplus", (9.75, -0.25, 12.25, 2.25))
    return cell


def antenna_well_mim(broken: bool, junction: bool = False) -> gdstk.Cell:
    """Option-B FuseTop and Metal5 share contacted Nwell COMP."""
    cell = gdstk.Cell("antenna_well_mim")
    box(cell, "fusetop", (0, 0, 5, 5))  # MIMTM.8a's 25 um2 minimum.
    box(cell, "cap_mk", (0, 0, 5, 5))
    box(cell, "mim_l_mk", (0, 0, 5, 0.1))
    box(cell, "m4", (-0.6, -0.6, 5.6, 5.6))
    for y in (0.4, 1.2):
        box(cell, "via4", (0.4, y, 0.66, y + 0.26))

    box(cell, "nwell", (0, 10.5, 3.3 if junction else 3, 14.5))
    box(cell, "comp", (0.9, 11.5, 1.5, 13.5))
    box(cell, "nplus", (0.65, 11.25, 1.75, 13.75))
    for y in (12.0, 12.6):
        box(cell, "contact", (1.04, y, 1.26, y + 0.22))
        for level in range(1, 5):
            box(cell, f"via{level}", (1.04, y, 1.30, y + 0.26))
    for metal in ("m1", "m2", "m3"):
        box(cell, metal, (0.9, 11.2, 1.5, 13.8))
    if junction:
        box(cell, "comp", (2.0, 11.5, 2.6, 11.9))
        box(cell, "pplus", (1.8, 11.25, 2.8, 12.15))
        box(cell, "contact", (2.18, 11.6, 2.4, 11.82))
        for level in range(1, 5):
            box(cell, f"via{level}", (2.16, 11.58, 2.42, 11.84))
        for metal in ("m1", "m2", "m3", "m4"):
            box(cell, metal, (2.0, 11.35, 2.6, 12.05))
        box(cell, "m5", (0.9, 11.35, 2.6, 12.05))
    end = (
        (7829.335 if broken else 7829.330)
        if junction
        else (7225.395 if broken else 7225.390)
    )
    box(cell, "m4", (0, 10, 1.5, 14))
    box(cell, "m5", (0, 0, 1.5, end))
    return cell


def antenna_hierarchy(broken: bool) -> gdstk.Cell:
    """Gate in a child; its connected Metal1 antenna in the parent."""
    source = antenna_well_gate(1, False, broken)
    child = gdstk.Cell("antenna_gate_child")
    top = gdstk.Cell("antenna_hierarchy")
    for polygon in source.polygons:
        (top if polygon.layer == LAYERS["m1"][0] else child).add(polygon.copy())
    top.add(gdstk.Reference(child))
    return top


def antenna_res_marked_comp(well: bool, end: float) -> gdstk.Cell:
    """A marked COMP resistor shares a gate net, optionally with Nwell."""
    cell = gdstk.Cell("antenna_res_marked_comp")
    box(cell, "comp", (0, 0, 2, 1.8))
    box(cell, "nplus", (-0.25, -0.25, 2.25, 2.05))
    box(cell, "poly", (1, -0.3, 1.3, 3.3))
    box(cell, "poly", (0.93, 2.4, 1.42, 3.3))
    box(cell, "contact", (1.04, 2.7, 1.26, 2.92))
    box(cell, "m1", (0.9, 2.4, 1.5, end))

    box(cell, "comp", (0.9, 4, 1.9, 5))
    box(cell, "nplus", (0.65, 3.75, 2.15, 5.25))
    box(cell, "res_mk", (0.8, 3.9, 2, 5.1))
    box(cell, "contact", (1.04, 4.3, 1.26, 4.52))

    if well:
        box(cell, "nwell", (0, 7, 3, 10))
        box(cell, "comp", (0.9, 8, 1.5, 8.4))
        box(cell, "nplus", (0.65, 7.75, 1.75, 8.65))
        box(cell, "contact", (1.04, 8.1, 1.26, 8.32))
    box(cell, "comp", (10, 0, 12, 2))
    box(cell, "pplus", (9.75, -0.25, 12.25, 2.25))
    return cell


def antenna_plate_short(kind: str, broken: bool) -> gdstk.Cell:
    """One or two MIM top plates on a Metal4 bottom plate.

    A "bottom_gate" reaches the bottom plate alone, and the top plate's
    200 um Metal5 is no part of its node, whether broken or not.
    """
    cell = gdstk.Cell("antenna_plate_short")
    first_end = 4201.085 if broken else 4201.080
    for x in (0, 10) if kind in ("pool", "wrong_plate") else (0,):
        box(cell, "fusetop", (x, 0, x + 5, 5))
        box(cell, "cap_mk", (x, 0, x + 5, 5))
        box(cell, "mim_l_mk", (x, 0, x + 5, 0.1))
        box(cell, "via4", (x + 0.4, 0.4, x + 0.66, 0.66))
        if x:
            box(cell, "m5", (x + 0.2, 0.2, x + 1, 1.2))
    bottom_end = 15.6 if kind in ("pool", "wrong_plate") else 9
    box(cell, "m4", (-0.6, -0.6, bottom_end, 5.6))
    if kind == "wrong_plate":
        first_end = 8401 if broken else 8399
    if kind == "gate":
        first_end = 90.160 if broken else 90.155
    if kind == "bottom_gate":
        first_end = 200
    box(cell, "m5", (0.2, 0.2, 1, first_end))

    if kind in ("diode", "gate", "bottom_gate"):
        # This Via4 is outside FuseTop and reaches the bottom plate.
        # Its separate M5 island reaches a junction, or a gate, via a
        # remote stack.
        box(cell, "via4", (8, 0.4, 8.26, 0.66))
        box(cell, "m5", (7.8, 0.2, 8.8, 27.5))
        if kind == "bottom_gate":
            # The gate kind's 0.54 um2 gate, its contact under the stack.
            box(cell, "comp", (7.16, 23, 9.16, 24.8))
            box(cell, "nplus", (6.91, 22.75, 9.41, 25.05))
            box(cell, "comp", (11.16, 23, 13.16, 25))
            box(cell, "pplus", (10.91, 22.75, 13.41, 25.25))
            box(cell, "poly", (8.16, 22.7, 8.46, 26.3))
            box(cell, "poly", (8.09, 25.4, 8.58, 26.3))
        else:
            box(cell, "nwell", (7.3, 24, 10.3, 29))
            box(cell, "comp", (8, 25, 8.6, 27))
            box(cell, "nplus", (7.75, 24.75, 8.85, 27.25))
        for metal in ("m1", "m2", "m3", "m4"):
            box(cell, metal, (7.9, 24.8, 8.7, 27.2))
        box(cell, "contact", (8.2, 25.7, 8.42, 25.92))
        for layer in ("via1", "via2", "via3", "via4"):
            box(cell, layer, (8.2, 25.7, 8.46, 25.96))

    if kind == "gate":
        box(cell, "comp", (0, 130, 2, 131.8))
        box(cell, "nplus", (-0.25, 129.75, 2.25, 132.05))
        box(cell, "comp", (4, 130, 6, 132))
        box(cell, "pplus", (3.75, 129.75, 6.25, 132.25))
        box(cell, "poly", (1, 129.7, 1.3, 133.3))
        box(cell, "poly", (0.93, 132.4, 1.42, 133.3))
        box(cell, "contact", (1.04, 132.7, 1.26, 132.92))
        box(cell, "m1", (0.3, 80, 1.5, 133.2))
        for metal in ("m2", "m3", "m4"):
            box(cell, metal, (0.3, 80, 1.5, 82))
        for via in ("via1", "via2", "via3", "via4"):
            box(cell, via, (0.5, 81, 0.76, 81.26))
    return cell


def antenna_bottom_plate_vias() -> gdstk.Cell:
    """A MIM top plate whose bottom plate carries 7480 more Via4.

    Their area is 20.2 times FuseTop's, and no part of the top plate's
    node. Each plate and its Metal5 is under 30 um wide, unslotted.
    """
    cell = gdstk.Cell("antenna_bottom_plate_vias")
    box(cell, "fusetop", (0, 0, 5, 5))
    box(cell, "cap_mk", (0, 0, 5, 5))
    box(cell, "mim_l_mk", (0, 0, 5, 0.1))
    box(cell, "via4", (0.4, 0.4, 0.66, 0.66))
    box(cell, "m5", (0.2, 0.2, 1, 1.2))
    box(cell, "m4", (-0.6, -0.6, 28, 115))
    box(cell, "m5", (0, 7, 28, 115))
    for i in range(44):
        for j in range(170):
            x, y = 0.5 + i * 0.62, 8 + j * 0.62
            box(cell, "via4", (x, y, x + 0.26, y + 0.26))
    return cell


def antenna_mim_via3() -> gdstk.Cell:
    """A Via3 under option-B FuseTop, which MIMTM.10 forbids.

    It lands on the bottom plate, whose Metal4 runs 9.4 mm; FuseTop,
    above Metal4, is reached by its own Via4 alone.
    """
    cell = gdstk.Cell("antenna_mim_via3")
    box(cell, "fusetop", (0, 0, 5, 5))
    box(cell, "cap_mk", (0, 0, 5, 5))
    box(cell, "mim_l_mk", (0, 0, 5, 0.1))
    box(cell, "via4", (0.4, 0.4, 0.66, 0.66))
    box(cell, "m5", (0.2, 0.2, 1, 1.2))
    box(cell, "m4", (-0.6, -0.6, 5.6, 5.6))
    box(cell, "m4", (5.6, 0, 9400, 0.6))
    box(cell, "m3", (2, 2, 3, 3))
    box(cell, "via3", (2.37, 2.37, 2.63, 2.63))
    return cell


def wide_top(space: float, stub: bool = True, both_stubs: bool = False) -> gdstk.Cell:
    cell = gdstk.Cell("wide_top")
    box(cell, "m5", (0, 0, 12, 12))
    if stub:
        box(cell, "m5", (12, 5, 13, 6))
    box(
        cell,
        "m5",
        (13 + space if stub else 12 + space, 5, 15 + space if stub else 14 + space, 7),
    )
    if both_stubs:
        right = 13 + space
        box(cell, "m5", (right, 0, right + 12, 12))
        box(cell, "m5", (right + 12, 5.4, right + 13, 6.4))
    return cell


def jogged_wide_top(space: float) -> gdstk.Cell:
    """A genuinely wide plate with a one-micron jog and a short notch."""
    cell = gdstk.Cell("jogged_wide_top")
    box(cell, "m5", (0, 0, 12, 11))
    box(cell, "m5", (0, 11, 5, 13))
    box(cell, "m5", (6, 11, 12, 13))
    box(cell, "m5", (12, 4, 13, 8))
    box(cell, "m5", (13 + space, 4, 15 + space, 8))
    return cell


def notched_layer(layer: str, mouth: float) -> gdstk.Cell:
    """Three rectangles form a narrow U mouth in one merged shape."""
    cell = gdstk.Cell("notched_layer")
    box(cell, layer, (0, 0, 2 + mouth, 1))
    box(cell, layer, (0, 1, 1, 4))
    box(cell, layer, (1 + mouth, 1, 2 + mouth, 4))
    if layer == "comp":
        box(cell, "pplus", (-0.3, -0.3, 2.3 + mouth, 4.3))
    return cell


def contact_notch(mouth: float) -> gdstk.Cell:
    """Six square contacts frame an open U gap at their spacing edge."""
    cell = gdstk.Cell("contact_notch")
    for x in (0.0, 0.22 + mouth):
        for y in (0.0, 0.47, 0.94):
            box(cell, "contact", (x, y, x + 0.22, y + 0.22))
    box(cell, "poly", (-0.2, -0.2, 0.64 + mouth, 1.36))
    box(cell, "m1", (-0.2, -0.2, 0.64 + mouth, 1.36))
    return cell


def narrow_top_outline(kind: str) -> gdstk.Cell:
    """An L, U or ring whose box exceeds 10 um but whose limbs do not."""
    cell = gdstk.Cell("narrow_top_outline")
    box(cell, "m5", (0, 0, 1, 12))
    box(cell, "m5", (0, 0, 12, 1))
    if kind in ("u", "ring"):
        box(cell, "m5", (11, 0, 12, 12))
    if kind == "ring":
        box(cell, "m5", (0, 11, 12, 12))
    box(cell, "m5", (12.595, 0, 14.595, 1))
    return cell


def contact_array(space: float, tail: bool = True) -> gdstk.Cell:
    cell = gdstk.Cell("contact_array")
    pitch = 0.22 + space
    positions = [(i * pitch, j * pitch) for i in range(4) for j in range(4)]
    if tail:
        positions += [(i * pitch, j * pitch) for i in range(4, 8) for j in range(2)]
    xmax = (7 if tail else 3) * pitch + 0.22
    ymax = 3 * pitch + 0.22
    box(cell, "poly", (-0.20, -0.20, xmax + 0.20, ymax + 0.20))
    box(cell, "m1", (-0.20, -0.20, xmax + 0.20, ymax + 0.20))
    for x, y in positions:
        box(cell, "contact", (x, y, x + 0.22, y + 0.22))
    return cell


def tap_reach(dx: float, dy: float, medium_voltage: bool = False) -> gdstk.Cell:
    cell = gdstk.Cell("tap_reach")
    box(cell, "nwell", (0, 0, 50, 50))
    box(cell, "comp", (20, 20, 21, 21))
    box(cell, "nplus", (19.85, 19.85, 21.15, 21.15))
    box(cell, "comp", (21 + dx, 20 + dy, 22 + dx, 21 + dy))
    box(cell, "pplus", (20.8 + dx, 19.8 + dy, 22.2 + dx, 21.2 + dy))
    if medium_voltage:
        box(cell, "dualgate", (19, 19, 23 + dx, 22 + dy))
    return cell


def via_array(
    diagonal_gap: float,
    tail: bool = True,
    level: int = 1,
    array_space: float = 0.36,
    diagonal_gap_y: float | None = None,
) -> gdstk.Cell:
    cell = gdstk.Cell("via_array")
    pitch = 0.26 + array_space
    positions = [(i * pitch, j * pitch) for i in range(4) for j in range(4)]
    if tail:
        offset = 3 * pitch + 0.26 + diagonal_gap
        positions.append((offset, 3 * pitch + 0.26 + (diagonal_gap_y or diagonal_gap)))
    xmax = max(x for x, _ in positions) + 0.26
    ymax = max(y for _, y in positions) + 0.26
    lower, upper = ("m1", "m2", "m3", "m4", "m5")[level - 1 : level + 1]
    box(cell, lower, (-0.40, -0.40, xmax + 0.40, ymax + 0.40))
    box(cell, upper, (-0.40, -0.40, xmax + 0.40, ymax + 0.40))
    for x, y in positions:
        box(cell, f"via{level}", (x, y, x + 0.26, y + 0.26))
    return cell


def via_l_cluster(
    space: float, block: int | None = 8, arm: int = 8, level: int = 2
) -> gdstk.Cell:
    """An L of two arms of 2 vias across, `arm` and 8 long, at `space`,
    with a 4 by 4 block from column `block` of its horizontal arm, at its
    end by default, or none: the arms are 0.78 um wide and longer than
    1.86 um, the PDK's narrow parts."""
    pitch = 0.26 + space
    corners = [(i * pitch, j * pitch) for i, j in _l_positions(block, arm)]
    return _vias("via_l_cluster", corners, level)


def via_array_beside_l(dx: float, dy: float, level: int = 2) -> gdstk.Cell:
    """A 4 by 4 via array at 0.36 um, from (0, 0) to (2.12, 2.12), and
    `via_l_cluster(0.26, block=None)` from (2.12 + dx, 2.12 + dy): two
    clusters, whose vias grown by 0.20 um merge for dx and dy under
    0.40 um."""
    corners = [(i * 0.62, j * 0.62) for i in range(4) for j in range(4)]
    corners += [
        (2.12 + dx + i * 0.52, 2.12 + dy + j * 0.52) for i, j in _l_positions(None, 8)
    ]
    return _vias("via_array_beside_l", corners, level)


def _l_positions(block: int | None, arm: int) -> list[tuple[int, int]]:
    positions = {(i, j) for i in range(arm) for j in range(2)}
    positions |= {(i, j) for i in range(2) for j in range(8)}
    if block is not None:
        positions |= {(i, j) for i in range(block, block + 4) for j in range(4)}
    return sorted(positions)


def via_ring(space: float, side: int = 10, level: int = 2) -> gdstk.Cell:
    """A ring of single vias, `side` on each side, at `space`."""
    pitch = 0.26 + space
    corners = [
        (i * pitch, j * pitch)
        for i in range(side)
        for j in range(side)
        if i in (0, side - 1) or j in (0, side - 1)
    ]
    return _vias("via_ring", corners, level)


def _vias(name: str, corners: list[tuple[float, float]], level: int) -> gdstk.Cell:
    """Vias at `corners`, on metal plates 0.40 um past them."""
    cell = gdstk.Cell(name)
    xmax = max(x for x, _ in corners) + 0.26
    ymax = max(y for _, y in corners) + 0.26
    lower, upper = ("m1", "m2", "m3", "m4", "m5")[level - 1 : level + 1]
    box(cell, lower, (-0.40, -0.40, xmax + 0.40, ymax + 0.40))
    box(cell, upper, (-0.40, -0.40, xmax + 0.40, ymax + 0.40))
    for x, y in corners:
        box(cell, f"via{level}", (x, y, x + 0.26, y + 0.26))
    return cell


def gate_pair(space: float, medium_voltage: bool = False) -> gdstk.Cell:
    cell = gdstk.Cell("gate_pair")
    width = 0.70 if medium_voltage else 0.30
    box(cell, "comp", (0, 0, 3, 1))
    box(cell, "nplus", (-0.25, -0.25, 3.25, 1.25))
    box(cell, "comp", (5, 0, 6, 1))
    box(cell, "pplus", (4.80, -0.20, 6.20, 1.20))
    for x in (0.50, 0.50 + width + space):
        box(cell, "poly", (x, -0.30, x + width, 1.30))
    if medium_voltage:
        box(cell, "dualgate", (-1, -1, 4, 2))
    return cell


def accuracy_gate(
    bent: bool,
    memory: bool = False,
    bend_outside: bool = False,
    memory_mark: str = "gmcell",
) -> gdstk.Cell:
    """The SH.5 figure's gate bend inside or outside active."""
    cell = gdstk.Cell("accuracy_gate")
    box(cell, "comp", (0, 0, 2, 0.5 if bend_outside else 3))
    if bent:
        number, datatype = LAYERS["poly"]
        cell.add(
            gdstk.Polygon(
                [
                    (0.5, -0.5),
                    (0.8, -0.5),
                    (0.8, 0.7),
                    (1.0, 0.9),
                    (1.0, 1.7),
                    (0.8, 1.9),
                    (0.8, 3.5),
                    (0.5, 3.5),
                    (0.5, 1.8),
                    (0.7, 1.6),
                    (0.7, 1.0),
                    (0.5, 0.8),
                ],
                layer=number,
                datatype=datatype,
            )
        )
    else:
        box(cell, "poly", (0.5, -0.5, 0.8, 3.5))
    if memory:
        box(cell, memory_mark, (-0.2, -0.2, 2.2, 3.2))
    return cell


def dense_gate_pair(
    wider_region_closer: bool,
    *,
    extra_gate: bool = False,
    constant_width: bool = False,
) -> gdstk.Cell:
    """DFM.11's layout-b and layout-c gate-spacing alternatives."""
    cell = gdstk.Cell("dense_gate_pair")
    box(cell, "comp", (0, 0, 16 if extra_gate else 10, 10))
    # A long lower region with close gates is layout-b; a short one
    # puts the wider spacing beside the larger transistor, layout-c.
    low, high = (6, 7) if wider_region_closer else (3, 4)
    number, datatype = LAYERS["poly"]
    cell.add(
        gdstk.Polygon(
            [
                (3, -0.5),
                (3.4, -0.5),
                (3.4, low),
                (2.4, high),
                (2.4, 10.5),
                (2, 10.5),
                (2, high - (0.4 if constant_width else 0)),
                (3, low - (0.4 if constant_width else 0)),
            ],
            layer=number,
            datatype=datatype,
        )
    )
    cell.add(
        gdstk.Polygon(
            [
                (6.6, -0.5),
                (7, -0.5),
                (7, low - (0.4 if constant_width else 0)),
                (8, high - (0.4 if constant_width else 0)),
                (8, 10.5),
                (7.6, 10.5),
                (7.6, high),
                (6.6, low),
            ],
            layer=number,
            datatype=datatype,
        )
    )
    if extra_gate:
        cell.add(
            gdstk.Polygon(
                [
                    (11.6, -0.5),
                    (12, -0.5),
                    (12, low),
                    (13, high),
                    (13, 10.5),
                    (12.6, 10.5),
                    (12.6, high),
                    (11.6, low),
                ],
                layer=number,
                datatype=datatype,
            )
        )
    return cell


def stepped_gate_pairs(
    wide_gap: float,
    narrow_gap: float = 1.0,
    *,
    both_edges: bool = False,
    heads: bool = False,
) -> gdstk.Cell:
    """Two straight gate pairs cross the two widths of one stepped COMP."""
    cell = gdstk.Cell("stepped_gate_pairs")
    number, datatype = LAYERS["comp"]
    cell.add(
        gdstk.Polygon(
            (
                [(0, 0), (10, 0), (10, 4), (20, 4), (20, 8), (10, 8), (10, 9), (0, 9)]
                if both_edges
                else [(0, 0), (10, 0), (10, 4), (20, 4), (20, 8), (0, 8)]
            ),
            layer=number,
            datatype=datatype,
        )
    )
    for x in (2, 2.4 + wide_gap):
        box(cell, "poly", (x, -0.5, x + 0.4, 9.5 if both_edges else 8.5))
        if heads:
            box(cell, "poly", (x - 0.3, 8.5, x + 0.7, 9))
    for x in (12, 12.4 + narrow_gap):
        box(cell, "poly", (x, 3.5, x + 0.4, 8.5))
        if heads:
            box(cell, "poly", (x - 0.3, 8.5, x + 0.7, 9))
    return cell


def separate_comp_gate_pair(
    wider_region_closer: bool, *, cmos: bool = False, equal_gap: bool = False
) -> gdstk.Cell:
    """The same two jogged gates cross narrow and wide separate COMPs."""
    cell = gdstk.Cell("separate_comp_gate_pair")
    box(cell, "comp", (0, 0, 10, 4))
    box(cell, "comp", (0, 6, 10, 14))
    if cmos:
        box(cell, "nplus", (-0.25, -0.25, 10.25, 4.25))
        box(cell, "pplus", (-0.25, 5.75, 10.25, 14.25))
    upper_right = 5 if wider_region_closer else 5.6 if equal_gap else 8
    number, datatype = LAYERS["poly"]
    for low, high in ((3.0, 2.0), (6.6, upper_right)):
        cell.add(
            gdstk.Polygon(
                [
                    (low, -0.5),
                    (low + 0.4, -0.5),
                    (low + 0.4, 4.5),
                    (high + 0.4, 5.5),
                    (high + 0.4, 14.5),
                    (high, 14.5),
                    (high, 5.5),
                    (low, 4.5),
                ],
                layer=number,
                datatype=datatype,
            )
        )
    return cell


def bus_turns(
    level: int,
    square: bool,
    count: int = 3,
    split: bool = False,
    unequal_pitch: bool = False,
) -> gdstk.Cell:
    """Three nested right-angle bus turns or their mitered alternative."""
    cell = gdstk.Cell("bus_turns")
    number, datatype = LAYERS[f"m{level}"]
    for index in range(count):
        x = float(index)
        y = 8.0 - 2.0 * index - (0.5 if unequal_pitch and index == 2 else 0)
        if split:
            box(cell, f"m{level}", (x, 0, x + 0.5, y + 0.5))
            box(cell, f"m{level}", (x, y, 10, y + 0.5))
            continue
        points: list[tuple[float, float]] = [(x, 0), (x + 0.5, 0)]
        if square:
            points += [(x + 0.5, y), (10, y)]
        else:
            points += [(x + 0.5, y - 0.5), (x + 1, y), (10, y)]
        points += [(10, y + 0.5), (x, y + 0.5)]
        cell.add(gdstk.Polygon(points, layer=number, datatype=datatype))
    return cell


def bus_turn_probe(level: int, form: str) -> gdstk.Cell:
    """Isolate same and opposite turns, corner overlaps, and a blocked lane."""
    cell = gdstk.Cell("bus_turn_probe")
    number, datatype = LAYERS[f"m{level}"]
    # The two normal lines are the package's smallest bus.
    if form in ("pair", "opposite_third", "blocked"):
        source = bus_turns(level, True, count=2)
        cell.add(*source.polygons)
    elif form in ("small_inside", "corner_overlap", "opposite_pair"):
        source = bus_turns(level, True, count=1)
        cell.add(*source.polygons)
    if form in ("opposite_third", "opposite_pair"):
        # This L has the opposite hand and touches neither normal line.
        cell.add(
            gdstk.Polygon(
                [(2, 0.5), (9.5, 0.5), (9.5, 5.5), (9, 5.5), (9, 1), (2, 1)],
                layer=number,
                datatype=datatype,
            )
        )
    elif form == "small_inside":
        cell.add(
            gdstk.Polygon(
                [(8, 0.5), (8.3, 0.5), (8.3, 1), (9, 1), (9, 1.3), (8, 1.3)],
                layer=number,
                datatype=datatype,
            )
        )
    elif form == "corner_overlap":
        cell.add(
            gdstk.Polygon(
                [(5, 6), (5.5, 6), (5.5, 7), (12, 7), (12, 7.5), (5, 7.5)],
                layer=number,
                datatype=datatype,
            )
        )
    elif form == "blocked":
        box(cell, f"m{level}", (0.7, 0, 0.8, 5))
    return cell


def multi_turn_bus(level: int, count: int, *, z_turn: bool = False) -> gdstk.Cell:
    """One or two isolated U or Z wires with two square corners each."""
    cell = gdstk.Cell("multi_turn_bus")
    for index in range(count):
        left = float(index)
        top = 8.0 - 2.0 * index
        right = 10.0 + index if z_turn else 10.0 - index
        box(cell, f"m{level}", (left, 0, left + 0.5, top + 0.5))
        box(cell, f"m{level}", (left, top, right, top + 0.5))
        if z_turn:
            box(cell, f"m{level}", (right - 0.5, top, right, 14 - 2 * index))
        else:
            box(cell, f"m{level}", (right - 0.5, 4 - 2 * index, right, top + 0.5))
    return cell


def bjt_voltage_mark(
    marker: str,
    overlap: bool,
    margin_only: bool = False,
    two_comp: bool = False,
) -> gdstk.Cell:
    """Place an MV class marker on or away from a BJT marker."""
    cell = gdstk.Cell("bjt_voltage_mark")
    box(cell, "drc_bjt", (0, 0, 4, 4))
    box(cell, "comp", (1, 1, 2, 2))
    box(cell, "pplus", (0.8, 0.8, 2.2, 2.2))
    if two_comp:
        box(cell, "comp", (2.5, 1, 3.5, 2))
        box(cell, "pplus", (2.3, 0.8, 3.7, 2.2))
    x = 3.5 if margin_only else (0.5 if two_comp else (1 if overlap else 6))
    box(cell, marker, (x, 0.5 if two_comp else 1, 4 if two_comp else x + 2, 3))
    return cell


def sab_comp_crossing(extension: float, strip: bool = False) -> gdstk.Cell:
    """A SAB crosses COMP left, optionally ending within COMP right."""
    cell = gdstk.Cell("sab_comp_crossing")
    box(cell, "comp", (0, 0, 2, 4))
    box(cell, "nplus", (-0.25, -0.25, 2.25, 4.25))
    right = 1.7 if strip else 2.3
    bottom, top = (1, 3) if strip else (-0.3, 4.3)
    box(cell, "sab", (-extension, bottom, right, top))
    box(cell, "comp", (10, 0, 11, 1))
    box(cell, "pplus", (9.8, -0.2, 11.2, 1.2))
    return cell


def sab_comp_zero_edge(coincident: bool) -> gdstk.Cell:
    """One SAB end shares a COMP edge while its width enclosure is legal."""
    cell = gdstk.Cell("sab_comp_zero_edge")
    box(cell, "comp", (0, 0, 2, 5.3))
    box(cell, "nplus", (-0.25, -0.25, 2.25, 5.55))
    bottom = 0 if coincident else 0.22
    box(cell, "sab", (-0.3, bottom, 2.3, 5.0))
    box(cell, "comp", (10, 0, 11, 1))
    box(cell, "pplus", (9.8, -0.2, 11.2, 1.2))
    return cell


def sab_comp_overlap(overlap: float) -> gdstk.Cell:
    """SAB extends across a COMP side by the specified amount."""
    cell = gdstk.Cell("sab_comp_overlap")
    box(cell, "comp", (0, 0, 2, 4))
    box(cell, "nplus", (-0.25, -0.25, 2.25, 4.25))
    box(cell, "sab", (2 - overlap, 1, 3.5, 3))
    box(cell, "comp", (10, 0, 11, 1))
    box(cell, "pplus", (9.8, -0.2, 11.2, 1.2))
    return cell


def gate_cover(medium_voltage: bool = False) -> gdstk.Cell:
    cell = gdstk.Cell("gate_cover")
    box(cell, "comp", (0, 0, 2, 1))
    box(cell, "nplus", (-0.25, -0.25, 2.25, 1.25))
    box(cell, "poly", (-0.30, -0.30, 2.30, 1.30))
    box(cell, "comp", (5, 0, 6, 1))
    box(cell, "pplus", (4.80, -0.20, 6.20, 1.20))
    if medium_voltage:
        box(cell, "dualgate", (-1, -1, 3, 2))
    return cell


def gate_cover_compound(
    bad: bool = True, extra_poly: bool = False, split_gate: bool = False
) -> gdstk.Cell:
    """A short COMP finger makes the gate body an orthogonal L."""
    cell = gdstk.Cell("gate_cover_compound")
    box(cell, "comp", (0, 0, 2, 1))
    box(cell, "nplus", (-0.25, -0.25, 2.25, 1.25))
    if bad:
        if split_gate:
            box(cell, "poly", (-0.30, -0.30, 1.50, 1.30))
            box(cell, "poly", (1.50, -0.30, 3.30, 1.30))
        else:
            box(cell, "poly", (-0.30, -0.30, 3.30, 1.30))
    else:
        if split_gate:
            box(cell, "poly", (0.240, -0.30, 0.390, 1.30))
            box(cell, "poly", (0.390, -0.30, 0.540, 1.30))
        else:
            box(cell, "poly", (0.240, -0.30, 0.540, 1.30))
    box(cell, "comp", (5, 0, 6, 1))
    box(cell, "pplus", (4.80, -0.20, 6.20, 1.20))
    cell.name = "gate_cover_compound"
    box(cell, "comp", (2, 0.3, 3, 0.7))
    box(cell, "nplus", (2, 0.05, 3.25, 0.95))
    if extra_poly:
        box(cell, "poly", (20, 20, 21, 21))
    return cell


def gate_with_poly_appendage(kind: str, overhang: float | None = None) -> gdstk.Cell:
    """One gate edge, with Poly2 joined outside COMP to another shape."""
    cell = gdstk.Cell("gate_with_poly_appendage")
    box(cell, "comp", (0, 0, 2, 1))
    box(cell, "nplus", (-0.25, -0.25, 2.25, 1.25))
    left = 1.70 if overhang is None else overhang
    right = 2.30 if overhang is None else overhang + 0.30
    box(cell, "poly", (left, -0.30, right, 1.80))
    if kind == "fingers":
        other_left = 0.60 if overhang is None else 1.20
        box(cell, "poly", (other_left, -0.30, other_left + 0.30, 1.80))
        box(
            cell,
            "poly",
            (min(left, other_left), 1.50, max(right, other_left + 0.30), 1.80),
        )
    elif kind == "landing":
        box(cell, "poly", (left - 0.35, 1.50, right + 0.35, 2.50))
        center = (left + right) / 2
        box(cell, "contact", (center - 0.11, 1.89, center + 0.11, 2.11))
        box(cell, "m1", (center - 0.30, 1.70, center + 0.30, 2.30))
    elif kind == "merged_poly":
        box(cell, "poly", (right - 0.15, 1.50, 3.10, 1.80))
        box(cell, "poly", (2.80, 1.20, 3.80, 2.10))
    else:
        raise ValueError(kind)
    box(cell, "comp", (5, 0, 6, 1))
    box(cell, "pplus", (4.80, -0.20, 6.20, 1.20))
    return cell


def gate_end(overhang: float) -> gdstk.Cell:
    cell = gdstk.Cell("gate_end")
    box(cell, "comp", (0, 0, 2, 1))
    box(cell, "nplus", (-0.25, -0.25, 2.25, 1.25))
    box(cell, "poly", (overhang, -0.3, overhang + 0.3, 1.3))
    box(cell, "comp", (5, 0, 6, 1))
    box(cell, "pplus", (4.8, -0.2, 6.2, 1.2))
    return cell


def mim_bottom_via(
    outside_top: bool = True, via: bool = True, disconnected: bool = False
) -> gdstk.Cell:
    cell = gdstk.Cell("mim_bottom_via")
    if disconnected:
        box(cell, "m4", (0, 0, 3.5, 10))
        box(cell, "m4", (4, 0, 10, 10))
    else:
        box(cell, "m4", (0, 0, 10, 10))
    box(cell, "fusetop", (1, 1, 7, 7))
    box(cell, "cap_mk", (1, 1, 7, 7))
    box(cell, "mim_l_mk", (1, 1, 7, 1.1))
    if via:
        x = 8 if outside_top else 4
        box(cell, "via3", (x, 4, x + 0.26, 4.26))
        box(cell, "m3", (x - 0.50, 3.50, x + 0.76, 4.76))
    return cell


def mim_length_mark(
    mark: str = "edge", fuse: str = "", place: str = "over"
) -> gdstk.Cell:
    """A 6 x 5 um MIM top plate on its Metal4 bottom plate, with MIM_L_MK
    as `mark` says: "edge", 0.1 um deep along its bottom edge, as the PDK's
    generator draws it; "wide", past both ends of the edge; "outside", the
    same strip below the edge, abutting it; "whole", over the whole plate;
    "short", 5 nm short of the edge's end; "inset", 5 nm above the edge;
    "middle", across the middle of the plate; or "none". `fuse` names a
    fuse mark ("efuse_mk" or "plfuse"), whose area the PDK's LVS takes for
    no MIM, `place`d "over" the whole plate, "touching" its right edge from
    outside, or over its right half ("partial")."""
    cell = gdstk.Cell("mim_length_mark")
    box(cell, "m4", (0, 0, 10, 10))
    box(cell, "fusetop", (1, 1, 7, 6))
    box(cell, "cap_mk", (1, 1, 7, 6))
    marks = {
        "edge": (1, 1, 7, 1.1),
        "wide": (0.5, 1, 7.5, 1.1),
        "outside": (1, 0.9, 7, 1),
        "whole": (1, 1, 7, 6),
        "short": (1, 1, 6.995, 1.1),
        "inset": (1, 1.005, 7, 1.105),
        "middle": (1, 3, 7, 3.1),
    }
    if mark != "none":
        box(cell, "mim_l_mk", marks[mark])
    if fuse:
        places = {
            "over": (0.5, 0.5, 7.5, 6.5),
            "touching": (7, 1, 8, 6),
            "partial": (4, 0.5, 7.5, 6.5),
        }
        box(cell, fuse, places[place])
    return cell


def poly_contact_line(pad: bool = False, pad_excess: float | None = None) -> gdstk.Cell:
    cell = gdstk.Cell("poly_contact_line")
    box(cell, "poly", (0, 0, 0.36, 0.75))
    excess = pad_excess if pad_excess is not None else (0.10 if pad else 0)
    box(cell, "poly", (-excess, 0.30, 0.36 + excess, 0.89))
    box(cell, "contact", (0.07, 0.60, 0.29, 0.82))
    box(cell, "m1", (-0.10, 0.40, 0.46, 1.02))
    return cell


def comp_u(mouth: float) -> gdstk.Cell:
    cell = gdstk.Cell("comp_u")
    left = 0.50
    right = left + mouth
    number, datatype = LAYERS["comp"]
    cell.add(
        gdstk.Polygon(
            [
                (0, 0),
                (2, 0),
                (2, 2),
                (right, 2),
                (right, 0.8),
                (left, 0.8),
                (left, 2),
                (0, 2),
            ],
            layer=number,
            datatype=datatype,
        )
    )
    box(cell, "nplus", (-0.25, -0.25, 2.25, 2.25))
    box(cell, "comp", (5, 0, 6, 1))
    box(cell, "pplus", (4.80, -0.20, 6.20, 1.20))
    return cell


def comp_step() -> gdstk.Cell:
    cell = gdstk.Cell("comp_step")
    number, datatype = LAYERS["comp"]
    cell.add(
        gdstk.Polygon(
            [
                (0, 0),
                (3, 0),
                (3, 2),
                (1.80, 2),
                (1.80, 1.60),
                (1.76, 1.60),
                (1.76, 1.20),
                (0, 1.20),
            ],
            layer=number,
            datatype=datatype,
        )
    )
    box(cell, "nplus", (-0.25, -0.25, 3.25, 2.25))
    box(cell, "comp", (5, 0, 6, 1))
    box(cell, "pplus", (4.80, -0.20, 6.20, 1.20))
    return cell


def salicide_edge(extension: float) -> gdstk.Cell:
    cell = gdstk.Cell("salicide_edge")
    box(cell, "poly", (0, 0, 3, 3))
    box(cell, "sab", (-extension, -extension, 3 + extension, 3 + extension))
    return cell


def dummy_row(marker: str, side: float, row: bool = False) -> gdstk.Cell:
    cell = gdstk.Cell("dummy_row")
    box(cell, marker, (0, 0, side, side))
    x = side + 2
    box(cell, "comp", (x, 20, x + 2, 21))
    box(cell, "nplus", (x - 0.25, 19.75, x + 2.25, 21.25))
    box(cell, "poly", (x + 0.75, 19.70, x + 1.05, 21.30))
    box(cell, "comp", (x + 5, 20, x + 6, 21))
    box(cell, "pplus", (x + 4.80, 19.80, x + 6.20, 21.20))
    if row:
        box(cell, "comp", (side + 0.5, 19, side + 1.5, 22))
        box(cell, "pplus", (side + 0.3, 18.8, side + 1.7, 22.2))
        box(cell, "contact", (side + 0.89, 20.39, side + 1.11, 20.61))
        box(cell, "m1", (side + 0.50, 20, side + 1.50, 21))
    return cell


def shape_guideline(rule: str, bad: bool = True) -> gdstk.Cell:
    cell = gdstk.Cell("shape_guideline")
    if rule == "SH.3":
        # The shoulder is a concave COMP corner at (2, 1).
        number, datatype = LAYERS["comp"]
        cell.add(
            gdstk.Polygon(
                [(0, 0), (3, 0), (3, 1), (2, 1), (2, 3), (0, 3)],
                layer=number,
                datatype=datatype,
            )
        )
        x = 1.95 if bad else 1.30
        box(cell, "poly", (x, -0.3, x + 0.3, 3.3))
        box(cell, "nplus", (-0.25, -0.25, 3.25, 3.25))
    elif rule == "SH.4":
        box(cell, "comp", (0, 0, 6, 3))
        if bad:
            number, datatype = LAYERS["poly"]
            cell.add(
                gdstk.Polygon(
                    [
                        (2, -0.4),
                        (2.8, -0.4),
                        (2.8, 0.8),
                        (3.3, 1.3),
                        (3.3, 3.4),
                        (2, 3.4),
                    ],
                    layer=number,
                    datatype=datatype,
                )
            )
        else:
            box(cell, "poly", (2, -0.4, 2.8, 3.4))
        box(cell, "nplus", (-0.3, -0.3, 6.3, 3.3))
    elif rule == "SH.7":
        # A single active ring with a true interior hole.
        number, datatype = LAYERS["comp"]
        outer = gdstk.rectangle((0, 0), (6, 6))
        if bad:
            inner = gdstk.rectangle((2, 2), (4, 4))
            cell.add(
                *gdstk.boolean(
                    outer,
                    inner,
                    "not",
                    layer=number,
                    datatype=datatype,
                )
            )
        else:
            box(cell, "comp", (0, 0, 6, 6))
        box(cell, "poly", (0.8, -0.4, 1.2, 6.4))
        box(cell, "nplus", (-0.3, -0.3, 6.3, 6.3))
    elif rule == "SH.8":
        box(cell, "comp", (0, 0, 2, 2))
        if bad:
            box(cell, "comp", (2, 0.8, 2.5, 1.2))
            box(cell, "contact", (2.14, 0.89, 2.36, 1.11))
            box(cell, "m1", (2.04, 0.79, 2.46, 1.21))
        else:
            box(cell, "contact", (0.89, 0.89, 1.11, 1.11))
            box(cell, "m1", (0.79, 0.79, 1.21, 1.21))
        box(cell, "nplus", (-0.25, -0.25, 2.75, 2.25))
    elif rule == "SH.9":
        number, datatype = LAYERS["poly"]
        outline = (
            [(0, 0), (2, 0), (2, 4), (0, 4)]
            if not bad
            else [(0, 0), (2, 0), (2, 2), (3, 2), (3, 4), (0, 4)]
        )
        cell.add(gdstk.Polygon(outline, layer=number, datatype=datatype))
        box(cell, "sab", (-0.4, -0.4, 3.4, 4.4))
        box(cell, "pplus", (-0.4, -0.4, 3.4, 4.4))
        box(cell, "res_mk", (-0.2, -0.2, 3.2, 4.2))
    else:
        raise ValueError(rule)
    if rule in ("SH.3", "SH.4", "SH.7", "SH.8"):
        box(cell, "comp", (8, 0, 9, 1))
        box(cell, "pplus", (7.8, -0.2, 9.2, 1.2))
    return cell


def shape_on_main_strip(straddle: bool = False) -> gdstk.Cell:
    cell = gdstk.Cell("shape_on_main_strip")
    box(cell, "comp", (0, 0, 2, 2))
    box(cell, "comp", (2, 0.8, 2.5, 1.2))
    left = 1.89 if straddle else 1.65
    box(cell, "contact", (left, 0.89, left + 0.22, 1.11))
    box(cell, "m1", (left - 0.10, 0.79, left + 0.32, 1.21))
    box(cell, "nplus", (-0.25, -0.25, 2.75, 2.25))
    box(cell, "comp", (8, 0, 9, 1))
    box(cell, "pplus", (7.8, -0.2, 9.2, 1.2))
    return cell


def gmcell_cover(cell: gdstk.Cell) -> gdstk.Cell:
    cell.name = "gmcell_cover"
    bounds = cell.bounding_box()
    assert bounds is not None
    (x0, y0), (x1, y1) = bounds
    box(cell, "gmcell", (x0 - 1, y0 - 1, x1 + 1, y1 + 1))
    return cell


def pp_outside_near_well() -> gdstk.Cell:
    cell = gdstk.Cell("pp_outside_near_well")
    box(cell, "nwell", (0, 0, 10, 10))
    box(cell, "comp", (8.85, 4, 9.85, 5))
    box(cell, "nplus", (8.65, 3.80, 10.01, 5.20))
    box(cell, "pplus", (10, 4, 10.5, 5))
    return cell


def implant_well_case(implant: str, extension: float) -> gdstk.Cell:
    cell = gdstk.Cell("implant_well_case")
    box(cell, "nwell", (0, 0, 10, 10))
    if implant == "nplus":
        box(cell, "comp", (2, 0.48, 4, 1.48))
        box(cell, "nplus", (1.8, 0.48 - extension, 4.2, 1.68))
    else:
        box(cell, "comp", (2, -1.48, 4, -0.48))
        box(cell, "pplus", (1.8, -1.68, 4.2, -0.48 + extension))
    return cell


def jogged_implant_well_case(implant: str, extension: float) -> gdstk.Cell:
    """One implant half has the tested extension; the other has 0.2 um."""
    cell = gdstk.Cell("jogged_implant_well_case")
    box(cell, "nwell", (0, 0, 10, 10))
    if implant == "nplus":
        box(cell, "comp", (2, 0.48, 4, 1.48))
        box(cell, "nplus", (1.8, 0.48 - extension, 3.0, 1.68))
        box(cell, "nplus", (3.0, 0.28, 4.2, 1.68))
    else:
        box(cell, "comp", (2, -1.48, 4, -0.48))
        box(cell, "pplus", (1.8, -1.68, 3.0, -0.48 + extension))
        box(cell, "pplus", (3.0, -1.68, 4.2, -0.28))
    return cell


def butted_edge(short: float) -> gdstk.Cell:
    cell = gdstk.Cell("butted_edge")
    box(cell, "comp", (0, 0, 4, 2))
    n_number, n_type = LAYERS["nplus"]
    p_number, p_type = LAYERS["pplus"]
    cell.add(
        gdstk.Polygon(
            [
                (-0.3, -0.2),
                (2, -0.2),
                (2, short),
                (2.5, short),
                (2.5, 2.2),
                (-0.3, 2.2),
            ],
            layer=n_number,
            datatype=n_type,
        )
    )
    cell.add(
        gdstk.Polygon(
            [(2, -0.2), (4.3, -0.2), (4.3, 2.2), (2.5, 2.2), (2.5, short), (2, short)],
            layer=p_number,
            datatype=p_type,
        )
    )
    return cell


def disjoint_butted_edges(short: float) -> gdstk.Cell:
    """Two disjoint short butting edges, each on a wide COMP."""
    cell = gdstk.Cell("disjoint_butted_edges")
    for offset in (0, 8):
        for polygon in butted_edge(short).polygons:
            cell.add(polygon.copy().translate(offset, 0))
    return cell


def butted_other(implant: str, gap: float, well: bool = False) -> gdstk.Cell:
    cell = butted_edge(0.300)
    cell.name = "butted_other"
    if implant == "nplus":
        right = -0.3 - gap
        box(cell, "comp", (right - 1, 0.5, right, 1.5))
        overlap = 0.20 if well else 0.03
        box(
            cell,
            "pplus",
            (right - 1 - overlap, 0.5 - overlap, right + overlap, 1.5 + overlap),
        )
    else:
        left = 4.3 + gap
        box(cell, "comp", (left, 0.5, left + 1, 1.5))
        box(cell, "nplus", (left - 0.20, 0.30, left + 1.20, 1.70))
    if well:
        box(cell, "nwell", (-3, -1, 7, 3))
    return cell


def butted_near_well(implant: str, gap: float) -> gdstk.Cell:
    if implant == "nplus":
        cell = butted_edge(0.300)
        cell.name = "butted_near_well"
        box(cell, "nplus", (-0.525, -0.2, -0.3, 2.2))
        right = -0.525 - gap
        box(cell, "comp", (right - 1, 0.5, right, 1.5))
        box(cell, "pplus", (right - 1.20, 0.30, right + 0.20, 1.70))
        box(cell, "nwell", (-0.45, -1, 7, 3))
    else:
        cell = butted_edge(0.300)
        cell.name = "butted_near_well"
        left = 4.3 + gap
        box(cell, "comp", (left, 0.5, left + 0.22, 1.5))
        box(cell, "nplus", (left - 0.16, 0.34, left + 0.38, 1.66))
        box(cell, "nwell", (-1, -1, 4.8, 3))
    return cell


def second_butt(
    implant: str, gap: float, well: bool = False, near: bool = False
) -> gdstk.Cell:
    """Butt the nearby opposite active to a new implant at its far edge."""
    cell = butted_edge(0.300)
    cell.name = "second_butt"
    if implant == "nplus":
        if near:
            box(cell, "nplus", (-0.525, -0.2, -0.3, 2.2))
        right = (-0.525 if near else -0.3) - gap
        far_edge = right - 1.0
        box(cell, "comp", (far_edge - 1, 0.5, right, 1.5))
        box(cell, "nplus", (far_edge - 1.2, 0.3, far_edge, 1.7))
        box(cell, "pplus", (far_edge, 0.3, right + 0.2, 1.7))
        if near:
            box(cell, "nwell", (-0.45, -1, 7, 3))
    else:
        left = 4.3 + gap
        if near:
            # Keep the second butt deep inside Nwell: PP.11 forbids a
            # butt within 0.43 um of its edge, where PP.3c.II is read.
            box(cell, "comp", (left, 0.5, left + 0.30, 3.5))
            box(cell, "comp", (4.0, 3.0, left + 0.30, 3.5))
            box(cell, "comp", (3.0, 3.0, 4.0, 3.5))
            box(cell, "nplus", (left - 0.16, 0.34, left + 0.46, 3.7))
            box(cell, "nplus", (4.0, 2.8, left + 0.46, 3.7))
            box(cell, "pplus", (2.8, 2.8, 4.0, 3.7))
            box(cell, "nwell", (-1, -1, 4.88, 5))
            return cell
        far_edge = left + (0.25 if near else 1.0)
        box(cell, "comp", (left, 0.5, far_edge + 1, 1.5))
        box(cell, "nplus", (left - 0.2, 0.3, far_edge, 1.7))
        box(cell, "pplus", (far_edge, 0.3, far_edge + 1.2, 1.7))
    if well and not near:
        box(cell, "nwell", (-3, -1, 7, 3))
    return cell


def sab_to_related_poly(space: float) -> gdstk.Cell:
    cell = gdstk.Cell("sab_to_related_poly")
    box(cell, "poly", (0, 0, 3, 2))
    box(cell, "sab", (-0.3, -0.3, 3.3, 2.3))
    left = 3.3 + space
    box(cell, "poly", (left, 0, left + 3, 2))
    box(cell, "sab", (left + 0.22, -0.3, left + 2.78, 2.3))
    return cell


def field_poly_two_sabs() -> gdstk.Cell:
    """One field Poly2 body crosses two related SAB islands."""
    cell = gdstk.Cell("field_poly_two_sabs")
    box(cell, "poly", (0, 0, 8, 2))
    box(cell, "sab", (-0.3, -0.3, 3.3, 2.3))
    box(cell, "sab", (4.0, -0.3, 8.3, 2.3))
    return cell


def poly_bend(inset: float, bent: bool = True) -> gdstk.Cell:
    cell = gdstk.Cell("poly_bend")
    if bent:
        number, datatype = LAYERS["comp"]
        cell.add(
            gdstk.Polygon(
                [
                    (0, 0),
                    (4, 0),
                    (4, 2.05),
                    (1.3, 2.05),
                    (1.3, 1.7 + inset),
                    (0, 1.7 + inset),
                ],
                layer=number,
                datatype=datatype,
            )
        )
    else:
        box(cell, "comp", (0, 0, 4, 2))
    box(cell, "nplus", (-0.25, -0.25, 4.25, 2.30))
    number, datatype = LAYERS["poly"]
    if bent:
        cell.add(
            gdstk.Polygon(
                [(1, -0.3), (1.3, -0.3), (1.3, 1.7), (4.3, 1.7), (4.3, 2.3), (1, 2.3)],
                layer=number,
                datatype=datatype,
            )
        )
    else:
        box(cell, "poly", (1, -0.3, 1.3, 2.3))
    box(cell, "comp", (7, 0, 8, 1))
    box(cell, "pplus", (6.8, -0.2, 8.2, 1.2))
    return cell


def precision_body(kind: str, value: float = 0.0) -> gdstk.Cell:
    cell = gdstk.Cell("precision_body")
    box(cell, "poly", (0, 0, 1, 5))
    box(cell, "pplus", (-0.3, -0.3, 1.3, 5.3))
    if kind == "underhang":
        box(cell, "sab", (value, 0.22, 1 - value, 4.78))
    elif kind == "short_overlap":
        box(cell, "sab", (-value, 0.22, 1 + value, 4.78))
    else:
        box(cell, "sab", (-0.28, 0.22, 1.28, 4.78))
    if kind not in ("unmarked", "unmarked_neighbour"):
        if kind == "underhang":
            box(cell, "res_mk", (-0.3, -0.3, 1.3, 5.3))
        elif kind == "short_overlap":
            box(cell, "res_mk", (-value, 0.22, 1 + value, 4.78))
        else:
            box(cell, "res_mk", (-0.28, 0.22, 1.28, 4.78))
    if kind in ("space", "unmarked_neighbour"):
        left = 1 + value
        box(cell, "poly", (left, 0, left + 3, 1))
        box(cell, "sab", (left + 0.22, -0.3, left + 2.78, 1.3))
    return cell


def slanted_precision_body(underhang: bool) -> gdstk.Cell:
    """A straight 45-degree resistor with SAB narrower than its Poly2."""
    cell = gdstk.Cell("slanted_precision_body")
    number, datatype = LAYERS["poly"]
    cell.add(
        gdstk.Polygon(
            [(0, 0), (-0.8, 0.8), (3.2, 4.8), (4, 4)],
            layer=number,
            datatype=datatype,
        )
    )
    number, datatype = LAYERS["sab"]
    points = (
        [(-0.56, -0.24), (-1.04, 0.24), (3.76, 5.04), (4.24, 4.56)]
        if underhang
        else [(0.44, -0.04), (-0.84, 1.24), (2.76, 4.84), (4.04, 3.56)]
    )
    cell.add(gdstk.Polygon(points, layer=number, datatype=datatype))
    box(cell, "pplus", (-1.5, -1, 5, 5.5))
    box(cell, "res_mk", (-1.5, -1.5, 5.5, 5.5))
    return cell


def high_res_body(kind: str, value: float = 0.0) -> gdstk.Cell:
    cell = gdstk.Cell("high_res_body")
    box(cell, "poly", (0, 0, 1.2, 5))
    box(cell, "pplus", (-0.3, -0.3, 1.5, 0.32))
    box(cell, "pplus", (-0.3, 4.68, 1.5, 5.3))
    if kind == "underhang":
        box(cell, "sab", (value, 0.22, 1.2 - value, 4.78))
    elif kind == "one_side":
        box(cell, "sab", (value, 0.22, 1.48, 4.78))
    else:
        box(cell, "sab", (-0.28, 0.22, 1.48, 4.78))
    box(cell, "resistor", (-0.4, -0.4, 2.2 if kind == "overlap" else 1.6, 5.4))
    if kind not in ("unmarked", "unmarked_space"):
        if kind in ("underhang", "one_side"):
            box(cell, "res_mk", (-0.4, -0.4, 1.6, 5.4))
        else:
            box(cell, "res_mk", (-0.28, 0.32, 1.48, 4.68))
    if kind in ("space", "unmarked_space"):
        left = 1.6 + value
        box(cell, "poly", (left, 0, left + 3, 1))
        box(cell, "sab", (left + 0.22, -0.3, left + 2.78, 1.3))
    if kind == "overlap":
        box(cell, "poly", (1.785, 2, 2.185, 3))
    return cell


def via_line(
    level: int, pad_width: float | None = None, pad_shift: float = 0.0
) -> gdstk.Cell:
    cell = gdstk.Cell("via_line")
    lower, upper = ("m1", "m2", "m3", "m4", "m5")[level - 1 : level + 1]
    box(cell, lower, (0, 0, 0.4, 0.75))
    if pad_width is not None:
        box(
            cell,
            lower,
            (0.46 - pad_width + pad_shift, 0.3, 0.46 + pad_shift, 0.92),
        )
    else:
        box(cell, lower, (0, 0.3, 0.4, 0.92))
    box(cell, upper, (-0.4, 0.3, 0.8, 1.2))
    box(cell, f"via{level}", (0.07, 0.60, 0.33, 0.86))
    return cell


def compound_gate_pair(space: float, connected: bool = True) -> gdstk.Cell:
    """Two gates separated by a notch, with or without a COMP path below it."""
    cell = gdstk.Cell("compound_gate_pair")
    comp_number, comp_type = LAYERS["comp"]
    cell.add(
        *gdstk.boolean(
            gdstk.rectangle((0, 0), (3, 1)),
            gdstk.rectangle((0.80, 0 if not connected else 0.55), (0.90, 1)),
            "not",
            layer=comp_number,
            datatype=comp_type,
        )
    )
    box(cell, "poly", (0.40, -0.30, 0.70, 1.30))
    box(cell, "poly", (0.70 + space, -0.30, 1.00 + space, 1.30))
    return cell


def pl3b_field_slot(medium_voltage: bool = False) -> gdstk.Cell:
    """Reviewer U-shaped COMP, with the 255 nm gate gap in field."""
    cell = gdstk.Cell("pl3b_slot_mv" if medium_voltage else "pl3b_slot")
    number, datatype = LAYERS["comp"]
    cell.add(
        gdstk.Polygon(
            [
                (0, 0),
                (2.25, 0),
                (2.25, 3),
                (1.25, 3),
                (1.25, 0.5),
                (1, 0.5),
                (1, 3),
                (0, 3),
            ],
            layer=number,
            datatype=datatype,
        )
    )
    box(cell, "nplus", (-0.3, -0.3, 2.55, 3.3))
    box(cell, "poly", (-0.3, 1.5, 1, 1.8))
    box(cell, "poly", (1.255, 1.5, 2.55, 1.8))
    if medium_voltage:
        box(cell, "dualgate", (-0.4, -0.4, 2.65, 3.4))
    return cell


def open_transistor_loop(three_gates: bool = True) -> gdstk.Cell:
    cell = comp_u(1.000)
    cell.name = "open_transistor_loop"
    box(cell, "poly", (-0.3, 1.25, 0.8, 1.55))
    box(cell, "poly", (1.2, 1.25, 2.3, 1.55))
    if three_gates:
        box(cell, "poly", (0.85, -0.3, 1.15, 1.1))
    return cell


def wide_comp_tab(contact_on_tab: bool = True) -> gdstk.Cell:
    cell = gdstk.Cell("wide_comp_tab")
    box(cell, "comp", (0, 0, 2, 2))
    box(cell, "comp", (2, 0.8, 2.5, 1.2))
    box(cell, "nplus", (-0.25, -0.25, 2.75, 2.25))
    x = 2.14 if contact_on_tab else 0.89
    box(cell, "contact", (x, 0.89, x + 0.22, 1.11))
    box(cell, "m1", (x - 0.12, 0.77, x + 0.34, 1.23))
    return cell


def wide_via_line(line_width: float, pad_excess: float) -> gdstk.Cell:
    cell = gdstk.Cell("wide_via_line")
    center = line_width / 2
    box(cell, "m1", (0, 0, line_width, 0.75))
    box(cell, "m1", (-pad_excess, 0.30, line_width + pad_excess, 0.92))
    box(cell, "m2", (-0.3, 0.3, line_width + 0.3, 1.1))
    box(cell, "via1", (center - 0.13, 0.60, center + 0.13, 0.86))
    return cell


def wide_poly_contact_line(line_width: float, pad_excess: float) -> gdstk.Cell:
    cell = gdstk.Cell("wide_poly_contact_line")
    center = line_width / 2
    box(cell, "poly", (0, 0, line_width, 0.75))
    box(cell, "poly", (-pad_excess, 0.30, line_width + pad_excess, 0.89))
    box(cell, "contact", (center - 0.11, 0.60, center + 0.11, 0.82))
    box(cell, "m1", (-0.2, 0.3, line_width + 0.2, 1.02))
    return cell


def dummy_row_farther(marker: str, side: float) -> gdstk.Cell:
    cell = dummy_row(marker, side, row=True)
    # Behind the first channel, beyond a row that covers only y=19..22.
    x = side + 12
    box(cell, "comp", (x, 22.5, x + 2, 23.5))
    box(cell, "nplus", (x - 0.25, 22.25, x + 2.25, 23.75))
    box(cell, "poly", (x + 0.75, 22.20, x + 1.05, 23.80))
    return cell


def dummy_row_split(marker: str, side: float) -> gdstk.Cell:
    cell = dummy_row(marker, side)
    for bottom, top in ((15, 18), (22, 25)):
        box(cell, "comp", (side + 0.5, bottom, side + 1.5, top))
        box(cell, "pplus", (side + 0.3, bottom - 0.2, side + 1.7, top + 0.2))
        y = (bottom + top) / 2
        box(cell, "contact", (side + 0.89, y - 0.11, side + 1.11, y + 0.11))
        box(cell, "m1", (side + 0.5, y - 0.3, side + 1.5, y + 0.3))
    return cell


def dcf_review_row(kind: str, marker: str = "ndmy", fill_gap: float = 3) -> gdstk.Cell:
    """Ring, L leg, 3 um fill pitch, strip and missing-row controls."""
    name = "dcf_" + kind
    if kind == "fill" and fill_gap != 3:
        name += "_gap" + str(fill_gap).replace(".", "p")
    cell = gdstk.Cell(name)
    box(cell, marker, (0, 0, 80.005, 80.005))
    box(cell, "comp", (100, 20, 102, 30 if kind in ("fill", "strip") else 21))
    box(
        cell,
        "nplus",
        (99.75, 19.75, 102.25, 30.25 if kind in ("fill", "strip") else 21.25),
    )
    box(
        cell,
        "poly",
        (100.75, 19.7, 101.05, 30.3 if kind in ("fill", "strip") else 21.3),
    )
    if kind == "ring":
        for layer, outer, inner in (
            ("comp", (-3, -3, 83, 83), (-2, -2, 82, 82)),
            ("pplus", (-3.2, -3.2, 83.2, 83.2), (-1.8, -1.8, 81.8, 81.8)),
        ):
            number, datatype = LAYERS[layer]
            cell.add(
                *gdstk.boolean(
                    gdstk.rectangle(outer[:2], outer[2:]),
                    gdstk.rectangle(inner[:2], inner[2:]),
                    "not",
                    layer=number,
                    datatype=datatype,
                )
            )
        box(cell, "contact", (82.39, 40, 82.61, 40.22))
    elif kind == "lrow":
        for layer, coordinates in (
            (
                "comp",
                [(82.5, 19), (83.5, 19), (83.5, 90), (200, 90), (200, 91), (82.5, 91)],
            ),
            (
                "pplus",
                [
                    (82.3, 18.8),
                    (83.7, 18.8),
                    (83.7, 89.8),
                    (200.2, 89.8),
                    (200.2, 91.2),
                    (82.3, 91.2),
                ],
            ),
        ):
            number, datatype = LAYERS[layer]
            cell.add(gdstk.Polygon(coordinates, layer=number, datatype=datatype))
        box(cell, "contact", (82.89, 20.39, 83.11, 20.61))
    elif kind == "fill":
        y = 0.0
        while y < 82:
            box(cell, "dummy_comp", (90, y, 95, y + 5))
            y += 5 + fill_gap
    elif kind == "strip":
        box(cell, "dummy_comp", (90, -5, 91, 90))
    return cell


def dcf_distance(marker: str, separation: float) -> gdstk.Cell:
    cell = gdstk.Cell("dcf_distance_" + str(separation).replace(".", "p"))
    side = 80.005
    box(cell, marker, (0, 0, side, side))
    x = side + separation
    box(cell, "comp", (x, 20, x + 2, 21))
    box(cell, "nplus", (x - 0.25, 19.75, x + 2.25, 21.25))
    box(cell, "poly", (x + 0.75, 19.7, x + 1.05, 21.3))
    return cell


def sh3_review(kind: str, width: float = 0.4) -> gdstk.Cell:
    if kind.endswith("_turned"):
        cell = sh3_review(kind.removesuffix("_turned"), width)
        cell.name = "sh3_" + kind
        for polygon in cell.polygons:
            polygon.rotate(math.pi / 2)
        return cell
    name = "sh3_" + kind
    if kind == "end_width":
        name = f"sh3_end_w{round(width * 10):02d}"
    elif kind == "control":
        name = "sh3_ctrl"
    cell = gdstk.Cell(name)
    number, datatype = LAYERS["comp"]
    # The gate's right edge is at x = 1.3: a step 0.3 um past it, on it,
    # and one 5 nm grid step past it.
    steps = {"far_step": 1.6, "edge_step": 1.3, "near_step": 1.305}
    if kind in steps:
        x = steps[kind]
        cell.add(
            gdstk.Polygon(
                [(0, 0), (3, 0), (3, 0.6), (x, 0.6), (x, 1), (0, 1)],
                layer=number,
                datatype=datatype,
            )
        )
        box(cell, "poly", (1, -0.3, 1.3, 1.3))
    elif kind == "shared_step":
        # Two gates of unequal width on one COMP, its step between them
        # 0.44 um from the wider gate.
        cell.add(
            gdstk.Polygon(
                [(0, 0), (3.2, 0), (3.2, 0.6), (1.74, 0.6), (1.74, 1), (0, 1)],
                layer=number,
                datatype=datatype,
            )
        )
        box(cell, "poly", (1, -0.3, 1.3, 1.3))
        box(cell, "poly", (2.2, -0.3, 2.5, 0.9))
    elif kind == "offset":
        cell.add(
            gdstk.Polygon(
                [
                    (0, 0),
                    (1.15, 0),
                    (1.15, 0.2),
                    (3, 0.2),
                    (3, 1.2),
                    (1.15, 1.2),
                    (1.15, 1),
                    (0, 1),
                ],
                layer=number,
                datatype=datatype,
            )
        )
        box(cell, "poly", (1, -0.3, 1.3, 1.5))
    else:
        xend = 1.5 if kind == "end_width" else 1.2 if kind == "end" else 3
        box(cell, "comp", (0, 0, xend, width if kind == "end_width" else 1))
        if kind == "end_width":
            box(cell, "poly", (1, -0.3, 2, width + 0.3))
        else:
            box(cell, "poly", (1, -0.3, 1.3, 1.3))
    return cell


def sh7_one_arm() -> gdstk.Cell:
    cell = gdstk.Cell("sh7_onearm")
    number, datatype = LAYERS["comp"]
    cell.add(
        gdstk.Polygon(
            [
                (0, 0),
                (2, 0),
                (2, 6),
                (1.5, 6),
                (1.5, 0.8),
                (0.5, 0.8),
                (0.5, 6),
                (0, 6),
            ],
            layer=number,
            datatype=datatype,
        )
    )
    for y in (2, 3, 4):
        box(cell, "poly", (-0.3, y, 0.8, y + 0.3))
    return cell


def sh8_tab(width: float, body_width: float = 2) -> gdstk.Cell:
    if body_width == 10:
        name = "sh8_bigtab"
    elif width == 0.4:
        name = "sh8_min"
    else:
        name = "sh8_tab_" + str(width).replace(".", "p")
    cell = gdstk.Cell(name)
    center = body_width / 2
    length = 3 if body_width == 10 else 0.5
    offset = 1.39 if body_width == 10 else 0.14
    box(cell, "comp", (0, 0, body_width, body_width))
    box(
        cell,
        "comp",
        (body_width, center - width / 2, body_width + length, center + width / 2),
    )
    box(
        cell,
        "contact",
        (body_width + offset, center - 0.11, body_width + offset + 0.22, center + 0.11),
    )
    return cell


def sh8_long_thin_tab() -> gdstk.Cell:
    """Reviewer's 0.6 um tab on a 1 by 30 um COMP strip."""
    cell = gdstk.Cell("sh8_long")
    box(cell, "comp", (0, 0, 1, 30))
    box(cell, "comp", (1, 14.7, 1.5, 15.3))
    box(cell, "contact", (1.12, 14.89, 1.34, 15.11))
    return cell


def sh9_contact_column(partial: bool) -> gdstk.Cell:
    """Type-c head: a lone contact versus a column across the strip."""
    cell = gdstk.Cell("sh9_contact_column")
    box(cell, "poly", (0, 0, 5, 2))
    box(cell, "sab", (-0.3, -0.3, 5.3, 2.3))
    box(cell, "res_mk", (-0.3, -0.3, 5.3, 2.3))
    for x in (0.2, 4.58):
        for y in (0.89,) if partial and x == 0.2 else (0.2, 0.89, 1.58):
            box(cell, "contact", (x, y, x + 0.22, y + 0.22))
    return cell


def sh9_contact_step() -> gdstk.Cell:
    """Types a/b: a narrow section joins a wider contacted head."""
    cell = gdstk.Cell("sh9_contact_step")
    number, datatype = LAYERS["poly"]
    cell.add(
        gdstk.Polygon(
            [(0, 0), (3, 0), (3, 0.7), (5, 0.7), (5, 1.3), (3, 1.3), (3, 2), (0, 2)],
            layer=number,
            datatype=datatype,
        )
    )
    box(cell, "sab", (-0.3, -0.3, 5.3, 2.3))
    box(cell, "res_mk", (-0.3, -0.3, 5.3, 2.3))
    box(cell, "contact", (2.8, 0.89, 3.02, 1.11))
    return cell
