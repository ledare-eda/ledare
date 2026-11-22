"""Some of the expansion's fixtures expanded by `stick_expand` and lowered
(proposals/done/stick_blocks.md, "Where the tests go", "Ledare's own,
lowered"), on blocks of the test's own, which copy no block, with the
fixtures' devices and nets: each fixture's rows placed by `Layout`, as
the diagram declares them, the graph that `stick_expand` writes on them
converted by graph_messages.py and lowered by routing/lowered.py, as the
drawing step lowers it.

- contacts.stk: two rows whose contacts face each other on one track,
  sharing their vias, and a wire that takes one contact;
- shared_too_near.stk: contacts.stk's track on a tail of one finger,
  whose drain stands beside the pair's middle source, too near for a via
  each, which the lowering's proof refuses;
- shared_too_near_mirrored.stk: its track's column over the tail's drain,
  under a mirror_x that pairs the column with itself, which the drain holds
  off the axis, a conflict that the lowering names;
- gates_facing.stk, gates_facing_mirrored.stk: two rows whose gate straps
  face each other on one track, sharing their via, and the same under a
  `mirror_x`, whose via on the axis is its own image;
- capacitor.stk: a capacitor's terminal a taken by a wire of a
  neighbouring frame on m5, on its own metal on gf180mcuD and landed on
  from m4 on sky130A;
- terminals.stk: a resistor's terminal landed on from m1;
- lone_terminal.stk: a wire that takes one terminal alone on its own
  metal, which `stick_expand` refuses, as the lowering refuses its pin
  that nothing meets.
- columns.stk: columns joined by wires above, below and on their own
  layer, run on to the cell's edges, their pins there and whole;
- edges_both.stk, edges_sides.stk, and each under a mirror_x: columns to
  the top and bottom edges and wires to the left and right ones, each its
  net's pin, which reaches its edge, and nothing but pin metal beyond the
  rest;
- edges_mirror_y.stk, a column from the top edge to the bottom, its own
  image under a mirror_y, and edges_half_turn.stk, half_turn.stk's
  columns to the top edge, whose images under the half_turn run to the
  bottom one, each its net's pin: each pin reaches its edge, the cell as
  large as its twin's, whose column ends at the rails that it joins
  (edges_mirror_y_plain.stk), or whose columns are no pins
  (half_turn.stk);
- layer_change.stk: a column of no height where a run changes layer, and
  a wire to the cell's edge with its pin there;
- landings.stk: a column landed on a track between two contacts, and one
  on a track of one gate via (`Via.on`);
- over.stk: a column over a set's middle contact, whose via rises to it,
  and one over the gap between the middle two;
- part_over_outer.stk: a column over the outer part of a half's contacts,
  whose via rises from the outermost;
- part_left_of_supports.stk: two columns, each held left of the support
  of a contact of a part of a half's set by a `left_of`;
- part_cuts_lowered.stk: a wire that takes a half's contacts in parts,
  the outer one's with one cut;
- rails.stk: a rail's contacts strapped to it, a column landed on it and
  columns beyond its ends on its metal taken on, on to the cell's edges;
- rail_gates.stk: a row's dummies' gate straps strapped on m1 to the rail
  above them;
- ends_when.stk: one diagram of both PDKs, a column within a row's ends on
  gf180mcuD and left of them on sky130A, by two `left_end` entries, each
  under its `when`, as the crossings' quad needs;
- strap_width.stk: a ground strap 1 um wide on m2 beside a narrow wire of
  its net on m2;
- strap_width_rows.stk: a strap 1 um wide between a capacitor and a
  resistor, one above the other;
- straps.stk: straps between two rows, on m1, a diode, and a strap beside
  a rail on m2 to columns beyond it;
- strap_pin_mim.stk: a strap on a MIM capacitor's bottom terminal alone,
  its pin, whose metal holds a via's pad from the metal above on gf180mcuD
  and not on sky130A, where `stick_expand` refuses it;
- strap_pins.stk: straps that are pins: a diode's and a strap between two
  rows' pieces, a strap beside a rail's piece between two columns, and a
  strap on one terminal alone, whose pin is the terminal's own metal;
- strap_span_joined.stk: a strap's pin between two columns that land
  among two resistors' bracketed terminals, the run's own piece between
  their vias;
- wire_pin_landed.stk: a wire's pin between two columns that land among
  two resistors' bracketed terminals, the run's own piece between their
  vias;
- rail_landings.stk: a strap landing on each end of a rail, and one
  landing on a rail's end where its metal is taken on to a column beyond
  it, each held at its end;
- rail_landing_brackets.stk: a strap whose rail is written after empty
  brackets, which count as no join, held at the rail's right end;
- passive_straps.stk: a capacitor's and a resistor's terminals joined one
  above the other, and terminals and a body joined to columns beside them;
- over_shared.stk: a column over the lower row's contact that shares the
  upper row's via, which rises to the column;
- pin_landings.stk: a pin between two columns that land among a set, the
  wire's own pieces from the first to the last of its vias, one pin, and a
  rail's own pin, where it has none;
- substrate_tie.stk: a rail of vss, a ground port that no transistor of
  the rows, PMOS alone, has as its bulk: a substrate tie, the substrate's
  taps outside the well, its rail vss's pin;
- frames_ordered.stk: a column joined in two frames, in the order that
  its `above` states;
- frames_per_variant.stk: a frame that exists on sky130A alone, its row
  in the first frame's rows on gf180mcuD, and a gap to the frame after
  it, which stands beside the first frame where it doesn't exist;
- order_columns.stk, order_ends.stk, order_tracks.stk: the orders that
  the text binds, two columns whose metal overlaps in height, columns
  beyond the bands' ends, and two tracks whose wires pass each other, which
  every fixture's tracks in `rows` against the bands come with too;
- order_straps.stk: tracks in `rows` against the straps that land on the
  rails beside them, which stand at the rails' heights;
- order_strap_body.stk: a track below a row of resistors against a wide
  strap that lands on the row's body;
- order_unpassing.stk: two tracks whose wires, ended by contacts, the text
  alone can't say pass each other, which keep their written order;
- order_row_track.stk: a row's `above` and `below` tracks against the bands
  beyond their rows, and a strap on one of them;
- order_row_track_far.stk: a row's `above` track that takes none of its
  row's contacts, whose columns to the bottom edge and to a rail below pull
  it down, held above the band below its row;
- left_of.stk, above.stk: a `left_of` and an `above` between things that
  the written order doesn't bind, against the order of `columns` and of
  `rows`, which the lowering then draws so;
- order_frames.stk: three columns whose heights overlap, one of them
  joined in another frame between its joins in its own, each two ordered;
- left_of_layers.stk: a `left_of` on m4, which a wire has only at an
  interior join;
- left_of_bound.stk: a `left_of` that names what the text binds too, whose
  order keeps, with the pads;
- order_trunk.stk: a trunk and its landing, whose runs meet at one line
  alone, where a wire's piece runs from one to the other, ordered by the
  piece alone;
- order_through.stk: a trunk and its landing joined through a contact
  between them on one wire, ordered by the path of its pieces alone;
- column_within.stk: a column written within a wide row's ends and
  before a narrow row's, held within the wide one's by its centre line and
  drawn past the narrow one's end, and a column within the narrow row's
  ends whose wire, wider than the row, overhangs its end while its centre
  line stands within it;
- junction_within.stk: a column of no run, joined on its own layer by a
  strap on its band's line alone, whose junction there a within holds by
  its point;
- order_landings.stk: two columns whose runs meet at one line alone, both
  landed among the contacts in a wire's brackets there, which no piece
  orders, so that their order is stated;
- cells_layers.stk: a mirror_x over a lone cell whose pins of a pair stand
  at each other's mirror places, two of them on m2 and m3, whose straps'
  vias aren't images and give no centre, and two on m3, which give it,
  about which the lowering stands the columns that it pairs;
- cells_rail_pin_columns.stk: a wire on m1 that continues a row of cells'
  rail pin out through three columns on m2 beyond the cells, `a`, `c` and
  `b`, its pin between `a` and `b`: each piece of it a pin of its own, as
  pieces that continue a rail are;
- cells_lowered.stk: a row of cells, two instances of a child block placed
  as the cell that the child drew (fixtures/library.txtpb), given to the
  layout by its module, a track over the row landed on their pins by via3,
  both pins of one port among them, each cut within its pin, and their
  rails continued at their own width, out to the cell's edges and from one
  cell's to the other's;
- cells_through.stk: a cell's rail continued on its metal to another
  cell's terminal there, and no further, the piece beyond no continuation;
- cells_upright.stk: X2 turned a quarter, its vss rail standing upright on
  m1, which a column on m1 continues from its top end to the cell's top
  edge and from its bottom end to the bottom edge, as wide as the rail is
  across and on its middle line;
- cells_upright_between.stk: X1 and X2 turned a quarter in two rows, one
  above the other, a column on m1 standing on both upright vss rails: the
  piece between them continues the lower one up to the upper one's bottom
  end, at the lower rail's width and on its middle line;
- cells_upright_blocked.stk: the same with X2's rail crossed by a wire on
  m1 where the column stands on it: X1's rail continued down to that pin
  and no further, the column below it plain, at its own width;
- cells_reserved.stk: a track on m3 between two pins deep inside a child
  that fills m3, which its order above the row keeps off the child's
  reserved metal, so that the lowering refuses it, naming the order;
- cells_over_terminal.stk: a track on a layer that its child fills, landed
  on the child's pin there by the via of a column over it, which holds it
  there, so that it takes no order against its row;
- cells_outside_ends.stk: columns before the left end and after the right
  end of two rows of cells, at their heights, in a diagram of no wire to
  an edge, which a solve of differences alone stands beyond the rows;
- cells_unordered_open.stk: a column unordered against a row of cells, on
  m3, which its cell leaves open and draws nothing on, which its wire to
  the cell's pin stands over the cell's edge, as no order keeps it beside
  the cell;
- cells_unordered_beside.stk: a column on m3, ordered left of XK's row
  and unordered against X5's, which fills m3, joined to XK's pin by a
  track over it, which the lowering keeps off X5 by an order against its
  row's bound that its completion takes, so that it stands beside X5;
- cells_unordered_across.stk: the same column on XK's pin, which its
  `over` holds over X5's middle, run down across X5, where no shape of
  X5's contests it, which the lowering refuses, naming the column, the row
  and X5;
- cells_mixed_layers.stk: XK, which leaves m3 open, beside XV, which fills
  it, a column on m3 joined to XK's pin by a track, which the lowering lets
  stand over XK, as each cell reserves the layers that it fills alone;
- cells_half_turn_unordered.stk: two columns on m4, which the strips
  leave open, on XV's and the turned XW's pins of mid, which a `half_turn`
  pairs, each unordered against its own row and held within the other, the
  bands' images, lowered at mirror places;
- most_gap_free.stk, most_gap_tight.stk, most_gap_loose.stk,
  most_gap_conflict.stk: two pairs of m2 columns, each column landed on an
  m3 wire to its net's contact at the far end of its row, which a free
  solve stands beside its contact, a device apart from the other; held by
  `most_gap` at most 700 nm apart on sky130A and 900 on gf180mcuD, they are
  drawn that near, and at most 10 um apart, which the free cell meets, they
  draw the free cell; held at 340 and 280 nm on sky130A, the resistor
  preamp's bounds and the least that the columns' widths and m2's space
  allow, which `stick_check` lets pass, the two columns' vias on one track
  stand their m3 pads 630 nm apart, and the solve refuses the bound as a
  conflict that names it, where the preamp's steps land on staggered
  tracks;
- most_gap_mirrored.stk, most_gap_mirrored_free.stk: most_gap_free.stk's
  columns paired by a mirror_x, over a wider input row, an output's step and
  its side's input's, at different heights, held at most 340 nm apart, whose
  images the correspondence holds so too, and free;
- cells_order_pin.stk, cells_most_gap_pin.stk, cells_most_gap_pin_tight.stk:
  a column on X1's pin of bias alone, with no run, and one on the same metal
  beside the row, which a strap joins to it: the pin stands for the first in
  their order, and for it in a `most_gap`, by its point, at 600 nm, which the
  free cell meets, and at 500, nearer than the pin lets its point stand;
- cells_order_pin_shared.stk: cells_order_pin.stk with a second column,
  `down`, which leaves the same pin for the bottom edge: the two take no
  order;
- cells_order_pin_shared_reversed.stk: the same on XK, `down` written first,
  each joined by a strap of its own on either side;
- cells_order_pin_via.stk: cells_order_pin.stk with `b_left` on m4, which the
  m3 strap lands on by a via: the strap's stops take no order;
- cells_twin_columns.stk: X7's facing m3 pins `l` and `r`, each with a column
  on it alone, written as the cell places them, which take no order;
- cells_twin_mixed.stk: columns on X7's `p` on m2 and `q` on m3, one landing
  by a via and one on its pin alone, which take an order on m3;
- cells_twin_columns_turned.stk: the same with X7 turned by 270 degrees, the
  pins one above the other sharing an interval across x, no order either;
- cells_pin_terminal.stk: a column on XK's pin alone, 1200 nm across, and a
  run within the row beside it, joined from a track above, which the order
  holds clear of the pin's whole terminal;
- cells_pin_wide.stk, cells_pin_wide_gap.stk: a column on the pin of X1
  turned a quarter, 1000 nm across, whose point a strap through it to
  columns on both sides leaves free, and a `most_gap` that moves it;
- cells_flush_unordered.stk: cells_flush.stk's column on its pin, unordered
  against the pin's row and written before its left end, which the pin
  holds as it holds the ordered one;
- unordered.stk: a column on a gate via, unordered against the row below,
  whose end the via stands outside by less than half the column's width:
  no order and no within hold it against that row, and it lowers on the
  via, its wire over the row's end, a place that neither side of `columns`
  admits.

A column over an even set of a transistor's contacts that an m1 strap
takes (over_strap_even.stk) expands but doesn't lower here: the strap
between the middle two runs over the contact of another net between them,
as any two of a net's contacts in the test's rows have one between them.

And 2e's symmetry statements, each lowered with its correspondence and
the gaps that it holds equal stated on the layout, as the drawing step
states them:

- mirror_x.stk: a mirrored row's contacts and its columns paired across
  its axis, and a set that is its own image, its middle contact paired
  with itself;
- mirror_y.stk: two rows of one device turned top to bottom, their gaps to
  the rails held equal;
- half_turn.stk: two mirrored rows turned about their middle;
- half_turns.stk: two half turns over the same lines, the second's centre
  its written `about`, which binds;
- passive_mirror.stk: two resistors' terminals, each strapped to one
  column, whose vias the correspondence pairs;
- pinned_images.stk: two pinned gaps that are images, stated 0 nm and 1 nm,
  which the rows place alike;
- ends.stk: two free ends, each the other's image, which only their
  correspondence holds (stick_blocks.md, "Contacts"), each wire reaching
  towards the other's as near as the layout draws two nets apart;
- own_image_set.stk: a column paired with itself and a set's middle
  contact, each its own image, on the rows' axis;
- half_turn_swapped_refused.stk: a `half_turn` that swaps outn and outp
  over two rows whose drains, as placed, are their own nets' images, which
  the front end pairs by net and the expansion refuses, as it pairs no node
  on the placed rows;
- frames_mirrored.stk: two frames side by side, each with its own
  mirror_x, each pairing its own frame's points about its own axis;
- frames_mirror_y.stk: a mirror_y in the second of two frames, which holds
  its own rows' gaps equal and not the first frame's.
- image_gaps.stk: a mirror_y over rows whose channels need unlike room,
  two tracks against one, its derived gaps held equal in the room and
  drawn so; image_gaps_pinned.stk, the wider one pinned, its free image as
  wide; image_gaps_pinned_short.stk, the narrower one pinned, which the
  lowering refuses; image_gaps_apart.stk, both at least a width, the
  narrower placed as wide as the wider.

And 2f's statements, each stated on the layout as the drawing step states
them, those that the rows draw by before the rows are placed, as
`stick_declarations` writes them beside the declarations, and the others
with the abutting edges before the graph is lowered:

- cuts.stk: two cuts along x at a gate strap's via and one cut at each
  via of a set of contacts, the joins' `cuts`;
- cuts_shared.stk: one cut at the via that a column rises from, which the
  contacts' `cuts` names;
- via_cuts.stk: two cuts along y at a column's via on a rail, and a
  width;
- rail_landing_cuts.stk: one cut at a strap's landing on a rail, its
  join's `cuts`, and two along x at another's and at its column's via, its
  strap's;
- spacing.stk, width.stk, clear.stk, shield.stk: a spacing and a width
  on a layer, which the graph holds too, rows kept clear and a column
  shielded;
- least_spaces.stk: the least space of a net's metal, and of the rows'
  poly, which the rows draw by;
- no_end_pads_at.stk: the rooms of end pads released at the vias of the
  joins that a `no_end_pads` names (`at`), and kept at their neighbours,
  on gf180mcuD, whose descriptor names metals for end pads;
- single_cuts.stk: a net's single cuts, which the rows' heads draw by,
  and the cuts' heuristic mode;
- abut.stk: the cell's abutting edges.

Each case's rows are the diagram's declarations, which
`stick_declarations` writes in the variant, placed by
`Layout.place_declarations`, so that they are what the diagram declares,
written nowhere else; a row of cells' cells are its children's, which the
layout is given by their modules, as a diagram parent's draw step is.

Nothing is finished: the fixtures route a few nets of their blocks, so
`finish` would find the others open. That the lowering draws them is what
the test holds.
"""

from __future__ import annotations

import argparse
import contextlib
import io
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import units
from ledare.layout import abutment, cell_pb2, pinning, statements_pb2
from ledare.layout.cell import Edge, Shape
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.fill import fill_exclusion
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import Layout, NativeRows, _gaps_alike
from ledare.layout.routing.graph import Graph, Pin, Via
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of, room
from ledare.layout.routing.lowering.metric import BoxDependent, ConstraintError
from ledare.layout.routing.lowering.results import Unproven
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements import (
    Alike,
    Cleared,
    CutChoices,
    LeastSpaces,
    NoEndPads,
    Shielded,
    SingleCuts,
    Spaced,
    Stated,
    TwoCuts,
    Widened,
)
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.stick.frontend import part_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import Mirrored, Symmetric
from ledare.schematic.schematic import (
    Block,
    Netlist,
    bias,
    ground,
    inp,
    out,
    supply,
)

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"

# The rectangle's side at each edge of the cell.
_SIDE = {"top": "y1", "bottom": "y0", "left": "x0", "right": "x1"}

# The test's files, by flag: set from the command line in `main`.
FILES: dict[str, str] = {}


def _file(flag: str) -> str:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(FILES[flag])
    assert path is not None, flag
    return path


# The mirrored pairs that a fixture's rows mirror beyond the differential
# pair's, by fixture, which the test's block declares for it alone.
_PAIRS: dict[str, tuple[tuple[str, str], ...]] = {
    "gates_facing_mirrored": (("MA", "MB"), ("MC", "MD")),
    "frames_mirrored": (("MA", "MB"),),
}


