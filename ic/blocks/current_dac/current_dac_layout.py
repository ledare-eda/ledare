"""The current DAC's layout: its rows, placed natively (`place_current_dac`),
routed from a picture, ROUTING, with ibias's column on the axis drawn over
it, COLUMNS.

The rows, top to bottom, are the ones that the rows engine drew (README.md,
"Layout"): a substrate tap row; the switches of bit c, b and a, each row
with a tap row below it; and the sources, six rows of a common centroid,
a name a finger (`_ARRAY`), a dummy at each end of each, each pair of rows
facing each other between tap rows. The switches' sources and drains
escape up and their gates down. The sources' upper row of each pair has
its sources and drains down and the lower one up, so that a pair's drains
share the channel between its rows and their gates face the tap rows.

Only the sources' own nets' metal is drawn over their rows (`clear`, as
the rows engine's columns clear kept the controls off them), and none of
it over a gate but vss's, within the matching test's 1 %. Each row's
sources are collected on an m2 track over the row, fed to vss's columns
at both ends of the rows (U and V), so that every finger of every source
has the same metal over its gate; vss's wires are as wide as the
parameters state (`vss_width`, `techniques`), as their drops are most of
the sources' static error. ibias's column (I) stands on the axis, from
its pin at the bottom edge, over the drains' contacts between the middle
fingers, its edges over at most 0.156 % of the middle gates' area on
sky130A and none on gf180mcuD: it lands on every row's gates there,
which no current crosses, and on M0's drains, which the top and bottom
rows' accesses bring to it over the rows, so that the reference current
reaches M0 up the column alone. The bits' currents leave each pair's
channel, off the gates, for columns right of the rows (D, A, B and C),
which rise beside the rows to the switches' sources: xc's and xb's
collected from the upper row's outer drains, which the lower row's join
by stubs, and xa's and xd's, one drain a row on the axis, accessed. The
middle pair's lower row has no tracks of its own in its channel, so the
array is its own image top to bottom (`SYMMETRY`) but for that channel,
which is its own image; the gaps that the lowering derives then keep the
members' centroids together.

The controls' and vdd's columns (G to N) rise from their pins at the
bottom edge left of the rows to their switches' gates, each gate's feed
reaching its column without crossing another's, the highest row's
outermost. The outputs' columns stand beside the switches, outp's left
(P) and outn's right (Q), each row's drains of each collected and fed to
its column, which goes on to the top edge as its pin. vss's pin is V's
length beside the middle of the rows, between whose halves it carries
the sources' current.

The picture draws the parameter files' finger counts, a finger a name,
and refuses others (`_drawable`).
"""

from __future__ import annotations

from ic.blocks.current_dac.current_dac import current_dac
from ic.blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from ic.ledare import units
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, layout, row, tap
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Stated,
    clear,
    draw,
    expand,
    mirror_y,
    overlay,
    parse,
    width,
)

