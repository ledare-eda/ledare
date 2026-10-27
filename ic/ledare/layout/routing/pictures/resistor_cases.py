"""Resistor rows among native rows, routed from pictures through their
terminals' labels (pictures.md, "Passive terminals"):

- PAIR: a resistor-loaded differential pair, its loads a mirrored
  resistor row, `R1 | R2`, above the pair's row and its tap. vdd joins
  the loads' upper terminals on m1 to a via on the axis, whose column is
  its pin; each output runs on m1 from its load's lower terminal out of
  the row to its column, which a pin, and the drain's access below, join;
  vss's column on the axis lands on the loads' tap's rail and on the
  pair's tap's rail.
- CHAIN: four unit resistors in one row, turned alternately so that each
  meets the next at the end they share, as the voltage divider's are: m1
  runs between their terminals' labels join them, a via that lands on the
  first one's free terminal is the input's column, and the last one's
  upper terminal goes on through a via to an m2 column down to a landing
  on its rail taken on beyond the row's bracket.
- BETWEEN: a mirrored pair of resistors of two strips each, turned over,
  between a row of PMOS current sources and a pair's row of NMOS, each
  with its tap: the PMOS row's above it, in its well, which the resistors
  end, and the NMOS row's below. Each resistor runs on m1 from its upper
  terminal out of the row to its source's column, and from its lower one
  to its NMOS drain's.

The blocks are their own, not a block's of ic/blocks, as routing and its
tests don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.layout import Layout, NativeRows, resistors, row, tap
from ic.ledare.layout.routing.pictures import Picture, Symmetry, mirror_x, parse
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.intents import Symmetric
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
    supply,
)


def pair(pdk: pdk_lib.Pdk) -> Block:
    """A differential pair of two fingers each, 2 um wide, its drains
    loaded by two unit resistors 5 um long from vdd, its sources the tail,
    a port."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    load = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    netlist.add("M1", device, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", device, d="outp", g="inn", s="tail", b="vss")
    netlist.add("R1", load, a="vdd", b="outn", body="vss")
    netlist.add("R2", load, a="vdd", b="outp", body="vss")
    netlist.add_intents(Symmetric(("M1", "M2")), Symmetric(("R1", "R2")))
    return netlist.build(
        "resistor_pair",
        [
            supply("vdd"),
            inp("inp"),
            inp("inn"),
            out("outp"),
            out("outn"),
            inout("tail"),
            ground("vss"),
        ],
    )


def chain(pdk: pdk_lib.Pdk) -> Block:
    """Four unit resistors 2 um long in a chain from vin to vss, out
    between the second and the third, as a voltage divider's legs."""
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    nets = ["vin", "top1", "out", "bottom1", "vss"]
    netlist = Netlist()
    for k, (a, b) in enumerate(zip(nets, nets[1:], strict=False)):
        netlist.add(f"R{k}", unit, a=a, b=b, body="vss")
    return netlist.build("resistor_chain", [inp("vin"), out("out"), ground("vss")])


def between(pdk: pdk_lib.Pdk) -> Block:
    """PMOS current sources of two fingers each, from vdd to x1 and x2,
    each through a resistor of two strips, 2 um long, to y1 and y2, the
    drains of an NMOS pair of two fingers each."""
    core = pdk.device_class("core")
    least = core.min_length_nm
    source = core.pmos(w=units.um(2), l=least, fingers=2)
    device = core.nmos(w=units.um(2), l=least, fingers=2)
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2), multiplier=2)
    netlist = Netlist()
    netlist.add("MP1", source, d="x1", g="bias", s="vdd", b="vdd")
    netlist.add("MP2", source, d="x2", g="bias", s="vdd", b="vdd")
    netlist.add("R1", unit, a="y1", b="x1", body="vss")
    netlist.add("R2", unit, a="y2", b="x2", body="vss")
    netlist.add("MN1", device, d="y1", g="inp", s="vss", b="vss")
    netlist.add("MN2", device, d="y2", g="inn", s="vss", b="vss")
    netlist.add_intents(
        Symmetric(("MP1", "MP2")), Symmetric(("R1", "R2")), Symmetric(("MN1", "MN2"))
    )
    return netlist.build(
        "resistors_between",
        [
            supply("vdd"),
            inp("bias"),
            inp("inp"),
            inp("inn"),
            out("x1"),
            out("x2"),
            ground("vss"),
        ],
    )


