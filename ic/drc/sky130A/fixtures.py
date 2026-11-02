"""Hand-drawn fixtures of individual gaps in the running PDK decks."""

from __future__ import annotations

import datetime
import math
from pathlib import Path

import gdstk

LAYERS = {
    "well": (64, 20),
    "diff": (65, 20),
    "tap": (65, 44),
    "poly": (66, 20),
    "res": (66, 13),
    "licon": (66, 44),
    "li": (67, 20),
    "m1": (68, 20),
    "m2": (69, 20),
    "m3": (70, 20),
    "m4": (71, 20),
    "cap": (89, 44),
    "nsdm": (93, 44),
    "psdm": (94, 20),
    "npc": (95, 20),
    "rpm": (86, 20),
}


def box(cell: gdstk.Cell, layer: str, rect: tuple[float, float, float, float]) -> None:
    x0, y0, x1, y1 = rect
    number, datatype = LAYERS[layer]
    cell.add(gdstk.rectangle((x0, y0), (x1, y1), layer=number, datatype=datatype))


def write(
    path: Path,
    child: gdstk.Cell,
    rotation: int = 0,
    mirror: bool = False,
    precision: float = 1e-9,
) -> None:
    """Keep the geometry in a transformed child, rather than flatten it."""
    library = gdstk.Library(unit=1e-6, precision=precision)
    library.add(child)
    library.new_cell("fixture").add(
        gdstk.Reference(child, rotation=math.radians(rotation), x_reflection=mirror)
    )
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def contact(space: float, rpm: bool = False, active: bool = False) -> gdstk.Cell:
    cell = gdstk.Cell("contact")
    for layer, rect in (
        ("poly", (-0.08, -0.08, 0.25, 0.5)),
        ("licon", (0, 0, 0.17, 0.17)),
        ("li", (-0.08, -0.08, 0.25, 0.5)),
        ("npc", (-0.18, -0.18, 0.35, 0.6)),
        ("psdm", (0.17 + space, -0.5, 1.5 + space, 1)),
    ):
        box(cell, layer, rect)
    if rpm:
        box(cell, "rpm", (-0.6, -0.6, 0.67, 1))
    if active:
        box(cell, "tap", (0.295 + space, -0.375, 1.375 + space, 0.875))
    return cell


def contact_two_sided(space: float) -> gdstk.Cell:
    """Magic covers the right gap; the separate left PSDM has no active."""
    cell = contact(0.105, active=True)
    box(cell, "psdm", (-1.5, -0.5, -space, 1))
    return cell


def slots(space: float, ends: bool = False) -> gdstk.Cell:
    cell = gdstk.Cell("slots")
    if ends:
        # One wide terminal, two contacts aligned along their short ends.
        positions = [(0.0, 0.0), (2 + space, 0.0)]
        xmax, ymax = 4 + space, 0.19
    else:
        positions = [(0.0, 0.0), (0.0, 0.19 + space)]
        xmax, ymax = 2, 0.38 + space
    box(cell, "poly", (-0.08, -0.08, xmax + 0.08, ymax + 3))
    box(cell, "res", (-0.08, ymax + 0.5, xmax + 0.08, ymax + 2))
    box(cell, "rpm", (-0.4, -0.4, xmax + 0.4, ymax + 3.4))
    box(cell, "psdm", (-0.2, -0.2, xmax + 0.2, ymax + 3.2))
    box(cell, "npc", (-0.175, -0.175, xmax + 0.175, ymax + 0.175))
    for x, y in positions:
        box(cell, "licon", (x, y, x + 2, y + 0.19))
        box(cell, "li", (x - 0.08, y - 0.08, x + 2.08, y + 0.27))
    return cell


def npc(enclosure: float) -> gdstk.Cell:
    cell = gdstk.Cell("npc")
    box(cell, "poly", (-0.08, -0.08, 2.08, 5))
    box(cell, "res", (-0.08, 2.5, 2.08, 4))
    box(cell, "licon", (0, 0, 2, 0.19))
    box(cell, "li", (-0.08, -0.08, 2.08, 0.27))
    box(cell, "psdm", (-0.205, -0.205, 2.205, 5.125))
    box(cell, "rpm", (-0.28, -0.28, 2.28, 5.2))
    box(cell, "npc", (-0.175, -0.175, 2.08 + enclosure, 0.365))
    return cell


