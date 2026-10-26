"""The StrongARM's layout: the plain pair's rows, routed from a picture
whose outputs cross on three levels (`strongarm_layout`). The alternative,
whose outputs cross on four tracks (`strongarm_four_tracks_layout`, in
strongarm_four_tracks_layout.py), places the same rows (`place_strongarm`)
and draws its picture with the tail's column (TAIL), the declarations
(SYMMETRY) and the techniques (TECHNIQUES) of this one, as
`draw_from_picture` draws both.

The PMOS row's drains collect above it and its gates escape below it, as
the NMOS latch's gates escape above that row and its drains below it (drain), so
that both latches' gates meet in the channel between them. Each output's
drains join on a trunk on its own side (N, P), which rises to the top edge
as its pin; its gates on the other side join on a column (G, H) beside
them, and above the supply's tap the outputs cross from column to trunk.

The crossing is on three levels (the lines upper, mid and lower) between
two vdd tracks (above and below). G and H end on mid, from which outp
steps up to upper and outn down to lower, each to cross the axis to its
trunk: outn's route is outp's turned half a turn, so each output rises as
far and has the other output beside it on one side and vdd on the other.
The vdd tracks join two columns of vdd, which the picture draws at the
rail's ends, where a landing stands beyond the row's straps on that side:
they land just beyond the PMOS row's outermost straps, 2.84 um from the axis
on gf180mcuD and 2.15 um on sky130A, where the rail reaches 6.3 and 4.77
um. On two tracks, the upper output's longer route and the lower one's
nearness to the clock's metal below gave the outputs unequal capacitances,
which cancelled each other in the offset (README.md, "The picture's layout").

The internal nodes' columns (A, B) rise from the pair's outermost drains
to the reset switches' drains, and join the latch's sources on the way.
The tail rises from the tail transistor on the axis to the pair's sources;
the clock leaves the tail's gate on m2 (line clock) for two columns (C, D)
that rise over the pair to the channel above it (jog), and from there on
the axis to the PMOS row's gates and the top edge. The inputs leave their
gates' vias on m2, on the line below the clock's track, for columns of
their own beside the tail's (E and F), which fall over the tail row to
the bottom edge where the parameters state (`pins`): as near the axis as
the tail's column allows, so that a SAR ADC's DAC, whose two arrays' top
plates meet the inputs there, stands close below the cell (README.md,
"Standing on the DAC"). The jogs pass under the clock's track, which the
channel between the pair and the tail has room for (place_strongarm). An
arrow on the line top, or the last, ends each of these columns, the
outputs' trunks, the clock's and the inputs', at the cell's edge, where
the schematic says that a parent joins its port, so that its pin reaches
the edge.

The cell abuts its neighbours on every side (Layout.abut), so every shape
keeps its margin from its edges, but for its pins and its rails: the
supplies' rails go on to its left and right edges (← →), named as ports
(@vdd, @vss), so that they are its supplies' pins there and continue into
a neighbour's rails.

The tail's gate is on the axis too, so the clock's via to it is under the
tail's column, which TAIL draws over it (pictures.md, "A run over what it
doesn't join").

The picture states that the clock's metal stands twice each layer's least
spacing from the outputs' (`TECHNIQUES`), which the lowering keeps and
finish checks: in the gates' channel, the clock's gate track and the
outputs' gate accesses, which on gf180mcuD need the channel a little
taller (`_SPACED_GATES`), and on the axis, the clock's column and the
outputs' trunks, which on gf180mcuD already stood further apart and on
sky130A move from 0.315 to 0.6 um (README.md, "The clock kept from the
outputs"). The spec rewards it with a ceiling on the clock's coupling into
each output, which the picture fails without it (strongarm_spec.py,
test_coupling).
"""

from __future__ import annotations

from collections.abc import Sequence

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    layout,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Symmetry,
    draw,
    expand,
    mirror_x,
    overlay,
    parse,
    spacing,
)

