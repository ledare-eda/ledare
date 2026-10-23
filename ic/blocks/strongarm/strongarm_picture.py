"""The StrongARM's routing, drawn.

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
rail's ends, as a landing on a rail with straps goes beyond them: they
land just beyond the PMOS row's outermost straps, 2.84 um from the axis
on gf180mcuD and 2.15 um on sky130A, where the rail reaches 6.3 and 4.77
um. On two tracks, the upper output's longer route and the lower one's
nearness to the clock's metal below gave the outputs unequal capacitances,
which cancelled each other in the offset (README.md, "The picture's layout").

The internal nodes' columns (A, B) rise from the pair's outermost drains
to the reset switches' drains, and join the latch's sources on the way.
The tail rises from the tail transistor on the axis to the pair's sources;
the clock leaves the tail's gate on m2 (line clock) for two columns (C, D)
that rise over the pair to the channel above it (jog), and from there on
the axis to the PMOS row's gates and the top edge. The inputs fall from
the pair's gates to the bottom edge. An arrow on the line top, or the
last, ends each of these columns, the outputs' trunks, the clock's and the
inputs', at the cell's edge, where the schematic says that a parent joins
its port, so that its pin reaches the edge.

The tail's gate is on the axis too, under the tail's column, so its via is
drawn beside the column: a cell holds one of them.
"""

from __future__ import annotations

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    Style,
    columns_from_proto,
    layout,
    pins_from_proto,
    reach_from_proto,
    row,
    style_from_proto,
    tap,
)
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    draw,
    expand,
    mirror_x,
    parse,
)

ROUTING = """
          A     I           C           G     N                       T                       P     H           D           J     B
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
vdd     [•──────────────────────────────║─────║───────────────────────║──────── vdd ──────────║─────║──────────────────────────────•]
pmos                  [  vdd.sd↑ @vdd   ║     ║                       ║                       ║     ║                 ]  # M9 M7 M5 | M6 M8 M10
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
clock                       •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
                • inp.g↓                                              ║ │                                            inn.g↓ •
tail            ║                                    [                ║clk.g           ]                                    ║  # M0 | M0
                ║                                    [  tail.sd↓ ━━━━━•━━━━━ tail.sd↓  ]                                    ║
                ║                                    [  vss.sd↓ @vss                   ]                                    ║
vss     [───────║────────────────────────────────────────────────── vss ────────────────────────────────────────────────────║───────]
                ↓@inp                                                                                                   @inn↓
"""

# The schematic doesn't name the internal nodes, so they are named after a
# terminal, M1.d and M10.d, which a keyword can't write.
SYMMETRY = mirror_x(
    {"M1.d": "M10.d"}, inp="inn", outp="outn", A="B", I="J", C="D", G="H", N="P"
)


def routing() -> Picture:
    """The StrongARM's picture, as draw_strongarm_picture expands it."""
    return parse(ROUTING)


def place_strongarm(layout: Layout) -> NativeRows:
    """The plain pair's rows, with explicit channel gaps."""
    # Native-envelope gaps, top to bottom, about the least that the picture
    # fits in (200 to 300 nm less doesn't): none above the PMOS row, whose
    # tracks are over it; the gates' channel; the internal nodes, the
    # latch's drains and the clock's jog; the inputs and the tail's clock;
    # none for the tail's straps.
    gaps = {
        "gf180mcuD": (0, 1500, 1200, 600, 0),
        "sky130A": (0, 1300, 1300, 600, 0),
    }.get(layout.pdk.name)
    if gaps is None:
        raise LayoutError(f"the drawn StrongARM has no gaps for {layout.pdk.name}")
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row("M9 M7 M5 | M6 M8 M10", name="pmos", sd="up"),
        row("M3 | M4", name="latch", sd="down"),
        row("M1 | M2", name="pair", sd="up"),
        row("M0 | M0", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=gaps,
    )


# The outputs' crossing that each PDK's parameter file chooses for the
# rows-engine layout (params/<pdk>.textproto). The picture crosses on three
# levels whatever outputs_crossing says, so it takes the file's choice and
# refuses the other, so that a sweep over the crossing fails rather than
# drawing the same picture for each.
_FILES_CROSSING: dict[str, Style] = {
    "gf180mcuD": "two_tracks",
    "sky130A": "four_tracks",
}