ROUTING = """
      G    H    J    K    L    M    N   U        P                          I                        Q          V  D  A  B  C
                                                 ↑                                                   ↑
top                                        [─────║────────────── vss ────────────────────────────────║──────•]━━•
                                                 ║@outp                                         @outn║          ║
                                                 ║              outn.sd↑ ━━━━━━ outn.sd↑ •━━━━━━━━━━━•          ║
                                                 •━━• outp.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━ outp.sd↑   ║          ║
                                                 ║      xc.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━ xc.sd↑ •━━║━━━━━━━━━━║━━━━━━━━━━━•
swc                                              ║  [                                             ]  ║          ║           ║  # MCp MCn | MCn MCp
      •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━• c.g↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ c.g↓     ║          ║           ║
      ║    •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━• cn.g↓                  ║          ║           ║
tapc  ║    ║                               [─────║────────────── vss ────────────────────────────────║──────•]━━•           ║
      ║    ║                                     ║              outn.sd↑ ━━━━━━ outn.sd↑ •━━━━━━━━━━━•          ║           ║
      ║    ║                                     •━━━━━━• outp.sd↑ ━━━━━━━━━━━━━━━━━━ outp.sd↑       ║          ║           ║
      ║    ║                                     ║          xb.sd↑ ━━━━━━━━━━━━━━━━━━━ xb.sd↑ •━━━━━━║━━━━━━━━━━║━━━━━━━━•  ║
swb   ║    ║                                     ║      [                                     ]      ║          ║        ║  ║  # MBp MBn | MBn MBp
      ║    ║    •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━• b.g↓ ━━━━━━━━━━━━━━━━━━━━━━ b.g↓         ║          ║        ║  ║
      ║    ║    ║    •━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━• bn.g↓                  ║          ║        ║  ║
tapb  ║    ║    ║    ║                     [─────║────────────── vss ────────────────────────────────║──────•]━━•        ║  ║
      ║    ║    ║    ║                           ║              outn.sd↑ ━━━━━━ outn.sd↑ •━━━━━━━━━━━•          ║        ║  ║
      ║    ║    ║    ║                           •━━━━━━━━━━• outp.sd↑ ━━━━━━━━━━ outp.sd↑                      ║        ║  ║
      ║    ║    ║    ║                                          xa.sd↑ ━━━━━━━━━━━ xa.sd↑ •━━━━━━━━━━━━━━━━━━━━━║━━━━━•  ║  ║
      ║    ║    ║    ║                                               xd.sd↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║
swa   ║    ║    ║    ║                                      [                             ]                     ║  ║  ║  ║  ║  # MAp MAn MD | MD MAn MAp
      ║    ║    ║    ║    •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• a.g↓ ━━━━━━━━━━━━━━ a.g↓                        ║  ║  ║  ║  ║
      ║    ║    ║    ║    ║    •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• an.g↓ ━━━ an.g↓                            ║  ║  ║  ║  ║
      ║    ║    ║    ║    ║    ║    •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• vdd.g↓                            ║  ║  ║  ║  ║
tap3  ║    ║    ║    ║    ║    ║    ║   •━━[•─────────────────── vss ───────────────────────────────────────•]━━•  ║  ║  ║  ║
g5    ║    ║    ║    ║    ║    ║    ║   ║                          ibias.g↑ •                                   ║  ║  ║  ║  ║
r5    ║    ║    ║    ║    ║    ║    ║   •━━[• vss.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ vss.sd↑ •]━━•  ║  ║  ║  ║  # M3 M3 M0 | M0 M3 M3
      ║    ║    ║    ║    ║    ║    ║   ║  [                      ibias.sd↑ •                                ]  ║  ║  ║  ║  ║
      ║    ║    ║    ║    ║    ║    ║   ║               • xc.sd↓ ━━━━━━━━━━━━━━━━━━━━━━xc.sd↓ •━━━━━━━━━━━━━━━━━║━━║━━║━━║━━•
      ║    ║    ║    ║    ║    ║    ║   ║               │      vss.sd↕                        │                 ║  ║  ║  ║  ║
      ║    ║    ║    ║    ║    ║    ║   ║               │            xa.sd↑ •━━━━━━━━━━━━━━━━━┿━━━━━━━━━━━━━━━━━║━━║━━•  ║  ║
r4    ║    ║    ║    ║    ║    ║    ║   •━━[• vss.sd↓ ━━┿━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┿━━━━ vss.sd↓ •]━━•  ║  ║  ║  ║  # M3 M3 M1 | M1 M3 M3
      ║    ║    ║    ║    ║    ║    ║   ║  [          xc.sd                                 xc.sd            ]  ║  ║  ║  ║  ║
      ║    ║    ║    ║    ║    ║    ║   ║                          ibias.g↓ •                                   ║  ║  ║  ║  ║
tap2  ║    ║    ║    ║    ║    ║    ║   •━━[•─────────────────── vss ───────────────────────────────────────•]━━•  ║  ║  ║  ║
      ║    ║    ║    ║    ║    ║    ║   ║                          ibias.g↑ •                                   ║  ║  ║  ║  ║
r3    ║    ║    ║    ║    ║    ║    ║   •━━[• vss.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ vss.sd↑ •]━━•  ║  ║  ║  ║  # M2 M2 M4 | M4 M2 M2
      ║    ║    ║    ║    ║    ║    ║   ║  [                                                                 ]  ║  ║  ║  ║  ║
      ║    ║    ║    ║    ║    ║    ║   ║               • xb.sd↓ ━━━━━━━━━━━━━━━━━━━━━━xb.sd↓ •━━━━━━━━━━━━━━━━━║━━║━━║━━•  ║
      ║    ║    ║    ║    ║    ║    ║   ║               │            xd.sd↓ •━━━━━━━━━━━━━━━━━┿━━━━━━━━━━━━━━━━━║━━•  ║     ║
      ║    ║    ║    ║    ║    ║    ║   ║               │      vss.sd↕      │                 │             @vss║     ║     ║
r2    ║    ║    ║    ║    ║    ║    ║   ║  [          xb.sd               xd.sd             xb.sd            ]  ║     ║     ║  # M2 M2 M4 | M4 M2 M2
      ║    ║    ║    ║    ║    ║    ║   •━━[• vss.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ vss.sd↓ •]━━•     ║     ║
      ║    ║    ║    ║    ║    ║    ║   ║                          ibias.g↓ •                                   ║     ║     ║
tap1  ║    ║    ║    ║    ║    ║    ║   •━━[•─────────────────── vss ───────────────────────────────────────•]━━•     ║     ║
      ║    ║    ║    ║    ║    ║    ║   ║                          ibias.g↑ •                                   ║     ║     ║
r1    ║    ║    ║    ║    ║    ║    ║   ║  [          xc.sd                                 xc.sd            ]  ║     ║     ║  # M3 M3 M1 | M1 M3 M3
      ║    ║    ║    ║    ║    ║    ║   •━━[• vss.sd↑ ━━┿━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┿━━━━ vss.sd↑ •]━━•     ║     ║
      ║    ║    ║    ║    ║    ║    ║   ║               │            xa.sd↓ •━━━━━━━━━━━━━━━━━┿━━━━━━━━━━━━━━━━━║━━━━━•     ║
      ║    ║    ║    ║    ║    ║    ║   ║               │      vss.sd↕                        │                 ║           ║
      ║    ║    ║    ║    ║    ║    ║   ║               • xc.sd↑ ━━━━━━━━━━━━━━━━━━━━━━xc.sd↑ •━━━━━━━━━━━━━━━━━║━━━━━━━━━━━•
r0    ║    ║    ║    ║    ║    ║    ║   ║  [                      ibias.sd↓ •                                ]  ║  # M3 M3 M0 | M0 M3 M3
      ║    ║    ║    ║    ║    ║    ║   •━━[• vss.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ vss.sd↓ •]━━•
      ║    ║    ║    ║    ║    ║    ║   ║                          ibias.g↓ •                                   ║
tap0  ║    ║    ║    ║    ║    ║    ║   •━━[•─────────────────── vss ───────║───────────────────────────────•]━━•
      ║@c  ║@cn ║@b  ║@bn ║@a  ║@an ║@vdd                                   ║@ibias
      ↓    ↓    ↓    ↓    ↓    ↓    ↓                                       ↓
"""

