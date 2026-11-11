"""The Miller OTA's layout: frames of rows side by side, placed natively
(`place_miller_ota`), routed from one picture of them all, a picture per
PDK (ROUTING_GF180MCUD, ROUTING_SKY130A), as
ic/ledare/docs/proposals/done/composition.md's section 3 draws them.

On gf180mcuD, three frames aligned at their bottom rails
(`align=("ground", "ground2", "rz")`): the core, the first stage in mirror
image about its axis (the tail M5 with its diode M8 at its centre, the
input pair, its gates up, and the mirror, each pair interdigitated, a tap
row above the tail, a well tap and a substrate tap between the pair and
the mirror, and a substrate tap below the mirror); the second stage, M7 in
two rows with a well tap above, between and below them, and M6 between
substrate taps; and the compensation, the Miller capacitor CC, its bottom
plate's contacts on the left, over the nulling resistor RZ, turned over,
centred on its frame's axis. The core and the second stage stand at least
`stage_gap` apart, which keeps the second stage's well from the pair's;
the compensation as near the second stage as the routing lets it, or
`compensation_gap`. vss runs along the bottom rails' line between
landings, from beyond the core's bracket to the second stage's rail and
on to RZ's tap's; each frame stands as tall as its own routing needs, so
the second stage's top rail stands above the core's, and vdd steps up
from a landing beyond the core's top bracket to the second stage's top
rail, taken on to it (G). The gaps between the frames hold their lanes,
columns that join the frames' arms: vdd (G), ibias (B) and y (L) between
the core and the second stage, and out (K) between the second stage and
the compensation, on gf180mcuD on m4, from a via stacked on the end
contact of M6's drains' track to its via up to CC's terminal on m5, at
K's top; y runs on below the driver into RZ. The parameters state how
wide vdd's and vss's wires are from m2 up, and out's on m2 and m3
(`wire_width`, `techniques`), and how tall the tap rows' rails
(`rail_width`, `tap(..., rail_width=...)`), which carry the second stage's
current: on gf180mcuD 0.9 um, for GF180MCU's electromigration limits.

On sky130A, the core is one stack, the second stage split across its axis
in rows of its own, M7 above the tail and M6 below the mirror, as the rows
engine drew it, with a well tap between the tail and the pair
(`well_tail`), and the compensation a frame beside it, CC over RZ, the
core's ground rail and RZ's tap's rail level (`align=("ground", "rz")`).
The gf180mcuD core's column order doesn't fit sky130A's rows, so the
tail's columns stand outside the inner inputs' (composition.md, section
3). The compensation's wires are on m4, the metal above CC's bottom
plate: out over the tap rows between the pair and the mirror; y from the
core's axis between them too, below out, across to a lane (L), which
stands left of CC on CC's lines as well as RZ's, so that its run stands
apart from CC's terminals whatever RZ's length, and down it to RZ; and
vss along the line of the ground rail and RZ's tap's.

Every row has a dummy at each end, but on gf180mcuD the driver's
(`place_miller_ota`). The input pair's row ends on `tail`, so its
dummies' gates are on `vdd`: on gf180mcuD the picture lands them on
vdd's straps at the core's sides (D, V), on a line of the channel above
the pair, and on sky130A it straps them up to the well tap between the
tail and the pair.

On gf180mcuD the second stage's well has a third well tap, between M7's
rows (`well_mid`), its rail at its least (UNLOADED): M7's 144 um^2 of
channel ask GF180MCU's LU.7, a guideline, for tap contacts of 3 % of it,
which the taps above and below the rows, 80 contacts, fell short of, at
2.69 % (decided by the user, 2026-10-30; proposals/done/signoff.md, step 8b).

The tap rows keep every point of every row's diffusion within the PDK's
latch-up distance of a tap. sky130A holds its blocks to 6 um, SkyWater's
distance where the chip doesn't mark them low tap density
(ic/ledare/docs/proposals/done/signoff.md, decision 4), which the tail's row,
the middle of sky130A's three PMOS rows between the top tap row and the
well tap below the pair, meets only with `well_tail` below it, which
stands between the tail's gates' access, on ibias, and the pair's, on the
inputs, which cross it on their columns. gf180mcuD's tap rows meet its
20 um, so its picture, one of its own, draws none there
(decisions/blocks.md, "Where one picture draws a block on both PDKs, its
tap rows go on both, ...").

The core's columns, the inputs' and the tail's, the supplies' straps and
out's, mirror about its axis (`SYMMETRY`, `frame="core"`), the inputs
crossing it above the top tap row on four m2 tracks, a half turn. The
input pair's row and the mirror's are kept clear of other nets' metal
(`TECHNIQUES`). M8's drain joins its gates in the tail's row, and M3's the
mirror's gates in the mirror's (diode connections), so that ibias's
column on the axis lands on the tail's gates alone, and x's column ends
above the mirror's row, which no column crosses but y's on sky130A, on
the core's axis, over the row's middle contact, where the declaration
holds it. The inputs' and ibias's pins reach the top edge, where the
schematic says that a parent joins them, the inputs' the whole of their
columns, from their gates (↕); out's, vdd's and vss's are straps over the
cell's height. Neither picture's labels depend on a
finger count; `drawable` refuses what the PDK's picture can't draw by
name.
"""