def resistors(
    space: float,
    ordinary: bool = False,
    generic: bool = False,
    mixed: bool = False,
) -> gdstk.Cell:
    cell = gdstk.Cell("resistors")
    first_width = 1.27 if mixed else 0.35
    for index in range(2):
        x = index * (first_width + space)
        width = first_width if index == 0 else 0.35
        box(cell, "poly", (x, 0, x + width, 8))
        if not ordinary or index == 0:
            box(
                cell,
                "res",
                (
                    x,
                    0 if generic or mixed else 2.5,
                    x + width,
                    8 if generic or mixed else 5.5,
                ),
            )
    end = first_width + 0.35 + space
    if mixed:
        box(cell, "rpm", (-0.2, -0.2, first_width + 0.2, 8.2))
    elif not generic:
        box(cell, "rpm", (-0.46, -0.2, (0.35 if ordinary else end) + 0.46, 8.2))
    box(cell, "npc", (-0.095, -0.095, end + 0.095, 8.095))
    box(cell, "psdm", (-0.125, -0.125, end + 0.125, 8.125))
    return cell


def capacitor(
    length: float = 2, under: str = "", relation: str = "cross"
) -> gdstk.Cell:
    cell = gdstk.Cell("capacitor")
    box(cell, "cap", (0, 0, 2, length))
    box(cell, "m3", (-0.2, -0.2, 2.2, length + 0.2))
    if under:
        rect = {
            "cross": (-1.0, 0.5, 3.0, 1.5),
            "inside": (0.5, 0.5, 1.5, 1.5),
            "cover": (-1.0, -1.0, 3.0, 3.0),
            "touch": (2.0, 0.5, 3.0, 1.5),
        }[relation]
        box(cell, under, rect)
        if under in ("diff", "tap"):
            x0, y0, x1, y1 = rect
            box(
                cell,
                "nsdm" if under == "diff" else "psdm",
                (x0 - 0.125, y0 - 0.125, x1 + 0.125, y1 + 0.125),
            )
        if under == "diff":
            support_tap(cell, -5, -5, False)
        if under == "well":
            tx, ty = {
                "cross": (-0.8, 0.7),
                "inside": (0.7, 0.7),
                "cover": (-0.8, -0.8),
                "touch": (2.2, 0.7),
            }[relation]
            support_tap(cell, tx, ty, True, size=0.6)
    return cell


def huge(
    metal: str,
    space: float,
    width: float = 4,
    stub: float | None = None,
    diagonal: bool = False,
    notch: bool = False,
    both: bool = False,
) -> gdstk.Cell:
    cell = gdstk.Cell("huge")
    reach = 0.28 if metal in ("m1", "m2") else 0.4
    length = reach if stub is None else stub
    box(cell, metal, (-width, -2, 0, 2))
    box(cell, metal, (-0.5, -0.5, length, 0.5))
    x, y = (length + space, 0.5 + space) if diagonal else (length + space, -0.5)
    if not both:
        box(cell, metal, (x, y, x + 1, y + 1))
    if notch:
        box(cell, metal, (x, y, x + 0.4, 4))
        box(cell, metal, (-2, 3.6, x + 0.4, 4))
        box(cell, metal, (-2, 1, -1.6, 4))
    if both:
        # The opposing feature is also in the huge halo: Magic's case.
        box(cell, metal, (-0.5, 0.5 + space, reach, 1.5 + space))
    return cell


def implant_space(space: float, active: str = "tap", well: bool = False) -> gdstk.Cell:
    cell = gdstk.Cell("implant_space")
    positive = (active == "tap") == well
    own, other = ("nsdm", "psdm") if positive else ("psdm", "nsdm")
    box(cell, active, (0, 0, 1, 1))
    box(cell, own, (-0.125, -0.125, 1.125, 1.125))
    box(cell, other, (1 + space, -0.5, 2 + space, 1.5))
    if well:
        box(cell, "well", (-1, -1, 3.5, 2.5))
        if active == "tap":
            tap_contact(cell, 0.4, 0.4)
        else:
            support_tap(cell, -0.8, -0.8, True, size=0.5)
    elif active == "diff":
        support_tap(cell, -3, -3, False)
    return cell


def implant_overlap(well: bool = False, overlap: bool = True) -> gdstk.Cell:
    cell = gdstk.Cell("implant_overlap")
    box(cell, "tap", (0, 0, 1, 1))
    box(cell, "nsdm" if well else "psdm", (-0.125, -0.125, 1.125, 1.125))
    x = 0.2 if overlap else 1.13
    box(cell, "psdm" if well else "nsdm", (x, 0.2, x + 0.6, 0.8))
    if well:
        box(cell, "well", (-1, -1, 3, 2))
        tap_contact(cell, 0.7, 0.05)
    return cell


