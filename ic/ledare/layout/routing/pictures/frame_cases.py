"""Frames side by side (`Layout.place_frames`), routed from one picture of
them all (pictures.md, "Frames side by side"): a two-stage amplifier's
first stage, its second and its Miller compensation, each a frame, as the
Miller OTA's are to be (proposals/done/composition.md, section 3).

- TOP: the frames aligned at their top rows' tops, so that the stages'
  top taps' rails stand level, on one line, and one run joins them; the
  compensation, a MIM capacitor over a resistor, much taller than the
  stages, reaches far below them. vss's columns fall from each stage's
  ground rail to a track on the line of the resistor's tap's rail, below
  everything else.
- BOTTOM: the same frames aligned at their bottom rows' bottoms, so that
  the stages' ground rails stand level and one run joins them, and the
  resistor's tap's rail on their line; vdd's columns rise from each
  stage's top rail to a track above the compensation.
- LEVEL: TOP's frames, aligned at their top rows' tops, but the stages'
  ground rails on one line, joined by a run between landings beyond their
  brackets, which holds the two rails at one height: placed first, the
  second stage's stands lower, and the lowering widens the first stage's
  gap above its ground rail to stand them so, as no alignment does
  (pictures.md, "Frames side by side"). vss's column from the second
  stage's ground rail alone falls to the track on the line of the
  resistor's tap's rail.
- WIDE: TOP's frames and picture, but for a block whose resistor, twelve
  strips in parallel, is wider than its capacitor, which stands above it:
  the second stage, as placed first, faces only the capacitor, whose
  clearance keeps it further from the compensation's envelope than its
  routing needs; widened, its lower rows reach down to face the resistor,
  which the rules then keep further from them, so the frames stand
  further apart than the room that the lowering found (proposals/done/
  composition.md, section 1).
- PAIRS: two differential pairs side by side, each a frame mirrored about
  its own axis, which a symmetry declaration of each frame's (`frame=`)
  holds: their gates on the same inputs, which two tracks above the rows
  join across both frames, their drains each on an output of its own.

The gaps between the frames are the lowering's to derive: TOP's, LEVEL's
and WIDE's are `auto`, BOTTOM's at least 2500 nm between the stages, a least
that something other than the routing sets, as the Miller OTA's
`stage_gap` is, and at least 1000 nm before the compensation, which the
routing widens. `PINNED` gives the gaps that composition.md's step 5
pinned, at which they drew as they did with single cuts.

Each stage is a PMOS above an NMOS, each with its tap: the first stage
from the input, inp, to its output, x, the second from x to out, both
PMOS biased by bias. The compensation is the capacitor from z to out in
series with the resistor from x to z. In each picture x leaves the first
stage's drains for a column in the gap between the stages, which feeds
the second stage's input and runs on below it to the resistor; out leaves
the second stage's drains for a column in the gap before the
compensation, which the capacitor's terminal b joins; and bias's column,
in the first gap, joins both PMOS gates. The capacitor's terminals are on
the metal above its bottom plate, m5 on GF180MCU and m4 on SKY130, so
each case has a picture per PDK. The block is Ledare's own, not one of
ic/blocks, as routing and its tests don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.layout import (
    Align,
    Frame,
    Gap,
    Layout,
    NativeRows,
    at_least,
    capacitors,
    frame,
    resistors,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import Picture, Symmetry, mirror_x, parse
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.intents import Symmetric
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply


def two_stages(pdk: pdk_lib.Pdk) -> Block:
    """A two-stage amplifier: a first stage, MN1 from x to vss with its
    gate on inp and its load MP1 from vdd, biased by bias; a second, MN2
    and MP2, twice as wide, from out, MN2's gate on x; and its Miller
    compensation from x to out, a resistor RZ, 4 um long, from x to z,
    and a MIM capacitor CC, 6 by 5 um, from z to out."""
    return _two_stages(pdk, (6, 5), 1)


def wide_resistor(pdk: pdk_lib.Pdk) -> Block:
    """`two_stages`, but its capacitor 5 by 6 um and its resistor twelve
    strips in parallel, wider than the capacitor."""
    return _two_stages(pdk, (5, 6), 12)


def _two_stages(pdk: pdk_lib.Pdk, capacitor: tuple[int, int], strips: int) -> Block:
    """`two_stages`, its capacitor ``capacitor`` um across and up, its
    resistor ``strips`` strips in parallel."""
    core = pdk.device_class("core")
    least = core.min_length_nm
    netlist = Netlist()
    first = units.um(2)
    second = units.um(4)
    netlist.add(
        "MP1", core.pmos(w=first, l=least, fingers=2), d="x", g="bias", s="vdd", b="vdd"
    )
    netlist.add(
        "MN1", core.nmos(w=first, l=least, fingers=2), d="x", g="inp", s="vss", b="vss"
    )
    netlist.add(
        "MP2",
        core.pmos(w=second, l=least, fingers=2),
        d="out",
        g="bias",
        s="vdd",
        b="vdd",
    )
    netlist.add(
        "MN2", core.nmos(w=second, l=least, fingers=2), d="out", g="x", s="vss", b="vss"
    )
    across, up = capacitor
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(across), l=units.um(up))
    netlist.add("CC", cap, a="z", b="out")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4), multiplier=strips)
    netlist.add("RZ", unit, a="x", b="z", body="vss")
    return netlist.build(
        "two_stages",
        [supply("vdd"), inp("bias"), inp("inp"), out("out"), ground("vss")],
    )


def _frames(
    layout: Layout, align: str, gaps: Sequence[Gap], compensation: Frame
) -> NativeRows:
    return layout.place_frames(
        frame(
            "first",
            tap("vdd", name="power"),
            row("MP1", name="load", sd="up"),
            row("MN1", name="input", sd="down"),
            tap("vss", name="ground"),
        ),
        frame(
            "second",
            tap("vdd", name="power2"),
            row("MP2", name="source", sd="up"),
            row("MN2", name="driver", sd="down"),
            tap("vss", name="ground2"),
        ),
        compensation,
        gaps=gaps,
        align="top" if align == "top" else "bottom",
    )


# The gaps between the frames, pinned, as composition.md's step 5 stated
# them: room for the columns in them.
PINNED = (2000, 2500)

# BOTTOM's gaps between the frames: the stages at least 2.5 um apart, and
# the compensation at least 1 um from the second stage.
BOTTOM_GAPS = (at_least(2500), at_least(1000))


def _top(layout: Layout, gaps: Sequence[Gap] = ()) -> NativeRows:
    # The capacitor over the resistor, turned over, so that its terminal b,
    # z's, faces the capacitor's terminal a.
    return _frames(
        layout,
        "top",
        gaps,
        frame(
            "compensation",
            capacitors("CC", name="cc", contacts="left"),
            resistors("RZ", name="rz", flipped=("RZ",)),
        ),
    )


def _bottom(layout: Layout, gaps: Sequence[Gap] = BOTTOM_GAPS) -> NativeRows:
    # The resistor over the capacitor, upright, its terminal b, z's,
    # facing the capacitor's terminal a.
    return _frames(
        layout,
        "bottom",
        gaps,
        frame(
            "compensation",
            resistors("RZ", name="rz"),
            capacitors("CC", name="cc", contacts="left"),
        ),
    )


# The frames aligned at their tops: the stages' top rails level on the
# first line, joined by one run between landings beyond their brackets;
# x's column (X) from the first stage's drains, through the second's gate,
# to a track under the second stage to the resistor's terminal a, at its
# bottom; bias's (B) between the PMOS gates; out's (O) from the second
# stage's drains to the capacitor's terminal b; and vss's columns (V, W)
# from the stages' ground rails to a track on the line of the resistor's
# tap's rail, far below them. The capacitor's terminal a runs down to the
# resistor's b, turned over to its top. On GF180MCU the capacitor's
# terminals' runs are m5.
TOP_GF180MCUD = """
                                        V       X   B                         W        O                       A
