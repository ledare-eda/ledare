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
    "res_mk": (110, 5),
    "ndmy": (111, 5),
    "cap_mk": (117, 5),
    "dummy_comp": (22, 4),
    "m1_dummy": (34, 4),
    "m2_dummy": (36, 4),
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
}


def box(cell: gdstk.Cell, layer: str, rect: tuple[float, float, float, float]) -> None:
    x0, y0, x1, y1 = rect
    number, datatype = LAYERS[layer]
    cell.add(gdstk.rectangle((x0, y0), (x1, y1), layer=number, datatype=datatype))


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
    library.add(child)
    library.new_cell("fixture").add(
        gdstk.Reference(child, rotation=math.radians(rotation), x_reflection=mirror)
    )
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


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


def dense_gate_pair(wider_region_closer: bool) -> gdstk.Cell:
    """DFM.11's layout-b and layout-c gate-spacing alternatives."""
    cell = gdstk.Cell("dense_gate_pair")
    box(cell, "comp", (0, 0, 10, 10))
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
                (2, high),
                (3, low),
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
                (7, low),
                (8, high),
                (8, 10.5),
                (7.6, 10.5),
                (7.6, high),
                (6.6, low),
            ],
            layer=number,
            datatype=datatype,
        )
    )
    return cell


def bus_turns(
    level: int, square: bool, count: int = 3, nonparallel: bool = False
) -> gdstk.Cell:
    """Three nested right-angle bus turns or their mitered alternative."""
    cell = gdstk.Cell("bus_turns")
    number, datatype = LAYERS[f"m{level}"]
    for index in range(count):
        x = float(index)
        y = 8.0 - 2.0 * index
        points: list[tuple[float, float]] = [(x, 0), (x + 0.5, 0)]
        if square:
            points += [(x + 0.5, y), (10, y)]
        else:
            points += [(x + 0.5, y - 0.5), (x + 1, y), (10, y)]
        points += [(10, y + 0.5), (x, y + 0.5)]
        if nonparallel and index == count - 1:
            points = [(10 - px, py) for px, py in points]
        cell.add(gdstk.Polygon(points, layer=number, datatype=datatype))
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
    if via:
        x = 8 if outside_top else 4
        box(cell, "via3", (x, 4, x + 0.26, 4.26))
        box(cell, "m3", (x - 0.50, 3.50, x + 0.76, 4.76))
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
    if kind != "unmarked":
        if kind in ("underhang", "one_side"):
            box(cell, "res_mk", (-0.4, -0.4, 1.6, 5.4))
        else:
            box(cell, "res_mk", (-0.28, 0.32, 1.48, 4.68))
    if kind == "space":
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