# ibias's column on the axis, from the top source row's gates to the bottom
# one's, landing on every row's gates and on M0's drains' accesses over the
# top and bottom rows, and passing over what it doesn't join there: the
# rows' vss tracks, the tap rows' rails, the bits' drains' tracks, and
# xa's and xd's accesses on the axis, with xd's stub (pictures.md,
# "Composing pictures").
COLUMNS = """
      G    H    J    K    L    M    N   U        P                          I                        Q          V  D  A  B  C
g5                                                                          •
                                                                            ║
                                                                            •
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            •
                                                                            ║
                                                                            •
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            •
                                                                            ║
                                                                            •
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            ║
                                                                            •
                                                                            ║
                                                                            •
"""

# The sources' rows and their tap rows are their own images top to bottom,
# so that the gaps that the lowering derives (auto) keep every row's image
# as far from the middle as the row, and the members' centroids together
# (pictures.md, "Symmetry").
SYMMETRY = (
    mirror_y(
        r0="r5", r1="r4", r2="r3", tap0="tap3", tap1="tap2", within=("tap3", "tap0")
    ),
)


def techniques(p: CurrentDacParameters) -> tuple[Stated, ...]:
    """No metal of another net than the sources' own over their rows, which
    the rows engine's `columns="clear"` asked of their group; and vss's
    wires from m2 up as wide as the parameters state (`vss_width`), if they
    do."""
    stated: list[Stated] = [
        clear("tap3", "r5", "r4", "tap2", "r3", "r2", "tap1", "r1", "r0", "tap0")
    ]
    if p.HasField("vss_width"):
        stated.append(width("vss", units.length_nm(p.vss_width)))
    return tuple(stated)


