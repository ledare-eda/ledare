"""The folded cascode's layout: its rows, placed natively
(`place_folded_cascode`), routed from a picture, ROUTING.

The rows, top to bottom, are the ones that the rows engine drew (README.md,
"The picture drawn"): the supply's tap; the mirror, `M9 M10 M10 M9 | M10
M9 M9 M10`, a common centroid in one row; the PMOS cascodes with MB7 and
MB9 at the row's ends; the supply's tap and the substrate's, for the
latch-up distance; the NMOS cascodes with MB2, MB5, MB6 and MB8 at the
row's ends; the sinks as a cross-coupled quad in two rows, MB1 at the
lower one's ends, with the substrate's tap between them; the input pair as
a cross-coupled quad in a well of its own, on `tail`, with its tap below
it; the substrate's tap; the tail with MB3 and MB4 at its ends; and the
supply's tap. Every bias device has a finger at each end of a row.

Each port's pin is a strap over the cell's height (↕), as the rows
engine's were: `vdd` and `vss` a strap each side (N and Q, L and S),
landing on their tap rows' rails and on the tracks that collect the
mirror's sources (sources) and the lower sink row's (sink2s), as wide as
the parameters state for the current that they carry (`techniques`);
`inn` the left one of its columns (K) and `inp` its image (T); `out` the
column that joins the cascodes' drains (R), whose image, x's column (M),
runs as far, as out's twin, so that the inputs see alike on both sides.
`vss`'s straps stand between them and the inputs', so that `out`, which
steps by the output's range, doesn't run beside the reference input over
the cell's height. `ibias` has a strap each side of the axis (O and P),
as x's access to the mirror's gate, its one contact, is on the axis in
the channel above the mirror (gate): they join the sinks' gates on the
axis (bias, bias2), MB2's and MB6's gates (bias) and MB1's drains
(diode).

Three pairs of nets cross the axis, each in the channel where its
contacts are, on four m2 tracks as the rows engine's crossings were
(pictures.md, "Ends at nothing"): `p1` and `p2`, the mirror's drains,
between the mirror and the PMOS cascodes (pc3 to pc0), from I and J to
their images; `f1` and `f2`, the folding nodes, between the lower sink
row's tracks and the input pair's (fc3 to fc0), from C and E; and the
inputs below the input pair (ic3 to ic0), from G and K. The rows engine
crossed all three above the top row, which ran the folding nodes' and the
inputs' columns up past the cascodes and the mirror (README.md, finding
1).

The folding nodes are on both sides of the axis in each of the sinks' and
the input pair's rows, and a collector takes a row's whole bundle, so each
place's three drains are labelled one by one in the row's band and reach
their vias on stubs, which runs join to the folding nodes' columns, C and
E on the left. The mirror's drains are accessed one by one alike, on the
two lines below sources. The rows' other bundles are collected, those on
both sides of the axis (the tails, the cascodes' sources, nb, pb) on
tracks across it.
"""

from __future__ import annotations

from blocks.folded_cascode.folded_cascode import folded_cascode
from blocks.folded_cascode.folded_cascode_pb2 import FoldedCascodeParameters
from ledare import units
from ledare.layout.layout import (
    Gap,
    Layout,
    LayoutError,
    NativeRows,
    allow_unrelated_conductors,
    auto,
    layout,
    least_spaces,
    no_end_pads,
    row,
    tap,
    two_cuts,
)
from ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Stated,
    draw,
    expand,
    half_turn,
    mirror_x,
    parse,
    same_metal,
    width,
)