from __future__ import annotations

from ic.blocks.miller_ota.miller_ota import miller_ota
from ic.blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ic.ledare.layout.layout import (
    Gap,
    Layout,
    LayoutError,
    NativeRows,
    at_least,
    auto,
    capacitors,
    frame,
    layout,
    resistors,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Stated,
    Symmetry,
    clear,
    draw,
    expand,
    half_turn,
    mirror_x,
    parse,
    width,
)
from ic.ledare.units import length_nm

ROUTING_GF180MCUD = """
                       S       D       N         I   T     Y     A     X     U   R         P       V     G W     B   L                   F           H           O       Q                               K                            C
                       ↑       ↑       ↑                         ↑                         ↑       ↑       ↑                             ↑           ↑           ↑       ↑
                       ║@vss↕  ║@vdd↕  ║@inn↕                    ║@ibias              @inp↕║  @vdd↕║  @vss↕║                             ║@vss↕      ║@ibias     ║@out↕  ║@vdd↕
t3                     ║       ║       •━━━━━━━━━━━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━━━━━━━━━━━•       ║       ║                             ║           ║           ║       ║
                       ║       ║       ║                         ║  ┃                      ║       ║       ║                             ║           ║           ║       ║
t2                     ║       ║       ║         •━━━━━━━━━━━━━━━║━━┛  ◦━━━━━━━━━•         ║       ║       ║                             ║           ║           ║       ║
                       ║       ║       ║         ║               ║               ║         ║       ║       ║                             ║           ║           ║       ║
t1                     ║       ║       ║         •━━━━━━━━━◦  ┏━━║━━━━━━━━━━━━━━━•         ║       ║       ║                             ║           ║           ║       ║
                       ║       ║       ║         ║            ┃  ║               ║         ║       ║       ║                             ║           ║           ║       ║
t0                     ║       ║       •━━━━━━━━━║━━━━━━━━━━━━┛  ║  ◦━━━━━━━━━━━━║━━━━━━━━━•       ║       ║                             ║           ║           ║       ║
, well2, cc            ║       ║       ║         ║               ║               ║         ║       ║     •─║───────────────────[─────────║───────────║───────────║───────•────── vdd ──────────]                   [                                       ]
                       ║       ║       ║         ║               ║               ║         ║       ║     ║ ║                             ║           ║           ║       ║                                         [                                       ]
top                    ║   [───•───────║─────────║───────────────║── vdd ────────║─────────║───────•───]─• ║                             ║           ║           ║       ║                                         [                                       ]
                       ║       ║       ║tail.sd↑━║━━━◆━━━━━━━━━━━║━━━━━━━━━━━◆━━━║━tail.sd↑║       ║       ║                    out.sd↑ ━║━━━━━━━━━━━║━━━━━━━━━━━◆━━━━━━━║━ out.sd↑                                [                                       ]
, source_0             ║       ║       ║         ║   ║           ║           ║   ║         ║       ║       ║                   [         ║           ║           ║       ║     vdd.sd↑         ]                   [                                       ]
tail                   ║     [ ║       ║         ║   ║ vdd.sd↑   ║ ibias.sd+g║   ║         ║       ║ ]     ║     •━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━• ibias.g↓  ║       ║                               •┄┄┄┄┄┄┄┄┄[┄CC.b                                  ]
                       ║       ║       ║         ║   ║           ║           ║   ║         ║       ║       ║     ║                       ║           ║           ║       ║                               ┇         [                                       ]
, well_mid             ║       ║       ║         ║   ║           ║           ║   ║         ║       ║       ║     ║             [─────────║───────────║───────────║───────•────── vdd ──────────]         ┇         [                                       ]
                       ║       ║       ║         ║   ║  ibias.g↓ •━━━━━━━━━━━║━━━║━━━━━━━━━║━━━━━━━║━━━━━━━║━━━━━•                       ║  ibias.g↑ •           ║       ║                               ┇         [                                       ]
                       ║       • vdd.g↑║         ║   ║                       ║   ║         ║vdd.g↑ •       ║                             ║                       ║       ║                               ┇         [                                       ]
, source_1             ║       ║inn.g↑ •  inp.g↑ •   ║                       ║   • inn.g↑  • inp.g↑║       ║                   [         ║                       ║       ║     vdd.sd↓         ]         ┇         [                                       ]
input                  ║   [   ║                     ║                       ║                     ║   ]   ║                    out.sd↓ ━║━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━║━ out.sd↓                      ┇         [                 CC.a                  ]
, well_bottom          ║       ║         y.sd↓ ━━━━━━║━━━━━•━━━━━━━━━━━━━━━━━║━y.sd↓               ║       ║                   [─────────║───────────────────────║───────•────── vdd ──────────]         ┇                            ┆
                       ║       ║         x.sd↓ ━━━━━━║━━━━━║━━━━━━━━━━━•━━━━━║━x.sd↓               ║       ║                             ║                       ║       ║                               ┇                            ┆
, substrate2           ║       ║         tail.sd↓━━━━◆━━━━━║━━━━━━━━━━━║━━━━━◆━━━━━tail.sd↓        ║       ║                   [─────────•───────────────────────║───────║────── vss ──────────]         ┇                            ┆
well                   ║   [───•───────────────────────────║───────────║──────────── vdd ──────────•───]   ║                    out.sd↑ ━║━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━║━ out.sd↑ •━•┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┛                            ┆
substrate, driver_0    •───[───║───────────────────────────║───────────║──────────── vss ──────────║───]───•                           [ ║                       ║       ║  vss.sd↑    ]                                              ┆
, , rz                 ║       ║         y.sd↑ ━━━━━━━━━━━━•━━━━━━━━━━━║━y.sd↑ •━━━━━━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━•                 [ ║          y.g          ║       ║             ]                                       [  RZ.b•      ]
                       ║       ║         x.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━•━x.sd↑                     ║       ║         ║                   ║           │           ║       ║                                                     [             ]
load                   ║       ║   [ vss.sd↑  x.sd+g                                           ]   ║       ║         •━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━•━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•──[──RZ.a       ]
                       ║       ║                                                                   ║       ║                             ║                       ║       ║                                                     [             ]
ground, ground2        •───[───║──────────────────────────────────────────────────── vss ──────────║───]───•━━━━━━━━━━━━━━━━━━━[•────────•───────────────────────║───────║────── vss ─────────•]━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━[•─── vss ────]
                       ║       ║                                                                   ║       ║                             ║                       ║       ║
                       ↓       ↓                                                                   ↓       ↓                             ↓                       ↓       ↓
"""