power, power2, cc   [──── @vdd ─────────────]─•━━━━━━━━━•─[───── vdd ─────────────]         [               CC.a          ]
                      x.sd↑ •━━━━━━━━━━━━━━━━━━━•             out.sd↑ •━━━━━━━━━━━━━━━━•┄┄┄┄[┄CC.b             ┆          ]
load, source        [ vdd.sd↑               ]   ║         [ vdd.sd↑               ]    ║                       ┆
                      bias.g↓ •━━━━━━━━━━━━━━━━━║━━━•                                  ║                       ┆
                   ←━━@inp━━━━━━• inp.g↑        ║   ║@bias                             ║                       ┆
input               [ vss.sd↓               ]   ║   •━━━━━━━━━• bias.g↓                ║@out                   ┆
                      x.sd↓ •━━━━━━━━━━━━━━━━━━━•                                      ║                       ┆
ground              [──── vss ──────────•───]   ║                                      ║                       ┆
                                        ║       •━━━━━━━━━━━━━━━━━━━• x.g↑             ║                       ┆
, driver                                ║       ║         [ vss.sd↓               ]    ║                       ┆
                                        ║       ║             out.sd↓ •━━━━━━━━━━━━━━━━•                       ┆
, ground2                               ║       ║         [──── vss ──────────•───]                            ┆
                                        ║       ║                             ║                                ┆