def rpm(space: float) -> gdstk.Cell:
    cell = gdstk.Cell("rpm")
    box(cell, "rpm", (0, 0, 1.27, 2))
    box(cell, "nsdm", (1.27 + space, 0.5, 2.27 + space, 1.5))
    return cell


def tap_contact(cell: gdstk.Cell, x: float, y: float) -> None:
    box(cell, "licon", (x, y, x + 0.17, y + 0.17))
    box(cell, "li", (x - 0.08, y - 0.08, x + 0.25, y + 0.25))


def support_tap(
    cell: gdstk.Cell, x: float, y: float, well: bool, size: float = 1
) -> None:
    box(cell, "tap", (x, y, x + size, y + size))
    box(
        cell,
        "nsdm" if well else "psdm",
        (x - 0.125, y - 0.125, x + size + 0.125, y + size + 0.125),
    )
    tap_contact(cell, x + 0.15, y + 0.15)


def diagonalize(cell: gdstk.Cell) -> gdstk.Cell:
    """Rotate 45 degrees and scale by sqrt(2), retaining the 5 nm grid."""
    result = gdstk.Cell(cell.name + "_diagonal")
    for polygon in cell.polygons:
        result.add(
            gdstk.Polygon(
                [(x - y, x + y) for x, y in polygon.points],
                layer=polygon.layer,
                datatype=polygon.datatype,
            )
        )
    return result


def npc_end_merge(gap: float) -> gdstk.Cell:
    cell = gdstk.Cell("npc_end_merge")
    for x in (0, 2.16 + gap):
        box(cell, "poly", (x - 0.08, -0.08, x + 2.08, 5))
        box(cell, "res", (x - 0.08, 2.5, x + 2.08, 4))
        box(cell, "licon", (x, 0, x + 2, 0.19))
        box(cell, "li", (x - 0.08, -0.08, x + 2.08, 0.27))
    right = 4.24 + gap
    box(cell, "rpm", (-0.28, -0.28, right + 0.2, 5.2))
    box(cell, "psdm", (-0.205, -0.205, right + 0.125, 5.125))
    box(cell, "npc", (-0.175, -0.175, right + 0.095, 0.365))
    return cell


def corner_contact(step: float) -> gdstk.Cell:
    cell = contact(0.11)
    number, datatype = LAYERS["psdm"]
    cell.remove(
        *[p for p in cell.polygons if p.layer == number and p.datatype == datatype]
    )
    box(cell, "psdm", (0.17 + step, 0.17 + step, 1.17 + step, 1.17 + step))
    return cell


def diamond_rpm(space: float) -> gdstk.Cell:
    cell = rpm(space)
    number, datatype = LAYERS["nsdm"]
    cell.remove(
        *[p for p in cell.polygons if p.layer == number and p.datatype == datatype]
    )
    x = 1.27 + space
    cell.add(
        gdstk.Polygon(
            [(x, 1), (x + 0.5, 0.5), (x + 1, 1), (x + 0.5, 1.5)],
            layer=number,
            datatype=datatype,
        )
    )
    return cell


def rpm_covered() -> gdstk.Cell:
    cell = rpm(0.195)
    box(cell, "diff", (1.59, 0.625, 2.34, 1.375))
    support_tap(cell, -3, -3, False)
    return cell


def rpm_two_sided(space: float) -> gdstk.Cell:
    """Magic covers the right gap; the separate left NSDM has no active."""
    cell = rpm_covered()
    box(cell, "nsdm", (-1 - space, 0.5, -space, 1.5))
    return cell


def abutting_active() -> gdstk.Cell:
    cell = gdstk.Cell("abutting_active")
    box(cell, "diff", (0, 0, 1, 1))
    box(cell, "tap", (1, 0, 2, 1))
    box(cell, "nsdm", (-0.13, -0.13, 1, 1.13))
    box(cell, "psdm", (1, -0.13, 2.13, 1.13))
    tap_contact(cell, 1.4, 0.4)
    return cell


def diff_implant_overlap() -> gdstk.Cell:
    cell = implant_overlap(False)
    for polygon in cell.polygons:
        if polygon.layer == 65 and polygon.datatype == 44:
            polygon.datatype = 20
    return cell