ROUTING_SKY130A = """
             S         O           D     N         T       I     Y     A     X     R       U         P     V           Q         W     L                         C
             ↑         ↑           ↑     ↑                             ↑                             ↑     ↑           ↑         ↑
             ║@vss↕    ║           ║     ║@inn↕                        ║@ibias                  @inp↕║     ║           ║    @vss↕║
t3           ║         ║           ║     •━━━━━━━━━━━━━━━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━━━━━━━━━━━━━━━•     ║           ║         ║
             ║         ║@out↕      ║     ║                             ║  ┃                          ║     ║      @out↕║         ║
t2           ║         ║           ║     ║                 •━━━━━━━━━━━║━━┛  ◦━━━━━•                 ║     ║           ║         ║
             ║         ║      @vdd↕║     ║                 ║           ║           ║                 ║     ║@vdd↕      ║         ║
t1           ║         ║           ║     ║                 •━━━━━◦  ┏━━║━━━━━━━━━━━•                 ║     ║           ║         ║
             ║         ║           ║     ║                 ║        ┃  ║           ║                 ║     ║           ║         ║
t0           ║         ║           ║     •━━━━━━━━━━━━━━━━━║━━━━━━━━┛  ║  ◦━━━━━━━━║━━━━━━━━━━━━━━━━━•     ║           ║         ║
top          ║ [───────║───────────•─────║─────────────────║───────────║───────────║──────── vdd ────║─────•───────────║───────] ║
             ║         •━• out.sd↑━║━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━║━out.sd↑ •━•         ║
source       ║ [       ║           ║     ║ vdd.sd↑         ║           ║           ║                 ║     ║           ║       ] ║
, cc         ║         ║           ║     ║                 ║           • ibias.g↓  ║                 ║     ║           ║         ║           [                                       ]
             ║         ║           •━━━━━║━• vdd.sd↑━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━vdd.sd↑ •━║━━━━━•           ║         ║           [                                       ]
             ║         ║           ║     ║tail.sd↑━◆━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━◆━tail.sd↑║     ║           ║         ║           [                                       ]
             ║         ║           ║     ║         ║       ║           ║           ║       ║         ║     ║           ║         ║           [                                       ]
tail         ║         ║         [ ║     ║         ║       ║           ║ ibias.sd+g║       ║         ║     ║ ]         ║         ║           [                                       ]
             ║         ║           ║     ║         ║       ║  ibias.g↓ •           ║       ║         ║     ║           ║         ║           [                                       ]
well_tail    ║ [───────║───────────•─────║─────────║───────║───────────────────────║───────║── vdd ──║─────•───────────║───────] ║           [                                       ]
             ║         ║           ║     • inn.g↑  ║       • inp.g↑         inn.g↑ •       ║  inp.g↑ •     ║           ║         ║           [                                       ]
input        ║         ║   [       ║               ║                vdd.g↑                 ║               ║       ]   ║         ║           [                                       ]
             ║         ║           ║       y.sd↓ ━━║━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━║━━ y.sd↓       ║           ║         ║           [                                       ]
             ║         ║           ║       x.sd↓ ━━║━━━━━━━━━━━━━━━━━━━║━━━━━•━━━━━━━━━━━━━║━━ x.sd↓       ║           ║         ║           [                                       ]
             ║         ║           ║      tail.sd↓━◆━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━◆━tail.sd↓      ║           ║         ║           [                                       ]
well         ║ [───────║───────────•───────────────────────────────────║─────║──────────────── vdd ────────•───────────║───────] ║           [                                       ]
             ║         ║           ║                                   ║     ║                             ║           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅[┅CC.b                                  ]
             ║         ║           ║                                   ║     ║                             ║           ║         ║           [                                       ]
             ║         ║           ║                                   •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┓     [                                       ]
             ║         ║           ║                                   ║     ║                             ║           ║         ║     ┇     [                                       ]
substrate    •─[───────║───────────║───────────────────────────────────║─────║──────────────── vss ────────║───────────║───────]─•     ┇     [                                       ]
             ║         ║           ║       y.sd↑ ━━━━━━━━━━━━━━━━━━━━━━•━━━━━║━━━━━━━━━━━━━━━━ y.sd↑       ║           ║         ║     ┇     [                                       ]
             ║         ║           ║       x.sd↑ ━━━━━━━━━━━━━━━━━━━━━━║━━━━━•━━━━━━━━━━━━━━━━ x.sd↑       ║           ║         ║     ┇     [                                       ]
load         ║         ║           ║ [ vss.sd↑  x.sd+g                 ║                                 ] ║           ║         ║     ┇     [                 CC.a                  ]
             ║         ║           ║                                   ║                                   ║           ║         ║     ┇                         ┇
, rz         ║         ║           ║                                   ║                                   ║           ║         ║     ┇                   [ RZ.b•     ]
             ║         ║           ║                                   ║                                   ║           ║         ║     ┇                   [           ]
             ║         ║           ║                                   • y.g↑                              ║           ║         ║     ┇                   [           ]
driver       ║         ║           ║ [ vss.sd↓                                                           ] ║           ║         ║     ┇                   [           ]
             ║         •━━━━━━━━━━━║━━━━━• out.sd↓━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━out.sd↓ •━━━━━║━━━━━━━━━━━•         ║     ┗┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅[┅┅•RZ.a    ]
ground       •─[───────║───────────║────────────────────────────────────────────────────────── vss ────────║───────────║───────]─•┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅[•── vss ───]
             ║         ║           ║                                                                       ║           ║         ║
             ↓         ↓           ↓                                                                       ↓           ↓         ↓
"""

