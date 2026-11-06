"""Capacitor rows among native rows, routed from pictures through their
terminals' labels (pictures.md, "Passive terminals"):

- OVER: a MIM capacitor over a resistor, in series, as a Miller
  compensation's are, joined as proposals/done/composition.md draws the Miller
  OTA's: a run on the capacitor's terminals' metal from its terminal a
  straight down out of its row to a via that lands on the resistor's upper
  terminal, which stands under the capacitor. The capacitor's terminal b,
  its bottom plate's, runs out of its row to out's column, which rises to
  its pin; the resistor's lower terminal runs out to x's column, which
  rises beside both rows to its pin; the resistor's tap's rail is vss's.
- AMONG: a capacitor between the rows of a common-source stage, a PMOS
  current source above it in its well and an NMOS input below it, each
  with its tap, from the drains, out, to the input's gate, inp. Out's
  column joins both drains' tracks and the capacitor's terminal a beside
  the rows; inp's column joins its terminal b to the gate's track.
- GUARDED: an NMOS input below a capacitor 85 um square, from out to its
  gate, inp, whose fill exclusion over its bottom plate is larger than
  80 um both ways, so that on GF180MCU a substrate tie must stand between
  it and each channel within 20 um of it (DCF.11b;
  ic/ledare/layout/intervening_rows.py): the input's tap row, between
  them, its sources strapped up to it, which `UNGUARDED_ROWS` puts below
  the input instead.

A capacitor's terminals are on the metal above its bottom plate, m5 on
GF180MCU and m4 on SKY130, so each case has a picture per PDK, which draw
the runs from the terminals on that metal: a via that lands on one from
below would stand on the plate. The blocks are their own, not a block's of
ic/blocks, as routing and its tests don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass

from ic.ledare import units, units_pb2
from ic.ledare.layout.layout import (
    Layout,
    NativeRows,
    capacitors,
    layout,
    resistors,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import Picture, draw, expand, parse
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)


def over(pdk: pdk_lib.Pdk) -> Block:
    """A MIM capacitor 6 by 5 um from z to out, its bottom plate out's, in
    series with a unit resistor 4 um long from x to z, its body vss."""
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(5))
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4))
    netlist = Netlist()
    netlist.add("CC", cap, a="z", b="out")
    netlist.add("RZ", unit, a="x", b="z", body="vss")
    return netlist.build("capacitor_over", [inout("out"), inout("x"), ground("vss")])


def among(pdk: pdk_lib.Pdk) -> Block:
    """A common-source stage: an NMOS input of two fingers, 2 um wide, from
    out to vss, its PMOS current source of two fingers from vdd, biased by
    bias, and a MIM capacitor 6 by 5 um from out to the input's gate,
    inp."""
    core = pdk.device_class("core")
    least = core.min_length_nm
    source = core.pmos(w=units.um(2), l=least, fingers=2)
    device = core.nmos(w=units.um(2), l=least, fingers=2)
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(5))
    netlist = Netlist()
    netlist.add("MP", source, d="out", g="bias", s="vdd", b="vdd")
    netlist.add("MN", device, d="out", g="inp", s="vss", b="vss")
    netlist.add("CC", cap, a="out", b="inp")
    return netlist.build(
        "capacitor_among",
        [supply("vdd"), inp("bias"), inp("inp"), out("out"), ground("vss")],
    )


@generator(
    parameters=units_pb2.Length,
    ports=[inp("inp"), out("out"), ground("vss")],
)
def guarded_input(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An NMOS input of two fingers, 2 um wide, from out to vss, and a MIM
    capacitor `p` square from out to its gate, inp."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    cap = pdk.capacitor_class("mim").capacitor(w=p, l=p)
    netlist.add("MN", device, d="out", g="inp", s="vss", b="vss")
    netlist.add("CC", cap, a="out", b="inp")


@layout(schematic=guarded_input)
def guarded_input_layout(p: units_pb2.Length, drawing: Layout) -> None:
    """GUARDED's rows, routed by its picture on GF180MCU, so that a parent
    can place it."""
    del p
    native = drawing.place_rows(*GUARDED_ROWS)
    picture = parse(GUARDED_GF180MCUD)
    draw(drawing, expand(picture, native, name="guarded"), native)


def guarded(pdk: pdk_lib.Pdk) -> Block:
    """`guarded_input`, its capacitor 85 um square."""
    return guarded_input(units.um(85), pdk)


def _over_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        capacitors("CC", name="cc", contacts="left"),
        resistors("RZ", name="rz", flipped=("RZ",)),
    )


def _among_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        tap("vdd", name="power"),
        row("MP", name="pmos", sd="up"),
        capacitors("CC", name="cc", contacts="left"),
        row("MN", name="nmos", sd="down"),
        tap("vss", name="ground"),
    )


def _guarded_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(*GUARDED_ROWS)


# The rows of GUARDED, and UNGUARDED_ROWS, whose tap row stands below the
# input, not between it and the capacitor: the rule's refusal's fixture.
GUARDED_ROWS = (
    capacitors("CC", name="cc", contacts="left"),
    tap("vss", name="ground"),
    row("MN", name="nmos", sd="up"),
)
UNGUARDED_ROWS = (
    capacitors("CC", name="cc", contacts="left"),
    row("MN", name="nmos", sd="down"),
    tap("vss", name="ground"),
)


# The capacitor's terminal a, on its row's first line, runs down out of
# the row to the via on the resistor's terminal b, at its top, as RZ is
# turned over; its terminal b, at its left, on the row's second line, runs
# out of the row to out's column (O), which rises to the top edge. The
# resistor's lower terminal runs out to x's column (X), which rises to the
# top edge beside both rows. On GF180MCU the capacitor's terminals' runs
# are m5.
OVER_GF180MCUD = """
            O                                     X
