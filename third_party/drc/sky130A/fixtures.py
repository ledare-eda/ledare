# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Hand-drawn fixtures of individual gaps in the running PDK decks."""

from __future__ import annotations

import datetime
import math
from pathlib import Path

import gdstk

LAYERS = {
    "well": (64, 20),
    "dnwell": (64, 18),
    "diff": (65, 20),
    "tap": (65, 44),
    "poly": (66, 20),
    "res": (66, 13),
    "licon": (66, 44),
    "li": (67, 20),
    "m1": (68, 20),
    "mcon": (67, 44),
    "via": (68, 44),
    "m2": (69, 20),
    "via2": (69, 44),
    "m3": (70, 20),
    "via3": (70, 44),
    "m4": (71, 20),
    "via4": (71, 44),
    "m5": (72, 20),
    "cap": (89, 44),
    "nsdm": (93, 44),
    "psdm": (94, 20),
    "npc": (95, 20),
    "rpm": (86, 20),
    "uhvi": (74, 22),
    "core": (81, 4),
    "areaid_core": (81, 2),
    "areaid_st": (81, 53),
    "urpm": (79, 20),
    "lvtn": (125, 44),
    "hvtp": (78, 44),
    "hvi": (75, 20),
    "prune": (84, 44),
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
    library.add(*child.dependencies(True), child)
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
        tap_contact(cell, 0.70 + space, 0.40)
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
    box(cell, "poly", (-0.08, -0.08, xmax + 0.08, ymax + 8))
    box(cell, "res", (-0.08, ymax + 2.5, xmax + 0.08, ymax + 5.5))
    box(cell, "rpm", (-0.4, -0.4, xmax + 0.4, ymax + 8.4))
    box(cell, "psdm", (-0.2, -0.2, xmax + 0.2, ymax + 8.125))
    box(cell, "npc", (-0.175, -0.175, xmax + 0.175, ymax + 8.095))
    for x, y in positions:
        box(cell, "licon", (x, y, x + 2, y + 0.19))
        box(cell, "li", (x - 0.08, y - 0.08, x + 2.08, y + 0.27))
    return cell


def slot_square(space: float) -> gdstk.Cell:
    """A square cut in the same extended poly head as a valid slot."""
    cell = npc(0.095)
    cell.remove(*(polygon for polygon in cell.polygons if polygon.layer == 95))
    box(cell, "npc", (-0.175, -0.1, 2.175, 6.595))
    y = 0.19 + space
    box(cell, "licon", (0, y, 0.17, y + 0.17))
    box(cell, "li", (-0.08, y - 0.08, 0.25, y + 0.25))
    return cell


def offgrid_purpose(
    layer: int, purpose: int, offset: float, *, seal_ring: bool = False
) -> gdstk.Cell:
    """A valid 1 um box whose left vertices may be off the 5 nm grid."""
    cell = gdstk.Cell("offgrid_purpose")
    cell.add(
        gdstk.rectangle((offset, 0), (1 + offset, 1), layer=layer, datatype=purpose)
    )
    if purpose == 16:
        box(cell, "m1", (-0.2, -0.2, 1.2, 1.2))
    if seal_ring:
        cell.add(gdstk.rectangle((-1, -1), (2, 2), layer=81, datatype=1))
    return cell


def sloped_mask(layer: int, purpose: int, diagonal: bool) -> gdstk.Cell:
    """An allowed or forbidden slope with no acute interior corner."""
    cell = gdstk.Cell("sloped_mask")
    height, width = (3, 4) if layer == 64 else (2, 3)
    dx = 1 if diagonal else 0.3
    cell.add(
        gdstk.Polygon(
            [
                (0, 0),
                (width, 0),
                (width, height - 1),
                (width - dx, height),
                (0, height),
            ],
            layer=layer,
            datatype=purpose,
        )
    )
    if layer == 64:
        support_tap(cell, 1, 0.8, True)
    return cell


def npc(enclosure: float) -> gdstk.Cell:
    cell = gdstk.Cell("npc")
    box(cell, "poly", (-0.08, -0.08, 2.08, 6.5))
    box(cell, "res", (-0.08, 2.5, 2.08, 4))
    box(cell, "licon", (0, 0, 2, 0.19))
    box(cell, "li", (-0.08, -0.08, 2.08, 0.27))
    box(cell, "psdm", (-0.205, -0.205, 2.205, 6.625))
    box(cell, "rpm", (-0.28, -0.28, 2.28, 6.7))
    box(cell, "npc", (-0.175, -0.175, 2.08 + enclosure, 6.595))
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


def precision_resistor(
    width: float = 0.35,
    rpm_margin: float = 0.2,
    psdm_margin: float = 0.11,
    npc_margin: float = 0.095,
    extra_contact: bool = False,
) -> gdstk.Cell:
    """A high resistor strip with LI heads at both ends."""
    cell = gdstk.Cell("precision_resistor")
    box(cell, "poly", (0, 0, width, 9.4))
    box(cell, "res", (0, 3.2, width, 6.2))
    box(cell, "rpm", (-1.0, -0.2, width + rpm_margin, 9.6))
    box(cell, "psdm", (-psdm_margin, -0.125, width + psdm_margin, 9.525))
    box(cell, "npc", (-npc_margin, -0.095, width + npc_margin, 9.495))
    for y in (0.2, 7.0):
        box(cell, "licon", (0.08, y, 0.27, y + 2))
        box(cell, "li", (0, y - 0.08, 0.35, y + 2.08))
    if extra_contact:
        box(cell, "licon", (0.09, 2.75, 0.26, 2.92))
        box(cell, "li", (0, 0.12, 0.35, 3.0))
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
        if under == "tap":
            tx, ty = {
                "cross": (-0.7, 0.7),
                "inside": (0.7, 0.7),
                "cover": (-0.7, -0.7),
                "touch": (2.2, 0.7),
            }[relation]
            tap_contact(cell, tx, ty)
        if under == "well":
            tx, ty = {
                "cross": (-0.8, 0.7),
                "inside": (0.7, 0.7),
                "cover": (-0.8, -0.8),
                "touch": (2.2, 0.7),
            }[relation]
            support_tap(cell, tx, ty, True, size=0.6)
    return cell


def resistor_id_contact(overlap: bool) -> gdstk.Cell:
    """Place an extra slot over, or beyond, a valid resistor body."""
    cell = npc(0.095)
    if overlap:
        box(cell, "licon", (0, 3, 2, 3.19))
        box(cell, "li", (-0.08, 2.92, 2.08, 3.27))
        box(cell, "npc", (-0.175, 2.825, 2.175, 3.365))
    return cell


def slot_size(width: float = 0.19, length: float = 2) -> gdstk.Cell:
    """One precision-resistor head with a variable drawn slot."""
    cell = gdstk.Cell("slot_size")
    for layer, rect in (
        ("poly", (-0.08, -0.08, 2.08, 6.5)),
        ("res", (-0.08, 2.5, 2.08, 4)),
        ("licon", (0, 0, length, width)),
        ("li", (-0.08, -0.08, 2.08, 0.27)),
        ("psdm", (-0.205, -0.205, 2.205, 6.625)),
        ("rpm", (-0.28, -0.28, 2.28, 6.7)),
        ("npc", (-0.175, -0.175, 2.175, 6.595)),
    ):
        box(cell, layer, rect)
    return cell


def pin_enclosure(kind: str, outside: bool) -> gdstk.Cell:
    """A pin inside its drawing, or extending beyond one drawing edge."""
    cell = gdstk.Cell("pin_enclosure")
    box(cell, kind, (0, 0, 1, 1))
    number, _ = LAYERS[kind]
    x1 = 1.005 if outside else 0.995
    cell.add(gdstk.rectangle((0.1, 0.1), (x1, 0.9), layer=number, datatype=16))
    return cell


def licon_support(missing: str = "") -> gdstk.Cell:
    """A square poly contact with either conductor optionally absent."""
    cell = gdstk.Cell("licon_support")
    box(cell, "licon", (0, 0, 0.17, 0.17))
    if missing != "li":
        box(cell, "li", (-0.08, -0.08, 0.25, 0.25))
    if missing != "poly":
        box(cell, "poly", (-0.08, -0.08, 0.25, 0.25))
        box(cell, "npc", (-0.10, -0.10, 0.27, 0.27))
    return cell


def partial_li_contact(*, partial: bool, core: bool = False) -> gdstk.Cell:
    """A poly cut with LI short of its right edge by one grid step."""
    cell = licon_support()
    if partial:
        cell.remove(
            *(p for p in cell.polygons if (p.layer, p.datatype) == LAYERS["li"])
        )
        box(cell, "li", (-0.08, -0.08, 0.165, 0.25))
    if core:
        box(cell, "areaid_core", (-1, -1, 2, 2))
    return cell


def analog_active(
    kind: str, *, bent: bool, marker: str = "cover", butted: bool = False
) -> gdstk.Cell:
    """A single analog active rectangle or an L made of two rectangles."""
    cell = gdstk.Cell("analog_active")
    box(cell, kind, (0, 0, 2, 1))
    if bent:
        box(cell, "tap" if butted else kind, (0, 1 if butted else 0, 1, 2))
    box(
        cell,
        "nsdm" if kind == "diff" else "psdm",
        (-0.125, -0.125, 2.125, 1 if butted else 2.125),
    )
    if butted:
        box(cell, "psdm", (-0.125, 1, 1.125, 2.125))
    if marker != "none":
        bounds = (1.5, -0.5, 2.5, 2.5) if marker == "edge" else (-0.5, -0.5, 2.5, 2.5)
        cell.add(gdstk.rectangle(bounds[:2], bounds[2:], layer=81, datatype=79))
    if kind == "diff":
        support_tap(cell, -3, -3, False)
    else:
        tap_contact(cell, 1.5, 0.4)
    return cell


def fuse_on_m4(*, outside: bool, metal: bool = True) -> gdstk.Cell:
    """A met4 fuse identifier, contained or protruding by one grid step."""
    cell = gdstk.Cell("fuse_on_m4")
    if metal:
        box(cell, "m4", (0, 0, 2, 8))
    cell.add(
        gdstk.rectangle(
            (0.6, 0.4),
            (2.005 if outside else 1.4, 7.6),
            layer=71,
            datatype=17,
        )
    )
    return cell


def hvt_varactor_contact(*, overlap: bool) -> gdstk.Cell:
    """HVT varactor poly with a contact on or away from its poly tail."""
    cell = gdstk.Cell("hvt_varactor_contact")
    box(cell, "well", (0, 0, 5, 5))
    box(cell, "tap", (1, 1, 3, 3))
    box(cell, "nsdm", (0.875, 0.875, 3.125, 3.125))
    box(cell, "poly", (1.8, 0.5, 2.1, 3.5))
    box(cell, "hvtp", (1.5, 0.7, 2.3, 3.3))
    tap_contact(cell, 1.2, 1.4)
    x = 1.865 if overlap else 3.5
    box(cell, "licon", (x, 0.6, x + 0.17, 0.77))
    box(cell, "li", (x - 0.08, 0.52, x + 0.25, 0.85))
    if not overlap:
        box(cell, "poly", (x - 0.08, 0.52, x + 0.25, 0.85))
    box(cell, "npc", (x - 0.10, 0.50, x + 0.27, 0.87))
    return cell


def npc_poly_contact(enclosure: float | None, core: bool = False) -> gdstk.Cell:
    """A square poly contact whose NPC margin can be absent or short."""
    cell = gdstk.Cell("npc_poly_contact")
    box(cell, "licon", (0, 0, 0.17, 0.17))
    box(cell, "li", (-0.08, -0.08, 0.25, 0.25))
    box(cell, "poly", (-0.08, -0.08, 0.25, 0.25))
    if enclosure is not None:
        box(cell, "npc", (-enclosure, -enclosure, 0.17 + enclosure, 0.17 + enclosure))
    if core:
        cell.add(gdstk.rectangle((-1, -1), (2, 2), layer=81, datatype=2))
    return cell


def npc_gate(space: float) -> gdstk.Cell:
    """A drawn gate and a separate NPC rectangle at a selected gap."""
    cell = gdstk.Cell("npc_gate")
    box(cell, "diff", (0, 0, 1, 1))
    box(cell, "nsdm", (-0.125, -0.125, 1.125, 1.125))
    box(cell, "poly", (0.4, -0.25, 0.6, 1.25))
    box(cell, "npc", (0.6 + space, 0.3, 1.0 + space, 0.7))
    support_tap(cell, -3, -3, False)
    return cell


def poly_tap(
    overlap: bool, name: str = "poly_tap", *, uhvi: bool = False
) -> gdstk.Cell:
    """A P+ tap with poly crossing it or spaced well away from it."""
    cell = gdstk.Cell(name)
    box(cell, "tap", (0, 0, 2, 2))
    box(cell, "psdm", (-0.125, -0.125, 2.125, 2.125))
    tap_contact(cell, 0.2, 0.2)
    x0 = 0.7 if overlap else 3
    box(cell, "poly", (x0, 0.7, x0 + 1, 1.7))
    if uhvi:
        box(cell, "uhvi", (-0.5, -0.5, 2.5, 2.5))
    return cell


def poly_tap_named_child(name: str) -> gdstk.Cell:
    """A rotated exempt child and a separate parent poly/tap overlap."""
    parent = poly_tap(True, "poly_tap_parent")
    parent.add(
        gdstk.Reference(poly_tap(True, name), origin=(10, 0), rotation=math.pi / 2)
    )
    return parent


def contacted_source(
    tap_cut: bool, source_cut: bool, *, uhvi: bool = False
) -> gdstk.Cell:
    """An N+ diffusion abutting a P+ tap in the same default well."""
    cell = gdstk.Cell("contacted_source")
    box(cell, "tap", (0, 0, 1, 1))
    box(cell, "diff", (1, 0, 2, 1))
    box(cell, "psdm", (-0.125, -0.125, 1, 1.125))
    box(cell, "nsdm", (1, -0.125, 2.125, 1.125))
    if tap_cut:
        tap_contact(cell, 0.2, 0.4)
    if source_cut:
        tap_contact(cell, 1.4, 0.4)
    if uhvi:
        box(cell, "uhvi", (-0.5, -0.5, 2.5, 1.5))
    return cell


def lone_tap(contact: bool, *, uhvi: bool = False) -> gdstk.Cell:
    """A tap and implant, with an optional licon and li over it."""
    cell = gdstk.Cell("lone_tap")
    box(cell, "tap", (0, 0, 1, 1))
    box(cell, "psdm", (-0.125, -0.125, 1.125, 1.125))
    if contact:
        tap_contact(cell, 0.4, 0.4)
    if uhvi:
        box(cell, "uhvi", (-0.5, -0.5, 1.5, 1.5))
    return cell


def capacitor_without_bottom_plate(missing: bool) -> gdstk.Cell:
    """A top plate with a met3 bottom plate, or none at all."""
    cell = gdstk.Cell("capacitor_without_bottom_plate")
    box(cell, "cap", (0, 0, 2, 2))
    if not missing:
        box(cell, "m3", (-0.2, -0.2, 2.2, 2.2))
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
    else:
        tap_contact(cell, 0.4, 0.4)
    return cell


def implant_margin(
    active: str, well: bool, margin: float | None, *, zero_resistance: bool = False
) -> gdstk.Cell:
    """A drawn active and its corresponding implant, optionally absent."""
    cell = gdstk.Cell("implant_margin")
    box(cell, active, (0, 0, 1, 1))
    if margin is not None:
        implant = "psdm" if (active == "tap") != well else "nsdm"
        box(cell, implant, (-margin, -0.125, 1.125, 1.125))
    if well:
        box(cell, "well", (-2, -2, 3, 3))
        support_tap(cell, -1.5, -1.5, True, size=0.7)
    elif active == "diff":
        support_tap(cell, -3, -3, False)
    if active == "tap":
        tap_contact(cell, 0.4, 0.4)
    if zero_resistance:
        cell.add(gdstk.rectangle((-0.5, -0.5), (1.5, 1.5), layer=81, datatype=18))
    return cell


def butt_implants(
    short: bool,
    offset: float = 0,
    *,
    inside_well: bool = False,
    half: bool = False,
    n_margin: float = 0.125,
) -> gdstk.Cell:
    """N+ diffusion and P+ tap meet where their implants should meet."""
    cell = gdstk.Cell("butt_implants")
    box(cell, "diff", (0, 0, 1, 1))
    box(cell, "tap", (1, 0, 2, 1 + offset))
    n_layer = "psdm" if inside_well else "nsdm"
    if half:
        box(cell, n_layer, (-n_margin, -0.125, 1, 0.5))
        box(cell, n_layer, (-n_margin, 0.5, 0.995, 1.125))
    else:
        box(cell, n_layer, (-n_margin, -0.125, 0.995 if short else 1, 1.125))
    box(cell, "nsdm" if inside_well else "psdm", (1, -0.125, 2.125, 1.125 + offset))
    if inside_well:
        box(cell, "well", (-1, -1, 3, 3))
    tap_contact(cell, 1.4, 0.4)
    tap_contact(cell, 0.4, 0.4)
    return cell


def exempt_implant_cell(
    name: str, *, missing: bool, active: str = "diff"
) -> gdstk.Cell:
    """Named diff cell used to test the n/psd.9 source exclusions."""
    cell = implant_margin(active, False, None if missing else 0.125)
    cell.name = name
    return cell


def same_doped_butt(
    short: bool = False,
    tap_width: float = 1,
    second: bool = False,
    offset: float = 0,
    psdm_left_margin: float = 0.125,
) -> gdstk.Cell:
    """A P+ diffusion and P+ tap butted inside the UHVI exemption."""
    cell = gdstk.Cell("same_doped_butt")
    box(cell, "diff", (0, 0, 1, 1))
    box(cell, "tap", (1, 0, 1 + tap_width, 1 + offset))
    if second:
        box(cell, "diff", (1 + tap_width, 0, 2 + tap_width, 1))
    box(
        cell,
        "psdm",
        (
            -psdm_left_margin,
            -0.125,
            0.995 if short else 2.125 + tap_width,
            1.125 + offset,
        ),
    )
    box(cell, "uhvi", (-1, -1, 3, 3))
    tap_contact(cell, 0.4, 0.4)
    tap_contact(cell, 1.055 if tap_width <= 0.4 else 1.4, 0.4)
    if second:
        tap_contact(cell, 1 + tap_width + 0.4, 0.4)
    return cell


def floating_m2_gap(
    gap: float,
    *,
    active_path: str = "",
    core: bool = False,
    no_lower_via: bool = False,
    small_b: bool = False,
) -> gdstk.Cell:
    """Two floating met2 nets with Table C3's two ratio denominators."""
    cell = gdstk.Cell("floating_m2_gap")
    for side in (0, 1):
        shift = 0 if side == 0 else 4 + gap
        sign = 1 if side == 0 else -1

        def mirrored(
            rect: tuple[float, float, float, float],
        ) -> tuple[float, float, float, float]:
            x0, y0, x1, y1 = rect
            a, b = shift + sign * x0, shift + sign * x1
            return min(a, b), y0, max(a, b), y1

        box(cell, "m2", mirrored((0, 0, 2, 0.3)))
        box(
            cell,
            "m2",
            mirrored(
                (-3.5, -0.1 if small_b else -0.85, -1.5, 0.4 if small_b else 1.15)
            ),
        )
        box(cell, "m3", mirrored((-3.1, -0.05, 0.5, 0.35)))
        for x in (-3.0, -2.5, -2.0, 0.2):
            box(cell, "via2", mirrored((x, 0.05, x + 0.2, 0.25)))
        if not no_lower_via:
            if small_b:
                box(cell, "via", mirrored((-3.3, 0.1, -3.15, 0.25)))
                box(cell, "m1", mirrored((-3.4, 0, -3.05, 0.35)))
            else:
                box(cell, "via", mirrored((-2.95, 0.6, -2.8, 0.75)))
                box(cell, "m1", mirrored((-3.1, 0.2, -2.55, 0.9)))
        if side == 0 and active_path:
            box(cell, active_path, mirrored((-3.25, 0, -2.45, 0.9)))
            box(
                cell,
                "psdm" if active_path == "tap" else "nsdm",
                mirrored((-3.375, -0.125, -2.325, 1.025)),
            )
            box(cell, "licon", mirrored((-3.0, 0.3, -2.83, 0.47)))
            box(cell, "li", mirrored((-3.08, 0.22, -2.75, 0.55)))
            box(cell, "mcon", mirrored((-3.0, 0.3, -2.83, 0.47)))
            if active_path == "diff":
                support_tap(cell, -5.5, -2, False)
    if core:
        box(cell, "core", (1.8, -0.2, 2.2 + gap, 0.5))
    return cell


def fet_model_bin(
    length: float,
    *,
    width: float = 1,
    kind: str = "pfet_lvt",
    core: bool = False,
    pruned: bool = False,
    cell_name: str = "fet_model_bin",
) -> gdstk.Cell:
    """A rectangular transistor and nearby taps for bin-boundary checks."""
    cell = gdstk.Cell(cell_name)
    pfet = kind.startswith("pfet")
    box(cell, "diff", (0, 0, length + 0.6, width))
    box(cell, "poly", (0.3, -0.3, 0.3 + length, width + 0.3))
    box(
        cell,
        "psdm" if pfet else "nsdm",
        (-0.125, -0.125, length + 0.725, width + 0.125),
    )
    if pfet:
        box(cell, "well", (-0.6, -0.6, length + 2.6, width + 0.6))
        support_tap(cell, length + 1.4, 0, True, size=0.6)
        if length > 15:
            support_tap(cell, -0.5, width + 0.05, True, size=0.6)
    else:
        if width > 15:
            box(cell, "tap", (-2, -0.5, -1, width + 0.5))
            box(cell, "psdm", (-2.125, -0.625, -0.875, width + 0.625))
            for y in range(0, int(width) + 1, 10):
                tap_contact(cell, -1.8, float(y))
        else:
            support_tap(cell, -2, -2, False)
        if length > 15:
            support_tap(cell, length + 1.5, -2, False)
            for x in range(10, int(length) - 5, 10):
                support_tap(cell, float(x), -2, False)
    if kind.endswith("lvt"):
        box(cell, "lvtn", (-0.4, -0.4, length + 1, width + 0.4))
    if kind.endswith("hvt"):
        box(cell, "hvtp", (-0.4, -0.4, length + 1, width + 0.4))
    if kind.endswith("hv"):
        box(
            cell,
            "hvi",
            (-0.6, -0.6, length + 2.6, width + 0.6)
            if pfet
            else (-0.4, -0.4, length + 1, width + 0.4),
        )
    if core:
        box(cell, "core", (-1, -1, length + 3, width + 1))
    if pruned:
        box(cell, "prune", (0.3, 0, 0.3 + length, width))
    return cell


def implant_overlap(well: bool = False, overlap: bool = True) -> gdstk.Cell:
    cell = gdstk.Cell("implant_overlap")
    box(cell, "tap", (0, 0, 1, 2))
    box(cell, "nsdm" if well else "psdm", (-0.125, -0.125, 1.125, 2.125))
    x = 0.2 if overlap else 1.13
    box(cell, "psdm" if well else "nsdm", (x, 0.2, x + 0.6, 0.8))
    if well:
        box(cell, "well", (-1, -1, 3, 3))
    tap_contact(cell, 0.4, 1.4)
    return cell


def implant_area(kind: str, height: float) -> gdstk.Cell:
    """A bare drawn implant whose 0.5 um width fixes its area."""
    cell = gdstk.Cell("implant_area")
    box(cell, kind, (0, 0, 0.5, height))
    return cell


def implant_hole(kind: str, height: float) -> gdstk.Cell:
    """A large implant with a rectangular interior hole."""
    cell = gdstk.Cell("implant_hole")
    outer = gdstk.rectangle((0, 0), (2, 2))
    inner = gdstk.rectangle((0.5, 0.5), (1, 0.5 + height))
    number, datatype = LAYERS[kind]
    cell.add(*gdstk.boolean(outer, inner, "not", layer=number, datatype=datatype))
    return cell


def p_diff_well(well: bool, *, uhvi: bool = False) -> gdstk.Cell:
    """A P+ diffusion with an enclosing nwell, or no nwell at all."""
    cell = gdstk.Cell("p_diff_well")
    box(cell, "diff", (0, 0, 1, 1))
    box(cell, "psdm", (-0.125, -0.125, 1.125, 1.125))
    if well:
        box(cell, "well", (-2, -2, 2, 2))
        support_tap(cell, -1.5, -1.5, True)
    else:
        support_tap(cell, -3, -3, False)
    if uhvi:
        box(cell, "uhvi", (-0.5, -0.5, 1.5, 1.5))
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
        box(cell, "poly", (x - 0.08, -0.08, x + 2.08, 6.5))
        box(cell, "res", (x - 0.08, 2.5, x + 2.08, 4))
        box(cell, "licon", (x, 0, x + 2, 0.19))
        box(cell, "li", (x - 0.08, -0.08, x + 2.08, 0.27))
    right = 4.24 + gap
    box(cell, "rpm", (-0.28, -0.28, right + 0.2, 6.7))
    box(cell, "psdm", (-0.205, -0.205, right + 0.125, 6.625))
    box(cell, "npc", (-0.175, -0.175, right + 0.095, 6.595))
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
    tap_contact(cell, 0.4, 0.4)
    return cell


def diff_implant_overlap() -> gdstk.Cell:
    cell = implant_overlap(False)
    for polygon in cell.polygons:
        if polygon.layer == 65 and polygon.datatype == 44:
            polygon.datatype = 20
    return cell


def well_active_distance(rule: str, distance: float) -> gdstk.Cell:
    """One drawn active shape at a rule's well boundary."""
    cell = gdstk.Cell("well_active_distance")
    if rule == "difftap.9":
        box(cell, "diff", (0, 0, 1, 1))
        box(cell, "nsdm", (-0.125, -0.125, 1.125, 1.125))
        support_tap(cell, -2, -2, False)
        box(cell, "well", (1 + distance, -1, 4, 3))
        support_tap(cell, 2, 1, True)
    elif rule == "difftap.10":
        box(cell, "well", (-distance, -distance, 3, 3))
        support_tap(cell, 0, 0, True)
    elif rule == "difftap.11":
        support_tap(cell, 0, 0, False)
        box(cell, "well", (1 + distance, -1, 4, 3))
        support_tap(cell, 2, 1, True)
    else:
        raise ValueError(rule)
    return cell


def resistor_body_width(width: float) -> gdstk.Cell:
    """A generic resistor body, with its identification drawn exactly."""
    cell = gdstk.Cell("resistor_body_width")
    box(cell, "poly", (0, 0, width, 2))
    box(cell, "res", (0, 0, width, 2))
    return cell


def well_contacted(contact: bool, uhvi: bool = False) -> gdstk.Cell:
    """A drawn N-well, optionally containing a contacted N+ tap."""
    cell = gdstk.Cell("well_contacted")
    box(cell, "well", (0, 0, 2, 2))
    if contact:
        support_tap(cell, 0.5, 0.5, True)
    if uhvi:
        box(cell, "uhvi", (-0.5, -0.5, 2.5, 2.5))
    return cell


def poly_licon_active(space: float, tap: bool = False) -> gdstk.Cell:
    """A poly contact beside diffusion or an N+ tap in N-well."""
    cell = gdstk.Cell("poly_licon_active")
    box(cell, "poly", (-0.08, -0.08, 0.25, 0.5))
    box(cell, "npc", (-0.18, -0.18, 0.35, 0.6))
    box(cell, "licon", (0, 0, 0.17, 0.17))
    box(cell, "li", (-0.08, -0.08, 0.25, 0.5))
    x = 0.17 + space
    if tap:
        box(cell, "well", (x - 0.2, -1, x + 1.2, 1))
        support_tap(cell, x, -0.5, True)
    else:
        box(cell, "diff", (x, -0.5, x + 1, 0.5))
        box(cell, "nsdm", (x - 0.125, -0.625, x + 1.125, 0.625))
        support_tap(cell, x + 2, -2, False)
    return cell


def capacitor_shape(rectangular: bool) -> gdstk.Cell:
    """A rectangular plate or an L, both enclosed by met3."""
    cell = gdstk.Cell("capacitor_shape")
    box(cell, "m3", (-0.2, -0.2, 3.2, 3.2))
    box(cell, "cap", (0, 0, 2, 2))
    if not rectangular:
        box(cell, "cap", (2, 0, 3, 1))
    return cell