# The core mirrors about its axis, its inputs' columns renamed, the tail's
# (T, U), vdd's (D, V) and vss's (S, W), and on sky130A out's (O, Q); the
# inputs' crossing above the top tap row turns half a turn about the axis
# (A). x and y have no mirror image, nor what stands in the gaps and the
# other frames.
SYMMETRY: dict[str, tuple[Symmetry, ...]] = {
    "gf180mcuD": (
        mirror_x(inn="inp", N="P", I="R", T="U", D="V", S="W", frame="core"),
        half_turn(
            inn="inp", N="P", I="R", center="A", within=("t3", "t0"), frame="core"
        ),
    ),
    "sky130A": (
        mirror_x(inn="inp", N="P", I="R", T="U", D="V", S="W", O="Q", frame="core"),
        half_turn(
            inn="inp", N="P", I="R", center="A", within=("t3", "t0"), frame="core"
        ),
    ),
}

# No other net's metal over the input pair's row and the mirror's than
# theirs (their precise matching asks for no unrelated conductors over their
# gates).
TECHNIQUES: tuple[Stated, ...] = (clear("input"), clear("load"))


def _nm(p: MillerOtaParameters, field: str) -> int | None:
    """A length of the parameters in nm; None where it is unset, for the
    least (a sweep clears it: `clear` in ic/ledare/sweep/sweep.proto)."""
    if not p.HasField(field):
        return None
    nm = length_nm(getattr(p, field))
    if nm <= 0:
        raise LayoutError(f"{field} is {nm} nm; unset, it is the least")
    return nm