def _pair_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        resistors("R1 | R2", name="loads"),
        row("M1 | M2", name="pair", sd="up"),
        tap("vss", name="vss"),
    )


def _chain_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        resistors("R0 R1 R2 R3", name="chain", flipped=("R1", "R3"))
    )


def _between_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        tap("vdd", name="power"),
        row("MP1 | MP2", name="pmos", sd="up"),
        resistors("R1 | R2", name="loads", flipped=("R1", "R2")),
        row("MN1 | MN2", name="nmos", sd="down"),
        tap("vss", name="ground"),
    )


# The loads' upper terminals, R1.a and R2.a, on vdd, join a via on the
# axis; their lower ones, on the outputs, run out of the row to the
# outputs' columns, N and P, which go on down to the drains' accesses. The
# tail's track collects the pair's sources; vss's column on the axis lands
# on both rows' rails.
PAIR = """
                  N                         T                         P
top               ↑                         ↑                         ↑
                  ║@outn                    ║@vdd                @outp║
loads             ║         [ R1.a ─────────•───────── R2.a ]         ║
                  ║         [                               ]         ║
                  •─────────[─R1.b                     R2.b─]─────────•
                  ║         [───────── vss ─•───────────────]         ║
                  ║                         ║                         ║
                  •━━━━━• outn.sd↑          ║          outp.sd↑ •━━━━━•
                      tail.sd↑ ━━━━━━━━━━━━━║━━@tail━━━━━━ tail.sd↑
pair                        [               ║               ]
          ←━━━@inp━━━━━━━━• inp.g↓          ║          inn.g↓ •━━━━━━━━@inn━━━→
vss                         [──────── @vss ─•───────────────]
"""

# R1 and R3 are turned over, so that R0.b and R1.a meet at the bottom, R1.b
# and R2.a at the top, where a via between them is out's pin's (O), and
# R2.b and R3.a at the bottom. vin's pin (V) rises from a via that lands
# on R0.a. R3.b, on vss at the top, goes on through a via and down to the
# rail's m1 taken on beyond the bracket. The rail is vss's pin.
CHAIN = """
                V                  O
top             ↑                  ↑
                ║@vin              ║@out
chain     [ R0.a•   R1.b ──────────•────────── R2.a    R3.b ──]─•
          [                                                   ] ┃
          [ R0.b ── R1.a           R2.b ── R3.a               ] ┃
          [──────────────── @vss ─────────────────────────────]─•
"""


# The sources' drains, x1 and x2, accessed above their row, step out to
# their columns, A and D, which go down beside it to the resistors' upper
# terminals, b, as R1 and R2 are turned over; their lower ones run out to
# B and C, down beside the pair's row to its drains, accessed below it.
# vss's column on the axis lands on the resistors' rail and the pair's
# tap's; the taps' rails are the supplies' pins. The sources' gates share
# one contact on the axis, whose column there is bias's pin.
BETWEEN = """
              A   B                     T                     C   D
top                                     ↑
                                        ║@bias
power                     [─────────────║── @vdd ─────]
              •━━@x1━━━━━━• x1.sd↑      ║      x2.sd↑ •━━━━━━@x2━━•
pmos          ║           [ vdd.sd↑     ║             ]           ║
              ║                 bias.g↓ •                         ║
loads         •─────────[─R1.b                     R2.b─]─────────•
                        [                               ]
                  •─────[─R1.a                     R2.a─]─────•
                  ║     [───────── vss ─•───────────────]     ║
          ←━━@inp━║━━━━━• inp.g↑        ║        inn.g↑ •━━━━━║━@inn━━→
nmos              ║       [ vss.sd↓     ║             ]       ║
                  •━━━━━• y1.sd↓        ║        y2.sd↓ •━━━━━•
ground                    [────── @vss ─•─────────────]
"""


@dataclass(frozen=True)
class Case:
    """A block, its rows, its picture and its symmetry declarations."""

    block: Callable[[pdk_lib.Pdk], Block]
    place: Callable[[Layout], NativeRows]
    text: str
    symmetry: Sequence[Symmetry]

    def routing(self) -> Picture:
        return parse(self.text)


CASES: dict[str, Case] = {
    "pair": Case(pair, _pair_rows, PAIR, (mirror_x(outn="outp", inp="inn", N="P"),)),
    "chain": Case(chain, _chain_rows, CHAIN, ()),
    "between": Case(
        between,
        _between_rows,
        BETWEEN,
        (mirror_x(x1="x2", y1="y2", inp="inn", A="D", B="C"),),
    ),
}