top         ↑                                     ↑
            ║@out                                 ║@x
cc          ║       [               CC.a    ]     ║
            •┄┄┄┄┄┄┄[┄CC.b             ┆    ]     ║
                                       ┆          ║
rz                          [      RZ.b•   ]      ║
                            [ RZ.a ────────]──────•
                            [─ @vss ───────]
"""

# The same on SKY130, whose terminals' runs are m4.
OVER_SKY130A = OVER_GF180MCUD.replace("┄", "┅").replace("┆", "┇")

# Out's column (O) joins the PMOS drain's track above its row, the
# capacitor's terminal a and the NMOS drain's track below its row; inp's
# (I) joins the capacitor's terminal b to the NMOS gate's track, which goes
# on to the left edge, as bias's does from the PMOS gate. The sources strap
# to their taps' rails, the supplies' pins. On GF180MCU the terminals' runs
# are m5.
AMONG_GF180MCUD = """
              I                                       O
power                 [──────── @vdd ─────────────]
                                      out.sd↑ •━━━━━━━•
pmos                  [ vdd.sd↑                   ]   ║@out
          ←━━@bias━━━━• bias.g↓                       ║
cc            •┄┄┄[┄CC.b                  CC.a┄┄]┄┄┄┄┄•
              ║                                       ║
          ←━━━•━━@inp━• inp.g↑                        ║
nmos                  [ vss.sd↓                   ]   ║
                                      out.sd↓ •━━━━━━━•
ground                [──────── @vss ─────────────]
"""

# The same on SKY130, whose terminals' runs are m4.
AMONG_SKY130A = AMONG_GF180MCUD.replace("┄", "┅")

# The capacitor's terminal b runs out of its row to inp's column (I), which
# falls past the tap row to the input's gates' track, below its row, and
# on to the left edge; its terminal a runs to out's column (O), which falls
# to the input's drains' track, above its row. The input's sources strap
# up to the tap row's rail, vss's pin, between the input and the
# capacitor. On GF180MCU the terminals' runs are m5.
GUARDED_GF180MCUD = """
              I                                       O
cc            •┄┄┄[┄CC.b                  CC.a┄┄]┄┄┄┄┄•
              ║                                       ║@out
ground        ║       [──────── @vss ─────────────]   ║
              ║                       out.sd↑ •━━━━━━━•
nmos          ║       [ vss.sd↑                   ]
          ←━━━•━━@inp━• inp.g↓
"""


@dataclass(frozen=True)
class Case:
    """A block, its rows and its picture on each PDK."""

    block: Callable[[pdk_lib.Pdk], Block]
    place: Callable[[Layout], NativeRows]
    texts: Mapping[str, str]

    def routing(self, pdk: str) -> Picture:
        return parse(self.texts[pdk])


CASES: dict[str, Case] = {
    "over": Case(
        over,
        _over_rows,
        {"gf180mcuD": OVER_GF180MCUD, "sky130A": OVER_SKY130A},
    ),
    "among": Case(
        among,
        _among_rows,
        {"gf180mcuD": AMONG_GF180MCUD, "sky130A": AMONG_SKY130A},
    ),
}

# GUARDED, apart from CASES, which every PDK draws: its subject is
# GF180MCU's DCF.11b, and its 85 um capacitor breaks SKY130's capm.12.
GUARDED = Case(guarded, _guarded_rows, {"gf180mcuD": GUARDED_GF180MCUD})