ROUTING = """
                                 A          B             D C              E G       I H          J K              L       M            N              O        X        P              Q            R       S              T U          W V       Y Z                F
top                                                                                                 ↑              ↑       ↑            ↑              ↑                 ↑              ↑            ↑       ↑              ↑
                                                                                                    ║@inn↕         ║@vss↕  ║            ║@vdd↕         ║@ibias↕   @ibias↕║         @vdd↕║       @out↕║  @vss↕║         @inp↕║
vdd_top              [──────────────────────────────────────────────────────────────────────────────║──────────────║───────║────────────•──────────────║────── vdd ──────║──────────────•────────────║───────║──────────────║──────────────────────────────────────────────────────────────────────────────]
gate                                                                                                ║              ║       •━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━• x.g↑   ║              ║            ║       ║              ║
mirror               [                                                                              ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║                                                                              ]  # M9 M10 M10 M9 | M10 M9 M9 M10
sources       vdd.sd↓━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━◆━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━◆━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━vdd.sd↑
                                                                           p1.sd↓ •━━•━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━• p1.sd↓  ║                 ║  p2.sd↓ •━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━•━━• p2.sd↓
                                                                                     ║  p2.sd↓ •━━•━║━━━━• p2.sd↓  ║       ║            ║              ║                 ║              ║            ║       ║  p1.sd↓ •━━━━║━•━━• p1.sd↓  ║
                                                                                     ║            ║ ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║ ║            ║
pc3                                                                                  ║            •━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━◦         ┏━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━•            ║
                                                                                     ║            ║ ║              ║       ║            ║              ║             ┃   ║              ║            ║       ║              ║ ║            ║
                                                                                     •━━━━━━━━━━━━║━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━┛ ◦━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━║━━━━━━━━━━━━•
                                                                                     ║            ║ ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║ ║            ║
                                                                                     •━━━━━━━━━━━━║━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━◦ ┏━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━║━━━━━━━━━━━━•
                                                                                     ║            ║ ║              ║       ║            ║              ║   ┃             ║              ║            ║       ║              ║ ║            ║
pc0                                                                                  ║            •━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━┛         ◦━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━•            ║
casx                                              bpc.sd↑ •              x.sd↑━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━◆━━━x.sd↑    ║              ║                 ║              ║  out.sd↑━━━◆━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━out.sd↑            • bpc.sd↑
casp                                                      ║  p1.sd↑━━━━━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━p1.sd↑     ║                 ║     p2.sd↑━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━━━━━p2.sd↑  ║
               pb.sd↑━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━pb.sd↑
pcas                 [                                    ║                                         ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║                                         ║                                    ]  # MB9 MB7 M7 | M8 MB7 MB9
                                           bpc.g↓━━━━━━━━━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━━━bpc.g↓
vdd_mid              [────────────────────────────────────║─────────────────────────────────────────║──────────────║───────║────────────•──────────────║────── vdd ──────║──────────────•────────────║───────║──────────────║─────────────────────────────────────────║────────────────────────────────────]
vss_mid              [────────────────────────────────────║─────────────────────────────────────────║──────────────•───────║────────────║──────────────║────── vss ──────║──────────────║────────────║───────•──────────────║─────────────────────────────────────────║────────────────────────────────────]
                                 •━━━━━━━━━━━━━━━━━━━━━━━━║━━━• bnc.sd↑                             ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║                             bnc.sd↑ •━━━║━━━━━━━━━━━━━━━━━━━━━━━━•
                                 ║          •━━━━━━━━━━━━━║━━• bp.sd↑                               ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║                               bp.sd↑ •━━║━━━━━━━━━━━━━•          ║
fold                             ║          ║             ║                •━━• f1.sd↑━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━f1.sd↑     ║                 ║     f2.sd↑━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━f2.sd↑ •━━•                ║             ║          ║
                                 ║          ║  bpc.sd↑ •━━•                ║                        ║    x.sd↑━━━━━║━━━━━━━◆━━━x.sd↑    ║              ║                 ║              ║  out.sd↑━━━◆━━━━━━━║━━━━━out.sd↑  ║                        ║                •━━• bpc.sd↑  ║          ║
                                 ║          ║                              ║  nb.sd↑━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━nb.sd↑  ║                              ║          ║
ncas                             ║          ║ [  vss.sd↑                   ║                        ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║                        ║                            ] ║          ║  # MB6 MB2 MB8 MB5 M5 | M6 MB5 MB8 MB2 MB6
                                 •━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━• bnc.g↓━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━bnc.g↓ •━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━•
bias                             ║          ║  ibias.g↓ •━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━•━━━━━━━━•━━━━━━━━•━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━• ibias.g↓  ║          ║
                                 ║          ║                              ║                        ║              ║       ║            ║              ║        │        ║              ║            ║       ║              ║                        ║                              ║          ║
sink1                [  vss.sd↓  ║          ║                              ║                        ║              ║       ║            ║              ║     ibias.g     ║              ║            ║       ║              ║                        ║                              ║          ║           ]  # M3 M4 | M3 M4
                     [   f1.sd   ║  f1.sd   ║  f1.sd                       ║  f2.sd  f2.sd          ║              ║       ║  f2.sd     ║              ║                 ║              ║     f1.sd  ║       ║              ║          f1.sd  f1.sd  ║                       f2.sd  ║   f2.sd  ║   f2.sd   ]
                           │     ║    │     ║    │                         ║    │      │            ║              ║       ║    │       ║              ║                 ║              ║       │    ║       ║              ║            │      │    ║                         │    ║     │    ║     │
                           •━━━━━║━━━━•━━━━━║━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━•    │      │            ║              ║       ║    │       ║              ║                 ║              ║       │    ║       ║              ║            │      │    •━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━║━━━━━•━━━━║━━━━━•
                                 ║          ║               •━━━━━━━━━━━━━━║━━━━•━━━━━━•━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━•       ║              ║                 ║              ║       •━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━•━━━━━━•━━━━║━━━━━━━━━━━━━━•               ║          ║
vss_sink             [───────────║──────────║───────────────║──────────────║────────────────────────║──────────────•───────║────────────║──────────────║────── vss ──────║──────────────║────────────║───────•──────────────║────────────────────────║──────────────║───────────────║──────────║───────────]
bias2                            ║          ║               ║              ║                        ║              ║       ║            ║              •━━━━━━━━•━━━━━━━━•              ║            ║       ║              ║                        ║              ║               ║          ║
                                 ║          ║               ║              ║                        ║              ║       ║            ║              ║        │        ║              ║            ║       ║              ║                        ║              ║               ║          ║
sink2                [           ║          ║               ║              ║                        ║              ║       ║            ║              ║     ibias.g     ║              ║            ║       ║              ║                        ║              ║               ║          ║           ]  # MB1 M4 M3 | M4 M3 MB1
                     [   f2.sd   ║  f2.sd   ║  f2.sd        ║              ║  f1.sd  f1.sd          ║              ║       ║  f1.sd     ║              ║                 ║              ║     f2.sd  ║       ║              ║          f2.sd  f2.sd  ║              ║        f1.sd  ║   f1.sd  ║   f1.sd   ]
                           │     ║    │     ║    │          ║              ║    │      │            ║              ║       ║    │       ║              ║                 ║              ║       │    ║       ║              ║            │      │    ║              ║          │    ║     │    ║     │
                           •━━━━━║━━━━•━━━━━║━━━━•━━━━━━━━━━•              •━━━━•━━━━━━•━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━•       ║              ║                 ║              ║       •━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━•━━━━━━•━━━━•              •━━━━━━━━━━•━━━━║━━━━━•━━━━║━━━━━•
sink2s        vss.sd↓━━━━━━━━━━━━║━━━━━━━━━━║━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━◆━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━◆━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━║━━━━━━━━━━║━━━━━━━━━━━━vss.sd↓
diode       ibias.sd↓━━━━━━━━━━━━║━━━━━━━━━━║━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━║━━━━━━━━━━║━━━━━━━━━━━━ibias.sd↓
fc3                              ║          ║               ║              •━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━◦         ┏━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━•              ║               ║          ║
                                 ║          ║               ║              ║                        ║              ║       ║            ║              ║             ┃   ║              ║            ║       ║              ║                        ║              ║               ║          ║
                                 ║          ║               •━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━┛ ◦━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━•               ║          ║
                                 ║          ║               ║              ║                        ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║                        ║              ║               ║          ║
                                 ║          ║               •━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━◦ ┏━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━•               ║          ║
                                 ║          ║               ║              ║                        ║              ║       ║            ║              ║   ┃             ║              ║            ║       ║              ║                        ║              ║               ║          ║
fc0                              ║          ║               ║              •━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━┛         ◦━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━•              ║               ║          ║
tail1                            ║          ║  tail.sd↑━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━◆━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━◆━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━tail.sd↑  ║          ║
                                 ║          ║               •━━━━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━•━━━━║━━━━•━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━•         ║                 ║         •━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━•━━━━║━━━━•━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━━━━•               ║          ║
                                 ║          ║          •━━━━║━━━━━━━━━•━━━━•━━━━━━•    ║       │    ║    │         ║       ║            ║    │         ║                 ║         │    ║            ║       ║         │    ║    │       ║    •━━━━━━•━━━━•━━━━━━━━━║━━━━•          ║          ║
                                 ║          ║          │    ║         │    ║      │    ║       │    ║    │         ║       ║            ║    │         ║                 ║         │    ║            ║       ║         │    ║    │       ║    │      ║    │         ║    │          ║          ║
quad1                            ║          ║ [      f1.sd  ║       f1.sd  ║    f1.sd  ║     f2.sd  ║  f2.sd       ║       ║            ║  f2.sd       ║                 ║       f1.sd  ║            ║       ║       f1.sd  ║  f1.sd     ║  f2.sd    ║  f2.sd       ║  f2.sd      ] ║          ║  # M1 M2 | M1 M2
                                 ║          ║               ║  inp.g↓ •━━━━║━•         ║            •━━━━• inn.g↓  ║       ║            ║              ║                 ║              ║            ║       ║  inp.g↓ •━━━━•            ║         •━║━━━━• inn.g↓  ║               ║          ║
tail2                            ║          ║  tail.sd↑━━━━━║━━━━━━━━━━━━━━║━║━━━━━━━━━◆━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━◆━━━━━━━━━║━║━━━━━━━━━━━━━━║━━━━━tail.sd↑  ║          ║
                                 ║          ║               ║              •━║━━━━━━━━━║━━━━━━━•━━━━║━━━━•━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━•         ║                 ║         •━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━•━━━━║━━━━•━━━━━━━║━━━━━━━━━║━•              ║               ║          ║
                                 ║          ║          •━━━━•━━━━━━━━━•━━━━━━║━━━━•    ║       │    ║    │         ║       ║            ║    │         ║                 ║         │    ║            ║       ║         │    ║    │       ║    •━━━━║━━━━━━•━━━━━━━━━•━━━━•          ║          ║
                                 ║          ║          │              │      ║    │    ║       │    ║    │         ║       ║            ║    │         ║                 ║         │    ║            ║       ║         │    ║    │       ║    │    ║      │              │          ║          ║
quad2                            ║          ║ [      f2.sd          f2.sd    ║  f2.sd  ║     f1.sd  ║  f1.sd       ║       ║            ║  f1.sd       ║                 ║       f2.sd  ║            ║       ║       f2.sd  ║  f2.sd     ║  f1.sd  ║    f1.sd          f1.sd      ] ║          ║  # M2 M1 | M2 M1
                                 ║          ║                  inn.g↓ •━━━━━━║━━━━━━━━━║━━━━━━━━━━━━•              ║       ║            ║              ║                 ║              ║            ║       ║              •━━━━━━━━━━━━║━━━━━━━━━║━━━━━━• inp.g↓                  ║          ║
                                 ║          ║                                •━━━━━━━━━║━━━━━━━━━━━━║━━━━• inp.g↓  ║       ║            ║              ║                 ║              ║            ║       ║  inn.g↓ •━━━━║━━━━━━━━━━━━║━━━━━━━━━•                                ║          ║
ic3                              ║          ║                                ║         ║            •━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━◦         ┏━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━•            ║         ║                                ║          ║
                                 ║          ║                                ║         ║            ║              ║       ║            ║              ║             ┃   ║              ║            ║       ║              ║            ║         ║                                ║          ║
                                 ║          ║                                •━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━┛ ◦━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━•                                ║          ║
                                 ║          ║                                ║         ║            ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║            ║         ║                                ║          ║
                                 ║          ║                                •━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━◦ ┏━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━•                                ║          ║
                                 ║          ║                                          ║            ║              ║       ║            ║              ║   ┃             ║              ║            ║       ║              ║            ║                                          ║          ║
ic0                              ║          ║                                          ║            •━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━┛         ◦━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━•            ║                                          ║          ║
tail_tap             [───────────║──────────║──────────────────────────────────────────•────────────║──────────────║───────║────────────║──────────────║───── tail ──────║──────────────║────────────║───────║──────────────║────────────•──────────────────────────────────────────║──────────║───────────]
vss_tail             [───────────║──────────║──────────────────────────────────────────║────────────║──────────────•───────║────────────║──────────────║────── vss ──────║──────────────║────────────║───────•──────────────║────────────║──────────────────────────────────────────║──────────║───────────]
                                 ║  bp.g↑━━━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━━━bp.g↑  ║
tail                 [           ║          ║       vdd.sd↓                            ║            ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║            ║                                          ║          ║           ]  # MB4 MB3 M0 | M0 MB3 MB4
drain0                           ║          ║  tail.sd↓━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━║━━━━━━━━━━━━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━tail.sd↓  ║          ║
             bnc.sd↓ •━━━━━━━━━━━•          •━━• bp.sd↓                                             ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║                                             bp.sd↓ •━━•          •━━━━━━━━━━━• bnc.sd↓
vdd_bot              [──────────────────────────────────────────────────────────────────────────────║──────────────║───────║────────────•──────────────║────── vdd ──────║──────────────•────────────║───────║──────────────║──────────────────────────────────────────────────────────────────────────────]
                                                                                                    ║              ║       ║            ║              ║                 ║              ║            ║       ║              ║
bottom                                                                                              ↓              ↓       ↓            ↓              ↓                 ↓              ↓            ↓       ↓              ↓

"""