# The metals of out's wires that carry the second stage's current, its
# drains' tracks and its strap. Its run onto CC's bottom plate, terminal b,
# is on the metal above the plate, m5 on gf180mcuD and m4 on sky130A,
# within the plate's window, 0.44 um across on gf180mcuD, which a wider
# wire doesn't fit; it carries no DC current. On gf180mcuD its lane to CC
# (K) is m4, which this leaves at its least too: it carries only what
# charges CC, 0.06 of its limit while the stage slews, and 0.9 um wide on
# m2 and m3 it made the cell 1.415 um wider (README.md, "`out`'s lane on
# m4"). Redrawn on m2 or m3, it would be 0.9 um wide again.
OUT_LAYERS = ("m2", "m3")


def techniques(p: MillerOtaParameters) -> tuple[Stated, ...]:
    """TECHNIQUES, and the width that the parameters state (`wire_width`)
    of vdd's and vss's wires from m2 up and of out's on OUT_LAYERS, which
    carry the second stage's current; none, each layer's least, where they
    don't."""
    wide = _nm(p, "wire_width")
    if wide is None:
        return TECHNIQUES
    return (
        *TECHNIQUES,
        width(("vdd", "vss"), wide),
        width("out", wide, layers=OUT_LAYERS),
    )


# On sky130A, how far apart two pairs of the core's rows stand at least
# (nm): the input pair above the well tap below it, and the load above the
# substrate tap above it. The lowering decides the gaps between a frame's
# rows outside its solve (decisions/authored_routing.md, "A gap between
# native rows is pinned, ..."), so it widens them for no second cut: at the
# gaps that the routing needs, 1760 and 1135 nm, x's collectors under the
# pair and over the load kept one cut each, and these are the least gaps at
# which both take two (README.md, "Single cuts").
INPUT_TO_WELL_SKY130A = 2160
LOAD_TO_SUBSTRATE_SKY130A = 1535