, , rz                                  ║       ║                             ║                     [      RZ.b•  ]
                                        ║       •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━•───[─RZ.a        ]
                                        •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━•─[─── @vss ────]
"""

# The same on SKY130, whose capacitor's terminals' runs are m4.
TOP_SKY130A = TOP_GF180MCUD.replace("┄", "┅").replace("┆", "┇")

# TOP's frames, aligned at their tops, the stages' ground rails on one
# line, joined by one run between landings beyond their brackets, which
# holds them at one height, each landing within its rail; vss's column (W)
# from the second stage's ground rail alone to the track on the line of
# the resistor's tap's rail; the rest as TOP draws it.
LEVEL_GF180MCUD = """
                                                X   B                         W        O                       A
power, power2, cc   [──── @vdd ─────────────]─•━━━━━━━━━•─[───── vdd ─────────────]         [               CC.a          ]
                      x.sd↑ •━━━━━━━━━━━━━━━━━━━•             out.sd↑ •━━━━━━━━━━━━━━━━•┄┄┄┄[┄CC.b             ┆          ]
load, source        [ vdd.sd↑               ]   ║         [ vdd.sd↑               ]    ║                       ┆
                      bias.g↓ •━━━━━━━━━━━━━━━━━║━━━•                                  ║                       ┆
                   ←━━@inp━━━━━━• inp.g↑        ║   ║@bias                             ║                       ┆
input               [ vss.sd↓               ]   ║   •━━━━━━━━━• bias.g↓                ║@out                   ┆
                      x.sd↓ •━━━━━━━━━━━━━━━━━━━•                                      ║                       ┆
                                                ║                                      ║                       ┆
                                                •━━━━━━━━━━━━━━━━━━━• x.g↑             ║                       ┆
, driver                                        ║         [ vss.sd↓               ]    ║                       ┆
                                                ║             out.sd↓ •━━━━━━━━━━━━━━━━•                       ┆
ground, ground2     [──── vss ──────────────]─•━║━━━━━━━•─[──── vss ──────────•───]                            ┆
                                                ║                             ║                                ┆
, , rz                                          ║                             ║                     [      RZ.b•  ]
                                                •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━•───[─RZ.a        ]
                                                                              •━━━━━━━━━━━━━━━━━━━•─[─── @vss ────]