# The sides are mirror images, x's and out's columns each other's twins,
# and each crossing is its own image turned half a turn about the axis.
SYMMETRY = (
    mirror_x(f1="f2", p1="p2", inp="inn", x="out", center="X"),
    half_turn(p1="p2", center="X", within=("pc3", "pc0")),
    half_turn(f1="f2", center="X", within=("fc3", "fc0")),
    half_turn(inp="inn", center="X", within=("ic3", "ic0")),
)


# The gaps between the rows' envelopes, top to bottom, each the least that
# the picture draws in, which the lowering derives (auto); see README.md,
# "The picture drawn", for what they come to.
_GAPS: tuple[Gap, ...] = (auto,) * 14

# The vias whose cuts the lowering's solve chooses, as it chose them with
# every via open (full auto) before the rows' latch-up distance was a step
# of the solve's: all 244 two cuts, 82 along x (`ALONG_X`) and 162 along y
# (`ALONG_Y`), none one cut, stated so that its solve decides none of them,
# in 47 s of CPU rather than 78. Open, the solve now takes 21 of them the
# other way and draws the cell 1.775 um taller, with 12 more landings left
# without an end pad: the layout keeps these (README.md, "Single cuts").
ALONG_X = (
    "landing.B.vss_tail+1",
    "landing.D.pcas+1",
    "landing.F+14.vss_tail+1",
    "landing.F.pcas+1",
    "landing.H.drain0",
    "landing.H.tail1",
    "landing.H.tail2",
    "landing.I.casp",
    "landing.V.casp",
    "landing.W.drain0",
    "landing.W.tail1",
    "landing.W.tail2",
    "quad1.inn.gate.access.2.via",
    "quad1.inn.gate.access.via",
    "quad1.inp.gate.access.2.via",
    "quad1.inp.gate.access.via",
    "quad2.f1.sd.access.4.via",
    "quad2.f1.sd.access.5.via",
    "quad2.f2.sd.access.2.via",
    "quad2.f2.sd.access.3.via",
    "quad2.inn.gate.access.2.via",
    "quad2.inn.gate.access.via",
    "quad2.inp.gate.access.2.via",
    "quad2.inp.gate.access.via",
    "tail_tap.landing",
    "tail_tap.landing.2",
    "via.A.drain0+1",
    "via.A.ncas+1",
    "via.A.vss_mid+1",
    "via.B.vss_mid+2",
    "via.C.fc3+2",
    "via.C.fc3+4",
    "via.C.sink2+3",
    "via.C.tail1+1",
    "via.C.tail2+2",
    "via.D.fold+1",
    "via.E.fc0",
    "via.E.fc3",
    "via.E.fold",
    "via.E.sink2+3",
    "via.E.tail1+2",
    "via.E.tail2+1",
    "via.F+14.vss_mid+2",
    "via.F+25.drain0+1",
    "via.F+25.ncas+1",
    "via.F+25.vss_mid+1",
    "via.F.fold+1",
    "via.G.ic3+2",
    "via.G.ic3+4",
    "via.G.quad1+1",
    "via.G.quad2+2",
    "via.I.pc3+2",
    "via.I.pc3+4",
    "via.I.sources+1",
    "via.J.pc0",
    "via.J.pc3",
    "via.J.sources+2",
    "via.K.ic0",
    "via.K.ic3",
    "via.T.ic0",
    "via.T.ic3",
    "via.U.pc0",
    "via.U.pc3",
    "via.U.sources+2",
    "via.V.pc3+2",
    "via.V.pc3+4",
    "via.V.sources+1",
    "via.Y.ic3+2",
    "via.Y.ic3+4",
    "via.Y.quad1+1",
    "via.Y.quad2+2",
    "via.Z+15.fc3+2",
    "via.Z+15.fc3+4",
    "via.Z+15.sink2+3",
    "via.Z+15.tail1+1",
    "via.Z+15.tail2+2",
    "via.Z.fc0",
    "via.Z.fc3",
    "via.Z.fold",
    "via.Z.sink2+3",
    "via.Z.tail1+2",
    "via.Z.tail2+1",
)