ROUTING = """
          A     I           C           G     N                E      T      F                P     H           D           J     B
top                                           ↑                       ↑                       ↑
                                              ║@outn                  ║@clk              @outp║
above    •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
upper    ║                                 ┏━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━•                                    ║
         ║                                 ┃  ║                       ║                       ║                                    ║
mid      ║                              •━━┛  ║                       ║                       ║  ┏━━•                              ║
         ║                              ║     ║                       ║                       ║  ┃  ║                              ║
lower    ║                              ║     •━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━┛  ║                              ║
below    •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
         ║                              ║     ║                       ║                       ║     ║                              ║
vdd    ←[•──────────────────────────────║─────║───────────────────────║─────── @vdd ──────────║─────║──────────────────────────────•]→
pmos                  [  vdd.sd↑        ║     ║                       ║                       ║     ║                 ]  # M9 M7 M5 | M6 M8 M10
          •━━━━━━━━━━━[━━━• M1.d.sd↑    ║     •━━━•━━━━ outn.sd↑      ║      outp.sd↑ ━━━━•━━━•     ║   M10.d.sd↑ •━━━]━━━━━━━━━━━•
          ║                clk.g↓ •━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━• clk.g↓                ║
          ║                             •━━━━━║━━━━━━• outp.g↓        ║        outn.g↓ •━━━━━━║━━━━━•                             ║
          ║                             ║     ║                       ║                       ║     ║                             ║
          ║                             •━━━━━║━━• outp.g↑            ║            outn.g↑ •━━║━━━━━•                             ║
latch     ║                                [  ║                       ║                       ║  ]                                ║  # M3 | M4
          •━━━━━━━━━━━━━━━━━━━━━• M1.d.sd↓    ║                       ║                       ║   M10.d.sd↓ •━━━━━━━━━━━━━━━━━━━━━•
drain     ║                                   •━━━━━━━━━━• outn.sd↓   ║   outp.sd↓ •━━━━━━━━━━•                                   ║
jog       ║                 •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                 ║
pair    [ •━━━━ M1.d.sd↑    ║                                                                                   ║   M10.d.sd↑ ━━━━• ]  # M1 | M2
        [ tail.sd↑ ━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━ tail.sd↑ ]
                            ║                                                                                   ║
clock                       •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
         inp.g↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•      │      •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• inn.g↓
tail                                              [            ║    clk.g    ║            ]  # M0 | M0
                                                  [ tail.sd↓ ━━║━━━━━━•━━━━━━║━━ tail.sd↓ ]
                                                  [ vss.sd↓    ║             ║            ]
vss    ←[──────────────────────────────────────────────────────║── @vss ─────║──────────────────────────────────────────────────────]→
                                                               ↓@inp     @inn↓
"""

# The tail's column, from the pair's sources to the tail's, over the clock's
# via to the tail's gate, the via's m1 stub and the gate's label, all on the
# axis: a cell holds one glyph, so the column is drawn over them. Its T
# stands where ROUTING's does, and its lines follow on from the pair row's
# first, so a column inserted or deleted in ROUTING left of T, or a line from
# the pair row to the tail row's second line, is inserted or deleted in TAIL
# too. The four tracks' picture draws it over FOUR_TRACKS
# (strongarm_four_tracks_layout.py), whose columns and lines from the vdd
# rail down are ROUTING's, so such an edit is made in FOUR_TRACKS too.
TAIL = """
                                                                      T
pair
                                                                      •
                                                                      ║
                                                                      ║
                                                                      ║
                                                                      ║
                                                                      •
"""

# The schematic doesn't name the internal nodes, so they are named after a
# terminal, M1.d and M10.d, which a keyword can't write.
SYMMETRY = mirror_x(
    {"M1.d": "M10.d"},
    inp="inn",
    outp="outn",
    A="B",
    I="J",
    C="D",
    G="H",
    N="P",
    E="F",
)


def routing() -> Picture:
    """The StrongARM's picture, as draw_strongarm expands it."""
    return overlay(parse(ROUTING), parse(TAIL))


# The clock's metal kept twice each layer's least spacing from the
# outputs', which takes 4.8 and 14.5 % of the clock's coupling into each
# output, alike on both sides, under the spec's ceiling on it, which the
# picture fails without it (strongarm_spec.py, test_coupling; README.md,
# "The clock kept from the outputs").
TECHNIQUES = (spacing("clk", ("outp", "outn"), times=2),)

# How much taller the gates' channel is for TECHNIQUES, in nm: the least in
# which the size variants that the picture drew without it still draw
# (//ic/framework_tests:strongarm_size_variants_golden pins them). On
# gf180mcuD the parameter files' sizes need 50 nm, and twice the reset
# switches' fingers 100.
_SPACED_GATES = {"gf180mcuD": 100, "sky130A": 0}