# The tap rows whose rails carry no current, which `rail_width` doesn't
# widen: the second stage's well tap between M7's rows on gf180mcuD, there
# for GF180MCU's LU.7, as M7's sources strap to the taps above and below
# them; at the stated 0.9 um it stood the cell 0.52 um taller.
UNLOADED = frozenset({"well_mid"})


def place_miller_ota(p: MillerOtaParameters, layout: Layout) -> NativeRows:
    """The frames that the PDK's picture routes, as near as the rules let
    them: their gaps are auto, but the core's and the second stage's at
    least `stage_gap` and the compensation's at least `compensation_gap`,
    where they are set, which the lowering widens to the room that the
    picture needs (`Layout.native_rows` gives the rows as drawn)."""
    rail = _nm(p, "rail_width")
    compensation = frame(
        "compensation",
        capacitors("CC", name="cc", contacts="left"),
        resistors("RZ", name="rz", flipped=("RZ",)),
    )
    beside: Gap = (
        at_least(length_nm(p.compensation_gap))
        if p.HasField("compensation_gap")
        else auto
    )
    if layout.pdk.name == "gf180mcuD":
        # Every row but the driver's has a dummy at each end, which Ledare's
        # estimate of gf180mcuD's diffusion's stress rewards: without them
        # it moved the supply current past its budget after layout, which
        # they bring back within it (README.md, "8. Dummies"). The input
        # pair's row ends on `tail`, so its dummies' gates go up to vdd's
        # straps at the core's sides (`vdd.g↑`, at D and V). The driver's
        # dummies, tied to vss on m1 at its row's ends, the lowering can't
        # prove apart from y's m1 run into RZ.
        core = frame(
            "core",
            tap("vdd", name="top", rail_width=rail),
            row("M5 M8 | M8 M5", name="tail", sd="up", dummies=1),
            row("M1 M2 | M1 M2", name="input", sd="down", dummies=1),
            tap("vdd", name="well", rail_width=rail),
            tap("vss", name="substrate", rail_width=rail),
            # The load's and the driver's rows butt a tap at each end,
            # their sources on vss (GF180MCU's LU.8), which at the block's
            # sizes costs the cell nothing, the taps standing within the
            # frames' width; a frame whose widest row is butted widens by
            # its taps (README.md, "Butted taps").
            row("M3 M4 | M3 M4", name="load", sd="up", butted=True, dummies=1),
            tap("vss", name="ground", rail_width=rail),
        )
        second = frame(
            "second",
            tap("vdd", name="well2", rail_width=rail),
            row("M7", name="source_0", sd="up", dummies=1),
            tap("vdd", name="well_mid"),
            row("M7", name="source_1", sd="down", dummies=1),
            tap("vdd", name="well_bottom", rail_width=rail),
            tap("vss", name="substrate2", rail_width=rail),
            row("M6", name="driver_0", sd="up", butted=True),
            tap("vss", name="ground2", rail_width=rail),
        )
        stage: Gap = (
            at_least(length_nm(p.stage_gap)) if p.HasField("stage_gap") else auto
        )
        return layout.place_frames(
            core,
            second,
            compensation,
            gaps=[stage, beside],
            # The bottom rails level, so that vss's run along their line
            # lands on each, and each frame as tall as its own routing
            # needs: aligned at their tops, the core's gaps widened to meet
            # the second stage's ground rail and its bias's gates, and the
            # cell stood 3.30 um taller as !262 drew it, 2.12 um with its
            # bottom rails level too.
            align=("ground", "ground2", "rz"),
        )
    # On sky130A every row has a dummy at each end, which SKY130's models
    # reward: the stress of a diffusion that ends at a finger moved the
    # mean offset and the gain at a low output past their limits after
    # layout, which a dummy brings back within them (README.md, "8.
    # Dummies"). The input pair's row ends on `tail`, so its
    # dummies' gates are straps up to the well tap above it (`vdd.g↑`).
    core = frame(
        "core",
        tap("vdd", name="top", rail_width=rail),
        row("M7 | M7", name="source", sd="up", dummies=1),
        row("M5 M8 | M8 M5", name="tail", sd="up", dummies=1),
        tap("vdd", name="well_tail", rail_width=rail),
        row("M1 M2 | M1 M2", name="input", sd="down", dummies=1),
        tap("vdd", name="well", rail_width=rail),
        tap("vss", name="substrate", rail_width=rail),
        row("M3 M4 | M3 M4", name="load", sd="up", dummies=1),
        row("M6 | M6", name="driver", sd="down", dummies=1),
        tap("vss", name="ground", rail_width=rail),
        # The rows as far apart as x's collectors' second cuts need.
        gaps=[auto] * 4
        + [at_least(INPUT_TO_WELL_SKY130A), auto, at_least(LOAD_TO_SUBSTRATE_SKY130A)]
        + [auto] * 2,
    )
    return layout.place_frames(
        core,
        compensation,
        gaps=[beside],
        # The core's ground rail and RZ's tap's level, so that vss's run
        # along their line lands on both: aligned at their rows' bottoms,
        # RZ's would stand 50 nm higher, as its row's envelope holds its
        # tap's implant.
        align=("ground", "rz"),
    )