ALONG_Y = (
    "landing.M.casx",
    "landing.M.fold+1",
    "landing.O.diode",
    "landing.P.diode",
    "landing.R.casx",
    "landing.R.fold+1",
    "mirror+pcas.vdd.sd.collect.via0",
    "mirror+pcas.vdd.sd.collect.via1",
    "mirror+pcas.vdd.sd.collect.via10",
    "mirror+pcas.vdd.sd.collect.via2",
    "mirror+pcas.vdd.sd.collect.via3",
    "mirror+pcas.vdd.sd.collect.via4",
    "mirror+pcas.vdd.sd.collect.via5",
    "mirror+pcas.vdd.sd.collect.via6",
    "mirror+pcas.vdd.sd.collect.via7",
    "mirror+pcas.vdd.sd.collect.via8",
    "mirror+pcas.vdd.sd.collect.via9",
    "mirror.p1.sd.access.2.via",
    "mirror.p1.sd.access.3.via",
    "mirror.p1.sd.access.4.via",
    "mirror.p1.sd.access.via",
    "mirror.p2.sd.access.2.via",
    "mirror.p2.sd.access.3.via",
    "mirror.p2.sd.access.4.via",
    "mirror.p2.sd.access.via",
    "mirror.x.gate.access.via",
    "ncas.bnc.gate.collect.via0",
    "ncas.bnc.gate.collect.via1",
    "ncas.bnc.gate.collect.via2",
    "ncas.bnc.gate.collect.via3",
    "ncas.bnc.gate.collect.via4",
    "ncas.bnc.gate.collect.via5",
    "ncas.bnc.sd.access.2.via",
    "ncas.bnc.sd.access.via",
    "ncas.bp.sd.access.2.via",
    "ncas.bp.sd.access.via",
    "ncas.bpc.sd.access.2.via",
    "ncas.bpc.sd.access.via",
    "ncas.f1.sd.collect.via0",
    "ncas.f1.sd.collect.via1",
    "ncas.f1.sd.collect.via2",
    "ncas.f2.sd.collect.via0",
    "ncas.f2.sd.collect.via1",
    "ncas.f2.sd.collect.via2",
    "ncas.ibias.gate.access.2.via",
    "ncas.ibias.gate.access.via",
    "ncas.out.sd.collect.via0",
    "ncas.out.sd.collect.via1",
    "ncas.x.sd.collect.via0",
    "ncas.x.sd.collect.via1",
    "pcas.bpc.gate.collect.via0",
    "pcas.bpc.gate.collect.via1",
    "pcas.bpc.gate.collect.via2",
    "pcas.bpc.gate.collect.via3",
    "pcas.bpc.gate.collect.via4",
    "pcas.bpc.gate.collect.via5",
    "pcas.bpc.sd.access.2.via",
    "pcas.bpc.sd.access.via",
    "pcas.out.sd.collect.via0",
    "pcas.out.sd.collect.via1",
    "pcas.out.sd.collect.via2",
    "pcas.out.sd.collect.via3",
    "pcas.p1.sd.collect.via0",
    "pcas.p1.sd.collect.via1",
    "pcas.p1.sd.collect.via2",
    "pcas.p1.sd.collect.via3",
    "pcas.p2.sd.collect.via1",
    "pcas.p2.sd.collect.via2",
    "pcas.p2.sd.collect.via3",
    "pcas.p2.sd.collect.via4",
    "pcas.x.sd.collect.via0",
    "pcas.x.sd.collect.via1",
    "pcas.x.sd.collect.via2",
    "pcas.x.sd.collect.via3",
    "quad1.f1.sd.access.2.via",
    "quad1.f1.sd.access.3.via",
    "quad1.f1.sd.access.4.via",
    "quad1.f1.sd.access.5.via",
    "quad1.f1.sd.access.6.via",
    "quad1.f1.sd.access.via",
    "quad1.f2.sd.access.2.via",
    "quad1.f2.sd.access.3.via",
    "quad1.f2.sd.access.4.via",
    "quad1.f2.sd.access.5.via",
    "quad1.f2.sd.access.6.via",
    "quad1.f2.sd.access.via",
    "quad1.tail.sd.collect.via0",
    "quad1.tail.sd.collect.via1",
    "quad1.tail.sd.collect.via10",
    "quad1.tail.sd.collect.via11",
    "quad1.tail.sd.collect.via12",
    "quad1.tail.sd.collect.via2",
    "quad1.tail.sd.collect.via3",
    "quad1.tail.sd.collect.via4",
    "quad1.tail.sd.collect.via5",
    "quad1.tail.sd.collect.via6",
    "quad1.tail.sd.collect.via7",
    "quad1.tail.sd.collect.via8",
    "quad1.tail.sd.collect.via9",
    "quad2.f1.sd.access.2.via",
    "quad2.f1.sd.access.3.via",
    "quad2.f1.sd.access.6.via",
    "quad2.f1.sd.access.via",
    "quad2.f2.sd.access.4.via",
    "quad2.f2.sd.access.5.via",
    "quad2.f2.sd.access.6.via",
    "quad2.f2.sd.access.via",
    "quad2.tail.sd.collect.via0",
    "quad2.tail.sd.collect.via1",
    "quad2.tail.sd.collect.via11",
    "quad2.tail.sd.collect.via12",
    "quad2.tail.sd.collect.via3",
    "quad2.tail.sd.collect.via4",
    "quad2.tail.sd.collect.via5",
    "quad2.tail.sd.collect.via6",
    "quad2.tail.sd.collect.via7",
    "quad2.tail.sd.collect.via8",
    "quad2.tail.sd.collect.via9",
    "sink1.f1.sd.access.2.via",
    "sink1.f1.sd.access.3.via",
    "sink1.f1.sd.access.4.via",
    "sink1.f1.sd.access.via",
    "sink1.f2.sd.access.3.via",
    "sink1.f2.sd.access.4.via",
    "sink1.f2.sd.access.5.via",
    "sink1.f2.sd.access.6.via",
    "sink1.ibias.gate.access.via",
    "sink2.f1.sd.access.2.via",
    "sink2.f1.sd.access.3.via",
    "sink2.f1.sd.access.4.via",
    "sink2.f1.sd.access.5.via",
    "sink2.f1.sd.access.6.via",
    "sink2.f1.sd.access.via",
    "sink2.f2.sd.access.2.via",
    "sink2.f2.sd.access.3.via",
    "sink2.f2.sd.access.4.via",
    "sink2.f2.sd.access.5.via",
    "sink2.f2.sd.access.6.via",
    "sink2.f2.sd.access.via",
    "sink2.ibias.gate.access.via",
    "sink2.ibias.sd.collect.via0",
    "sink2.ibias.sd.collect.via1",
    "tail.bnc.sd.access.2.via",
    "tail.bnc.sd.access.via",
    "tail.bp.gate.collect.via0",
    "tail.bp.gate.collect.via1",
    "tail.bp.gate.collect.via2",
    "tail.tail.sd.collect.via0",
    "tail.tail.sd.collect.via1",
    "tail.tail.sd.collect.via10",
    "tail.tail.sd.collect.via11",
    "tail.tail.sd.collect.via2",
    "tail.tail.sd.collect.via3",
    "tail.tail.sd.collect.via4",
    "tail.tail.sd.collect.via5",
    "tail.tail.sd.collect.via6",
    "tail.tail.sd.collect.via7",
    "tail.tail.sd.collect.via8",
    "tail.tail.sd.collect.via9",
    "via.M.gate",
    "via.O.bias2",
    "via.P.bias2",
)