def place_strongarm(layout: Layout) -> NativeRows:
    """The plain pair's rows, with explicit channel gaps, the gates' channel
    as tall as TECHNIQUES needs, which both pictures state."""
    # Native-envelope gaps, top to bottom, found by trial with the orders
    # that draw completes at them: none above the PMOS row, whose tracks are
    # over it; the gates' channel; the internal nodes, the latch's drains
    # and the clock's jog; the tail's clock and, below it, the inputs' jogs,
    # 600 nm of it; none for the tail's straps. Pinned, not auto, for now:
    # auto derives gaps 0.95 and 1.77 um lower in all, but there the
    # lowering puts the clock's column T, its own image, 0.6 um left of the
    # axis on gf180mcuD, as Ledare holds on the axis no point that is its
    # own image, and the clock couples 0.16 fF more to outn than to outp,
    # which the symmetry test and the spec fail. A follow-up that fixes
    # that (branch t3/self-mirror-axis) adopts auto here.
    gaps = {
        "gf180mcuD": (0, 1500, 1200, 1200, 0),
        "sky130A": (0, 1300, 1300, 1200, 0),
    }.get(layout.pdk.name)
    if gaps is None:
        raise LayoutError(f"the drawn StrongARM has no gaps for {layout.pdk.name}")
    gaps = (gaps[0], gaps[1] + _SPACED_GATES[layout.pdk.name], *gaps[2:])
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row("M9 M7 M5 | M6 M8 M10", name="pmos", sd="up"),
        row("M3 | M4", name="latch", sd="down"),
        row("M1 | M2", name="pair", sd="up"),
        row("M0 | M0", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=gaps,
    )


# The rows-engine layout's choices, deprecated fields of the parameters,
# which no layout draws since that layout was removed, each with what the
# pictures draw instead. The pictures refuse each, set to anything, rather
# than ignore it, so that a sweep over it fails rather than drawing the
# same picture for each variant.
_DEPRECATED = {
    "outputs_reach": "the outputs' pins reach the top edge from their crossing",
    "inputs_reach": (
        "the inputs' pins reach the bottom edge from their columns beside the tail's"
    ),
    "outputs_pins": "each output has one pin, its trunk",
    "input_pair": "they draw the plain input pair",
    "quad_crossings": "they draw no quad",
    "input_pair_columns": "their clock crosses the pair, so they keep no columns clear",
    "outputs_crossing": "each crosses the outputs as its picture does",
}

# What a refusal says of the layout that drew the choices.
_REMOVED = (
    "; only the rows-engine layout did, and it was removed, so these fields are "
    "deprecated (README.md, Layout)"
)


def _choice(p: StrongArmParameters, field: str) -> str:
    """`field: VALUE`, as a parameter file writes it."""
    descriptor = p.DESCRIPTOR
    assert descriptor is not None
    enum = descriptor.fields_by_name[field].enum_type
    assert enum is not None
    return f"{field}: {enum.values_by_number[getattr(p, field)].name}"


def undrawn(p: StrongArmParameters) -> list[str]:
    """The rows-engine layout's choices that the parameters set, which the
    pictures don't draw, each with what they draw instead."""
    return [
        f"{_choice(p, field)}: {why}"
        for field, why in _DEPRECATED.items()
        if p.HasField(field)
    ]


def draw_from_picture(
    p: StrongArmParameters,
    layout: Layout,
    picture: Picture,
    symmetry: Sequence[Symmetry],
    what: str,
) -> Drawn:
    """Place the StrongARM's rows (`place_strongarm`) and route them from
    ``picture``, with the declarations ``symmetry``, to abut its
    neighbours, its inputs' pins where the parameters state (`pins`), if
    they do; or refuse the rows-engine layout's choices (`undrawn`), saying
    that ``what`` doesn't draw them.
    Both pictures, this file's and the four tracks'
    (strongarm_four_tracks_layout.py), state the clock kept from the
    outputs (TECHNIQUES), which the spec's ceiling on its coupling asks
    (strongarm_spec.py)."""
    found = undrawn(p)
    if found:
        raise LayoutError(f"{what} doesn't draw " + "; ".join(found) + _REMOVED)
    native = place_strongarm(layout)
    layout.abut("top", "bottom", "left", "right")
    layout.pins_at(p.pins)
    expansion = expand(
        picture, native, name="strongarm", symmetry=symmetry, techniques=TECHNIQUES
    )
    return draw(layout, expansion, native)


def draw_strongarm(p: StrongArmParameters, layout: Layout) -> Drawn:
    """Draw the plain pair from its picture, to abut its neighbours, its
    inputs' pins where the parameters state (`pins`), if they do. The
    picture chooses the pins (the outputs' reaching the top edge, one each,
    and the inputs' the bottom) and the outputs' crossing, and refuses the
    rows-engine layout's choices (`undrawn`)."""
    # The clock's columns C and D rise from the tail's gate over the pair to
    # the jog, the pair's shortfall of "no unrelated metal" in its matching
    # test (BUILD.bazel), so it can't state clear("pair"): expand refuses
    # it, naming the two columns' cells within the pair's brackets
    # (ic/framework_tests/strongarm_picture_test.py).
    return draw_from_picture(p, layout, routing(), [SYMMETRY], "the drawn StrongARM")


@layout(schematic=strongarm)
def strongarm_layout(p: StrongArmParameters, layout: Layout) -> None:
    """The plain-pair StrongARM, routed from its picture, to abut its
    neighbours."""
    draw_strongarm(p, layout)