def routing(pdk: str) -> Picture:
    """The picture of ``pdk``'s layout."""
    if pdk == "gf180mcuD":
        return parse(ROUTING_GF180MCUD)
    return parse(ROUTING_SKY130A)


def drawable(p: MillerOtaParameters, pdk: str) -> None:
    """Refuse parameters that the picture isn't drawn for, before
    placement: a PDK without a picture, and a gap between a core and a
    second stage on sky130A, whose picture draws the second stage in the
    core's rows."""
    if pdk not in SYMMETRY:
        raise LayoutError(
            f"the Miller OTA has a picture for {' and '.join(SYMMETRY)}, not {pdk}"
        )
    if pdk == "sky130A" and p.HasField("stage_gap"):
        raise LayoutError(
            "stage_gap is the gap between the core and the second stage, which "
            "sky130A's picture draws in the core's rows, beside no second stage"
        )


def draw_miller_ota(p: MillerOtaParameters, layout: Layout) -> Drawn:
    """Place the frames (`place_miller_ota`) and route them from the PDK's
    picture, for the parameters that it is drawn for (`drawable`)."""
    pdk = layout.pdk.name
    drawable(p, pdk)
    native = place_miller_ota(p, layout)
    expansion = expand(
        routing(pdk),
        native,
        name="miller_ota",
        symmetry=SYMMETRY[pdk],
        techniques=techniques(p),
    )
    return draw(layout, expansion, native)


@layout(schematic=miller_ota)
def miller_ota_layout(p: MillerOtaParameters, layout: Layout) -> None:
    """The core, the second stage and the compensation side by side, routed
    from the PDK's picture."""
    draw_miller_ota(p, layout)