def place_folded_cascode(layout: Layout) -> NativeRows:
    """The rows that ROUTING routes, each gap the least that the picture
    draws in, which the lowering derives (auto)."""
    return layout.place_rows(
        tap("vdd", name="vdd_top"),
        row("M9 M10 M10 M9 | M10 M9 M9 M10", name="mirror", sd="down"),
        row("MB9 MB7 M7 | M8 MB7 MB9", name="pcas", sd="up"),
        tap("vdd", name="vdd_mid"),
        tap("vss", name="vss_mid"),
        row("MB6 MB2 MB8 MB5 M5 | M6 MB5 MB8 MB2 MB6", name="ncas", sd="up"),
        row("M3 M4 | M3 M4", name="sink1", sd="down"),
        tap("vss", name="vss_sink"),
        row("MB1 M4 M3 | M4 M3 MB1", name="sink2", sd="down"),
        row("M1 M2 | M1 M2", name="quad1", sd="up"),
        row("M2 M1 | M2 M1", name="quad2", sd="up"),
        tap("tail", name="tail_tap"),
        tap("vss", name="vss_tail"),
        row("MB4 MB3 M0 | M0 MB3 MB4", name="tail", sd="down"),
        tap("vdd", name="vdd_bot"),
        gaps=_GAPS,
    )


