# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Draw connected-gate antenna cases on SKY130's original GDS masks."""

from __future__ import annotations

import gdstk

from third_party.drc.sky130A import fixtures as f


def poly_tail(end: float) -> gdstk.Cell:
    """A minimum-length, 1 um-wide NFET with a long field-poly tail."""
    cell = f.fet_model_bin(
        0.15,
        width=1,
        kind="nfet",
        cell_name="antenna_poly",
    )
    f.box(cell, "poly", (0.3, 1.3, 0.45, end))
    return cell


def licon_array(count: int) -> gdstk.Cell:
    """A four-column array, counted from the original GDS polygons."""
    cell = f.fet_model_bin(
        0.15,
        width=1,
        kind="nfet",
        cell_name="antenna_licon",
    )
    f.box(cell, "poly", (0.3, 1.3, 0.45, 1.85))
    f.box(cell, "poly", (0.22, 1.85, 1.57, 3.20))
    f.box(cell, "npc", (0.12, 1.75, 1.67, 3.30))
    f.box(cell, "li", (0.22, 1.85, 1.57, 3.20))
    for index in range(count):
        x = 0.30 + 0.34 * (index % 4)
        y = 1.93 + 0.34 * (index // 4)
        f.box(cell, "licon", (x, y, x + 0.17, y + 0.17))
    return cell


_CUT_STAGES = (
    ("licon", "poly", "li"),
    ("mcon", "li", "m1"),
    ("via", "m1", "m2"),
    ("via2", "m2", "m3"),
    ("via3", "m3", "m4"),
    ("via4", "m4", "m5"),
)


def upper_cut_array(
    cut: str,
    count: int,
    pitch_override: float = 0,
    *,
    gate_length: float = 0.15,
    diode: bool = False,
    short: bool = False,
) -> gdstk.Cell:
    """A cut array with one gate-side contact on every earlier level."""
    cell = f.fet_model_bin(
        gate_length,
        width=1,
        kind="nfet",
        cell_name="antenna_cut",
    )
    f.box(cell, "poly", (0.3, 1.3, 0.45, 1.52))
    f.box(cell, "poly", (0.22, 1.52, 0.57, 2.02))
    f.box(cell, "npc", (0.12, 1.42, 0.67, 2.12))
    if diode:
        _source_diode(cell)
    if short:
        f.box(cell, "li", (-1.93, -1.93, -1.52, 1.95))
        f.box(cell, "li", (-1.93, 1.58, 0.60, 1.95))
    x_end = 18.0 if cut == "via4" and count > 2 else 8.5
    for name, lower, upper in _CUT_STAGES:
        if lower != "poly":
            f.box(cell, lower, (0.10, 1.45, x_end, 8.5))
        if name == cut:
            size = (
                0.8
                if name == "via4"
                else 0.2
                if name in ("via2", "via3")
                else 0.15
                if name == "via"
                else 0.17
            )
            pitch = pitch_override or (2.0 if name == "via4" else 0.5)
            for index in range(count):
                x = 3.0 + pitch * (index % 7)
                y = 3.0 + pitch * (index // 7)
                f.box(cell, name, (x, y, x + size, y + size))
            f.box(cell, upper, (0.10, 1.45, x_end, 8.5))
            break
        size = (
            0.17
            if name in ("licon", "mcon")
            else 0.15
            if name == "via"
            else 0.2
            if name in ("via2", "via3")
            else 0.8
        )
        f.box(cell, name, (0.30, 1.68, 0.30 + size, 1.68 + size))
        if name != "licon":
            f.box(cell, name, (1.0, 1.68, 1.0 + size, 1.68 + size))
    return cell


def shorted_upper_metal(layer: str, end: float) -> gdstk.Cell:
    """Connect a high metal to the nearby substrate tap through LI."""
    cell = conductor_tail(layer, end)
    cell.name = "antenna_shorted_upper"
    f.box(cell, "li", (-1.93, -1.93, -1.52, 1.95))
    f.box(cell, "li", (-1.93, 1.58, 0.60, 1.95))
    return cell


def _source_diode(cell: gdstk.Cell) -> None:
    """Connect the gate to a diffusion region outside its gate oxide."""
    f.box(cell, "licon", (0.05, 0.25, 0.22, 0.42))
    f.box(cell, "li", (-0.03, 0.17, 0.30, 1.95))
    f.box(cell, "li", (0.20, 1.58, 0.60, 1.95))


def metal_tail(
    end: float,
    short: bool = False,
    diode: bool = False,
) -> gdstk.Cell:
    """A Metal1 strip attached to a gate, optionally to a substrate tap."""
    cell = f.fet_model_bin(0.15, width=1, kind="nfet", cell_name="antenna_m1")
    f.box(cell, "poly", (0.3, 1.3, 0.45, 1.52))
    f.box(cell, "poly", (0.22, 1.52, 0.57, 2.02))
    f.box(cell, "npc", (0.12, 1.42, 0.67, 2.12))
    f.box(cell, "licon", (0.30, 1.68, 0.47, 1.85))
    f.box(cell, "li", (0.20, 1.58, 0.60, 1.95))
    f.box(cell, "mcon", (0.30, 1.68, 0.47, 1.85))
    f.box(cell, "m1", (0.20, 1.58, end, 1.95))
    if short:
        f.box(cell, "li", (-1.93, -1.93, -1.52, 1.95))
        f.box(cell, "li", (-1.93, 1.58, 0.60, 1.95))
    if diode:
        _source_diode(cell)
    return cell


def conductor_tail(layer: str, end: float, diode: bool = False) -> gdstk.Cell:
    """A single gate with one long conductor at a chosen etch stage."""
    cell = f.fet_model_bin(
        0.15,
        width=1,
        kind="nfet",
        cell_name="antenna_wire",
    )
    f.box(cell, "poly", (0.3, 1.3, 0.45, 1.52))
    f.box(cell, "poly", (0.22, 1.52, 0.57, 2.02))
    f.box(cell, "npc", (0.12, 1.42, 0.67, 2.12))
    f.box(cell, "licon", (0.30, 1.68, 0.47, 1.85))
    if diode:
        _source_diode(cell)
    if layer == "li":
        f.box(cell, "li", (0.20, 1.58, end, 1.95))
        return cell
    f.box(cell, "li", (0.20, 1.58, 0.60, 1.95))
    f.box(cell, "mcon", (0.30, 1.68, 0.47, 1.85))
    metals = ("m1", "m2", "m3", "m4", "m5")
    vias = ("via", "via2", "via3", "via4")
    widths = {"m1": 0.37, "m2": 0.30, "m3": 0.40, "m4": 0.80, "m5": 1.60}
    for index, metal in enumerate(metals):
        if metal == layer:
            f.box(cell, metal, (0.20, 1.58, end, 1.58 + widths[metal]))
            return cell
        f.box(cell, metal, (0.20, 1.50, 2.20, 3.20))
        cut = vias[index]
        if cut == "via4":
            size = 0.80
        elif cut in ("via2", "via3"):
            size = 0.20
        else:
            size = 0.15
        x = 1.0 if cut == "via4" else 0.4
        y = (
            1.98
            if cut == "via4"
            else 1.88
            if metals[index + 1] == "m4" and layer == "m4"
            else 1.68
            if metals[index + 1] == "m3" and layer == "m3"
            else 1.64
            if metals[index + 1] == layer
            else 1.70
        )
        f.box(cell, cut, (x, y, x + size, y + size))
        if cut != "via4":
            f.box(cell, cut, (1.2, y, 1.2 + size, y + size))
    raise ValueError(layer)


def capm_decoupling_tail(
    end: float,
    *,
    bottom_diode: bool = False,
) -> gdstk.Cell:
    """A gate's Metal4 crosses a MiM whose bottom reaches tap or diode."""
    cell = conductor_tail("m4", end)
    cell.name = "antenna_capm_decoupling"
    f.box(cell, "cap", (20.2, 4.2, 22.2, 6.2))
    f.box(cell, "m3", (19.8, 3.8, 22.6, 6.6))
    f.box(cell, "via3", (20.9, 5.0, 21.1, 5.2))
    f.box(cell, "via3", (21.4, 5.0, 21.6, 5.2))
    f.box(cell, "m4", (20.8, 2.0, 21.8, 5.8))
    # The lower electrode reaches a separate terminal through via2.
    # Neither the tap nor the diode is on the gate's top electrode.
    f.box(cell, "via2", (19.4, 5.1, 19.6, 5.3))
    f.box(cell, "m3", (19.2, 5.0, 20.0, 5.4))
    f.box(cell, "m2", (-1.9, 5.0, 19.7, 5.4))
    f.box(cell, "m2", (-1.9, -1.9, -1.4, 5.4))
    f.box(cell, "via", (-1.75, -1.75, -1.60, -1.60))
    f.box(cell, "m1", (-2.0, -2.0, -1.5, -1.5))
    if bottom_diode:
        f.box(cell, "via", (-1.75, -1.25, -1.60, -1.10))
        f.box(cell, "licon", (0.05, 0.25, 0.22, 0.42))
        f.box(cell, "li", (-0.03, 0.17, 0.30, 0.50))
        f.box(cell, "mcon", (0.05, 0.25, 0.22, 0.42))
        f.box(cell, "m1", (-1.80, 0.12, 0.35, 0.55))
        f.box(cell, "m1", (-1.93, -1.93, -1.47, 0.55))
    else:
        f.box(cell, "mcon", (-1.85, -1.85, -1.68, -1.68))
        f.box(cell, "li", (-1.93, -1.93, -1.60, -1.60))
    return cell


def cap2m_decoupling_tail(end: float) -> gdstk.Cell:
    """A gate's Metal5 crosses a second MiM with grounded Metal4."""
    cell = conductor_tail("m5", end)
    cell.name = "antenna_cap2m_decoupling"
    cell.add(
        gdstk.rectangle(
            (8.0, 4.0),
            (12.0, 8.0),
            layer=97,
            datatype=44,
        )
    )
    f.box(cell, "m4", (7.2, 3.8, 12.2, 8.2))
    for x in (9.0, 10.7):
        f.box(cell, "via4", (x, 5.0, x + 0.8, 5.8))
    f.box(cell, "m5", (8.5, 2.0, 12.0, 6.2))
    # A separate lower stack ties only the MiM bottom electrode to tap.
    f.box(cell, "via3", (7.4, 5.1, 7.6, 5.3))
    f.box(cell, "m3", (7.2, 5.0, 7.9, 5.4))
    f.box(cell, "via2", (7.4, 5.1, 7.6, 5.3))
    f.box(cell, "m2", (-1.9, 5.0, 7.7, 5.4))
    f.box(cell, "m2", (-1.9, -1.9, -1.4, 5.4))
    f.box(cell, "via", (-1.75, -1.75, -1.60, -1.60))
    f.box(cell, "m1", (-2.0, -2.0, -1.5, -1.5))
    f.box(cell, "mcon", (-1.85, -1.85, -1.68, -1.68))
    f.box(cell, "li", (-1.93, -1.93, -1.60, -1.60))
    return cell


def two_gates_one_metal1_net(end: float) -> gdstk.Cell:
    """Two gates share one long Metal1 net across child instances."""
    gate = conductor_tail("m1", 2.2)
    gate.name = "antenna_shared_gate"
    top = gdstk.Cell("antenna_two_gates")
    top.add(gdstk.Reference(gate))
    top.add(gdstk.Reference(gate, origin=(0, 10)))
    f.box(top, "m1", (2.0, 1.58, 2.37, 11.95))
    f.box(top, "m1", (2.0, 11.58, end, 11.95))
    return top


def m2_joined_tail(end: float) -> gdstk.Cell:
    """Join a second conductor piece at M2, beyond the gate-side via."""
    cell = conductor_tail("m2", 2.2)
    cell.name = "antenna_joined_m2"
    f.box(cell, "m2", (2.0, 1.58, end, 1.88))
    return cell


def hierarchical_m1_tail(end: float) -> gdstk.Cell:
    """Place the gate below the top cell's long Metal1 conductor."""
    gate = conductor_tail("m1", 2.2)
    gate.name = "antenna_nested_gate"
    top = gdstk.Cell("antenna_hierarchical")
    top.add(gdstk.Reference(gate))
    f.box(top, "m1", (2.0, 1.58, end, 1.95))
    return top


def tap_reached_at_m2() -> gdstk.Cell:
    """The tap protects M2 after its via, but not earlier Metal1."""
    cell = conductor_tail("m2", 100)
    cell.name = "antenna_high_tap"
    f.box(cell, "m1", (0.2, 1.58, 700, 1.95))
    f.box(cell, "m2", (-1.9, 1.58, 0.5, 1.98))
    f.box(cell, "m2", (-1.9, -1.9, -1.4, 1.98))
    f.box(cell, "via", (-1.75, -1.75, -1.60, -1.60))
    f.box(cell, "m1", (-2.0, -2.0, -1.5, -1.5))
    f.box(cell, "mcon", (-1.85, -1.85, -1.68, -1.68))
    f.box(cell, "li", (-1.93, -1.93, -1.60, -1.60))
    return cell
