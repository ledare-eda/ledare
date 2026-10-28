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

A capacitor's terminals are on the metal above its bottom plate, m5 on
GF180MCU and m4 on SKY130, so each case has a picture per PDK, which draw
the runs from the terminals on that metal: a via that lands on one from
below would stand on the plate. The blocks are their own, not a block's of
ic/blocks, as routing and its tests don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.layout import (
    Layout,
    NativeRows,
    capacitors,
    resistors,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import Picture, parse
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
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