def techniques(p: FoldedCascodeParameters) -> tuple[Stated, ...]:
    """The width of vdd's and vss's wires from m2 up, their straps and the
    tracks that collect the mirror's sources and the lower sink row's,
    which the parameters state for the current that they carry (`drawable`
    refuses parameters that don't); no metal over the gates of MB1 and
    MB2, the sinks' and the NMOS cascodes' bias devices, a matched group
    that asks for the same metal, so that the lowering stands the tracks
    from MB6's and MB2's drains to bpc's and bp's columns, which run inside
    the NMOS cascodes' row, clear of MB2's narrower fingers; and the same
    share of MB3's and M0's gates, the tail's diode and the tail, under
    each metal, so that the lowering places bnc's and bp's columns, which
    cross MB3's gates, for MB3's share of m3 to match M0's, which the
    supplies' and the ports' straps cover (README.md, Matching)."""
    return (
        width(("vdd", "vss"), units.length_nm(p.supply_width)),
        same_metal("MB1", "MB2", coverage="none"),
        same_metal("MB3", "M0", coverage="equal"),
    )


def routing() -> Picture:
    """ROUTING, as draw_folded_cascode expands it."""
    return parse(ROUTING)


def drawable(p: FoldedCascodeParameters) -> None:
    """Refuse parameters that the picture isn't drawn for, before
    placement: without the supplies' width (`supply_width`), at which each
    layer's least width would carry their current at three times
    electromigration's limit (README.md, finding 6); and at other finger
    counts than the parameter file's. The picture labels each drain of the
    input pair's, the sinks' and the mirror's places on its own (three a
    place of the quads, one of the mirror) and each bias device's contacts
    at a row's two ends, and its columns stand where these counts put the
    rows' contacts: with 16 fingers of the tail (tail_ratio 8), 6 of each
    NMOS cascode or 4 of each PMOS cascode, its orders or its lowering's
    constraints contradict. Widths and lengths aren't checked: where they
    move the contacts past the picture's orders, as twice the length of
    the input pair, the sinks or the mirror does, the picture's error says
    where."""
    if not p.HasField("supply_width") or units.length_nm(p.supply_width) <= 0:
        raise LayoutError(
            "the folded cascode's parameters give no supply_width, the width "
            "of vdd's and vss's wires, which each layer's least width is too "
            "narrow for (README.md, finding 6)"
        )
    counts = {
        "the input pair": (p.input.fingers * p.input.multiplier, 24),
        "each sink": (p.n_bias.fingers * p.n_bias.multiplier * p.sink_ratio, 24),
        "the tail": (p.p_bias.fingers * p.p_bias.multiplier * p.tail_ratio, 24),
        "each NMOS cascode": (p.n_cascode.fingers * p.n_cascode.multiplier, 4),
        "each PMOS cascode": (p.p_cascode.fingers * p.p_cascode.multiplier, 8),
        "the mirror": (p.load.fingers * p.load.multiplier, 8),
    }
    for name, size in (
        ("n_bias", p.n_bias),
        ("p_bias", p.p_bias),
        ("n_cascode_bias", p.n_cascode_bias),
        ("n_cascode_shift", p.n_cascode_shift),
        ("p_cascode_bias", p.p_cascode_bias),
        ("p_cascode_shift", p.p_cascode_shift),
    ):
        counts[f"{name}'s bias devices"] = (size.fingers * size.multiplier, 2)
    wrong = [
        f"{what} has {got} fingers, the picture {drawn}"
        for what, (got, drawn) in counts.items()
        if got != drawn
    ]
    if wrong:
        raise LayoutError(
            "the folded cascode's picture is drawn for the parameter file's "
            "finger counts, labelling the input pair's, the sinks' and the "
            "mirror's drains place by place: " + "; ".join(wrong)
        )