# The sources' rows from the top, a name a finger. Every member is its own
# image along x, and row pairs put its y centroid at the array's centre.
# Identical neighbours share their drains, and their neighbours sources.
_ARRAY = (
    "M3 M3 M0 | M0 M3 M3",
    "M3 M3 M1 | M1 M3 M3",
    "M2 M2 M4 | M4 M2 M2",
    "M2 M2 M4 | M4 M2 M2",
    "M3 M3 M1 | M1 M3 M3",
    "M3 M3 M0 | M0 M3 M3",
)


def _drawable(p: CurrentDacParameters) -> None:
    """Refuse parameters that the picture isn't drawn for: it names one
    contact of each net a place where the rows give one finger a place,
    the reference's four sources and each LSB switch's two."""
    if p.unit.fingers * p.unit.multiplier * p.reference_units != 4:
        raise LayoutError(
            "the current DAC's picture is drawn for four reference fingers, one a place"
        )
    if p.steering.fingers * p.steering.multiplier != 2:
        raise LayoutError(
            "the current DAC's picture is drawn for two fingers of each LSB "
            "switch, one a place"
        )


def place_current_dac(p: CurrentDacParameters, layout: Layout) -> NativeRows:
    """Place the switches' rows and the sources' array, as near as the
    rules let them: their gaps are auto, which the lowering widens to the
    room that the picture needs (`Layout.native_rows` gives the rows as
    drawn)."""
    _drawable(p)
    switches = (
        tap("vss", name="top"),
        row("MCp MCn | MCn MCp", name="swc", sd="up"),
        tap("vss", name="tapc"),
        row("MBp MBn | MBn MBp", name="swb", sd="up"),
        tap("vss", name="tapb"),
        row("MAp MAn MD | MD MAn MAp", name="swa", sd="up"),
    )
    # From the top, r5 to r0: the upper row of each pair with its sources
    # and drains down, the lower one up, so that the two face each other.
    sources = [
        row(names, name=f"r{5 - k}", sd="down" if k % 2 == 0 else "up", dummies=1)
        for k, names in enumerate(_ARRAY)
    ]
    taps = [tap("vss", name=f"tap{i}") for i in (3, 2, 1, 0)]
    return layout.place_rows(
        *switches,
        taps[0],
        *sources[0:2],
        taps[1],
        *sources[2:4],
        taps[2],
        *sources[4:6],
        taps[3],
    )


def picture() -> Picture:
    """ROUTING, with ibias's column drawn over it, COLUMNS."""
    return overlay(parse(ROUTING), parse(COLUMNS))


def draw_current_dac(p: CurrentDacParameters, layout: Layout) -> Drawn:
    """Place the rows (`place_current_dac`) and route them from the
    picture; what `draw` drew, with the orders that it completed."""
    native = place_current_dac(p, layout)
    expansion = expand(
        picture(),
        native,
        name="current_dac",
        symmetry=SYMMETRY,
        techniques=techniques(p),
    )
    return draw(layout, expansion, native)


@layout(schematic=current_dac)
def current_dac_layout(p: CurrentDacParameters, layout: Layout) -> None:
    """The DAC, drawn from its picture (`draw_current_dac`)."""
    draw_current_dac(p, layout)