_ROWS_ENGINE = "ic.blocks.strongarm.strongarm_layout:strongarm_layout"


def _choice(p: StrongArmParams, field: str) -> str:
    """`field: VALUE`, as a parameter file writes it."""
    descriptor = p.DESCRIPTOR
    assert descriptor is not None
    enum = descriptor.fields_by_name[field].enum_type
    assert enum is not None
    return f"{field}: {enum.values_by_number[getattr(p, field)].name}"


def undrawn(
    p: StrongArmParams, pdk: str, *, crossing: Style | None = None
) -> list[str]:
    """The parameters' choices that the picture doesn't draw, which the
    rows-engine layout does, each with why. An unset choice is the
    picture's own. ``crossing`` is the outputs' crossing that the picture
    draws, if the rows engine has it too (strongarm_four_tracks_picture.py),
    which it takes besides the parameter file's; else it crosses them on
    three levels."""
    found = []
    if p.input_pair == StrongArmParams.CROSS_COUPLED_QUAD:
        found.append(f"{_choice(p, 'input_pair')}: it draws the plain input pair")
    if p.HasField("input_pair_columns") and (
        columns_from_proto(p.input_pair_columns) == "clear"
    ):
        found.append(
            f"{_choice(p, 'input_pair_columns')}: its clock crosses the pair, "
            "so it keeps no columns clear"
        )
    if p.HasField("outputs_reach") and reach_from_proto(p.outputs_reach) != "top":
        found.append(
            f"{_choice(p, 'outputs_reach')}: the outputs' pins reach the top "
            "edge from their crossing (TOP)"
        )
    if p.HasField("inputs_reach") and reach_from_proto(p.inputs_reach) != "bottom":
        found.append(
            f"{_choice(p, 'inputs_reach')}: the inputs' pins reach the bottom "
            "edge from the pair's gates (BOTTOM)"
        )
    if p.HasField("outputs_pins") and pins_from_proto(p.outputs_pins) != "one":
        found.append(
            f"{_choice(p, 'outputs_pins')}: each output has one pin, its trunk (ONE)"
        )
    files = _FILES_CROSSING.get(pdk)
    if (
        files is not None
        and p.HasField("outputs_crossing")
        and style_from_proto(p.outputs_crossing) not in (files, crossing)
    ):
        if crossing is None:
            why = (
                "it crosses the outputs on three levels, and takes only the "
                f"parameter file's {files.upper()}, the rows-engine layout's choice"
            )
        else:
            why = f"it crosses the outputs as {crossing.upper()}"
            if files != crossing:
                why += (
                    f", and takes the parameter file's {files.upper()} too, the "
                    "rows-engine layout's choice"
                )
        found.append(f"{_choice(p, 'outputs_crossing')}: {why}")
    return found


def draw_strongarm_picture(p: StrongArmParams, layout: Layout) -> Drawn:
    """Draw the plain pair from its picture. The picture chooses the pins
    (the outputs' reaching the top edge, one each, and the inputs' the
    bottom) and the outputs' crossing, and refuses the parameters that
    choose others for the rows engine (`undrawn`)."""
    found = undrawn(p, layout.pdk.name)
    if found:
        raise LayoutError(
            "the drawn StrongARM doesn't draw "
            + "; ".join(found)
            + f"; the rows-engine layout does (--layout={_ROWS_ENGINE})"
        )
    native = place_strongarm(layout)
    # It states no technique. The clock's columns C and D rise from the
    # tail's gate over the pair to the jog, the pair's shortfall of "no
    # unrelated metal" in its matching test (BUILD.bazel), so it can't state
    # clear("pair"): expand refuses it, naming the two columns' cells within
    # the pair's brackets (strongarm_picture_test).
    expansion = expand(routing(), native, name="strongarm", symmetry=[SYMMETRY])
    return draw(layout, expansion, native)


@layout(schematic=strongarm)
def strongarm_picture_layout(p: StrongArmParams, layout: Layout) -> None:
    """The plain-pair StrongARM, routed from its picture."""
    draw_strongarm_picture(p, layout)