def cut_statements() -> tuple[Stated, ...]:
    """The vias' cuts that the layout states (README.md, "Single cuts"):
    two along x and two along y as the lowering's solve stood them with
    every via open (`ALONG_X`, `ALONG_Y`), so that its solve decides none;
    inn's and inp's m2 at the least space, where the input pair's gate
    accesses' second cuts fit only so; and no room for the end pads of f1's
    and f2's m2 collectors, which end facing each other between the NMOS
    cascodes' contacts (README.md, "Single cuts")."""
    return (
        two_cuts(ALONG_X, along="x"),
        two_cuts(ALONG_Y, along="y"),
        least_spaces(
            ("inn", "inp"),
            layers="m2",
            why="the input pair's gate accesses' second cuts, on quad1, fit only "
            "at the least space from the metal beside them",
        ),
        no_end_pads(
            ("f1", "f2"),
            layers="m2",
            at=("ncas.f1.sd.collect.via2", "ncas.f2.sd.collect.via0"),
            why="f1's and f2's m2 collectors end facing each other between the "
            "NMOS cascodes' contacts, with no room for their end pads",
        ),
    )


# Why the layout allows other nets' conductors over the precise groups'
# gates, as BUILD.bazel's _QUAD_METAL says why the groups fall short of
# that rule (README.md, "Matching").
_QUAD_METAL = (
    "the ports' straps over the cell's height stand near the axis, over the "
    "quads' and the mirror's gates (ibias's, vdd's and vss's, 0.90 um wide, "
    "and the inputs'), and so do x's and out's columns, over the input pair "
    "and the sinks too, and bnc's over the sinks; vss's strap fits between "
    "none of their gates, and standing the straps beside the rows would make "
    "the cell wider, with pins that no parent asks for there"
)