def block(
    pdk: pdk_lib.Pdk,
    *,
    mirrored: bool = False,
    pairs: tuple[tuple[str, str], ...] = (),
) -> Block:
    """The fixtures' devices and nets (fixtures/circuit.txtpb), at the
    PDK's devices: a differential pair M1 and M2 on a tail M0, their loads
    M3 and M4, resistors R1 from outp to mid and R2 from mid to vss, a MIM
    capacitor C1 from outp to vss, and the NMOS MA to MD from outp and outn
    to vss, their gates on bias, as M0's are; the pair mirrored where
    ``mirrored``, and each of ``pairs``, as a row that mirrors them needs."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(2), l=units.nm(500), fingers=2)
    pmos = core.pmos(w=units.um(2), l=units.nm(500), fingers=2)
    netlist = Netlist()
    netlist.add("M0", nmos, d="tail", g="bias", s="vss", b="vss")
    netlist.add(
        "M9",
        core.nmos(w=units.um(1), l=units.nm(500)),
        d="tail",
        g="bias",
        s="vss",
        b="vss",
    )
    netlist.add("M1", nmos, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="tail", b="vss")
    netlist.add("M3", pmos, d="outn", g="outn", s="vdd", b="vdd")
    netlist.add("M4", pmos, d="outp", g="outn", s="vdd", b="vdd")
    for name, drain in (("MA", "outp"), ("MB", "outn"), ("MC", "outp"), ("MD", "outn")):
        netlist.add(name, nmos, d=drain, g="bias", s="vss", b="vss")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    netlist.add("R1", unit, a="outp", b="mid", body="vss")
    netlist.add("R2", unit, a="mid", b="vss", body="vss")
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
    netlist.add("C1", cap, a="outp", b="vss")
    if mirrored:
        netlist.add_intents(Mirrored(("M1", "M2")))
    for pair in pairs:
        netlist.add_intents(Mirrored(pair))
    return netlist.build(
        "stick_lowered",
        [
            inp("inp"),
            inp("inn"),
            bias("bias"),
            out("outp"),
            out("outn"),
            out("mid"),
            supply("vdd"),
            ground("vss"),
        ],
    )


# The fixtures whose rows of cells place the child block `stage`, of
# `cells_block`'s layout.
_CELLS = (
    "cells_flush",
    "cells_flush_unordered",
    "cells_half_turn_unordered",
    "cells_flush_both",
    "cells_flush_both_open",
    "cells_flush_pair",
    "cells_flush_wide",
    "cells_layers",
    "cells_lowered",
    "cells_through",
    "cells_upright",
    "cells_upright_between",
    "cells_upright_blocked",
    "cells_reserved",
    "cells_over_terminal",
    "cells_outside_ends",
    "cells_unordered_open",
    "cells_unordered_beside",
    "cells_unordered_across",
    "cells_mixed_layers",
    "cells_order_pin",
    "cells_most_gap_pin",
    "cells_most_gap_pin_tight",
    "cells_order_pin_shared",
    "cells_order_pin_shared_reversed",
    "cells_order_pin_via",
    "cells_twin_columns",
    "cells_twin_columns_turned",
    "cells_twin_mixed",
    "cells_pin_terminal",
    "cells_pin_wide",
    "cells_pin_wide_gap",
    "cells_rail_pin_columns",
)


# The fixtures' rows of cells' instances (`cells_block`): each one's child,
# by its name in fixtures/library.txtpb, and its ports' nets.
_INSTANCES: dict[str, tuple[str, dict[str, str]]] = {
    "X1": ("stage", {"a": "bias", "y": "mid", "vdd": "vdd", "vss": "vss"}),
    "X2": ("stage", {"a": "mid", "y": "tail", "vdd": "vdd", "vss": "vss"}),
    "X3": ("plug", {"vss": "vss"}),
    "X4": ("bar", {"vss": "vss"}),
    "X5": ("big", {"p": "bias"}),
    "X6": ("tab", {"vss": "vss"}),
    "X7": ("twin", {"l": "outp", "r": "outn", "p": "inp", "q": "inn"}),
    "XK": ("plank", {"p": "bias"}),
    "XS": ("strip", {"d": "tail", "h": "mid", "o": "bias", "s": "vss"}),
    "XU": ("strip", {"d": "tail", "h": "mid", "o": "bias", "s": "vss"}),
    "XV": ("strip", {"d": "tail", "h": "mid", "o": "bias", "s": "vss"}),
    "XW": ("strip", {"d": "tail", "h": "mid", "o": "bias", "s": "vss"}),
}


def cells_block(
    pdk: pdk_lib.Pdk, only: Sequence[str] | None = None
) -> tuple[Block, dict[str, str]]:
    """The block of the fixtures' rows of cells (fixtures/circuit.txtpb's
    instances) and the names of its children's modules, which their blocks'
    digests name, by their names in fixtures/library.txtpb: `stage`, an
    inverter of ports a, y, vdd and vss, placed as X1 from bias to mid and
    as X2 from mid to tail; `plug`, `bar` and `tab`, of a port vss, placed
    as X3, X4 and X6; `big`, of a port p, placed as X5 on bias; `twin`, of
    ports l, r, p and q, placed as X7 on outp, outn, inp and inn; `strip`,
    of ports s, h, d and o, placed as XS, XU, XV and XW on vss, mid, tail
    and bias, XS and XU a pair; `plank`, of a port p, placed as XK on
    bias; and `turn`, of ports u and w, and `tie`, of a port c, which the
    expansion's fixtures alone place.
    Each child's devices are its own business: the parent's rows place its
    cell. Where `only` names some of the instances, the block holds those
    alone, and the ports of their nets, as a diagram with subcells, which
    places every instance of its block, draws one (stick_format.md,
    "Subcells")."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(1), l=units.nm(500))
    stage = Netlist()
    stage.add(
        "MP", core.pmos(w=units.um(2), l=units.nm(500)), d="y", g="a", s="vdd", b="vdd"
    )
    stage.add("MN", nmos, d="y", g="a", s="vss", b="vss")
    blocks = {
        "stage": stage.build(
            "stage", [inp("a"), out("y"), supply("vdd"), ground("vss")]
        )
    }
    for name, port in (
        ("plug", ground("vss")),
        ("bar", ground("vss")),
        ("tab", ground("vss")),
        ("big", out("p")),
    ):
        one = Netlist()
        net = port.name
        one.add("MN", nmos, d=net, g=net, s=net, b=net)
        blocks[name] = one.build(name, [port])
    twin = Netlist()
    twin.add("MN", nmos, d="p", g="l", s="q", b="r")
    blocks["twin"] = twin.build("twin", [inp("l"), inp("r"), out("p"), out("q")])
    turn = Netlist()
    turn.add("MN", nmos, d="u", g="w", s="u", b="u")
    blocks["turn"] = turn.build("turn", [inp("u"), out("w")])
    tie = Netlist()
    tie.add("MN", nmos, d="c", g="c", s="c", b="c")
    blocks["tie"] = tie.build("tie", [inp("c")])
    plank = Netlist()
    plank.add("MN", nmos, d="p", g="p", s="p", b="p")
    blocks["plank"] = plank.build("plank", [inp("p")])
    strip = Netlist()
    strip.add("MN", nmos, d="s", g="h", s="o", b="d")
    blocks["strip"] = strip.build("strip", [inp("d"), inp("h"), inp("o"), inp("s")])
    netlist = Netlist()
    placed = [name for name in _INSTANCES if only is None or name in only]
    for name in placed:
        child, nets = _INSTANCES[name]
        netlist.add(name, blocks[child], **nets)
    # The two strips a pair of the schematic's, which a row mirrors.
    if {"XS", "XU"} <= set(placed):
        netlist.add_intents(Symmetric(("XS", "XU")))
    used = {net for name in placed for net in _INSTANCES[name][1].values()}
    ports = [
        bias("bias"),
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        out("mid"),
        out("tail"),
        supply("vdd"),
        ground("vss"),
    ]
    parent = netlist.build(
        "stick_lowered_cells", [port for port in ports if port.name in used]
    )
    return parent, {name: b.name for name, b in blocks.items()}


def children(modules: dict[str, str], pdk: str) -> ChildCells:
    """The children's cells, fixtures/library.txtpb's, drawn on gf180mcuD,
    each as a Library of its own of its module of `modules`, by its name
    there, given by its module alone, as a diagram parent's draw step is
    given it, on `pdk`: on sky130A the same shapes, which its rules take
    too."""
    library = cell_pb2.Library()
    with open(_file("--library")) as f:
        text_format.Parse(f.read(), library)
    found = []
    for cell in library.cells:
        alone = cell_pb2.Library(pdk=pdk, top=modules[cell.name])
        alone.cells.add().CopyFrom(cell)
        alone.cells[0].name = modules[cell.name]
        found.append(
            ChildCell.of_library(alone, f"fixtures/library.txtpb's {cell.name}")
        )
    return ChildCells(found)


def _edges(words: Sequence[str]) -> tuple[Edge, ...]:
    """The edges that `words` name, as `Layout.abut` takes them: a
    ValueError for a word that names none."""
    found: list[Edge] = []
    for word in words:
        edge = next((e for e in abutment.SIDES if e == word), None)
        if edge is None:
            raise ValueError(f"{word!r} is no edge of a cell")
        found.append(edge)
    return tuple(found)


def _variant(work: Path, pdk: str, layout: Layout) -> str:
    """The `--variant` of `layout`'s block on `pdk`, its files written into
    `work`, as `stick_check` and its siblings take it."""
    (work / "circuit.binpb").write_bytes(layout.schematic.package.SerializeToString())
    # No net's image matters to the expansion so far, nor does a parameter.
    (work / "images.binpb").write_bytes(b"")
    (work / "parameters.binpb").write_bytes(b"")
    files = [work / f"{name}.binpb" for name in ("parameters", "circuit", "images")]
    return ":".join(["fixture", pdk, *map(str, files), _file(f"--{pdk}")])


def _program(name: str, fixture: str, *flags: str) -> list[str]:
    """The command line of program `name` on fixture `fixture`, with
    `flags` after its own, which name its variant."""
    return [
        _file(f"--{name}"),
        f"--diagram={_file(f'--{fixture}')}",
        f"--descriptors={_file('--descriptors')}",
        f"--message={PARAMETERS}",
        # Both PDKs, so that a fixture can choose by `pdk()`; the variant
        # names the one that it is on.
        "--pdks=gf180mcuD,sky130A",
        f"--pdk-descriptors={_file('--pdk-descriptors')}",
        *flags,
    ]


def declared(
    fixture: str, pdk: str, layout: Layout, work: Path
) -> tuple[Declarations, list[Stated]]:
    """The declarations of fixture `fixture`'s rows in the variant of
    `layout`'s block on `pdk`, and the statements that the rows draw by, as
    `stick_declarations` writes them."""
    output = work / "declarations.binpb"
    statements = work / "statements.binpb"
    variant = _variant(work, pdk, layout)
    subprocess.run(
        _program(
            "stick_declarations",
            fixture,
            f"--variant={variant}",
            f"--output={output}",
            f"--statements={statements}",
        ),
        check=True,
    )
    drawn_by = statements_pb2.Statements.FromString(statements.read_bytes())
    return Declarations.FromString(output.read_bytes()), [
        statement_of_message(m) for m in drawn_by.statements
    ]


def expand(
    fixture: str, pdk: str, layout: Layout, native: NativeRows, work: Path
) -> subprocess.CompletedProcess[str]:
    """`stick_expand` on fixture `fixture` in the variant of `layout`'s
    block on `pdk`, on its rows `native`, writing into `work`."""
    assert native.placed is not None
    variant = _variant(work, pdk, layout)
    (work / "rows.binpb").write_bytes(native.placed.rows.SerializeToString())
    return subprocess.run(
        _program(
            "stick_expand",
            fixture,
            f"--variant={variant}",
            f"--rows={work / 'rows.binpb'}",
            f"--output={work / 'expanded.binpb'}",
        ),
        capture_output=True,
        text=True,
        check=False,
    )