"""

# The same on SKY130, whose capacitor's terminals' runs are m4.
LEVEL_SKY130A = LEVEL_GF180MCUD.replace("┄", "┅").replace("┆", "┇")

# The frames aligned at their bottoms: the stages' ground rails level on
# the last line, joined by one run, and taken on to vss's column (V) to the
# resistor's tap's rail, above the capacitor; vdd's columns (P, Q) rising
# from the stages' top rails, at their own heights, to a track above both;
# x's column from the first stage's drains, through the second's gate, to
# a track above the second stage to the resistor's terminal a, at its top;
# bias's and out's as above. The capacitor's terminal a runs up to the
# resistor's b, across its tap's rail. On GF180MCU the capacitor's
# terminals' runs are m5, and cross vss's column (V) as ╫.
BOTTOM_GF180MCUD = """
                                              P X   B   Q                           O     V                    A
top                                           •━━@vdd━━━•
, , rz                                        ║ •━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•───[─RZ.a        ]
                                              ║ ║       ║                                           [      RZ.b•  ]
, power2                                      ║ ║       •─[──── vdd ─────────────]        •─────────[── @vss ──┆──]
                                              ║ ║             out.sd↑ •━━━━━━━━━━━━━•     ║                    ┆
power, source       [──── vdd ──────────────]─• ║         [ vdd.sd↑               ] ║     ║                    ┆
                      x.sd↑ •━━━━━━━━━━━━━━━━━━━•   •━━━━━━━━━• bias.g↓             ║     ║                    ┆
load                [ vdd.sd↑               ]   ║   ║@bias                          ║     ║                    ┆
                      bias.g↓ •━━━━━━━━━━━━━━━━━║━━━•                               ║@out ║                    ┆
                   ←━━@inp━━━━━━• inp.g↑        •━━━━━━━━━━━━━━━━━━━• x.g↑          ║     ║                    ┆
input, driver       [ vss.sd↓               ]   ║         [ vss.sd↓               ] ║     ║                    ┆
                                                ║             out.sd↓ •━━━━━━━━━━━━━•     ║                    ┆
                      x.sd↓ •━━━━━━━━━━━━━━━━━━━•                                   ║     ║                    ┆
, , cc                                                                              ║     ║ [               CC.a          ]
                                                                                    ║     ║ [                             ]
                                                                                    •┄┄┄┄┄╫┄[┄CC.b                        ]
                                                                                          ║ [                             ]
ground, ground2     [──── vss ──────────────]─•━━━━━━━━━•─[──── vss ──────────────]───────• [                             ]
"""

# The same on SKY130, whose capacitor's terminals' runs are m4, over vss's
# m3 column where they cross it.
BOTTOM_SKY130A = BOTTOM_GF180MCUD.replace("┄", "┅").replace("┆", "┇").replace("╫", "┅")


def two_pairs(pdk: pdk_lib.Pdk) -> Block:
    """Two differential pairs, MN1 and MN2, and MN3 and MN4, each pair's
    halves each other's images under the circuit's symmetry (Symmetric),
    their gates on inp and inn and their drains on outn1 and outp1, and
    outn2 and outp2, their sources on vss."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    for name, d, g in (
        ("MN1", "outn1", "inp"),
        ("MN2", "outp1", "inn"),
        ("MN3", "outn2", "inp"),
        ("MN4", "outp2", "inn"),
    ):
        netlist.add(name, device, d=d, g=g, s="vss", b="vss")
    netlist.add_intents(Symmetric(("MN1", "MN2")), Symmetric(("MN3", "MN4")))
    return netlist.build(
        "two_pairs",
        [
            inp("inp"),
            inp("inn"),
            *(out(net) for net in ("outn1", "outp1", "outn2", "outp2")),
            ground("vss"),
        ],
    )