def unrelated_statements() -> tuple[Stated, ...]:
    """The precise groups over whose gates the layout allows other nets'
    conductors, whose routing the lowering would otherwise keep off them
    (README.md, "Matching")."""
    return tuple(
        allow_unrelated_conductors(*group, why=_QUAD_METAL)
        for group in (("M1", "M2"), ("M3", "M4"), ("M9", "M10"))
    )


def draw_folded_cascode(p: FoldedCascodeParameters, layout: Layout) -> Drawn:
    """Place the rows (`place_folded_cascode`) and route them from the
    picture, for the finger counts that it is drawn for (`drawable`), with
    the vias' cuts that the layout states (`cut_statements`) and the groups
    over whose gates it allows other nets' conductors
    (`unrelated_statements`)."""
    drawable(p)
    layout.state(*cut_statements(), *unrelated_statements())
    native = place_folded_cascode(layout)
    expansion = expand(
        routing(),
        native,
        name="folded_cascode",
        symmetry=SYMMETRY,
        techniques=techniques(p),
    )
    return draw(layout, expansion, native)


@layout(schematic=folded_cascode)
def folded_cascode_layout(p: FoldedCascodeParameters, layout: Layout) -> None:
    """The mirrored pairs in mirror image about a vertical axis, the
    common centroids of the input pair, the sinks and the mirror about it,
    routed from the picture."""
    draw_folded_cascode(p, layout)