class LoweredTest(unittest.TestCase):
    # The rows that the last lowering of `lowered` drew on.
    rows: NativeRows
    # The statements of the last expansion that `lowered` lowered.
    statements: list[Stated]
    # The statements that the rows of the last that `placed` placed draw by.
    drawn_by: list[Stated]
    # What the last lowering of `lowered` drew.
    drawn: DrawnGraph
    # The last expansion that `lowered` lowered.
    expanded: expansion_pb2.Expanded

    def placed(
        self, fixture: str, pdk_name: str, *, mirrored: bool = False
    ) -> tuple[Layout, NativeRows]:
        """`fixture`'s rows on `pdk_name`, its diagram's declarations placed
        in a layout of the test's block, its pair mirrored where
        `mirrored`."""
        pdk = pdk_lib.load(pdk_name)
        if fixture in _CELLS:
            parent, modules = cells_block(pdk)
            layout = Layout(parent, pdk, children(modules, pdk_name))
        else:
            layout = Layout(
                block(pdk, mirrored=mirrored, pairs=_PAIRS.get(fixture, ())), pdk
            )
        with tempfile.TemporaryDirectory() as work:
            declarations, self.drawn_by = declared(
                fixture, pdk_name, layout, Path(work)
            )
        layout.state(*self.drawn_by)
        return layout, layout.place_declarations(declarations)

    def lowered(
        self, fixture: str, pdk_name: str, *, mirrored: bool = False
    ) -> tuple[Graph, Layout, dict[str, tuple[int, int]]]:
        """Fixture `fixture` on `pdk_name`, its rows placed, its pair
        mirrored where `mirrored`, expanded and lowered: its graph, its
        layout and where the lowering put each node."""
        layout, native = self.placed(fixture, pdk_name, mirrored=mirrored)
        with tempfile.TemporaryDirectory() as work:
            ran = expand(fixture, pdk_name, layout, native, Path(work))
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            expanded = expansion_pb2.Expanded.FromString(
                (Path(work) / "expanded.binpb").read_bytes()
            )
        self.expanded = expanded
        self.statements = [statement_of_message(m) for m in expanded.statements]
        graph = graph_of_message(expanded.graph)
        # The statements, the gaps that the symmetry statements hold equal
        # among them, stated as the drawing step states them, and the abutting
        # edges.
        if expanded.abut:
            layout.abut(*_edges(expanded.abut))
        layout.state(*self.statements)
        drawn = apply_lowering(layout, graph, native.pins, objects_of(native))
        self.assertTrue(drawn.shapes)
        self.drawn = drawn
        # The rows as the lowering drew on them, placed again wider where it
        # widened a gap.
        self.rows = drawn.native or native
        return graph, layout, {name: (x, y) for name, x, y in drawn.points}

    def test_facing_contacts_lower_on_their_shared_vias(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("contacts", pdk)
                landings = [a.landing for a in graph.accesses]
                # Two contacts share a via.
                self.assertLess(len(set(landings)), len(landings))

    def test_contacts_too_near_for_a_via_each_on_one_track_are_refused(
        self,
    ) -> None:
        # The tail's one drain next to the pair's middle source, on one
        # track: their windows apart, but too near for a via each, which the
        # lowering's proof finds, as the contacts fix their x and no order
        # can part them. Located as the drawing step locates it, each via at
        # its join, and each join's line after.
        fixture = diagram.Diagram(
            Path(_file("--shared_too_near")),
            Path(_file("--descriptors")),
            ("gf180mcuD", "sky130A"),
            "fixture",
        )
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                with self.assertRaisesRegex(
                    Unproven,
                    r"^t_tail\.tail/pair\.tail\.sd\.5\.via \((via1|m1), tail\) and "
                    r"t_tail\.tail/tail\.tail\.sd\.1\.via \((via1|m1), tail\) lack a "
                    "proven separation",
                ) as raised:
                    self.lowered("shared_too_near", pdk)
                said = str(diagram.located(raised.exception, fixture, self.expanded))
                self.assertRegex(
                    said,
                    r"^t_tail\.tail/pair\.tail\.sd\.5\.via \(shared_too_near\.stk:12:46\) "
                    r"\((via1|m1), tail\) and t_tail\.tail/tail\.tail\.sd\.1\.via "
                    r"\(shared_too_near\.stk:12:70\) \((via1|m1), tail\) lack a proven "
                    "separation",
                )
                self.assertIn(
                    "Where the diagram writes them:\n"
                    "shared_too_near.stk:12:46: t_tail.tail/pair.tail.sd.5.via: the via "
                    'of the wire of "tail" on `t_tail` over one of `pair`\'s contacts of '
                    '"tail"\n',
                    said,
                )
                self.assertIn(
                    "shared_too_near.stk:12:70: t_tail.tail/tail.tail.sd.1.via: the via "
                    'of the wire of "tail" on `t_tail` over one of `tail`\'s contacts of '
                    '"tail"\n',
                    said,
                )

    def test_a_shared_track_lowers_between_its_rows(self) -> None:
        # Its vias on one line, between the rows; each escape reaches from
        # its contact to the track, from above or below: the pair's three,
        # and the tail's one, where it doesn't share the pair's via.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, _, points = self.lowered("contacts", pdk)
                vias = [
                    y
                    for name, (_, y) in points.items()
                    if name.startswith("t_tail.tail/") and name.endswith(".via")
                ]
                self.assertEqual(len(set(vias)), 1)
                pair, tail = (self.rows.objects[f"row.{r}"] for r in ("pair", "tail"))
                self.assertLess(tail.y1, vias[0])
                self.assertLess(vias[0], pair.y0)
                escapes = [
                    s.rect
                    for owner, s in self.drawn.shapes
                    if owner.startswith("t_tail.tail/")
                    and owner.endswith(".escape")
                    and s.layer == "m1"
                ]
                self.assertTrue(any(r.y1 > pair.y0 for r in escapes), escapes)
                self.assertTrue(any(r.y0 < tail.y1 for r in escapes), escapes)

    def test_a_column_on_the_axis_over_an_asymmetric_row_contradicts_the_mirror(
        self,
    ) -> None:
        # The shared track's column over the tail's one drain, which stands
        # right of the axis, under a mirror_x that pairs the column with
        # itself and so holds it on the axis: the lowering says the two
        # can't both hold, before its proof could find the contacts too
        # near.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                with self.assertRaisesRegex(
                    ConstraintError, r"(?s)contradictory geometry constraints.*mirror_x"
                ):
                    self.lowered("shared_too_near_mirrored", pdk, mirrored=True)

    def test_facing_gate_straps_lower_on_their_shared_via(self) -> None:
        # The upper row's gate strap and the lower row's, which face each
        # other on one track, escape to one via, the upper one's.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("gates_facing", pdk)
                (via,) = {a.landing for a in graph.accesses}
                self.assertEqual(via, "t_bias.bias/upper.bias.gate.0.via")
                self.assertEqual(len(graph.accesses), 2)
                self.assertIn(via, points)

    def test_facing_gate_straps_lower_on_one_via_that_is_its_own_image(
        self,
    ) -> None:
        # Under a `mirror_x`, the two rows' one gate strap each, across the
        # axis, share a via on the axis, which is its own image.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("gates_facing_mirrored", pdk)
                (via,) = {a.landing for a in graph.accesses}
                (mirror,) = graph.correspondences
                self.assertIn((via, via), mirror.pairs)
                # On the rows' axis, at x = 0.
                self.assertEqual(points[via][0], 0)

    def test_a_capacitors_terminal_a_lowers_on_its_metal_or_landed_on(
        self,
    ) -> None:
        for pdk, on_run in (("gf180mcuD", True), ("sky130A", False)):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("capacitor", pdk)
                landed = [
                    n for n in graph.nodes if isinstance(n, Via) and n.at == "cc.C1.a"
                ]
                self.assertEqual(not landed, on_run, graph.nodes)

    def test_a_resistors_terminal_lowers_landed_on(self) -> None:
        self.lowered("terminals", "gf180mcuD")

    def test_columns_lower_through_their_joins_to_the_edges(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("columns", pdk)
                self.assertTrue(any(e.run for e in graph.exports))

    def test_a_wire_to_an_edge_lowers_with_its_pin_there(self) -> None:
        graph, _, _ = self.lowered("layer_change", "gf180mcuD")
        self.assertIn(
            "t_outp.outp.change/outp_col-right", [e.segment for e in graph.exports]
        )

    # The edges that each edges fixture runs its pins on to.
    _EDGES: dict[str, dict[str, Edge]] = {
        "edges_both": {"outn": "top", "outp": "bottom"},
        "edges_both_mirror_x": {"outn": "bottom", "outp": "bottom"},
        "edges_sides": {"inp": "left", "inn": "right"},
        "edges_sides_mirror_x": {"inp": "left", "inn": "right"},
    }

    def test_pins_reach_their_edges_with_and_without_a_mirror(self) -> None:
        # Each column's pin reaches from its join to its edge, the cell's
        # edge there; and each track's wire to its edge.
        for fixture, edges in self._EDGES.items():
            for pdk in ("gf180mcuD", "sky130A"):
                with self.subTest(fixture=fixture, pdk=pdk):
                    _, layout, _ = self.lowered(fixture, pdk, mirrored=True)
                    box = layout.cell.bbox
                    self.assertEqual(
                        pinning.unreached(layout.cell.pins, box, edges), []
                    )
                    for net, edge in edges.items():
                        (pin,) = [p for p in layout.cell.pins if p.net == net]
                        self.assertEqual(
                            getattr(pin.rect, _SIDE[edge]), getattr(box, _SIDE[edge])
                        )

    def test_only_a_pins_own_metal_reaches_past_the_rest(self) -> None:
        # A pin reaches the extreme of everything else drawn, or, where its
        # via is the outermost shape, as far as its least area needs: only
        # pin metal is beyond the rest.
        for fixture in self._EDGES:
            for pdk in ("gf180mcuD", "sky130A"):
                with self.subTest(fixture=fixture, pdk=pdk):
                    _, layout, _ = self.lowered(fixture, pdk, mirrored=True)
                    pins = layout.cell.pins

                    def pin_metal(s: Shape) -> bool:
                        return any(
                            p.net == s.net
                            and p.layer == s.layer
                            and p.rect.contains(s.rect)
                            for p in pins
                        )

                    rest = Rect.bounding(
                        s.rect for s in layout.cell.shapes if not pin_metal(s)
                    )
                    beyond = [
                        s for s in layout.cell.shapes if not rest.contains(s.rect)
                    ]
                    self.assertTrue(all(map(pin_metal, beyond)), beyond)

    # The fixtures under a mirror_y and a half_turn, each with its twin,
    # whose column ends at its joins or whose columns are no pins, whether
    # it mirrors the pair, and the edges that each net's pins reach.
    _IMAGED_EDGES: dict[str, tuple[str, bool, dict[str, tuple[Edge, ...]]]] = {
        "edges_mirror_y": ("edges_mirror_y_plain", False, {"vss": ("top", "bottom")}),
        "edges_half_turn": (
            "half_turn",
            True,
            {"outn": ("top", "bottom"), "outp": ("top", "bottom")},
        ),
    }

    def test_pins_reach_the_edges_under_a_mirror_y_and_a_half_turn(self) -> None:
        # A mirror_y and a half_turn pair a column's end at the top edge
        # with one at the bottom edge, which the lowering doesn't reflect
        # across the cell's edges: each net's pins reach its edges, and the
        # cell is as large as its twin's. Under the half_turn, the twin's
        # columns run to the edges too: a column that ends at its one join
        # has no height, and is no column whose end could stand near the
        # edge, as a picture's that ends at its port does.
        for fixture, (plain, mirrored, edges) in self._IMAGED_EDGES.items():
            for pdk in ("gf180mcuD", "sky130A"):
                with self.subTest(fixture=fixture, pdk=pdk):
                    _, layout, _ = self.lowered(fixture, pdk, mirrored=mirrored)
                    box = layout.cell.bbox
                    for net, sides in edges.items():
                        for edge in sides:
                            self.assertEqual(
                                pinning.unreached(layout.cell.pins, box, {net: edge}),
                                [],
                            )
                    _, twin, _ = self.lowered(plain, pdk, mirrored=mirrored)
                    self.assertEqual(box, twin.cell.bbox)

    def test_a_column_lowers_landed_between_two_contacts(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("landings", pdk)
                landing = next(
                    n
                    for n in graph.nodes
                    if isinstance(n, Via) and n.name == "tail_col@t_tail"
                )
                assert landing.on is not None
                self.assertNotEqual(landing.on[0], landing.on[1])

    def test_a_column_over_contacts_lowers_on_the_middle_or_between_two(
        self,
    ) -> None:
        graph, _, _ = self.lowered("over", "gf180mcuD")
        vias = {n.name: n for n in graph.nodes if isinstance(n, Via)}
        self.assertEqual(vias["odd@t_tail"].bottom, "m1")
        self.assertIsNotNone(vias["even@t_outn"].on)

    def test_a_column_over_a_sets_outer_part_rises_from_its_outermost_contact(
        self,
    ) -> None:
        # `trunk` stands over the outer one of the left half's two contacts
        # of tail, whose via rises to it, left of the other's.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("part_over_outer", pdk, mirrored=True)
                vias = [n for n in graph.nodes if isinstance(n, Via)]
                (rises,) = [v for v in vias if v.name == "trunk@t_tail"]
                self.assertEqual((rises.bottom, rises.top), ("m1", "m3"))
                others = [v.name for v in vias if v.name.startswith("t_tail.tail/")]
                self.assertEqual(len(others), 1, others)
                self.assertLess(at["trunk@t_tail"][0], at[others[0]][0])

    def test_a_left_of_against_a_part_lowers_beside_its_contacts_supports(
        self,
    ) -> None:
        # Each column's m3 stands left of the support of the contact that
        # its statement names, on no layer of its own: `outn_col` left of
        # the left half's inner tail contact, and `outp_col` left of the
        # right half's outer one.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("part_left_of_supports", pdk, mirrored=True)
                objects = objects_of(self.rows)
                stated = [
                    o
                    for o in graph.orders
                    if o.items[1] in objects and objects[o.items[1]].role == "support"
                ]
                self.assertEqual(
                    sorted((o.items[0], o.layers) for o in stated),
                    [("outn_col/t_out-top", ()), ("outp_col/t_out-top", ())],
                )
                for order in stated:
                    piece, support = order.items
                    right = max(
                        s.rect.x1 for owner, s in self.drawn.shapes if owner == piece
                    )
                    self.assertLessEqual(right, objects[support].rect.x0, order.name)

    def test_a_rails_contacts_landings_and_metal_beyond_its_ends_lower(
        self,
    ) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("rails", pdk)
                self.assertTrue(any(s.continues for s in graph.segments))

    def test_a_rails_gate_straps_lower_strapped_to_it(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("rail_gates", pdk)
                straps = [s for s in graph.segments if s.name.endswith(".strap")]
                self.assertEqual(len(straps), 2)
                for strap in straps:
                    self.assertEqual(strap.layer, "m1")
                    # Straight up from the gate strap to the rail.
                    self.assertEqual(at[strap.start][0], at[strap.end][0])
                    self.assertLess(at[strap.start][1], at[strap.end][1])

    def test_straps_between_rows_a_diode_and_beside_a_rail_lower(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                self.lowered("straps", pdk)

    def test_straps_land_at_their_rails_ends(self) -> None:
        # Each landing's m1 pad, on the rail, stands flush with the end of
        # the rail's object as the rows place it, or less than a grid step
        # inside it where the pad's offset leaves the end off the grid: at
        # `top`'s right end too, where its metal runs on beyond it to
        # `vdd_right`.
        landings = (
            ("strap.vss.vss_left-ground/ground", "native.ground.rail", "left"),
            ("strap.vss.ground-vss_right/ground", "native.ground.rail", "right"),
            ("strap.vdd.top-vdd_right/top", "native.top.rail", "right"),
        )
        self.assert_flush("rail_landings", landings)

    def test_a_strap_after_empty_brackets_lands_on_its_rails_right_end(
        self,
    ) -> None:
        # An empty bracket counts as no join: `ground`, written after it,
        # is the strap's first join, and its other joins stand right of it.
        self.assert_flush(
            "rail_landing_brackets",
            (("strap.vss.ground-vss_right/ground", "native.ground.rail", "right"),),
        )

    def assert_flush(
        self, fixture: str, landings: Sequence[tuple[str, str, str]]
    ) -> None:
        """Fixture `fixture`'s withins are of `landings`, each a via, its
        rail's object and its end, and each via's m1 pad, on the rail, is
        drawn flush with that end, or less than a grid step inside it, on
        each PDK."""
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, layout, _ = self.lowered(fixture, pdk)
                self.assertEqual(
                    {(w.item, w.object, w.end) for w in graph.withins},
                    set(landings),
                )
                grid = layout.tech.grid
                objects = objects_of(self.rows)
                for via, rail, end in landings:
                    (pad,) = (
                        s.rect
                        for owner, s in self.drawn.shapes
                        if owner == via and s.layer == "m1"
                    )
                    edge = objects[rail].rect
                    inside = pad.x0 - edge.x0 if end == "left" else edge.x1 - pad.x1
                    self.assertGreaterEqual(inside, 0, (via, pad, edge))
                    self.assertLess(inside, grid, (via, pad, edge))

    def test_passive_terminals_joined_by_straps_lower(self) -> None:
        self.lowered("passive_straps", "gf180mcuD")

    def test_a_column_over_a_contact_that_shares_a_via_rises_from_it(
        self,
    ) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("over_shared", pdk)
                rises = next(
                    n
                    for n in graph.nodes
                    if isinstance(n, Via) and n.name == "c@t_tail"
                )
                self.assertEqual((rises.bottom, rises.top), ("m1", "m3"))

    def test_a_pin_between_two_landings_and_a_rails_own_pin_lower(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("pin_landings", pdk)
                # The pin between `a` and `b`, which land among the three vdd
                # contacts, is the wire's own pieces from the first to the
                # last of their vias, one pin: one rectangle that they make.
                self.assertEqual(
                    sorted((e.segment, e.parts) for e in graph.exports),
                    [
                        (
                            "t_vdd.vdd/load.vdd.sd.3-load.vdd.sd.4",
                            ("t_vdd.vdd/load.vdd.sd.4-load.vdd.sd.5",),
                        ),
                        ("top.pin", ()),
                    ],
                )
                # Drawn so: two pins of vdd, the rail's and the wire's, the
                # wire's from the first via to the last.
                pins = [p for net, p in self.drawn.routed.pins if net == "vdd"]
                self.assertEqual(len(pins), 2, pins)
                vias = [points[f"t_vdd.vdd/load.vdd.sd.{k}.via"][0] for k in (3, 4, 5)]
                wire = [p for p in pins if p.layer == "m2"]
                self.assertEqual(len(wire), 1, pins)
                self.assertLessEqual(wire[0].rect.x0, min(vias))
                self.assertGreaterEqual(wire[0].rect.x1, max(vias))

    def test_a_substrate_tie_lowers_as_the_substrates_taps_outside_the_well(
        self,
    ) -> None:
        # Its rows are the PMOS loads alone, and the tie of vss, whose
        # bulk no transistor of them is, is a row of the substrate's taps,
        # in p+, outside the loads' n-well, its rail vss's pin.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, layout, _ = self.lowered("substrate_tie", pdk)
                self.assertEqual([e.segment for e in graph.exports], ["tie.pin"])
                shapes = layout.cell.shapes
                taps = [s.rect for s in shapes if s.layer == "tap" and s.net == "vss"]
                self.assertTrue(taps)
                wells = [s.rect for s in shapes if s.layer == "nwell"]
                implants = [s.rect for s in shapes if s.layer == "pplus"]
                for tap in taps:
                    self.assertFalse(any(tap.overlaps(w) for w in wells), tap)
                    self.assertTrue(any(i.contains(tap) for i in implants), tap)

    def test_a_column_across_frames_lowers_in_the_order_stated(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("frames_ordered", pdk)
                link = next(s for s in graph.segments if s.name == "link/ground-roof")
                self.assertEqual((link.start, link.end), ("link_ground", "link_roof"))

    def test_a_frame_that_doesnt_exist_stands_nowhere(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                self.lowered("frames_per_variant", pdk)
                objects = objects_of(self.rows)
                pair = objects["row.pair"].rect
                # The tail's row, `low` in the first frame.
                tail = objects["row.low" if pdk == "gf180mcuD" else "row.tail"].rect
                load = objects["row.load"].rect
                if pdk == "gf180mcuD":
                    # The tail stands below the pair, in the first frame,
                    # and the last frame next to it, the gap between them
                    # stated.
                    self.assertLessEqual(tail.y1, pair.y0)
                    self.assertLess(tail.x0, pair.x1)
                    self.assertLess(pair.x0, tail.x1)
                    self.assertGreaterEqual(load.x0 - max(pair.x1, tail.x1), 1000)
                else:
                    # The tail stands in its own frame, between the first
                    # and the last.
                    self.assertLessEqual(pair.x1, tail.x0)
                    self.assertGreaterEqual(load.x0 - tail.x1, 1000)

    def test_two_columns_that_overlap_in_height_lower_in_their_order(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_columns", pdk)
                self.assertIn(
                    "left_of(outn_col, outp_col)", {o.label for o in graph.orders}
                )
                self.assertLess(at["outn_col@t_out"][0], at["outp_col@t_out"][0])

    def test_columns_beside_the_bands_lower_beyond_their_ends(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_ends", pdk)
                labels = {o.label for o in graph.orders}
                self.assertIn("left_of(vss_left, pair)", labels)
                self.assertIn("left_of(pair, vss_right)", labels)
                # The column within the bands' ends has no order against
                # them, nor those that the rail is taken on to against it.
                self.assertFalse({label for label in labels if "ground" in label})
                self.assertLess(at["vss_left.top"][0], at["vss_col@t_vss"][0])
                self.assertLess(at["vss_col@t_vss"][0], at["vss_right.top"][0])

    def test_a_column_lowers_within_its_bands_ends_by_its_centre_line(
        self,
    ) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("column_within", pdk)
                held = {(w.item.split("/")[0], w.object) for w in graph.withins}
                self.assertEqual(
                    held,
                    {
                        ("outn_col", "row.pair"),
                        ("outn_col", "row.ground"),
                        ("bias_col", "row.pair"),
                        ("bias_col", "row.tail"),
                    },
                )
                self.assertTrue(all(w.points for w in graph.withins))
                objects = objects_of(self.rows)
                pair, tail = objects["row.pair"].rect, objects["row.tail"].rect
                # Written within the wide row's ends and before the narrow
                # one's: its centre line within the wide row, past the narrow
                # one's left end.
                outn = at["outn_col.bottom"][0]
                self.assertLessEqual(pair.x0, outn)
                self.assertLess(outn, tail.x0)
                # Its 5 um wire wider than the narrow row: its centre line
                # within the row, its wire past one of its ends.
                bias = at["bias_col.top"][0]
                self.assertLessEqual(tail.x0, bias)
                self.assertLessEqual(bias, tail.x1)
                half = 2500
                self.assertTrue(bias - half < tail.x0 or tail.x1 < bias + half)

    def test_a_column_of_no_run_lowers_held_by_its_junctions_point(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("junction_within", pdk)
                junction = "bias_col@strap.bias.tail.gate-bias_col"
                self.assertEqual(
                    {(w.item, w.object, w.points) for w in graph.withins},
                    {(junction, "row.tail", True)},
                )
                tail = objects_of(self.rows)["row.tail"].rect
                self.assertLessEqual(tail.x0, at[junction][0])
                self.assertLessEqual(at[junction][0], tail.x1)

    def test_two_tracks_whose_wires_pass_lower_in_their_order(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_tracks", pdk)
                labels = {o.label for o in graph.orders}
                # t_x's wire passes neither, but a frame's tracks keep their
                # written order, every two.
                self.assertLessEqual(
                    {"above(t_n, t_x)", "above(t_n, t_p)", "above(t_x, t_p)"}, labels
                )
                self.assertGreater(at["n1@t_n"][1], at["p2@t_x"][1])
                self.assertGreater(at["p2@t_x"][1], at["p1@t_p"][1])

    def test_tracks_whose_wires_dont_pass_lower_in_their_written_order(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_unpassing", pdk)
                self.assertIn("above(t_p, t_n)", {o.label for o in graph.orders})
                self.assertGreater(at["p1@t_p"][1], at["n1@t_n"][1])

    def test_a_rows_own_tracks_lower_within_the_bands_beyond_their_row(
        self,
    ) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_row_track", pdk)
                labels = {o.label for o in graph.orders}
                self.assertLessEqual(
                    {
                        "above(top, t_load)",
                        "above(t_pair, ground)",
                        "above(t_load, t_pair)",
                    },
                    labels,
                )
                # Of the row's own tracks, nothing against their own rows.
                self.assertFalse(
                    {"above(t_load, load)", "above(pair, t_pair)"} & labels
                )
                self.assertGreater(
                    at["vdd_col@strap.vdd.top-vdd_col"][1], at["out_col@t_load"][1]
                )
                self.assertGreater(at["out_col@t_load"][1], at["tail_col@t_pair"][1])

    def test_a_rows_own_track_lowers_above_the_band_beyond_its_row(self) -> None:
        # `t`, in `pair`'s `above`, takes none of `pair`'s contacts: its wire
        # joins two columns beyond the rows' ends, one to the bottom edge and
        # one to `ground`, whose lengths pull it down, so only its order
        # against `lower`, the band below `pair`, keeps it above that band.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_row_track_far", pdk)
                labels = {o.label for o in graph.orders}
                self.assertLessEqual({"above(top, t)", "above(t, lower)"}, labels)
                self.assertGreater(at["c1@t"][1], self.rows.objects["row.lower"].y1)

    def test_tracks_lower_in_their_order_against_the_straps_on_the_rails(
        self,
    ) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_straps", pdk)
                stated = {o.label: o.items for o in graph.orders if "strap." in o.name}
                self.assertEqual(
                    stated,
                    {
                        "above(top, t_out)": (
                            "strap.vdd.top-vdd_col/top-vdd_col",
                            "t_out.outn/load.outn.sd.1-out_col",
                        ),
                        "above(t_tail, ground)": (
                            "t_tail.tail/tail.tail.sd.1-tail_col",
                            "strap.vss.ground-vss_col/ground-vss_col",
                        ),
                    },
                )
                self.assertGreater(
                    at["vdd_col@strap.vdd.top-vdd_col"][1], at["out_col@t_out"][1]
                )
                self.assertGreater(
                    at["tail_col@t_tail"][1], at["vss_col@strap.vss.ground-vss_col"][1]
                )

    def test_a_track_lowers_below_a_strap_on_a_row_of_resistors_body(self) -> None:
        # The strap, 1500 nm wide on m2, stands at the body's height, below
        # the row of resistors that `rows` names, and the track below them.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, layout, _ = self.lowered("order_strap_body", pdk)
                stated = {o.label: o.items for o in graph.orders if "strap." in o.name}
                self.assertEqual(
                    stated,
                    {
                        "above(body, t)": (
                            "strap.vss.body-vss/body-vss",
                            "t.outn/a-b",
                        )
                    },
                )
                m2 = [s for s in layout.cell.shapes if s.layer == "m2"]
                strap = min(s.rect.y0 for s in m2 if s.net == "vss")
                track = max(s.rect.y1 for s in m2 if s.net == "outn")
                self.assertGreater(strap, track)

    def test_a_left_of_lowers_against_the_order_of_columns(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("left_of", pdk)
                self.assertIn(
                    "left_of(tail_land, outn_col)", {o.label for o in graph.orders}
                )
                self.assertLess(at["tail_land"][0], at["outn_col@t_out"][0])

    def test_an_above_lowers_against_the_order_of_rows(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("above", pdk)
                self.assertIn("above(t_p, t_n)", {o.label for o in graph.orders})
                self.assertGreater(at["p1@t_p"][1], at["n1@t_n"][1])

    def test_columns_whose_heights_another_frame_splits_lower_in_their_order(
        self,
    ) -> None:
        # `b`'s run passes `a`'s join, though its pieces' ends stand in two
        # frames: the orders of `a`, `b` and `c`, each two, hold.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_frames", pdk)
                labels = {o.label for o in graph.orders}
                self.assertLessEqual(
                    {"left_of(a, b)", "left_of(a, c)", "left_of(b, c)"}, labels
                )
                self.assertLess(at["a@t_low"][0], at["b_ground"][0])
                self.assertLess(at["b_ground"][0], at["c@t_out"][0])

    def test_a_left_of_on_a_layer_of_a_wires_interior_join_lowers(self) -> None:
        # `w`'s metal on m4 is the via up to `hi`, within its run.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("left_of_layers", pdk)
                stated = [o for o in graph.orders if o.label.startswith("left_of(w, d")]
                self.assertEqual([o.items[0] for o in stated], ["hi@t_out"])
                self.assertLess(at["hi@t_out"][0], at["d@t_tail"][0])

    def test_a_left_of_that_the_text_binds_too_keeps_its_pads(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("left_of_bound", pdk)
                pair = ("outn_col/t_out-top", "outp_col/t_out-top")
                (order,) = [o for o in graph.orders if o.items == pair]
                self.assertEqual(
                    (order.label, order.own),
                    ('left_of(outn_col, outp_col, layers = ["m3"])', False),
                )
                self.assertLess(at["outn_col@t_out"][0], at["outp_col@t_out"][0])

    def test_a_trunk_and_its_landing_lower_in_the_order_of_their_run(self) -> None:
        # Their runs meet at `t_mid` alone, whose wire joins them: its piece
        # orders them, and no order keeps their runs a space apart.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_trunk", pdk)
                self.assertFalse(
                    [o for o in graph.orders if o.label == "left_of(trunk, land)"]
                )
                self.assertLess(at["trunk@t_mid"][0], at["land@t_mid"][0])

    def test_a_trunk_and_its_landing_lower_through_a_stop_between(self) -> None:
        # Their runs meet at `t_mid` alone, whose wire runs from the trunk
        # through `tail`'s contact to the landing: its pieces order them, and
        # no order keeps their runs a space apart.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_through", pdk)
                self.assertFalse(
                    [o for o in graph.orders if o.label == "left_of(trunk, land)"]
                )
                self.assertLess(at["trunk@t_mid"][0], at["land@t_mid"][0])

    def test_two_landings_in_one_wires_brackets_lower_in_their_order(
        self,
    ) -> None:
        # Their runs meet at `t_pair` alone, both landed among the wire's
        # contacts there, which no piece of the wire orders: the order of
        # `columns` is stated, and holds.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("order_landings", pdk)
                self.assertTrue(
                    [o for o in graph.orders if o.label == "left_of(trunk, land)"]
                )
                self.assertLess(at["trunk@t_pair"][0], at["land@t_pair"][0])

    def test_a_mirror_x_lowers_its_pairs_about_the_rows_axis(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("mirror_x", pdk, mirrored=True)
                (mirror,) = graph.correspondences
                self.assertEqual(mirror.transform, "mirror_x")
                # The middle contact of the tail's set is its own image.
                self.assertIn(("t_tail.tail/pair.tail.sd.5.via",) * 2, mirror.pairs)

    def test_a_mirror_y_lowers_with_its_gaps_held_equal(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("mirror_y", pdk)
                (mirror,) = graph.correspondences
                self.assertEqual(mirror.transform, "mirror_y")
                self.assertEqual(
                    [a.gaps for a in self.statements if isinstance(a, Alike)],
                    [(("top", "upper"), ("lower", "bottom"))],
                )

    def test_a_half_turn_lowers_about_the_rows_middle(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("half_turn", pdk, mirrored=True)
                (turn,) = graph.correspondences
                self.assertEqual(turn.transform, "half_turn")

    def test_a_written_about_binds_and_lowers(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("half_turns", pdk, mirrored=True)
                # The second's written `about`, right(upper)'s and
                # left(lower)'s first contacts of outp.
                self.assertEqual(
                    [c.about for c in graph.correspondences],
                    [
                        ("upper.outn.sd.2", "lower.outn.sd.2"),
                        ("upper.outp.sd.3", "lower.outp.sd.3"),
                    ],
                )

    def test_a_straps_vias_on_terminals_lower_paired(self) -> None:
        graph, _, _ = self.lowered("passive_mirror", "gf180mcuD")
        (mirror,) = graph.correspondences
        self.assertIn(
            (
                "strap.mid.upper-mid_col/upper.R1.b.via",
                "strap.mid.lower-mid_col/lower.R2.a.via",
            ),
            mirror.pairs,
        )

    def test_pinned_images_that_place_alike_lower_held_equal(self) -> None:
        # 0 nm and 1 nm both place at the rows' least.
        graph, _, _ = self.lowered("pinned_images", "gf180mcuD")
        self.assertEqual(len(graph.correspondences), 1)
        self.assertEqual(
            [a.gaps for a in self.statements if isinstance(a, Alike)],
            [(("top", "upper"), ("lower", "bottom"))],
        )

    def test_free_ends_lower_held_by_their_correspondence(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("ends", pdk, mirrored=True)
                (mirror,) = graph.correspondences
                self.assertIn(("t_in.inp.right", "t_in.inn.left"), mirror.pairs)

    def test_a_column_that_is_its_own_image_lowers_on_the_axis(self) -> None:
        # The tail's column, paired with itself, and the set's middle
        # contact, its own image, stand on the rows' axis, x = 0, which
        # nothing but the statement puts the column at.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("own_image_set", pdk, mirrored=True)
                (mirror,) = graph.correspondences
                for own in ("tail_col@t_tail", "t_tail.tail/pair.tail.sd.5.via"):
                    self.assertIn((own, own), mirror.pairs)
                    self.assertEqual(points[own][0], 0)
                self.assertEqual(points["tail_col.bottom"][0], 0)

    def test_a_statement_that_placement_pairs_nothing_is_refused(self) -> None:
        # The front end pairs upper's outn with lower's outp by their nets,
        # but as placed each contact of outn in upper mirrors onto one of
        # outn in lower: the statement pairs no node, so `stick_expand`, the
        # build's expand step, refuses it at its place and says that the
        # placement pairs nothing, naming a contact and its mirror place.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                layout, native = self.placed(
                    "half_turn_swapped_refused", pdk, mirrored=True
                )
                with tempfile.TemporaryDirectory() as work:
                    ran = expand(
                        "half_turn_swapped_refused", pdk, layout, native, Path(work)
                    )
                self.assertEqual(ran.returncode, 1, ran.stdout + ran.stderr)
                self.assertIn(
                    "half_turn_swapped_refused.stk:28:17: this half_turn pairs no node "
                    "as the rows are placed",
                    ran.stdout,
                )
                self.assertIn('where no contact of "outp" stands', ran.stdout)

    def test_free_ends_reach_towards_their_images(self) -> None:
        # Each free end's wire reaches towards the other's, its image, as
        # near it as the layout draws two nets' m2 apart, about the axis
        # where the gates' vias are each other's images.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, layout, points = self.lowered("ends", pdk, mirrored=True)
                shapes = dict(self.drawn.shapes)
                left = shapes["t_in.inp/inp_col-right"].rect
                right = shapes["t_in.inn/left-inn_col"].rect
                tech = layout.tech
                gap = right.x0 - left.x1
                self.assertGreaterEqual(gap, tech.drawn_space("m2"))
                self.assertLess(gap, tech.drawn_space("m2") + 2 * tech.grid)
                self.assertEqual(
                    left.x0 + right.x1,
                    points["t_gates.inp/pair.inp.gate.1.via"][0]
                    + points["t_gates.inn/pair.inn.gate.0.via"][0],
                )

    def test_each_frames_statement_lowers_about_its_own_frames_axis(self) -> None:
        # Two frames side by side, each with its own mirror_x: each pairs
        # its own frame's points alone, takes its centre from its own
        # frame's rows, and stands its pairs mirrored about its frame's
        # axis, where the frames are placed (`NativeFrame.offset`), not
        # about x = 0.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("frames_mirrored", pdk, mirrored=True)
                axes = {f.name: f.offset for f in self.rows.frames}
                self.assertGreater(axes["loads"], axes["pair"])
                rows = {
                    "pair": ("pair.", "t_gates.", "inp_col", "inn_col"),
                    "loads": ("loads.", "t_out.", "outp_col", "outn_col"),
                }
                for correspondence, frame in zip(
                    graph.correspondences, ("pair", "loads"), strict=True
                ):
                    self.assertTrue(
                        all(a.startswith(f"{frame}.") for a in correspondence.about),
                        correspondence.about,
                    )
                    for a, b in correspondence.pairs:
                        self.assertTrue(a.startswith(rows[frame]), a)
                        self.assertTrue(b.startswith(rows[frame]), b)
                        (xa, ya), (xb, yb) = points[a], points[b]
                        self.assertEqual((xa + xb, ya), (2 * axes[frame], yb), (a, b))

    def test_a_frames_and_a_free_centres_variables_are_placed_as_the_index_says(
        self,
    ) -> None:
        # The lowering's own variables of the second frame, by its declared
        # name, its top labelled band's, and of its correspondence's free
        # centre, named in values that the box decides, are placed by what
        # the expansion records of them, the frame's index entry
        # (`FrameIndex.name`, its range) and the correspondence, never by
        # splitting the names: at the frame's definition and the statement.
        self.lowered("frames_mirrored", "gf180mcuD", mirrored=True)
        frame = self.expanded.frames[1]
        self.assertEqual((frame.label, frame.name), ("", "loads"))
        correspondence = self.expanded.graph.correspondences[1].name
        fixture = diagram.Diagram(
            Path(_file("--frames_mirrored")),
            Path(_file("--descriptors")),
            ("gf180mcuD", "sky130A"),
            "fixture",
        )
        text = fixture.path.read_text()
        second = text.index("        frame(", text.index("        frame(") + 1) + 8
        at = f"frames_mirrored.stk:{text[:second].count(chr(10)) + 1}:9"
        statement = text.index("mirror_x", text.index("loads := row("))
        line = text[:statement].count("\n") + 1
        centre = f"frames_mirrored.stk:{line}:17"
        error = BoxDependent(["$frame.loads", f"$centre.{correspondence}.x"])
        said = str(diagram.located(error, fixture, self.expanded))
        self.assertIn(f"$frame.loads ({at})", said)
        self.assertIn(f"$centre.{correspondence}.x ({centre})", said)
        self.assertIn(
            f"{at}: $frame.loads: the offset of the frame named by its top labelled "
            "band's label, `loads`, as the rows place it\n",
            said,
        )
        self.assertIn(
            f"{centre}: $centre.{correspondence}: the free centre of the "
            "correspondence of a mirror_x of a frame\n",
            said,
        )

    def test_a_frames_mirror_y_holds_its_own_rows_gaps_alone(self) -> None:
        # The second frame's mirror_y holds the gaps between its rows that
        # are each other's images equal; the first frame's gap, which no
        # statement of its own pairs, it leaves alone.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                self.lowered("frames_mirror_y", pdk)
                self.assertEqual(
                    [a.gaps for a in self.statements if isinstance(a, Alike)],
                    [(("top", "upper"), ("lower", "bottom"))],
                )

    def centroids(self, native: NativeRows) -> set[float]:
        """MA's and MB's centroids across y, nm, in the image gaps'
        fixtures, whose rows a and d hold MA and b and c MB: each its
        channels', poly over diffusion within its rows, weighted by
        area."""
        polys = [s.rect for s in native.shapes if s.layer == "poly"]
        diffs = [s.rect for s in native.shapes if s.layer == "diff"]
        moments: dict[str, list[float]] = {}
        for placed in native.rows:
            member = {"a": "MA", "d": "MA", "b": "MB", "c": "MB"}.get(
                placed.declaration.name
            )
            if member is None:
                continue
            envelope = placed.envelope
            for p in polys:
                for d in diffs:
                    x0, y0 = max(p.x0, d.x0), max(p.y0, d.y0)
                    x1, y1 = min(p.x1, d.x1), min(p.y1, d.y1)
                    if x0 >= x1 or y0 >= y1 or not envelope.y0 <= y0 < envelope.y1:
                        continue
                    area = (x1 - x0) * (y1 - y0)
                    total = moments.setdefault(member, [0.0, 0.0])
                    total[0] += area
                    total[1] += area * (y0 + y1) / 2
        self.assertEqual(set(moments), {"MA", "MB"})
        # To the half nm, as channels on the grid stand.
        return {round(2 * moment / area) / 2 for area, moment in moments.values()}

    def gaps(self, native: NativeRows) -> list[int]:
        """The gaps between `native`'s rows, top to bottom, between their
        envelopes."""
        rows = native.rows
        return [u.envelope.y0 - v.envelope.y1 for u, v in zip(rows, rows[1:])]

    def test_the_room_holds_image_gaps_equal_where_alone_it_is_one_sides(
        self,
    ) -> None:
        # On the rows as their auto gaps place them, the least room for the
        # orders is wider between a and b, which hold two tracks, than
        # between their images, c and d, which hold one; with the gaps that
        # mirror_y pairs held equal, as the expansion states them, the two
        # are one width, as are b to ground and ground to c.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                layout, native = self.placed("image_gaps", pdk)
                with tempfile.TemporaryDirectory() as work:
                    ran = expand("image_gaps", pdk, layout, native, Path(work))
                    self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                    expanded = expansion_pb2.Expanded.FromString(
                        (Path(work) / "expanded.binpb").read_bytes()
                    )
                graph = graph_of_message(expanded.graph)
                alike = [statement_of_message(m) for m in expanded.statements]
                least = {}
                for held, snapshot in (
                    (False, layout.snapshot()),
                    (True, layout.snapshot().state(*alike)),
                ):
                    fit = room(snapshot, graph, native.pins, objects_of(native))
                    assert fit is not None and fit.gaps is not None
                    least[held] = [g.least for g in fit.gaps]
                self.assertGreater(least[False][0], least[False][3])
                self.assertEqual(least[True][0], least[True][3])
                self.assertEqual(least[True][1], least[True][2])

    def test_derived_image_gaps_lower_held_equal_and_are_recorded(self) -> None:
        # The gaps that mirror_y pairs, a to b with c to d and b to ground
        # with ground to c, stated equal (`Alike`); the rows placed again
        # wider, as a to b's two tracks need, c to d as wide as it, its
        # image; and the cell's record of the gaps held equal, each at its
        # width as the rows stand.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, first = self.placed("image_gaps", pdk)
                _, layout, _ = self.lowered("image_gaps", pdk)
                self.assertEqual(
                    sorted(a.gaps for a in self.statements if isinstance(a, Alike)),
                    [(("a", "b"), ("c", "d")), (("b", "ground"), ("ground", "c"))],
                )
                gaps = self.gaps(self.rows)
                self.assertEqual(gaps, gaps[::-1])
                self.assertGreater(gaps[0], self.gaps(first)[0])
                # MA's and MB's channels, as drawn, keep one centroid.
                self.assertEqual(len(self.centroids(self.rows)), 1)
                recorded = sorted(
                    _gaps_alike(layout.native_rows, layout._stated),
                    key=lambda s: s.gaps,
                )
                self.assertEqual(
                    [tuple(w for _, _, w in s.gaps) for s in recorded],
                    [(gaps[0], gaps[3]), (gaps[1], gaps[2])],
                )

    def test_a_free_image_gap_stands_as_wide_as_its_pinned_one(self) -> None:
        # a to b pinned (`exact_gap`), c to d free: c to d as wide.
        for pdk, pinned in (("gf180mcuD", 1600), ("sky130A", 1000)):
            with self.subTest(pdk=pdk):
                self.lowered("image_gaps_pinned", pdk)
                gaps = self.gaps(self.rows)
                self.assertEqual((gaps[0], gaps[3]), (pinned, pinned))
                self.assertEqual(len(self.centroids(self.rows)), 1)

    def test_a_free_image_gap_that_needs_more_than_its_pinned_one_is_refused(
        self,
    ) -> None:
        # c to d pinned at 600 nm, where its one track fits; a to b's two
        # need more, but the lowering holds it as wide as its pinned image,
        # so nothing fits: the conflict says so, and how wide both would
        # need to be.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                with self.assertRaisesRegex(
                    ConstraintError,
                    r"(?s)the gap a to b as wide as c to d, its image.*"
                    r"c to d \d+ nm \(placed 600, pinned\)",
                ):
                    self.lowered("image_gaps_pinned_short", pdk)

    def test_free_image_gaps_placed_apart_stand_as_wide_as_the_widest(self) -> None:
        # a to b at least 2.5 um and c to d at least 0.7 um, each wide
        # enough for its tracks: c to d stands as wide as a to b.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                self.lowered("image_gaps_apart", pdk)
                gaps = self.gaps(self.rows)
                self.assertEqual((gaps[0], gaps[3]), (2500, 2500))
                self.assertEqual(len(self.centroids(self.rows)), 1)

    def test_the_centroids_refusals_pair_points_of_their_rows(self) -> None:
        # The expansion refuses each of these fixtures where the group asks
        # for a common centroid (fixtures_golden.txt), though its mirror_y
        # pairs points of its rows about a centre that they give: on the
        # test's block, which declares no group, the expansion takes it and
        # its correspondence pairs them. So the refusal is of the centroids,
        # not of a statement that pairs nothing.
        for fixture in ("centroids_off_middle", "centroids_unlike"):
            for pdk in ("gf180mcuD", "sky130A"):
                with self.subTest(fixture=fixture, pdk=pdk):
                    layout, native = self.placed(fixture, pdk)
                    with tempfile.TemporaryDirectory() as work:
                        ran = expand(fixture, pdk, layout, native, Path(work))
                        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                        expanded = expansion_pb2.Expanded.FromString(
                            (Path(work) / "expanded.binpb").read_bytes()
                        )
                    (mirror,) = graph_of_message(expanded.graph).correspondences
                    self.assertEqual(mirror.transform, "mirror_y")
                    self.assertTrue(
                        [(a, b) for a, b in mirror.pairs if a != b], mirror.pairs
                    )

    def test_the_joins_cuts_lower_at_their_vias(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, layout, _ = self.lowered("cuts", pdk)
                vias = {n.name for n in graph.nodes if isinstance(n, Via)}
                (two,) = [s for s in self.statements if isinstance(s, TwoCuts)]
                (one,) = [s for s in self.statements if isinstance(s, SingleCuts)]
                self.assertEqual(two.along, "x")
                self.assertEqual(one.nets, ("tail",))
                self.assertLessEqual({*two.at, *one.at}, vias)
                self.assertEqual(layout.single_cuts(), (one,))

    def test_a_columns_cuts_on_a_rail_lower_with_a_width(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                self.lowered("via_cuts", pdk)
                (two,) = [s for s in self.statements if isinstance(s, TwoCuts)]
                self.assertEqual((two.at, two.along), (("vss_col@ground",), "y"))
                self.assertIn(Widened(("tail",), 500), self.statements)

    def test_a_straps_cuts_at_its_landing_on_a_rail_lower_there(self) -> None:
        # `via(ground, cuts = "one")` keeps the landing on ground's left end
        # at one cut, and vdd's strap's `cuts = "two_x"` reaches its landing
        # on top and its column's via; the landing on ground's right end,
        # which states none, takes two cuts where they fit, as the lowering
        # chooses.
        single = "strap.vss.vss_left-ground/ground"
        free = "strap.vss.ground-vss_right/ground"
        two = "strap.vdd.top-vdd_right/top"
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                self.lowered("rail_landing_cuts", pdk)
                (one,) = [s for s in self.statements if isinstance(s, SingleCuts)]
                self.assertEqual((one.nets, one.at), (("vss",), (single,)))
                (x,) = [s for s in self.statements if isinstance(s, TwoCuts)]
                self.assertEqual(
                    (x.at, x.along), ((two, "vdd_right@strap.vdd.top-vdd_right"), "x")
                )
                metals = {"m1", "m2", "m3"}

                def cuts(via: str) -> list[Shape]:
                    return [
                        shape
                        for owner, shape in self.drawn.shapes
                        if owner == via and shape.layer not in metals
                    ]

                self.assertEqual(len(cuts(single)), 1)
                self.assertEqual(len(cuts(free)), 2)
                # Two cuts side by side along the rail, at one height.
                first, second = cuts(two)
                self.assertEqual(first.rect.y0, second.rect.y0)
                self.assertNotEqual(first.rect.x0, second.rect.x0)

    def test_a_no_end_pads_releases_the_rooms_at_the_vias_that_it_names(
        self,
    ) -> None:
        # `at = [outn_end, outp_end, tail_top]`: the outputs' columns' vias
        # at their wires' ends and the tail's collector's vias go without
        # their rooms on m2, where the outputs' contacts' vias at their
        # wires' other ends keep theirs.
        released = {"outn_end", "outp_end"}
        graph, _, _ = self.lowered("no_end_pads_at", "gf180mcuD")
        kept = {
            n.name
            for n in graph.nodes
            if isinstance(n, Via) and n.name.startswith(("t_out.outn/", "t_out.outp/"))
        }
        self.assertEqual(len(kept), 2)
        (statement,) = [s for s in self.statements if isinstance(s, NoEndPads)]
        self.assertEqual(statement.nets, ("outn", "outp", "tail"))
        self.assertEqual(statement.layers, ("m2",))
        self.assertLessEqual(released, set(statement.at))
        tail = set(statement.at) - released
        self.assertTrue(tail)
        self.assertTrue(all(via.startswith("t_tail.tail/") for via in tail))
        rooms = {owner for owner, shape in self.drawn.end_rooms if shape.layer == "m2"}
        self.assertFalse(rooms & set(statement.at))
        self.assertLessEqual(kept, rooms)

    def test_a_spacing_and_a_width_lower_as_the_graph_holds_them(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("spacing", pdk)
                self.assertEqual(
                    [s.label for s in graph.spacings],
                    ['spacing(["outn"], ["tail"], times = 2)'],
                )
                self.assertIn(Spaced(("outn",), ("tail",), 2), self.statements)
                graph, _, _ = self.lowered("width", pdk)
                self.assertEqual(
                    [(w.nets, w.nm, w.layers) for w in graph.widths],
                    [(("tail",), 600, ("m2",))],
                )

    def test_rows_kept_clear_and_a_shielded_column_are_stated(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                self.lowered("clear", pdk)
                self.assertEqual(self.statements, [Cleared(("pair", "tail", "ground"))])
                self.lowered("shield", pdk)
                self.assertEqual(self.statements, [Shielded("tail", "vss")])

    def test_what_the_rows_draw_by_is_stated_before_they_are_placed(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                self.lowered("least_spaces", pdk)
                (poly,) = self.drawn_by
                (metal,) = self.statements
                assert isinstance(poly, LeastSpaces)
                assert isinstance(metal, LeastSpaces)
                self.assertEqual((poly.nets, poly.layers), ((), ("poly",)))
                self.assertEqual((metal.nets, metal.layers), (("tail",), ("m2",)))
                _, layout, _ = self.lowered("single_cuts", pdk)
                (single,) = self.drawn_by
                self.assertIsInstance(single, SingleCuts)
                self.assertEqual(layout.single_cuts(), (single,))
                self.assertEqual(self.statements, [CutChoices("heuristic")])

    def test_the_abutting_edges_are_stated(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, layout, _ = self.lowered("abut", pdk)
                self.assertEqual(layout.abutting, {"top", "bottom"})

    def test_a_contacts_cuts_name_the_via_that_a_column_rises_from(self) -> None:
        # The lower row's contact shares the upper's via, which the column
        # rises from: the contacts' `cuts` names it.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, layout, _ = self.lowered("cuts_shared", pdk)
                (one,) = [s for s in self.statements if isinstance(s, SingleCuts)]
                self.assertEqual((one.nets, one.at), (("tail",), ("c@t_tail",)))
                self.assertEqual(layout.single_cuts(), (one,))

    def test_a_parts_cuts_lower_at_its_contacts_alone(self) -> None:
        # Of the left half's two contacts of tail, the wire takes the outer
        # one by a part with `cuts = "one"`, and the other by its
        # complement: the outer contact's via alone keeps one cut, the
        # other's as the lowering chooses.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, layout, _ = self.lowered("part_cuts_lowered", pdk, mirrored=True)
                (one,) = [s for s in self.statements if isinstance(s, SingleCuts)]
                vias = [
                    n.name
                    for n in graph.nodes
                    if isinstance(n, Via) and n.name.startswith("t_tail.tail/")
                ]
                self.assertEqual(len(vias), 2, vias)
                self.assertEqual(one.nets, ("tail",))
                (single,) = one.at
                (other,) = [v for v in vias if v != single]
                self.assertEqual(layout.single_cuts(), (one,))
                metals = {"m1", "m2", "m3"}

                def cuts(via: str) -> list[Shape]:
                    return [
                        shape
                        for owner, shape in self.drawn.shapes
                        if owner == via and shape.layer not in metals
                    ]

                self.assertEqual(len(cuts(single)), 1)
                self.assertEqual(len(cuts(other)), 2)
                # The single cut is the outer contact's, left of the other.
                self.assertLess(cuts(single)[0].rect.x0, cuts(other)[0].rect.x0)

    def box(self, owner: str, layer: str) -> tuple[int, int, int, int]:
        """The box of the first shape on `layer` of `owner` that the last
        lowering drew."""
        found = [
            s.rect for o, s in self.drawn.shapes if o == owner and s.layer == layer
        ]
        self.assertTrue(found, f"{owner} draws nothing on {layer}")
        r = found[0]
        return (r.x0, r.y0, r.x1, r.y1)

    def test_a_row_of_cells_lowers_with_a_track_over_it_and_its_rails_continued(
        self,
    ) -> None:
        # X1 and X2 side by side, their cells the child's, placed in the
        # layout's cell; their vss and vdd rails, on m1 along their bottoms
        # and tops, each continued as wide as it is across and on its middle
        # line: from X1's left end past the row's left edge, from its right
        # end on to X2's rail, and from X2's right end past the right edge;
        # and the track of mid on m4 over the row, landed on both of X1's y
        # pins and on X2's a pin, each by via3, each of its cuts within the
        # pin's metal, two of them where the pins hold two.
        graph, layout, _ = self.lowered("cells_lowered", "gf180mcuD")
        self.assertEqual(sorted(i.name for i in layout.cell.instances), ["X1", "X2"])
        pins = self.rows.pins
        bound = self.rows.objects["row.stages"]
        for net in ("vss", "vdd"):
            with self.subTest(net=net):
                wire = f"t_{net}.{net}"
                first, second = (
                    pins[f"stages.X1.{net}"].rect,
                    pins[f"stages.X2.{net}"].rect,
                )
                across = first.y1 - first.y0
                x0, y0, x1, y1 = self.box(f"{wire}/stages.X1.{net}.left_end-left", "m1")
                self.assertEqual((y0, y1, x1), (first.y0, first.y1, first.x0 + across))
                self.assertLessEqual(x0, bound.x0)
                x0, y0, x1, y1 = self.box(
                    f"{wire}/stages.X1.{net}.right_end-stages.X2.{net}.left_end", "m1"
                )
                self.assertEqual((y0, y1, x0), (first.y0, first.y1, first.x1 - across))
                self.assertGreater(x1, second.x0)
                x0, y0, x1, y1 = self.box(
                    f"{wire}/stages.X2.{net}.right_end-right", "m1"
                )
                self.assertEqual(
                    (y0, y1, x0), (second.y0, second.y1, second.x1 - across)
                )
                self.assertGreaterEqual(x1, bound.x1)
        counts = []
        for pin in ("stages.X1.y.0", "stages.X1.y.1", "stages.X2.a"):
            with self.subTest(pin=pin):
                cuts = [
                    s.rect
                    for o, s in self.drawn.shapes
                    if o == f"t_mid.mid/{pin}.via" and s.layer == "via3"
                ]
                self.assertTrue(cuts, pin)
                r = pins[pin].rect
                for cut in cuts:
                    self.assertTrue(
                        r.x0 <= cut.x0
                        and cut.x1 <= r.x1
                        and r.y0 <= cut.y0
                        and cut.y1 <= r.y1,
                        f"{pin}'s cut {cut} within {r}",
                    )
                counts.append(len(cuts))
        # The pins hold two cuts one above the other, which the lowering
        # takes where they fit: each cut is checked, not only the first.
        self.assertIn(2, counts)
        self.assertTrue(any(s.continues for s in graph.segments))

    def test_a_mirror_x_pairs_a_lone_cells_pins_on_one_layer_alone(self) -> None:
        # X7's p pin on m2 and q pin on m3, of inp and inn, stand at each
        # other's mirror places about its middle, which the rows put on the
        # axis, but aren't images, as their straps' vias differ: the first
        # candidate for the centre, they don't give it, nor does the
        # correspondence pair their vias, but the columns that their straps
        # run to, ci and cq. Its l and r pins, of outp and outn, on m3, give
        # the centre, and their straps' vias pair. The lowering stands the
        # columns at each other's mirror places.
        graph, _, at = self.lowered("cells_layers", "gf180mcuD")
        [held] = graph.correspondences
        self.assertEqual(set(held.about), {"lone.X7.l", "lone.X7.r"})
        paired = {name for pair in held.pairs for name in pair}
        self.assertFalse(
            [n for n in paired if n.startswith(("strap.inp", "strap.inn"))]
        )
        self.assertIn("strap.outp.co-lone/lone.X7.l.via", paired)
        l, r = self.rows.pins["lone.X7.l"].rect, self.rows.pins["lone.X7.r"].rect
        ci, cq = at["ci@strap.inp.ci-lone"], at["cq@strap.inn.lone-cq"]
        self.assertEqual(ci[0] + cq[0], l.x0 + r.x1)
        self.assertEqual(ci[1], cq[1])

    def test_the_expand_step_prints_the_cells_pins_that_have_no_image(self) -> None:
        # X7's p pin on m2 and q pin on m3, which the mirror_x pairs as sets
        # but which aren't images as placed: the build's expand step
        # (diagram.py) writes the expansion and prints each, in the words in
        # which stick_check lists a point, at the strap that takes it, as
        # the action's output.
        layout, native = self.placed("cells_layers", "gf180mcuD")
        assert native.placed is not None
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            _variant(work, "gf180mcuD", layout)
            rows = work / "rows.binpb"
            rows.write_bytes(native.placed.rows.SerializeToString())
            printed = io.StringIO()
            with contextlib.redirect_stdout(printed):
                diagram.expand(
                    diagram.Programs(
                        Path(),
                        Path(_file("--stick_expand")),
                        Path(_file("--pdk-descriptors")),
                    ),
                    diagram.Diagram(
                        Path(_file("--cells_layers")),
                        Path(_file("--descriptors")),
                        ("gf180mcuD", "sky130A"),
                        "//fixture",
                    ),
                    diagram.Variant(
                        name="fixture",
                        pdk="gf180mcuD",
                        message=PARAMETERS,
                        parameters=work / "parameters.binpb",
                        circuit=work / "circuit.binpb",
                        images=work / "images.binpb",
                        descriptor=Path(_file("--gf180mcuD")),
                    ),
                    rows,
                    work / "expanded.binpb",
                )
        out = printed.getvalue()
        self.assertIn("The cells' pins that no symmetry statement gives an image:", out)
        # The statement by its line in the diagram.
        text = Path(_file("--cells_layers")).read_text().splitlines()
        [line] = [i + 1 for i, t in enumerate(text) if "mirror_x(" in t]
        for pin in ('X7\'s pin p, of "inp"', 'X7\'s pin q, of "inn"'):
            self.assertIn(
                f"{pin}, in `lone` has no image under the symmetry statement at "
                f"line {line} that compares it, as the rows place it",
                out,
            )
        self.assertIn("(in fixture on gf180mcuD)", out)
        self.assertNotIn("pin l,", out)

    def test_a_column_on_a_cells_pin_on_its_own_metal_lowers_within_the_pin(
        self,
    ) -> None:
        # XV's s pin, on m3 from its bottom edge to its top, a layer that XV
        # fills, as the CDAC's columns: `up`, on m3, stands on it, its
        # station the pin itself, and runs up to the top edge. The lowering
        # holds the column's end within the pin, and so the whole column
        # across x, and the pin reaches XV's top edge, so the column's metal
        # over XV stands on XV's own m3 alone, which `finish` takes; off the
        # pin it refuses it. On sky130A, whose fill keeps 5 nm from a cell's
        # edge, where gf180mcuD's 6 um would leave XV no fill to keep a
        # parent's metal off.
        graph, layout, _ = self.lowered("cells_flush", "sky130A")
        self.assertFalse([o for o in graph.orders if "row.strips" in o.items])
        pin = self.rows.pins["strips.XV.s"].rect
        x0, y0, x1, y1 = self.box("up/strips-top", "m3")
        self.assertTrue(pin.x0 <= x0 and x1 <= pin.x1, (x0, x1, pin))
        self.assertLess(y0, pin.y1)
        rings = {
            f.layer: f.edge_nm for f in layout.pdk.descriptor.verification.fill.layers
        }
        self.assertIn("m3", rings)
        self.assertEqual(fill_exclusion.over_reserved(layout.cell, rings), [])
        # The same column beside the pin, over XV's inside.
        beside = Rect(pin.x1, y0, pin.x1 + x1 - x0, y1)
        layout.cell.shapes.append(Shape("m3", beside, "vss"))
        [refused] = fill_exclusion.over_reserved(layout.cell, rings)
        self.assertIn("is over XV", refused)

    def test_a_column_unordered_against_its_pins_row_lowers_on_the_pin(
        self,
    ) -> None:
        # cells_flush's `up`, unordered against XV's row and written before
        # its left end, in brackets with the pin: the pin holds it on the
        # same legal metal as the ordered column, which no within holds.
        graph, layout, _ = self.lowered("cells_flush_unordered", "sky130A")
        self.assertFalse([o for o in graph.orders if "row.strips" in o.items])
        self.assertFalse(graph.withins)
        pin = self.rows.pins["strips.XV.s"].rect
        x0, _, x1, _ = self.box("up/strips-top", "m3")
        self.assertTrue(pin.x0 <= x0 and x1 <= pin.x1, (x0, x1, pin))
        rings = {
            f.layer: f.edge_nm for f in layout.pdk.descriptor.verification.fill.layers
        }
        self.assertEqual(fill_exclusion.over_reserved(layout.cell, rings), [])

    def test_columns_unordered_against_image_rows_of_cells_lower_at_mirror_places(
        self,
    ) -> None:
        # `a` on XV's h pin, unordered against XV's row and within XW's,
        # and `b` on the turned XW's, unordered against XW's row and within
        # XV's: the half_turn's images, each against the other's band's
        # image, which it pairs at mirror places about the two pins.
        graph, _, at = self.lowered("cells_half_turn_unordered", "gf180mcuD")
        self.assertEqual(
            {(w.item.split("/")[0], w.object) for w in graph.withins},
            {("a", "row.lower"), ("b", "row.upper")},
        )
        for o in graph.orders:
            self.assertFalse(
                {"row.upper"} & set(o.items)
                and any(i.startswith("a/") for i in o.items),
                o,
            )
            self.assertFalse(
                {"row.lower"} & set(o.items)
                and any(i.startswith("b/") for i in o.items),
                o,
            )
        xs, xu = self.rows.pins["upper.XV.h"].rect, self.rows.pins["lower.XW.h"].rect
        a, b = at["a@t_up"], at["b@t_low"]
        self.assertEqual(a[0] + b[0], (xs.x0 + xs.x1 + xu.x0 + xu.x1) // 2)
        self.assertEqual(a[1] + b[1], (xs.y0 + xs.y1 + xu.y0 + xu.y1) // 2)
        self.assertTrue(xs.x0 <= a[0] <= xs.x1 and xu.x0 <= b[0] <= xu.x1)

    def test_a_most_gap_draws_two_columns_nearer(self) -> None:
        # Free, each pair's wires pull its columns further apart than the
        # bound; the bound holds their centre lines within it, as `most_gap`
        # states it, by the graph's distance. (Under the lengths' level at
        # K = 100, lowering_objective.md's step 7, sky130A's free columns
        # stand 1300 nm apart, nearer than the cell's opposite edges.)
        for pdk, out_most, in_most in (("gf180mcuD", 900, 900), ("sky130A", 700, 700)):
            with self.subTest(pdk=pdk):
                _, _, free = self.lowered("most_gap_free", pdk)
                graph, _, tight = self.lowered("most_gap_tight", pdk)
                self.assertEqual(
                    {d.label.split("(")[1].split(",")[0] for d in graph.distances},
                    {"outp_step", "inp_step"},
                )
                for a, b, most in (
                    ("outp_step.top", "outn_step.top", out_most),
                    ("inp_step.bottom", "inn_step.bottom", in_most),
                ):
                    self.assertGreater(abs(free[a][0] - free[b][0]), most)
                    self.assertLessEqual(abs(tight[a][0] - tight[b][0]), most)

    def test_a_column_on_a_pin_alone_lowers_ordered_against_one_on_its_metal(
        self,
    ) -> None:
        # `up` stands on X1's pin of bias alone, with no run, and `b_left`
        # runs on the same metal, m3, beside the row: the pin's terminal, as
        # the rows place it, stands for `up` in their order, which holds
        # `b_left`'s run left of the pin's metal.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("cells_order_pin", pdk)
                [order] = [o for o in graph.orders if o.label == "left_of(b_left, up)"]
                self.assertEqual(order.items[1], "native.strips.X1.a")
                pin = self.rows.pins["strips.X1.a"].rect
                _, _, x1, _ = self.box("b_left/strips-top", "m3")
                self.assertLess(x1, pin.x0)

    def test_a_most_gap_holds_a_column_on_a_pin_alone_by_the_pins_point(
        self,
    ) -> None:
        # The free cell stands `b_left` as near the pin as the order lets
        # it, 590 nm from the pin's point on gf180mcuD and 600 on sky130A: a
        # bound of 600 nm draws the free cell, and one of 500 can't hold, as
        # the pin's point stands within its terminal: the solve's conflict,
        # whose rows name the statement.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, _, free = self.lowered("cells_order_pin", pdk)
                free_shapes = sorted((o, s.layer, s.rect) for o, s in self.drawn.shapes)
                graph, _, held = self.lowered("cells_most_gap_pin", pdk)
                [distance] = graph.distances
                self.assertEqual(distance.first, "up@strap.bias.b_left-up")
                self.assertEqual(held, free)
                self.assertEqual(
                    sorted((o, s.layer, s.rect) for o, s in self.drawn.shapes),
                    free_shapes,
                )
                up, left = held["up@strap.bias.b_left-up"], held["b_left.top"]
                self.assertLessEqual(abs(up[0] - left[0]), 600)
                with self.assertRaises(ConstraintError) as raised:
                    self.lowered("cells_most_gap_pin_tight", pdk)
                conflict = raised.exception.conflict
                self.assertIsNotNone(conflict)
                assert conflict is not None
                self.assertTrue(
                    any(
                        row.reason.startswith("most_gap(up, b_left, 500")
                        for row in conflict.rows
                    ),
                    [row.reason for row in conflict.rows],
                )

    def test_two_columns_on_one_pin_take_no_order(self) -> None:
        # `up` on a pin of bias alone and `down`, which leaves the same pin
        # for the bottom edge, written either way round (X1's, and XK's,
        # whose pin leaves room for a strap on each side): the pin's metal
        # joins the two, which take no order, an order of two footprints and
        # a space between them within one terminal; `b_left` takes one
        # against each.
        for fixture in ("cells_order_pin_shared", "cells_order_pin_shared_reversed"):
            for pdk in ("gf180mcuD", "sky130A"):
                with self.subTest(fixture=fixture, pdk=pdk):
                    graph, _, _ = self.lowered(fixture, pdk)
                    labels = {o.label for o in graph.orders}
                    self.assertNotIn("left_of(up, down)", labels)
                    self.assertNotIn("left_of(down, up)", labels)
                    self.assertTrue(
                        {"left_of(b_left, up)", "left_of(b_left, down)"} <= labels,
                        labels,
                    )

    def test_a_via_on_one_pin_and_a_pin_alone_take_an_order(self) -> None:
        # X7's `p` on m2 and `q` on m3: `col_p`, on m3, lands on its pin by a
        # via, which stands for it at the row, and `col_q` stands on its pin
        # alone, whose terminal stands for it. The pair takes the joins'
        # case, and its order on m3, the via left of the terminal.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("cells_twin_mixed", pdk)
                [order] = [
                    o for o in graph.orders if o.label == "left_of(col_p, col_q)"
                ]
                self.assertEqual(order.items[1], "native.strips.X7.q")
                self.assertEqual(order.layers, ("m3",))
                # Its first item, `col_p`'s via from the m2 pin to m3, there.
                [via] = [
                    n
                    for n in graph.nodes
                    if isinstance(n, Via) and n.name == order.items[0]
                ]
                self.assertEqual(
                    (via.bottom, via.top, via.at), ("m2", "m3", "strips.X7.p")
                )

    def test_a_straps_stops_take_no_order_of_their_own(self) -> None:
        # `b_left` on m4 and the strap on m3, which lands on it by a via:
        # the strap's pieces order the via and `up`'s pin, its stops, so the
        # two columns take no order on m3, where the terminal would stand
        # for the pin and keep a space from the strap's own via.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("cells_order_pin_via", pdk)
                self.assertFalse(
                    [o for o in graph.orders if o.label == "left_of(b_left, up)"]
                )

    def test_two_columns_on_two_pins_alone_take_the_cells_order(self) -> None:
        # X7's `l` and `r`, of outp and outn, facing on m3, each with a
        # column on it alone, written as the cell places them: no order,
        # as the cell places their terminals (cells_twin_columns_reversed,
        # which writes them the other way, is refused before it lowers).
        # Turned by 270 degrees, `l` and `r` share an interval across x, one
        # above the other: no order either, as their straps have room in y,
        # where an order of their points would ask a space between landings
        # that the cell keeps apart already.
        for fixture in ("cells_twin_columns", "cells_twin_columns_turned"):
            for pdk in ("gf180mcuD", "sky130A"):
                with self.subTest(fixture=fixture, pdk=pdk):
                    graph, _, _ = self.lowered(fixture, pdk)
                    labels = {o.label for o in graph.orders}
                    self.assertNotIn("left_of(col_l, col_r)", labels)

    def test_a_column_on_a_pin_alone_holds_a_run_clear_of_its_whole_terminal(
        self,
    ) -> None:
        # XK's pin of bias, 1200 nm across: the strap to `b_left` pulls
        # `up`'s landing to the pin's left end, and `in_col`, on a track
        # above, would stand nearer still. Its order against `up` names the
        # pin's terminal, which it is drawn clear of whole, right of the pin,
        # and not of the landing alone, which it could stand beside within
        # the terminal.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("cells_pin_terminal", pdk)
                [order] = [o for o in graph.orders if o.label == "left_of(up, in_col)"]
                self.assertEqual(order.items[0], "native.strips.XK.p")
                pin = self.rows.pins["strips.XK.p"].rect
                landing = at["up@strap.bias.b_left-up"][0]
                self.assertLess(landing, (pin.x0 + pin.x1) // 2)
                x0, _, _, _ = self.box("in_col/bottom-t", "m3")
                self.assertGreater(x0, pin.x1)

    def test_a_most_gap_moves_a_pins_point_along_its_terminal(self) -> None:
        # X1 turned a quarter, its pin of bias 1000 nm across: free, `up`'s
        # point stands at the pin's left end, 1705 nm from `b_right`; held
        # at most 1300 nm from it, the point moves along the pin, within it.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, _, free = self.lowered("cells_pin_wide", pdk)
                graph, _, held = self.lowered("cells_pin_wide_gap", pdk)
                [distance] = graph.distances
                self.assertEqual(distance.first, "up@strap.bias.b_left-b_right")
                pin = self.rows.pins["strips.X1.a"].rect
                up = "up@strap.bias.b_left-b_right"
                right = held["b_right.top"][0]
                self.assertGreater(free["b_right.top"][0] - free[up][0], 1300)
                self.assertNotEqual(held[up][0], free[up][0])
                self.assertLessEqual(right - held[up][0], 1300)
                self.assertTrue(pin.x0 <= held[up][0] <= pin.x1, (held[up], pin))

    def test_a_most_gap_that_cant_hold_is_the_solves_conflict_naming_it(
        self,
    ) -> None:
        with self.assertRaises(ConstraintError) as raised:
            self.lowered("most_gap_conflict", "sky130A")
        conflict = raised.exception.conflict
        self.assertIsNotNone(conflict)
        assert conflict is not None
        label = "most_gap(outp_step, outn_step, out_most"
        self.assertTrue(
            any(row.reason.startswith(label) for row in conflict.rows),
            [row.reason for row in conflict.rows],
        )

    def test_one_most_gap_holds_its_columns_images_too(self) -> None:
        # outp_step and inp_step, an output's step and its side's input's,
        # at different heights, held at most 340 nm apart: the mirror_x that
        # pairs them with outn_step and inn_step carries the bound to those,
        # which no statement names.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, _, free = self.lowered("most_gap_mirrored_free", pdk)
                graph, _, at = self.lowered("most_gap_mirrored", pdk)
                self.assertEqual(len(graph.distances), 1)
                for a, b in (
                    ("outp_step.top", "inp_step.bottom"),
                    ("outn_step.top", "inn_step.bottom"),
                ):
                    self.assertGreater(abs(free[a][0] - free[b][0]), 340)
                    self.assertLessEqual(abs(at[a][0] - at[b][0]), 340)

    def test_a_most_gap_that_the_layout_meets_draws_the_same_cell(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, _, free = self.lowered("most_gap_free", pdk)
                free_shapes = sorted(
                    (s.layer, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1, s.net)
                    for _, s in self.drawn.shapes
                )
                _, _, loose = self.lowered("most_gap_loose", pdk)
                loose_shapes = sorted(
                    (s.layer, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1, s.net)
                    for _, s in self.drawn.shapes
                )
                self.assertEqual(free, loose)
                self.assertEqual(free_shapes, loose_shapes)

    def test_two_columns_on_one_cells_pin_lower_within_it(self) -> None:
        # `up` to the top edge and `down` to the bottom, both on XV's s pin
        # on m3, each its station a pin of its own on the pin, which the
        # pin's metal joins: no order keeps them apart, and the lowering
        # stands both within the pin, which `finish` takes.
        _, layout, _ = self.lowered("cells_flush_both", "sky130A")
        pin = self.rows.pins["strips.XV.s"].rect
        for piece in ("up/strips-top", "down/bottom-strips"):
            x0, _, x1, _ = self.box(piece, "m3")
            self.assertTrue(pin.x0 <= x0 and x1 <= pin.x1, (piece, x0, x1, pin))
        rings = {
            f.layer: f.edge_nm for f in layout.pdk.descriptor.verification.fill.layers
        }
        self.assertEqual(fill_exclusion.over_reserved(layout.cell, rings), [])

    def test_two_columns_on_a_short_cells_pin_lower_as_one_conductor(self) -> None:
        # `up` and `down`, each 300 nm wide on sky130A, on X7's l pin, on m3,
        # which X7 leaves open, 400 nm wide and 600 nm tall: each column's
        # end stands within the pin, so their ends can't stand a space apart
        # along it nor beside each other across it. The pin's metal joins
        # them, as the separation proof takes it (proofs.rs `one_conductor`),
        # and the lowering stands both within the pin.
        self.lowered("cells_flush_both_open", "sky130A")
        pin = self.rows.pins["lone.X7.l"].rect
        ends = []
        for piece in ("up/lone-top", "down/bottom-lone"):
            x0, y0, x1, y1 = self.box(piece, "m3")
            self.assertTrue(pin.x0 <= x0 and x1 <= pin.x1, (piece, x0, x1, pin))
            ends.append((y0, y1))
        (up_bottom, _), (_, down_top) = ends
        self.assertLess(up_bottom - down_top, 300)

    def test_columns_on_mirrored_cells_pins_lower_at_mirror_places(self) -> None:
        # XS and XU, XS mirrored, each a column on its s pin on m3: the
        # correspondence pairs the two stations, the pins themselves, and
        # takes its centre from them, and the lowering stands them at mirror
        # places about the row's axis, each column within its pin.
        graph, layout, at = self.lowered("cells_flush_pair", "sky130A")
        left = "up_left@strap.vss.strips.left-up_left"
        right = "up_right@strap.vss.strips.right-up_right"
        [held] = graph.correspondences
        self.assertEqual(set(held.about), {left, right})
        a, b = self.rows.pins["strips.XS.s"].rect, self.rows.pins["strips.XU.s"].rect
        self.assertEqual(at[left][0] + at[right][0], a.x0 + b.x1)
        self.assertEqual(at[left][1], at[right][1])
        rings = {
            f.layer: f.edge_nm for f in layout.pdk.descriptor.verification.fill.layers
        }
        self.assertEqual(fill_exclusion.over_reserved(layout.cell, rings), [])

    def test_a_column_wider_than_the_pin_that_it_stands_on_is_refused(self) -> None:
        # `up`, 600 nm wide, on XV's s pin, 400 nm wide: the lowering holds
        # the column's end within the pin, which can't hold it, and names
        # the pin's window and both widths.
        with self.assertRaisesRegex(
            Exception,
            r"native m3 pin window .*0\.6 um wide, is wider than the window, 0\.4 um",
        ):
            self.lowered("cells_flush_wide", "sky130A")

    def test_a_rails_continuation_stops_at_a_terminal_on_its_metal(self) -> None:
        # X1's vss rail continued on m1 to X3's vss pin, a terminal on the
        # same metal, as wide as the rail; the piece from the terminal on to
        # the edge no continuation, the lowering's least width there, as the
        # lowering would take the terminal at a continued piece's start for
        # the rail that it continues.
        graph, _, _ = self.lowered("cells_through", "gf180mcuD")
        pins = self.rows.pins
        rail, terminal = pins["stages.X1.vss"].rect, pins["stages.X3.vss"].rect
        continued = {s.name: s.continues for s in graph.segments}
        self.assertEqual(
            continued,
            {
                "t_vss.vss/stages.X1.vss.left_end-left": True,
                "t_vss.vss/stages.X1.vss.right_end-stages.X3.vss": True,
                "t_vss.vss/stages.X3.vss-right": False,
            },
        )
        x0, y0, x1, y1 = self.box(
            "t_vss.vss/stages.X1.vss.right_end-stages.X3.vss", "m1"
        )
        self.assertEqual((y0, y1), (rail.y0, rail.y1))
        self.assertGreater(x1, terminal.x0)
        x0, y0, x1, y1 = self.box("t_vss.vss/stages.X3.vss-right", "m1")
        self.assertLess(y1 - y0, rail.y1 - rail.y0)
        # Its pin is each of its straight runs as the lowering finds them,
        # the continuation's to the terminal and the plain piece beyond it
        # two, as their widths differ: each run of the wire is exported.
        exported = {e.segment for e in graph.exports if e.run}
        runs = [set(r) for _, r in self.drawn.runs if any(n in continued for n in r)]
        self.assertIn({"t_vss.vss/stages.X3.vss-right"}, runs)
        for run in runs:
            self.assertTrue(run & exported, f"{sorted(run)} is no pin")

    def test_a_column_continues_a_cells_upright_rail_at_its_width(self) -> None:
        # X2 turned a quarter, its vss rail upright on m1: the column on m1
        # that stands on it is the rail continued, up from its top end past
        # the row's top edge and down from its bottom end past its bottom
        # edge, each piece as wide as the rail is across, on its middle
        # line, and reaching the rail's own end within it by the rail's
        # width, as the lowering starts a continuation half its width
        # within the end; each straight run is a pin.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("cells_upright", pdk)
                continued = {s.name: s.continues for s in graph.segments}
                self.assertEqual(
                    continued,
                    {
                        "up/stages.X2.vss.top_end-top": True,
                        "up/stages.X2.vss.bottom_end-bottom": True,
                    },
                )
                rail = self.rows.pins["stages.X2.vss"].rect
                bound = self.rows.objects["row.stages"]
                across = rail.x1 - rail.x0
                self.assertGreater(rail.y1 - rail.y0, across)
                x0, y0, x1, y1 = self.box("up/stages.X2.vss.top_end-top", "m1")
                self.assertEqual((x0, x1, y0), (rail.x0, rail.x1, rail.y1 - across))
                self.assertGreaterEqual(y1, bound.y1)
                x0, y0, x1, y1 = self.box("up/stages.X2.vss.bottom_end-bottom", "m1")
                self.assertEqual((x0, x1, y1), (rail.x0, rail.x1, rail.y0 + across))
                self.assertLessEqual(y0, bound.y0)
                exported = {e.segment for e in graph.exports if e.run}
                self.assertEqual(exported, set(continued))

    def source(self, graph: Graph, segment: str) -> str:
        """The rail whose pin `segment` of `graph` starts at."""
        (s,) = [s for s in graph.segments if s.name == segment]
        (pin,) = [n for n in graph.nodes if isinstance(n, Pin) and n.name == s.start]
        return pin.source

    def test_a_piece_between_two_upright_rails_continues_the_lower_one(
        self,
    ) -> None:
        # Two upright rails on one column: the piece between them runs up
        # from the lower rail's top end to the upper one's bottom end,
        # continuing the lower one, as wide as it and on its middle line;
        # the pieces beyond continue each rail away from the other.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("cells_upright_between", pdk)
                way = {s.name: (s.direction, s.continues) for s in graph.segments}
                between = "up/lower.X2.vss.top_end-upper.X1.vss.bottom_end"
                self.assertEqual(
                    way,
                    {
                        "up/upper.X1.vss.top_end-top": ("up", True),
                        between: ("up", True),
                        "up/lower.X2.vss.bottom_end-bottom": ("down", True),
                    },
                )
                self.assertEqual(self.source(graph, between), "lower.X2.vss")
                self.assertEqual(
                    self.source(graph, "up/lower.X2.vss.bottom_end-bottom"),
                    "lower.X2.vss",
                )
                upper = self.rows.pins["upper.X1.vss"].rect
                lower = self.rows.pins["lower.X2.vss"].rect
                across = lower.x1 - lower.x0
                x0, y0, x1, y1 = self.box(between, "m1")
                self.assertEqual((x0, x1, y0), (lower.x0, lower.x1, lower.y1 - across))
                self.assertGreater(y1, upper.y0)

    def test_a_continuation_of_an_upright_rail_stops_at_a_pin_that_it_crosses(
        self,
    ) -> None:
        # X2's rail, which a wire crosses where the column stands on it, is
        # no continuation's: X1's rail is continued down to its pin, as wide
        # as X1's rail, and the column below it is plain, at its own width.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("cells_upright_blocked", pdk)
                way = {
                    s.name: (s.direction, s.continues)
                    for s in graph.segments
                    if s.name.startswith("up/")
                }
                down = "up/upper.X1.vss.bottom_end-t"
                self.assertEqual(
                    way,
                    {
                        "up/upper.X1.vss.top_end-top": ("up", True),
                        down: ("down", True),
                        "up/bottom-t": ("up", False),
                    },
                )
                self.assertEqual(self.source(graph, down), "upper.X1.vss")
                upper = self.rows.pins["upper.X1.vss"].rect
                across = upper.x1 - upper.x0
                x0, y0, x1, y1 = self.box(down, "m1")
                self.assertEqual((x0, x1, y1), (upper.x0, upper.x1, upper.y0 + across))
                x0, _, x1, _ = self.box("up/bottom-t", "m1")
                self.assertLess(x1 - x0, across)

    def test_a_track_landed_on_its_rows_pin_by_a_via_on_its_layer_lowers_over_it(
        self,
    ) -> None:
        # X3's vss terminal, on m1, which X3 fills, taken by an m1 track
        # with an m2 column over it, which rises from a via at the pin: the
        # via holds the track to the pin, so the track takes no order
        # against its own row on m1, and the lowering draws it from the pin.
        graph, _, _ = self.lowered("cells_over_terminal", "gf180mcuD")
        self.assertFalse([o for o in graph.orders if "row.stages" in o.items])
        r = self.rows.pins["stages.X3.vss"].rect
        x0, y0, x1, y1 = self.box("up@t_vss", "via1")
        self.assertTrue(r.x0 <= x0 and x1 <= r.x1 and r.y0 <= y0 and y1 <= r.y1)

    def test_columns_beyond_the_ends_of_rows_of_cells_lower_beyond_them(
        self,
    ) -> None:
        # Two columns of mid on m3, one written before the rows' left end
        # and one after their right end, each run from the track over X1's
        # row to the one over X2's, at both rows' heights, and no wire to an
        # edge, so that the lowering's solve is of differences alone. The left
        # column's order against each row, and its wires to the pins, bound
        # it from the right alone; the wires' least length stands it against
        # the rows' bounds, left of both, as the right one's orders stand it
        # right of them.
        self.lowered("cells_outside_ends", "gf180mcuD")
        for column, left in (("mid_left", True), ("mid_right", False)):
            run = [
                s.rect
                for o, s in self.drawn.shapes
                if o.startswith(f"{column}/") and s.layer == "m3"
            ]
            self.assertTrue(run, f"{column} draws nothing on m3")
            for row in ("upper", "lower"):
                with self.subTest(column=column, row=row):
                    bound = self.rows.objects[f"row.{row}"]
                    for r in run:
                        if left:
                            self.assertLess(r.x1, bound.x0)
                        else:
                            self.assertGreater(r.x0, bound.x1)

    def test_a_column_unordered_against_rows_of_cells_lowers_over_them(
        self,
    ) -> None:
        # The column of vss on m3, which X3 leaves open and draws nothing on,
        # unordered against its row and run on to the bottom edge across it:
        # no order keeps it beside the cell, and its wire to X3's pin of vss
        # stands it over the cell's edge, where a column written before the
        # row's left end would stand with its wire clear of the row.
        graph, _, _ = self.lowered("cells_unordered_open", "gf180mcuD")
        for o in graph.orders:
            if any(i.startswith("vss_left") for i in o.items):
                self.assertNotIn("row.plugs", o.items)
        self.assertFalse(graph.withins)
        run = [
            s.rect
            for o, s in self.drawn.shapes
            if o.startswith("vss_left/") and s.layer == "m3"
        ]
        self.assertTrue(run, "vss_left draws nothing on m3")
        bound = self.rows.objects["row.plugs"]
        self.assertTrue(any(bound.x0 < r.x1 and r.x0 < bound.x1 for r in run), run)

    def test_a_column_unordered_against_a_row_of_cells_that_fills_its_layer_stands_beside(
        self,
    ) -> None:
        # c, the column of bias on m3, written left of XK's row and
        # unordered against X5's, which fills m3, and run down to the
        # cell's bottom edge, joined to XK's pin by a track on m4 over XK:
        # its wire pulls it toward the pin, over X5's middle, where `finish`
        # refuses it, but the lowering keeps it off what of X5's box its
        # fill may reach, 30 um square within a ring of 5 nm on sky130A and
        # 6 um on gf180mcuD, by an order against X5's row's bound on m3 that
        # its completion takes, so that it stands left of X5.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                _, layout, _ = self.lowered("cells_unordered_beside", pdk)
                self.assertTrue(
                    [
                        o
                        for o in self.drawn.orders
                        if "row.wide" in o.items
                        and any(i.startswith("c/") for i in o.items)
                        and o.layers == ("m3",)
                    ],
                    self.drawn.orders,
                )
                bound = self.rows.objects["row.wide"]
                run = [
                    s.rect
                    for o, s in self.drawn.shapes
                    if o.startswith("c/") and s.layer == "m3"
                ]
                self.assertTrue(run, "c draws nothing on m3")
                for r in run:
                    self.assertLessEqual(r.x1, bound.x0, (r, bound))
                rings = {
                    f.layer: f.edge_nm
                    for f in layout.pdk.descriptor.verification.fill.layers
                }
                self.assertEqual(fill_exclusion.over_reserved(layout.cell, rings), [])

    def test_a_column_that_over_fixes_across_a_cells_reserved_metal_is_refused(
        self,
    ) -> None:
        # c, the column of bias on m3, standing on XK's pin, which XK leaves
        # open, unordered against X5's row below it, and run down across X5,
        # which fills m3, to the cell's bottom edge: its `over` holds it over
        # X5's middle, where no shape of X5's contests it, so every relation
        # of its run and X5's row's bound contradicts XK's pin's window, the
        # completion leaves the pair unordered, and the lowering refuses it,
        # naming the column's run, the row and X5, the cell that it stands
        # over, where it returned the column across X5 before and `finish`
        # refused the drawn cell.
        for pdk in ("gf180mcuD", "sky130A"):
            with (
                self.subTest(pdk=pdk),
                self.assertRaisesRegex(
                    Exception,
                    r"c/\S+ \(m3, bias\) and row\.wide \(m3, \) lack a proven "
                    r"separation, as the first stands over X5, a cell of row\.wide "
                    r"that fills m3, .*no order can keep them apart",
                ),
            ):
                self.lowered("cells_unordered_across", pdk)

    def test_a_column_over_a_cell_that_leaves_its_layer_open_lowers_in_a_mixed_row(
        self,
    ) -> None:
        # XK, which leaves m3 open, beside XV, which fills it, in one row:
        # the column of bias on m3, joined to XK's pin by a track on m4, runs
        # down over XK, which reserves no m3, though the row's bound stands
        # for m3 as XV fills it. On sky130A, whose fill keeps 5 nm from a
        # cell's edge, where gf180mcuD's 6 um would leave both cells no fill.
        _, layout, _ = self.lowered("cells_mixed_layers", "sky130A")
        self.assertIn("m3", self.rows.object_layers["row.mixed"])
        boxes = {i: r for i, r, _ in self.rows.object_cells["row.mixed"]}
        run = [
            s.rect
            for o, s in self.drawn.shapes
            if o.startswith("c/") and s.layer == "m3"
        ]
        self.assertTrue(run, "c draws nothing on m3")
        xk = boxes["XK"]
        self.assertTrue(
            any(xk.x0 < r.x1 and r.x0 < xk.x1 and r.y0 < xk.y1 for r in run),
            (run, xk),
        )
        rings = {
            f.layer: f.edge_nm for f in layout.pdk.descriptor.verification.fill.layers
        }
        self.assertEqual(fill_exclusion.over_reserved(layout.cell, rings), [])

    def test_rails_continued_across_the_seam_between_two_cells_lower_on_sky130A(
        self,
    ) -> None:
        # cells_lowered's stages, X1 and X2, which fill m1, their vss and vdd
        # rails continued on m1 from one cell's to the other's, across the
        # seam between them, which is in the row's bound but no cell's, and
        # out to the cell's edges. On sky130A, whose fill keeps 5 nm from a
        # cell's edge, each stage reserves m1 within its box, which the
        # rails' continuations stand on or beside alone.
        _, layout, _ = self.lowered("cells_lowered", "sky130A")
        (x1, _, _), (x2, _, _) = self.rows.object_cells["row.stages"]
        boxes = {i: r for i, r, _ in self.rows.object_cells["row.stages"]}
        self.assertEqual((x1, x2), ("X1", "X2"))
        seam = (boxes["X1"].x1, boxes["X2"].x0)
        self.assertLess(seam[0], seam[1])
        crossing = [
            s.rect
            for o, s in self.drawn.shapes
            if s.layer == "m1"
            and "X1.vss.right_end" in o
            and s.rect.x0 < seam[0]
            and seam[1] < s.rect.x1
        ]
        self.assertTrue(crossing, "no continuation of X1's vss rail crosses the seam")
        rings = {
            f.layer: f.edge_nm for f in layout.pdk.descriptor.verification.fill.layers
        }
        self.assertEqual(fill_exclusion.over_reserved(layout.cell, rings), [])

    def test_a_column_unordered_against_a_row_lowers_on_its_gate_via_by_its_end(
        self,
    ) -> None:
        # inp_col stands on M1's gate via, which the rows place outside the
        # lower row's left end, by less than half the column's 3.2 um width,
        # 1.48 um on gf180mcuD and 1.18 um on sky130A:
        # written within that row's ends, its centre line couldn't stand
        # there, and written before them, its wire couldn't either.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, at = self.lowered("unordered", pdk)
                self.assertFalse(
                    [
                        o
                        for o in graph.orders
                        if any(i.startswith("inp_col") for i in o.items)
                    ]
                )
                self.assertFalse(graph.withins)
                tail = objects_of(self.rows)["row.tail"].rect
                x = at["inp_col.bottom"][0]
                self.assertEqual(x, at["inp_col@t_inp"][0])
                self.assertLess(x, tail.x0)
                self.assertLess(tail.x0, x + 1600)

    def test_a_track_over_metal_that_a_child_fills_is_kept_off_it(self) -> None:
        # X5 fills m3 and has two pins of bias on m2 deep inside it: the
        # track of bias on m3 between them would stand over its reserved m3,
        # which `finish` refuses; its order above the row on m3 keeps it
        # off, and the lowering finds no place for it, naming the order.
        with self.assertRaisesRegex(Exception, r"above\(t_bias, wide\)"):
            self.lowered("cells_reserved", "gf180mcuD")

    def test_straps_that_are_pins_lower_their_pieces_and_a_lone_terminals_metal(
        self,
    ) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("strap_pins", pdk)
                self.assertEqual(
                    sorted((e.net, e.segment) for e in graph.exports if e.net != "vdd"),
                    [
                        ("mid", "chain.R1.b"),
                        ("outn", "strap.outn.load-load.gate/load.outn.sd.1"),
                        (
                            "outn",
                            "strap.outn.load-load.gate/load.outn.sd.1-load.outn.gate.0",
                        ),
                        ("outp", "strap.outp.load-pair/pair.outp.sd.3-load.outp.sd.2"),
                        ("vss", "strap.vss.ground-vss_b/vss_a-vss_b"),
                    ],
                )
                # A strap beside a rail, `pin = True`, is a pin of its whole
                # straight run, as a wire's is.
                self.assertEqual(
                    [(e.segment, e.run) for e in graph.exports if e.net == "vdd"],
                    [("strap.vdd.top-vdd_a/top-vdd_a", True)],
                )
                pins = dict(self.drawn.routed.pins)
                # The lone terminal's pin is its own metal, with no segment:
                # the terminal as the rows placed it.
                terminal = self.rows.pins["chain.R1.b"]
                self.assertEqual(
                    (pins["mid"].layer, pins["mid"].rect),
                    (terminal.layer, terminal.rect),
                )
                self.assertEqual(
                    {net for net, _ in self.drawn.routed.pins},
                    {"mid", "outn", "outp", "vdd", "vss"},
                )

    def test_a_straps_pin_between_landings_is_its_runs_own_piece(self) -> None:
        # `a` and `b` land on the strap's run among R1's and R2's `mid`
        # terminals: the pin between them is the run's own piece between
        # the two terminals' vias, which holds both landings, with no metal
        # of its own over the run, which the separation proof would hold
        # apart from the vias' pads, on sky130A too, where two resistor
        # terminals one unit apart leave no room for it.
        piece = "strap.mid.chain-b/chain.R1.b-chain.R2.a"
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("strap_span_joined", pdk)
                self.assertEqual(
                    [(e.net, e.segment) for e in graph.exports], [("mid", piece)]
                )
                (pin,) = [p for net, p in self.drawn.routed.pins if net == "mid"]
                # The pin is the piece as drawn, on m2, from `a`'s landing
                # to `b`'s and beyond.
                drawn = [s for owner, s in self.drawn.shapes if owner == piece]
                self.assertEqual(
                    [(s.layer, s.rect) for s in drawn], [(pin.layer, pin.rect)]
                )
                self.assertEqual(pin.layer, "m2")
                a, b = (
                    points[next(n for n in points if n.startswith(f"{c}@"))][0]
                    for c in ("a", "b")
                )
                self.assertLess(a, b)
                self.assertLessEqual(pin.rect.x0, a)
                self.assertGreaterEqual(pin.rect.x1, b)

    def test_a_pin_on_pieces_that_continue_a_rail_is_each_piece(self) -> None:
        # a, c and b stand left of the cells, on the vss rail pin that the
        # wire continues leftward: the pieces between a and b both continue
        # it, and the lowering holds an export's parts that continue a rail
        # to a pin of the rail among them, which the pin between two columns
        # beyond the rail doesn't take. So each piece is a pin of its own,
        # and the lowering draws both.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("cells_rail_pin_columns", pdk)
                exports = [(e.segment, e.parts) for e in graph.exports]
                self.assertEqual(len(exports), 2, exports)
                self.assertTrue(all(parts == () for _, parts in exports), exports)
                continuing = {s.name for s in graph.segments if s.continues}
                self.assertTrue(
                    all(segment in continuing for segment, _ in exports), exports
                )
                pins = [p for net, p in self.drawn.routed.pins if net == "vss"]
                self.assertEqual(len(pins), 2, pins)

    def test_a_wires_pin_between_landings_is_its_runs_own_piece(self) -> None:
        # `a` and `b` land on the wire's run among R1's and R2's `mid`
        # terminals: the pin between them is the run's own piece between the
        # two terminals' vias, as a strap's is, on sky130A too, where a span
        # of its own over the run, which the proof held apart from the vias'
        # pads, had no room.
        piece = "t.mid/chain.R1.b-chain.R2.a"
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("wire_pin_landed", pdk)
                self.assertEqual(
                    [(e.net, e.segment) for e in graph.exports], [("mid", piece)]
                )
                (pin,) = [p for net, p in self.drawn.routed.pins if net == "mid"]
                drawn = [s for owner, s in self.drawn.shapes if owner == piece]
                self.assertEqual(
                    [(s.layer, s.rect) for s in drawn], [(pin.layer, pin.rect)]
                )
                a, b = (
                    points[next(n for n in points if n.startswith(f"{c}@"))][0]
                    for c in ("a", "b")
                )
                self.assertLess(a, b)
                self.assertLessEqual(pin.rect.x0, a)
                self.assertGreaterEqual(pin.rect.x1, b)

    def test_a_lone_terminal_is_its_pin_only_where_its_metal_holds_a_vias_pad(
        self,
    ) -> None:
        # gf180mcuD's MIM bottom terminal holds a via's pad from the metal
        # above, and is the pin; sky130A's, a 330 nm strip of m4 where a
        # via4's pad is 1180 nm, holds none, and the strap is refused.
        layout, native = self.placed("strap_pin_mim", "gf180mcuD")
        with tempfile.TemporaryDirectory() as work:
            ran = expand("strap_pin_mim", "gf180mcuD", layout, native, Path(work))
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            expanded = expansion_pb2.Expanded.FromString(
                (Path(work) / "expanded.binpb").read_bytes()
            )
        graph = graph_of_message(expanded.graph)
        self.assertEqual(
            [(e.net, e.segment) for e in graph.exports], [("vss", "cc.C1.b")]
        )
        # It draws no shape, its pin the terminal as the rows placed it.
        drawn = apply_lowering(layout, graph, native.pins, objects_of(native))
        terminal = native.pins["cc.C1.b"]
        self.assertEqual(
            [(net, pin.layer, pin.rect) for net, pin in drawn.routed.pins],
            [("vss", terminal.layer, terminal.rect)],
        )
        layout, native = self.placed("strap_pin_mim", "sky130A")
        with tempfile.TemporaryDirectory() as work:
            ran = expand("strap_pin_mim", "sky130A", layout, native, Path(work))
        self.assertEqual(ran.returncode, 1, ran.stdout + ran.stderr)
        self.assertIn(
            "are 330 by 5130 nm of m4, which holds no pad of a via from the metal above, "
            "1180 by 1180 nm",
            ran.stdout,
        )

    def test_a_rows_end_under_when_places_a_column_by_the_variant(self) -> None:
        # The variant's one `left_end` of the pair stands after `a` on
        # sky130A, which puts `a` left of the pair, and before it on
        # gf180mcuD, which puts it within the pair's width; its one
        # `right_end` stands before `d` on sky130A, which puts `d` right of
        # the pair, and after it on gf180mcuD, within.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("ends_when", pdk)
                x = {
                    c: points[next(n for n in points if n.startswith(f"{c}@"))][0]
                    for c in ("a", "d")
                }
                (pair,) = [r for r in self.rows.rows if r.declaration.name == "pair"]
                x0, x1 = pair.envelope.x0, pair.envelope.x1
                orders = {o.label for o in graph.orders}
                if pdk == "gf180mcuD":
                    self.assertTrue(x0 <= x["a"] <= x1, (x, pair))
                    self.assertTrue(x0 <= x["d"] <= x1, (x, pair))
                    self.assertNotIn("left_of(pair, d)", orders)
                else:
                    self.assertLess(x["a"], x0, (x, pair))
                    self.assertGreater(x["d"], x1, (x, pair))
                    # The bound that the variant's right end gives: the pair
                    # left of `d`.
                    self.assertIn("left_of(pair, d)", orders)

    def test_a_straps_own_width_sizes_its_pieces_beside_its_nets_narrow_wires(
        self,
    ) -> None:
        # The ground strap's pieces on m2 are 1 um across, and its net's
        # wire on m2 beside them its layer's least.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                graph, layout, _ = self.lowered("strap_width", name)
                widths = {s.name: s.width for s in graph.segments}
                strap = [n for n in widths if n.startswith("strap.vss.")]
                self.assertTrue(strap, widths)
                self.assertEqual({widths[n] for n in strap}, {1000})
                self.assertEqual(widths["t.vss/va-vb"], 0)

                def across(pieces: list[str]) -> set[int]:
                    # The pieces' shapes on their layer, a straight run of
                    # them drawn as one by its first piece.
                    found = {
                        min(s.rect.x1 - s.rect.x0, s.rect.y1 - s.rect.y0)
                        for owner, s in self.drawn.shapes
                        if owner in pieces and s.layer == "m2"
                    }
                    self.assertTrue(
                        found, (pieces, sorted({o for o, _ in self.drawn.shapes}))
                    )
                    return found

                least = layout.tech.width("m2")
                self.assertEqual(across(strap), {1000})
                self.assertEqual(across(["t.vss/va-vb"]), {least})

    def test_a_straps_width_sizes_its_pieces_one_above_the_other(self) -> None:
        # The strap between the capacitor and the resistor, one above the
        # other, is 1 um wide, drawn so.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                graph, _, _ = self.lowered("strap_width_rows", name)
                widths = {s.name: s.width for s in graph.segments}
                vertical = [n for n in widths if n.startswith("strap.outp.")]
                self.assertTrue(vertical, widths)
                self.assertEqual({widths[n] for n in vertical}, {1000})
                layer = {s.name: s.layer for s in graph.segments}[vertical[0]]
                across = {
                    min(s.rect.x1 - s.rect.x0, s.rect.y1 - s.rect.y0)
                    for owner, s in self.drawn.shapes
                    if owner in vertical and s.layer == layer
                }
                self.assertEqual(across, {1000})

    def test_a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused(
        self,
    ) -> None:
        layout, native = self.placed("lone_terminal", "gf180mcuD")
        with tempfile.TemporaryDirectory() as work:
            ran = expand("lone_terminal", "gf180mcuD", layout, native, Path(work))
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertIn("so it draws nothing beyond the terminal", ran.stdout)
        # The graph that it would make, the terminal's pin alone, which the
        # lowering refuses.
        lone = Graph(nodes=(Pin("chain.R1.b", "chain.R1.b"),), segments=())
        with self.assertRaisesRegex(Exception, "chain.R1.b"):
            apply_lowering(layout, lone, native.pins, objects_of(native))


def _subcell_cells(
    block: Block,
    kids: ChildCells,
    name: str,
    placed: Sequence[tuple[str, Transform]],
    pdk: str,
    opened: Sequence[str] = (),
    own: Sequence[cell_pb2.Shape] = (),
) -> cell_pb2.Library:
    """The cells of `block`'s subcell `name` drawn by hand, as its own
    drawing would leave them once it flattened what it calls, as the rows'
    fixture of a subcell is (rows/testdata/subcell_chain.txtpb): each
    instance of `placed` at its transform, its child's cell among the
    Library's, and as the subcell's pins each of its blocks' pins on the
    block's net, as its `pass_through` would pass them, of a cell marked a
    subcell's, which leaves `opened` open, as its `leave_open` would, and
    draws the shapes `own` of its own, as its routing would. The fixtures'
    children's cells are drawn by hand for the lowering alone, and finish no
    drawing of their own."""
    library = cell_pb2.Library(pdk=pdk, top=f"{block.name}/{name}")
    top = library.cells.add(name=library.top)
    top.geometry.subcell = True
    top.geometry.shapes.extend(own)
    if opened:
        top.geometry.open_layers.add(
            layers=opened, why="its placer's track joins its pins over it"
        )
    by_module = {c.library.top: c.library for c in kids}
    instances = {i.name: i for i in block.module.netlist.instances}
    copied: set[str] = set()
    for instance, t in placed:
        module = instances[instance].module
        child = by_module[module]
        if module not in copied:
            library.cells.extend(child.cells)
            copied.add(module)
        top.geometry.placements.add(
            name=instance,
            cell=module,
            x=t.x,
            y=t.y,
            rotation=t.rotation,
            mirror=t.mirror,
        )
        nets = {c.port: c.net for c in instances[instance].connections}
        (cell,) = [c for c in child.cells if c.name == module]
        for pin in cell.geometry.pins:
            top.geometry.pins.add(
                net=nets[pin.net],
                layer=pin.layer,
                rect=t.rect(Rect.of(pin.rect)).proto(),
            )
    return library


class SubcellReservedTest(unittest.TestCase):
    """A row of cells that places a subcell holds the routing off the blocks
    that the subcell places, at any depth, each on the layers that its own
    cell fills, where its fill may reach, and off nothing of the subcell's
    own box (placed.proto's `Object.cells`; stick_format.md, "Subcells"): a
    diagram with a subcell read by the front end given its subcells'
    directories at the block's depth, its rows placed, its subcells' cells
    drawn by hand (`_subcell_cells`), and its own layout's derived source
    expanded on them and lowered, as the drawing step lowers it."""

    # The rows that the last lowering of `lowered` drew on.
    rows: NativeRows

    def lowered(
        self,
        text: str,
        pdk_name: str,
        only: Sequence[str],
        cells: dict[str, Sequence[tuple[str, Transform]]],
        depth: int = 1,
        opened: Sequence[str] = (),
        shapes: Sequence[cell_pb2.Shape] = (),
    ) -> tuple[Layout, DrawnGraph]:
        """The diagram `text` placed and expanded as `placed` does it, and
        its own layout lowered: its layout and what the lowering drew."""
        layout, native, expanded = self.placed(
            text, pdk_name, only, cells, depth, opened, shapes
        )
        if expanded.abut:
            layout.abut(*_edges(expanded.abut))
        layout.state(*(statement_of_message(m) for m in expanded.statements))
        drawn = apply_lowering(
            layout, graph_of_message(expanded.graph), native.pins, objects_of(native)
        )
        self.rows = drawn.native or native
        return layout, drawn

    def placed(
        self,
        text: str,
        pdk_name: str,
        only: Sequence[str],
        cells: dict[str, Sequence[tuple[str, Transform]]],
        depth: int = 1,
        opened: Sequence[str] = (),
        shapes: Sequence[cell_pb2.Shape] = (),
    ) -> tuple[Layout, NativeRows, expansion_pb2.Expanded]:
        """The diagram `text`, of the fixtures' block of the instances
        `only`, on `pdk_name` at the depth `depth`, each subcell of level 1
        that `cells` names drawn by hand as its instances placed so, leaving
        `opened` open and drawing `shapes` of its own: its layout, its rows
        placed and its own layout's derived source expanded on them."""
        pdk = pdk_lib.load(pdk_name)
        block, modules = cells_block(pdk, only)
        kids = children(modules, pdk_name)
        descriptors = Path(_file("--descriptors"))
        programs = diagram.Programs(
            Path(_file("--stick_declarations")),
            Path(_file("--stick_expand")),
            Path(_file("--pdk-descriptors")),
        )
        parameters = diagram.parameters_of(descriptors, PARAMETERS, b"")
        pdks = ("gf180mcuD", "sky130A")
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            path = work / "block.stk"
            path.write_text(text)
            for kind, data in (
                ("parameters", b""),
                ("circuit", block.package.SerializeToString(deterministic=True)),
                ("images", b""),
            ):
                (work / f"{kind}.binpb").write_bytes(data)
            variant = diagram.Variant(
                name="fixture",
                pdk=pdk_name,
                message=PARAMETERS,
                parameters=work / "parameters.binpb",
                circuit=work / "circuit.binpb",
                images=work / "images.binpb",
                descriptor=Path(_file(f"--{pdk_name}")),
            )
            given = diagram.Subcells(work / "subcells", work / "parts", work / "source")
            declared, statements = (
                work / "declarations.binpb",
                work / "statements.binpb",
            )
            diagram.declarations(
                programs,
                diagram.Diagram(path, descriptors, pdks, "fixture"),
                variant,
                declared,
                statements,
                depth,
                given,
            )
            subcells = [
                placement_pb2.Subcell(
                    part=part_pb2.Part.FromString(
                        (given.directory / "level_1" / name / "part.binpb").read_bytes()
                    ),
                    cells=_subcell_cells(
                        block, kids, name, placed, pdk_name, opened, shapes
                    ),
                )
                for name, placed in cells.items()
            ]
            layout = Layout(block, pdk, kids, subcells)
            native = diagram.place(
                layout,
                parameters,
                Declarations.FromString(declared.read_bytes()),
                statements_pb2.Statements.FromString(statements.read_bytes()),
                "fixture",
            )
            rows = work / "rows.binpb"
            rows.write_bytes(diagram.rows_of(native))
            output = work / "expanded.binpb"
            own = diagram.Diagram(
                diagram.derived_source(given.source), descriptors, pdks, "fixture"
            )
            diagram.expand(programs, own, variant, rows, output, subcells=given.parts)
            expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
        self.rows = native
        return layout, native, expanded

    def test_a_column_across_a_block_that_a_subcell_places_is_refused_naming_the_block(
        self,
    ) -> None:
        # The column of bias on m3, standing on XK's pin above, run down
        # across the row that places `held`, which places X5, which fills
        # m3: the lowering refuses it, naming the column, the row and X5, as
        # it refuses the column across X5 placed by the block itself; with
        # `held` mirrored, turned 180 and a quarter, and one level deeper, `held`
        # placed by `wrap`, which the row places, at a depth of 2.
        text = Path(_file("--subcell_reserved")).read_text()
        outer = (
            "def wrap():\n"
            "    return layout(\n"
            "        frames = [\n"
            "            frame(\n"
            "                columns = [\n"
            "                    left_end(r),\n"
            "                    right_end(r),\n"
            "                ],\n"
            "                rows = [\n"
            "                    r := cells(held()),\n"
            "                ],\n"
            "            ),\n"
            "        ],\n"
            "        statements = [\n"
            "            pass_through(r),\n"
            "        ],\n"
            "    )\n\n\n"
        )
        cases = (
            ("held", "upright", text, 1),
            (
                "held",
                "mirrored",
                text.replace("cells(held())", 'cells(held(), mirrored = ["held"])'),
                1,
            ),
            (
                "held",
                "turned",
                text.replace("cells(held())", 'cells(held(), turned = {"held": 180})'),
                1,
            ),
            (
                "held",
                "quarter",
                text.replace("cells(held())", 'cells(held(), turned = {"held": 90})'),
                1,
            ),
            (
                "wrap",
                "nested",
                text.replace("\nlayout(\n", "\n" + outer + "layout(\n", 1).replace(
                    "wide := cells(held())", "wide := cells(wrap())"
                ),
                2,
            ),
        )
        for pdk in ("gf180mcuD", "sky130A"):
            for name, label, case, depth in cases:
                with (
                    self.subTest(pdk=pdk, case=label),
                    self.assertRaisesRegex(
                        Exception,
                        r"c/\S+ \(m3, bias\) and row\.wide \(m3, \) lack a proven "
                        r"separation, as the first stands over X5, a cell of row\.wide "
                        r"that fills m3, .*no order can keep them apart",
                    ),
                ):
                    self.lowered(
                        case, pdk, ("XK", "X5"), {name: (("X5", Transform()),)}, depth
                    )

    def test_a_column_across_a_subcells_empty_interior_lowers(self) -> None:
        # The same column, `held` drawn by hand with a stub of its own on m1
        # at its origin and X5 60 um right of it, so that its box, 90 um
        # across, holds 59.6 um that no block fills: the rows give X5 alone
        # for `held`'s row, its box where `held` stands it, upright and
        # mirrored, and the column, held over XK's pin, runs down through
        # `held`'s empty interior, off X5, and lowers; `finish`'s check of
        # the assembled cell finds nothing over a block. On sky130A, as the
        # mixed case below.
        text = Path(_file("--subcell_reserved")).read_text()
        stub = cell_pb2.Shape(
            layer="m1", net="bias", rect=cell_pb2.Rect(x0=0, y0=0, x1=400, y1=400)
        )
        for case in (
            text,
            text.replace("cells(held())", 'cells(held(), mirrored = ["held"])'),
        ):
            with self.subTest(mirrored="mirrored" in case):
                layout, drawn = self.lowered(
                    case,
                    "sky130A",
                    ("XK", "X5"),
                    {"held": (("X5", Transform(60000, 0)),)},
                    shapes=(stub,),
                )
                ((name, box, layers),) = self.rows.object_cells["row.wide"]
                self.assertEqual(name, "X5")
                self.assertIn("m3", layers)
                self.assertNotIn("m4", layers)
                assert self.rows.placed is not None
                (placement,) = [
                    p
                    for r in self.rows.placed.placed_rows
                    for p in r.placements
                    if p.name == "held"
                ]
                t = Transform(
                    placement.x, placement.y, placement.rotation, placement.mirror
                )
                self.assertEqual(box, t.rect(Rect(60000, 0, 90000, 30000)))
                held = t.rect(Rect(0, 0, 90000, 30000))
                run = [
                    s.rect
                    for o, s in drawn.shapes
                    if o.startswith("c/") and s.layer == "m3"
                ]
                inside = [
                    r
                    for r in run
                    if held.x0 <= r.x0
                    and r.x1 <= held.x1
                    and r.y0 < held.y1
                    and held.y0 < r.y1
                ]
                self.assertTrue(inside, (run, held))
                for r in run:
                    self.assertFalse(
                        box.x0 < r.x1
                        and r.x0 < box.x1
                        and box.y0 < r.y1
                        and r.y0 < box.y1,
                        (r, box),
                    )
                rings = {
                    f.layer: f.edge_nm
                    for f in layout.pdk.descriptor.verification.fill.layers
                }
                self.assertEqual(
                    fill_exclusion.over_reserved(layout._assembled(), rings), []
                )

    def test_a_column_over_a_block_of_a_subcell_that_leaves_its_layer_open_lowers(
        self,
    ) -> None:
        # XK, which leaves m3 open, beside XV, which fills it, in `held`'s
        # one row of cells: the column of bias on m3, joined to XK's pin by a
        # track on m4 over the row, runs down over XK, as `held`'s box
        # reserves nothing of its own and XK reserves no m3, though the row's
        # bound stands for m3 as XV fills it; and `finish`'s check of the
        # assembled cell finds nothing over a block. On sky130A, whose fill
        # keeps 5 nm from a cell's edge, where gf180mcuD's 6 um would leave
        # both cells no fill.
        text = Path(_file("--subcell_mixed")).read_text()
        # XK, 2400 nm across, at held's origin, and XV 3000 nm to its right.
        layout, drawn = self.lowered(
            text,
            "sky130A",
            ("XK", "XV"),
            {"held": (("XK", Transform()), ("XV", Transform(3000, 0)))},
            opened=("m4",),
        )
        self.assertIn("m3", self.rows.object_layers["row.mixed"])
        boxes = {i: r for i, r, _ in self.rows.object_cells["row.mixed"]}
        self.assertEqual(sorted(boxes), ["XK", "XV"])
        layers = {i: ls for i, _, ls in self.rows.object_cells["row.mixed"]}
        self.assertNotIn("m3", layers["XK"])
        self.assertIn("m3", layers["XV"])
        run = [
            s.rect for o, s in drawn.shapes if o.startswith("c/") and s.layer == "m3"
        ]
        self.assertTrue(run, "c draws nothing on m3")
        xk = boxes["XK"]
        self.assertTrue(
            any(xk.x0 < r.x1 and r.x0 < xk.x1 and r.y0 < xk.y1 for r in run),
            (run, xk),
        )
        rings = {
            f.layer: f.edge_nm for f in layout.pdk.descriptor.verification.fill.layers
        }
        self.assertEqual(fill_exclusion.over_reserved(layout._assembled(), rings), [])


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = [
        "--stick_expand",
        "--stick_declarations",
        "--descriptors",
        "--pdk-descriptors",
        "--gf180mcuD",
        "--sky130A",
        "--contacts",
        "--shared_too_near",
        "--shared_too_near_mirrored",
        "--gates_facing",
        "--gates_facing_mirrored",
        "--capacitor",
        "--terminals",
        "--lone_terminal",
        "--column_within",
        "--columns",
        "--edges_both",
        "--edges_both_mirror_x",
        "--edges_sides",
        "--edges_sides_mirror_x",
        "--edges_mirror_y",
        "--edges_mirror_y_plain",
        "--edges_half_turn",
        "--layer_change",
        "--landings",
        "--over",
        "--rails",
        "--rail_gates",
        "--straps",
        "--ends_when",
        "--strap_width",
        "--strap_width_rows",
        "--strap_pins",
        "--strap_pin_mim",
        "--strap_span_joined",
        "--wire_pin_landed",
        "--rail_landings",
        "--rail_landing_brackets",
        "--rail_landing_cuts",
        "--passive_straps",
        "--over_shared",
        "--part_over_outer",
        "--part_left_of_supports",
        "--part_cuts_lowered",
        "--pin_landings",
        "--substrate_tie",
        "--frames_ordered",
        "--frames_per_variant",
        "--order_columns",
        "--order_ends",
        "--order_tracks",
        "--order_straps",
        "--order_strap_body",
        "--order_unpassing",
        "--order_row_track",
        "--order_row_track_far",
        "--left_of",
        "--above",
        "--order_frames",
        "--left_of_layers",
        "--left_of_bound",
        "--order_trunk",
        "--order_landings",
        "--order_through",
        "--mirror_x",
        "--mirror_y",
        "--half_turn",
        "--half_turns",
        "--junction_within",
        "--passive_mirror",
        "--pinned_images",
        "--ends",
        "--own_image_set",
        "--half_turn_swapped_refused",
        "--frames_mirrored",
        "--frames_mirror_y",
        "--image_gaps",
        "--centroids_off_middle",
        "--centroids_unlike",
        "--image_gaps_pinned",
        "--image_gaps_pinned_short",
        "--image_gaps_apart",
        "--cuts",
        "--cuts_shared",
        "--via_cuts",
        "--spacing",
        "--width",
        "--clear",
        "--shield",
        "--least_spaces",
        "--no_end_pads_at",
        "--single_cuts",
        "--abut",
        "--cells_lowered",
        "--cells_rail_pin_columns",
        "--cells_flush",
        "--cells_flush_both",
        "--cells_flush_both_open",
        "--cells_flush_pair",
        "--cells_flush_wide",
        "--cells_layers",
        "--cells_through",
        "--cells_upright",
        "--cells_upright_between",
        "--cells_upright_blocked",
        "--cells_reserved",
        "--cells_over_terminal",
        "--cells_outside_ends",
        "--cells_unordered_open",
        "--cells_unordered_beside",
        "--cells_unordered_across",
        "--cells_mixed_layers",
        "--cells_flush_unordered",
        "--most_gap_conflict",
        "--most_gap_free",
        "--most_gap_loose",
        "--most_gap_mirrored",
        "--most_gap_mirrored_free",
        "--most_gap_tight",
        "--cells_half_turn_unordered",
        "--cells_most_gap_pin",
        "--cells_most_gap_pin_tight",
        "--cells_order_pin",
        "--cells_order_pin_shared",
        "--cells_order_pin_shared_reversed",
        "--cells_order_pin_via",
        "--cells_twin_columns",
        "--cells_twin_columns_turned",
        "--cells_twin_mixed",
        "--cells_pin_terminal",
        "--cells_pin_wide",
        "--cells_pin_wide_gap",
        "--unordered",
        "--library",
        "--subcell_reserved",
        "--subcell_mixed",
    ]
    for flag in flags:
        parser.add_argument(flag, required=True)
    found, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = vars(found)[flag.removeprefix("--").replace("-", "_")]
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