def _pairs(
    layout: Layout, gaps: Sequence[Gap] = (), align: Align = "bottom"
) -> NativeRows:
    """The pairs, each a frame above its tap, aligned at their bottoms, so
    that the taps' rails stand level, or as ``align`` says."""
    return layout.place_frames(
        frame(
            "pair1",
            row("MN1 | MN2", name="pair1", sd="down"),
            tap("vss", name="ground"),
        ),
        frame(
            "pair2",
            row("MN3 | MN4", name="pair2", sd="down"),
            tap("vss", name="ground2"),
        ),
        gaps=gaps,
        align=align,
    )


# The pairs, each mirrored about its own axis: the inputs' pins (A, B) rise
# from the first pair's gates to the top edge, and two tracks join them to
# the second pair's (C, D), inp's (ti) crossing inn's column and inn's (tn)
# crossing inp's; each pair's drains fall to the bottom edge (E, F and G,
# H); and the taps' rails, level, join between landings in the gap.
PAIRS = """
                      A E                         F B                   C G                         H D
                      ↑                             ↑
                      ║@inp                     @inn║
ti                    •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━•
tn                    ║                             •━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
                      ║                             ║                   ║                             ║
                      • inp.g↑               inn.g↑ •                   • inp.g↑               inn.g↑ •
pair1, pair2      [ vss.sd↓                             ]           [ vss.sd↓                             ]
                        • outn1.sd↓     outp1.sd↓ •                       • outn2.sd↓     outp2.sd↓ •
ground, ground2   [─────║────────── vss ──────────║─────]─•━━━━━━━•─[─────║───────── @vss ──────────║─────]
                        ║@outn1             @outp1║                       ║@outn2             @outp2║
                        ↓                         ↓                       ↓                         ↓
"""

# Each pair mirrored about its own axis, within its frame's columns: the
# first's from the left edge to the second's span, the second's from the
# first's span to the right edge, the gap between them both's. The tracks,
# which cross from one frame to the other, and the rails' landings in the
# gap have no image.
PAIRS_SYMMETRY: tuple[Symmetry, ...] = (
    mirror_x(inp="inn", outn1="outp1", A="B", E="F", frame="pair1"),
    mirror_x(inp="inn", outn2="outp2", C="D", G="H", frame="pair2"),
)


@dataclass(frozen=True)
class Case:
    """A block, its frames, its picture on each PDK and the picture's
    symmetry declarations."""

    block: Callable[[pdk_lib.Pdk], Block]
    place: Callable[[Layout], NativeRows]
    texts: Mapping[str, str]
    symmetry: tuple[Symmetry, ...] = ()

    def routing(self, pdk: str) -> Picture:
        return parse(self.texts[pdk])


CASES: dict[str, Case] = {
    "top": Case(two_stages, _top, {"gf180mcuD": TOP_GF180MCUD, "sky130A": TOP_SKY130A}),
    "bottom": Case(
        two_stages,
        _bottom,
        {"gf180mcuD": BOTTOM_GF180MCUD, "sky130A": BOTTOM_SKY130A},
    ),
    "wide": Case(
        wide_resistor, _top, {"gf180mcuD": TOP_GF180MCUD, "sky130A": TOP_SKY130A}
    ),
    "level": Case(
        two_stages, _top, {"gf180mcuD": LEVEL_GF180MCUD, "sky130A": LEVEL_SKY130A}
    ),
}

# The two pairs, a picture for both PDKs, as it routes no capacitor; apart
# from CASES, whose frames are a two-stage amplifier's.
MIRRORED = Case(
    two_pairs, _pairs, {"gf180mcuD": PAIRS, "sky130A": PAIRS}, PAIRS_SYMMETRY
)

# Each case's placement, with the gaps between its frames given: a test
# states them otherwise.
PLACES: dict[str, Callable[[Layout, Sequence[Gap]], NativeRows]] = {
    "top": _top,
    "bottom": _bottom,
    "wide": _top,
    "level": _top,
}
