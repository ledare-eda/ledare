<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: rows draw MOSFET classes beyond core, gf180mcuD's thick oxide first

Status: proposed on 2026-12-06. Nothing is built. It comes from a downstream
project's feature request (an ADC whose sampler's bootstrapped switch wanted
gf180mcuD's 6 V devices and found that no layout can draw them) and from the
user's aim that Ledare support more device types, of which this is the first.
The user decided its four open points on 2026-12-06
([The user's decisions](#the-users-decisions)).

## Summary

A schematic may place a MOSFET of any device class that the PDK's descriptor
names. A layout draws only `core` ones: the rows refuse every other class, in
code, by name. So a block with a `thick_oxide` device simulates, is rated by the
voltage check against that class's figures, and can never have a layout.

This proposal makes the classes that rows draw a matter of the descriptor's
data:

- **A layout entry per MOSFET class.** The descriptor's layout rules say, for
  each class that rows may draw, which marker layers stand over its devices and
  which rule figures differ under them. A class without an entry is refused,
  with a message that names the PDK. `core` gets an entry with neither.
- **A class's rules are a view of the layout rules.** The code that draws a row
  is handed the rules as its class reads them, so the roughly 150 rule lookups
  in the layout code stay as they are. Only the code that relates two classes
  (rows of different classes, frames side by side, `finish`'s checks of flat
  shapes) reads more than one view.
- **A band of the marker over a run of rows**, drawn where the rows' wells and
  implants are drawn today, by the same code.
- **gf180mcuD's `thick_oxide` first:** the Dualgate layer and the design
  manual's 5 V/6 V figures. The first drawing step takes frames whose transistor
  rows are all of one class; a block mixes classes with frames side by side.
  Runs of different classes inside one frame come in a later step.

The same entry is what SKY130's low-threshold devices (a marker, no other
figures) and its 5 V devices (a marker and figures) need, so those become
descriptor work and tests rather than new mechanisms. They are
[left for later](#left-for-later), as are deep n-well, bipolar transistors and a
supply of a class other than `core`.

## Why

**The request.** The sampler's gate node reaches the input plus the supply, 7.26
V at a 3.63 V supply. Its project planned 6 V devices "only where a node leaves
the rails", found the refusal by reading the rows' sources, and drew every
device `core`, listing the voltage shortfalls. The limit is stated in one line
of [layout.md](../layout.md), and nowhere that a designer chooses a class.

**Ledare's own blocks want other classes too.** The preamplifier has no SKY130
parameters, because the core PMOS's threshold keeps its loads' outputs below the
StrongARM's input range, and its [README](../../blocks/preamp/README.md) names
the low-threshold PMOS that rows don't draw. The folded cascode's
[README](../../blocks/folded_cascode/README.md) names a supply above 1.8 V,
SKY130's thick-oxide devices, among what would make room for its output range.
[pdks_and_tools.md](../internal/decisions/pdks_and_tools.md#deferred) defers
low-threshold devices for the same reason.

**A descriptor that names a class reads as support.** gf180mcuD's descriptor
gives `thick_oxide` its cells, least sizes, voltage figures, tap distances,
model bins and stress estimates. Every check downstream of the drawing is
already by class or by cell ([Where the code stands](#where-the-code-stands)).
The drawing is the one part missing.

**What it does not buy the sampler.** gf180mcuD's `thick_oxide` figures are 6.0
V for V_GS, V_GD and V_GB. A gate at 7.26 V over a body at ground is still past
them, by about 1.2 where a `core` device is past its 3.63 V by about 1.9, and
the turn-on V_GD of a full-range step likewise. That block still needs a
`transient_figure`, a listed shortfall or a smaller input range; only a body
that follows the source (deep n-well) removes the V_GB finding. This proposal is
justified by the classes, not by that block's sign-off.

## Scope

In scope:

- the descriptor's format for a MOSFET class's layout, and both descriptors'
  `core` entries;
- the rows' refusal by that data;
- gf180mcuD's `thick_oxide`: the `dualgate` layer, the figures under it, the
  band, frames of one class, and frames of different classes side by side;
- the rule ledger's answers for the rules that Dualgate makes applicable;
- the public docs that present the classes.

Not in scope, and listed under [Left for later](#left-for-later):

- sky130A's `thick_oxide` (`hvi`) and low-threshold classes (`lvtn`, `hvtp`);
- a condition's supply taken from a class other than `core`;
- deep n-well and isolated NMOS, bipolar transistors, GF180MCU's 5 V devices
  (`nfet_05v0`, the V5_XTOR marker) and native devices;
- resistors, capacitors, diodes and child cells inside a thick-oxide frame.

No block in `blocks/` changes.

## Where the code stands

### The refusal

`ledare/layout/rows/planning.rs` (`m.device_class != "core"`) and
`ledare/layout/rows/checking.rs` refuse a row's device of any other class: "M1
is a thick_oxide device; rows only draw core devices" (`planning_tests.rs`,
`names_must_be_core_mosfets`). The decision is one paragraph of
[rows.md](../internal/decisions/rows.md): "Thick-oxide devices need markers
(GF180's Dualgate, SKY130's hvi) and their own rules; they can be added to
`LayoutRules` when a block needs them."

Besides these two, no layout code switches on the name `core`. The other uses
are the supply ([below](#the-supply-is-the-core-classs)) and a schematic label.

### The layout rules are one column

`LayoutRules` (`ledare/pdk/pdk.proto`) holds one set of layers, cuts, pair rules
(`Rule`), transistor rules (`MosRules`) and seam spaces. gf180mcuD's are headed
"for 3.3 V devices ("core")", and its seam spaces "the rules outside Dualgate,
the LV column, as the descriptor draws no Dualgate". `Tech`
(`ledare/layout/model/tech.rs`) indexes them by layer name; the layout code
reads them at roughly 150 places in over thirty files, none of which knows a
device's class.

Two things in the format already point the way:

- Resistors, capacitors and diodes each have a layout entry by cell
  (`ResistorLayout`, `CapacitorLayout`, `DiodeLayout`) with a list of `markers`.
  MOSFETs are the one device kind without one.
- A seam space may hold only where a layer is present (`SeamSpace.when`), so a
  figure that depends on a marker has a precedent.

`Pdk.source_drain`, from which a schematic's netlist takes each MOSFET's
junction areas, is one pair of lengths for the PDK.

### How rows draw wells and implants

`rows/stacking.rs` draws no well or implant with a row. Once the rows are
placed, `edged` draws one implant over each run of adjacent rows of one implant
and one n-well over each run of rows in a well, each from edge to edge of the
frame's rows, and gives each shape the rows that set its bottom and top edges,
so that the lowering can move rows and keep the shapes true. A new well keeps
the wells' space from the last one below, "as if they were on different nets".
The gaps between rows come from each row's reach (`implant_reach`, `well_reach`,
`active_gap`), all of which take the rows and read `Tech`.

A group of fingers (`devices/mos.rs`, `Group`) carries its `device_class`, and a
dummy copies its neighbour's. A drawn row (`mos::Row`) keeps only its `kind`
(`nmos`, `pmos`, `ptap`, `ntap`).

Frames stand side by side in one module, each with its own axis, wells and taps
([layout.md](../layout.md#frames-side-by-side)), and keep apart by the seam
table (`rows/seams.rs`, `space`), which reads the layers that either side draws.

The routing draws no poly. A row's poly is its gates and gate straps, drawn with
the row.

### What gf180mcuD asks of a 6 V device

The figures below are the design manual's, as the DRC package's ledger cites
them (`third_party/drc/gf180mcuD/rules.txtpb`, each entry's `figure`, 3.3 V
first). Only the rules whose figure differs are listed; NP, PP, SB, CO and the
metals and vias have one column.

| Rule | What it measures | 3.3 V | 6 V | Descriptor figure today |
| -- | -- | -- | -- | -- |
| DF.1a, DF.2a | COMP width, channel width | 0.22 | 0.30 | `diff`, `tap` width; the class's `min_finger_width_nm` is 300 already |
| DF.3a | COMP space | 0.28 | 0.36 | `diff`, `tap` space; `tap`–`diff` |
| DF.4c, DF.16 | N-well around PCOMP; N-well to NCOMP outside | 0.43 | 0.60 | `nwell`–`diff` |
| DF.4d, DF.17 | N-well around its tap; N-well to a substrate tap | 0.12 | 0.16 | `nwell`–`tap` |
| DF.6 | COMP beyond the gate | 0.24 | 0.40 | none; the rows' end region is 0.44 |
| DF.13, DF.14, LU.3, LU.4 | Tap distance | 20 | 15 | `tap_distance`, by class already |
| NW.2a, NW.2b | N-well space, one potential and two | 0.60, 1.4 | 0.74, 1.7 | `nwell` space (1.4) |
| PL.1 | Poly width off the gate | 0.18 | 0.20 | `poly` width |
| PL.2 | Gate length | 0.28 | 0.70 NMOS, 0.55 PMOS | the class's `min_length_nm`, already |
| PL.5a, PL.5b | Field poly to COMP | 0.10 | 0.30 | `poly`–`diff`, `poly`–`tap` |
| PL.3b (guideline) | Gate space on COMP | 0.26 | 0.40 | none; the rows' shared region is 0.52 |

Dualgate's own rules (`15_Dualgate40_1.csv`, `15_Dualgate40_2.csv`):

| Rule | Wording | Figure |
| -- | -- | -- |
| DV.2 | Dualgate space; merge if less | 0.44 |
| DV.3 | Dualgate to unrelated COMP | 0.24 |
| DV.5 | Dualgate width | 0.7 |
| DV.6 | Dualgate encloses COMP, except a substrate tap | 0.24 |
| DV.7 | COMP, except a substrate tap, cannot be partly overlapped by Dualgate |  |
| DV.8 | Dualgate encloses Poly2 | 0.4 |
| DV.9 | 3.3 V and 5 V/6 V PMOS cannot sit in the same N-well |  |
| PL.9 | No Poly2 interconnect between the areas inside and outside Dualgate; metal only |  |

Three readings of the pinned foundry deck matter to the design. They come from
reading its rule files during this proposal's survey, not from a run, and step 2
confirms each with a fixture before anything rests on it:

- **A shape's column is its overlap with Dualgate.** COMP, Poly2 and N-well that
  overlap Dualgate take the 6 V figure; shapes that neither touch Dualgate nor
  V5_XTOR take the 3.3 V one.
- **Between a shape of each column, no rule of either column measures.** DF.3a's
  two checks each measure within one column. What keeps a 3.3 V COMP from a 6 V
  one is DV.6 and DV.3 together, 0.48.
- **A 6 V gate is `nfet_06v0` or `pfet_06v0`** where no V5_XTOR covers it, to
  the deck's LVS, as `ledare/signoff/lvs/gf180mcuD_foundry_lvs.txtpb`'s
  `dualgate` variant already holds.

The rows' pitches need no change: CO.7 and CO.4, which set the shared and end
regions, have one column, so `source_drain` and the netlists' junction areas
hold for both classes, and the end region and the gates' space already exceed
DF.6's and PL.3b's 6 V figures.

### What is already by class downstream

- **DRC.** A block's DRC runs the foundry's KLayout deck, the package's own deck
  and its guidelines deck. The foundry deck holds every 6 V figure above and
  DV.1 to DV.9 but DV.4, a definition. The own deck has two of them in part.
  Magic's DRC is not configured.
- **Extraction and LVS.** Magic's technology file decides a device's cell from
  its layers, and Ledare has no map of its own: the flattening passes every
  layer but the fill's marks. The extraction's readers accept every class's
  cells, LVS compares cells, and the match of extracted devices to the
  schematic's is by cell and nets. That Magic reads Dualgate as `nfet_06v0` was
  read from the PDK's technology files in another checkout's Bazel cache, and no
  test of Ledare's inspects it: the foundry LVS test's `dualgate` variant checks
  the deck's cells and that Ledare's LVS mismatches.
- **Checks.** Tap distance, device sizes, voltages, hot carriers, matching's
  least sizes and the stress estimates are by class, and both descriptors give
  `thick_oxide` their figures. Electromigration, matched cuts and the MOS
  capacitors' area are by layer. gf180mcuD's high-voltage wells are unchecked by
  decision, as it marks its 6 V wells with Dualgate.
- **Simulation.** The netlister writes a class's cell, and the models' corners
  load the 6 V cards. No block and no test runs ngspice on a thick-oxide device
  today.
- **Fill.** The descriptor's fill already names Dualgate as a boundary of dummy
  COMP and dummy poly; the mirrored fill reads a boundary only where the layer
  is drawn.

### The rule ledger

`pdks/gf180mcuD/gf180mcuD_rules.txtpb` answers each rule of the PDK that no deck
holds in full. `//pdks/gf180mcuD:rules_test` (`ledare/pdk/rules_index.py`)
refuses an `absent` answer that names a layer which the descriptor's layout
draws. 116 answers name Dualgate; 33 of them rest on Dualgate alone, and the
rest also name a layer that stays absent (ESD_MK, LDMOS, DNWELL).

`drawable_classes` counts every device class of the descriptor as drawable,
`thick_oxide` and its cells among them, though rows refuse it.

### The supply is the core class's

A condition's supply is a scale of the `core` class's nominal supply, capped by
that class's voltage figures (`SUPPLY_CLASS` in `ledare/spec/conditions.py` and
`ledare/spec/runner/conditions.rs`). A block that mixes classes runs its
thick-oxide devices at the core supply, which is what the sampler wants. No test
can put 5 V on them: a scale of 1.52 is lowered to the cap, 1.1.

## The design

### A layout entry per MOSFET class

`LayoutRules` gains a repeated entry, by device class. A sketch, whose names
settle in implementation:

```proto
// How rows draw the MOSFETs of a device class: the marker layers that
// stand over them, and the figures of LayoutRules that differ under
// those markers. Rows draw the classes that have an entry.
message MosClassLayout {
  string device_class = 1;
  repeated ClassMarker markers = 2;
  // A layer's width and space under the markers, where they differ.
  repeated ClassLayer layers = 3;
  // The pairs' figures under the markers, where they differ; a field
  // that is unset keeps LayoutRules.rules' figure.
  repeated Rule rules = 4;
  // Whether the class's PMOS may share no n-well with another class's
  // (GF180MCU's DV.9).
  bool own_wells = 5;
}

// A layer of LayoutRules.layers drawn over a class's rows. Its least
// width and space are its Layer's, and its space to diffusion outside
// it a Rule's, as any layer's.
message ClassMarker {
  string layer = 1;
  // How far it reaches past the diffusion and the well taps under it,
  // and past their poly.
  int64 diffusion_enclosure_nm = 2;
  int64 poly_enclosure_nm = 3;
  // The foundry rules that ask these.
  repeated string rules = 4;
}

message ClassLayer {
  string name = 1;
  // 0 keeps the layer's own.
  int64 min_width_nm = 2;
  int64 min_space_nm = 3;
}
```

Both descriptors get `mos_classes { device_class: "core" }`, with nothing else.
gf180mcuD gets a `dualgate` layer (55/0, DV.5's width and DV.2's space), its
space to `diff` and `tap` outside it (DV.3), and:

```textproto
mos_classes {
  device_class: "thick_oxide"
  markers {
    layer: "dualgate"
    diffusion_enclosure_nm: 240  # DV.6
    poly_enclosure_nm: 400       # DV.8
    rules: [ "DV.6", "DV.7", "DV.8", "PL.9" ]
  }
  layers { name: "diff" min_width_nm: 300 min_space_nm: 360 }   # DF.1a, DF.3a
  layers { name: "tap" min_width_nm: 300 min_space_nm: 360 }
  layers { name: "poly" min_width_nm: 200 }                     # PL.1
  layers { name: "nwell" min_space_nm: 1700 }                   # NW.2b
  rules { layer: "poly" other: "diff" space_nm: 300 }           # PL.5a
  rules { layer: "poly" other: "tap" space_nm: 300 }
  rules { layer: "tap" other: "diff" space_nm: 360 }            # DF.3a
  rules { layer: "nwell" other: "diff" enclosure_nm: 600 space_nm: 600 }  # DF.4c, DF.16
  rules { layer: "nwell" other: "tap" enclosure_nm: 160 space_nm: 160 }   # DF.4d, DF.17
  own_wells: true                                               # DV.9
}
```

The descriptor's test holds each of these to the DRC package's ledger, figure by
figure, as `rows/seams_tests.rs` holds the seam spaces: an entry's layer and
pair must exist in `LayoutRules`, a figure must be no less than the one it
replaces, and each must be the ledger's 6 V figure of the rule that the base
figure cites.

`MosRules` and `source_drain` stay the PDK's. gf180mcuD's have one column. A PDK
whose class changes them adds the field then.

### A class's rules are a view

`Tech` gives the rules as a class reads them: `tech.of_class("thick_oxide")` is
a `Tech` of the same PDK whose layers and pair rules have the class's figures in
place of the base ones, and which knows its markers. `core`'s view is the `Tech`
itself.

- **Drawing a row** (`devices/mos.rs`, the rows' taps and rings) takes its
  class's view. Nothing inside it changes, and it cannot read the wrong column
  by forgetting an argument.
- **Relating two classes** takes both views and the larger figure: the gap
  between rows of different classes, and `finish`'s passes over flat shapes.
- **Everything else** (the metals, the cuts, the routing) reads figures that no
  class changes. The view returns them unchanged, so it does not matter which
  view such code holds.

A test lists, per PDK, the figures that some class changes and the modules that
read them, so that a new reader of `poly`–`diff` in a module that holds only the
base `Tech` fails a test rather than draws at the 3.3 V figure under Dualgate.

Because `core`'s view is the base rules, every existing layout draws as before
and no golden moves.

### A row is of one class, and a band stands over a run

A transistor row's devices are of one class; its dummies copy it, as now. A row
of two classes is refused. `mos::Row` gains its class.

Where the wells and implants are drawn (`stacking::edged`), each run of rows of
a class with markers gets one rectangle of each marker, its edges set by the
rows as a well's are. The band covers what the run draws on the layers that the
class changes: its diffusion and taps grown by the marker's diffusion enclosure,
its poly grown by the poly enclosure, and its wells as drawn, whichever reaches
furthest. So nothing of the run straddles the band (DV.7, PL.9), and the band is
never narrower than its least width.

**First, a frame is of one class.** In the first drawing step, every transistor
row of a frame is of the same class, and the band covers the frame: its
transistor rows, its tap rows, its rails' taps and its guard ring. Everything in
the frame is drawn with the class's view, the substrate taps included (DV.6 and
DV.7 except them, so they may be inside). The frame's wells are its own already,
which is DV.9. A frame of a class with markers holds transistor and tap rows
only: rows of resistors, capacitors, diodes or cells are refused there, as
gf180mcuD's resistor classes are its 3.3 V area's and a child draws its own
bands.

A block that mixes classes puts each in its own frame, side by side. The
sampler's switch and bootstrap devices would be one frame and its clock logic
another.

**Later, runs of classes within a frame.** A change of class ends a run of rows
in a well where either class has `own_wells`, and the two wells keep the larger
view's well space. Which band a tap row between two classes belongs to, and how
a marker-only class (a low-threshold row among core rows, sharing their well)
reads, are settled in that step's design, with the lowering's gaps between such
rows.

### Between frames, and between cells

Frames and placed cells keep apart by the seam table, which already reads the
layers that either side draws:

- the band's own space is its layer's (DV.2), so two bands stand 0.44 µm apart;
  merging two nearer bands is left for later;
- the band's space to diffusion and taps outside it is a pair rule (DV.3), which
  with the band's enclosure keeps a 3.3 V diffusion 0.48 µm from a 6 V one;
- a seam space `nwell`–`nwell` of 1.7 µm `when: "dualgate"` holds NW.2b's 6 V
  figure between a thick-oxide well and any other.

The seam table's test against the ledger extends to the 6 V figures where
`dualgate` is present; today it sets them aside.

### `finish`

`finish` sees flat shapes. A pass that reads a figure which some class changes
takes the view of the class whose marker overlaps the shape, as the decks do,
and the base view elsewhere. The inventory test above names those passes; from
the survey they are few (the fill of notches beside poly reads `poly`'s space to
a layer; the end caps' extension has one column).

`finish` gains one check of its own: a shape on a layer that a class changes
straddles no marker, and an n-well under a marker of a class with `own_wells`
holds no gate outside it. Both are the decks' (DV.7, PL.9, DV.9); `finish` says
them in milliseconds and in the layout's words.

### Refusals

- A device of a class with no layout entry: "M1 is a thick_oxide device, which
  sky130A's layout rules give no layout; its rows draw core".
- A row of two classes, and in the first step a frame of two: the message names
  the devices, their classes, and that each class takes a frame of its own.
- A passive row or a row of cells in a frame of a class with markers.

`checking.rs` gives the same findings with their advice, as it does today.

### Sign-off

- **The ledger.** Adding `dualgate` to the layout makes `rules_test` refuse the
  116 `absent` answers that name it. The 83 that also rest on another absent
  layer drop Dualgate and stay absent. The 33 that rest on Dualgate alone are
  answered again: by `drc` where the foundry deck holds them, by `Layout.finish`
  for the straddling check, `unchecked` or `chip` with why where that is the
  truth (DV.4, the high-voltage ESD notes), and `not_yet` with a step of
  `ledare/pdk/rules_steps.txtpb` for what waits on a later step here.
- **Drawable classes.** `drawable_classes` reads the MOSFET classes from the
  layout entries, so the ledger and the rows agree on what is drawable.
  sky130A's `thick_oxide` stops counting as drawable until it has an entry; any
  answer that leaned on it is corrected.
- **Foundry LVS.** `gf180mcuD_foundry_lvs.txtpb` gains an inverter of
  `thick_oxide` devices drawn by the rows: both LVS match it, and the deck
  extracts `nfet_06v0` and `pfet_06v0` with their nets and sizes. Its existing
  `dualgate` variant stays.
- **Extraction.** A test reads what Magic extracts from that inverter, which
  settles the reading of its technology file.
- **The other checks** need no change. The tap rows of a thick-oxide frame stand
  at that class's 15 µm, which `Tech::tap_distance` gives by class today.

### Docs

Public, in step 0, before any code: the device-class lines of
[writing_a_block.md](../writing_a_block.md),
[schematic_format.md](../schematic_format.md) and
[schematic_scripts.md](../schematic_scripts.md) point to the limit, and
[layout_coverage.md](../layout_coverage.md) gets a row for device classes
(thin-oxide only, per PDK) beside deep n-well's. Each later step updates that
row and [layout.md](../layout.md)'s line.

## Steps

Each step is one pull request or a short series, and leaves every existing
layout drawing as it did.

0. **Docs.** State the limit where a class is chosen, and the coverage row. No
   behaviour changes.
1. **The entry and the view.** `MosClassLayout` in `LayoutRules`; `core` entries
   in both descriptors; the rows' refusal by entry, with the PDK in its message;
   `Tech::of_class`; the descriptor's test of an entry; the inventory test of
   class-changed figures and their readers; `drawable_classes` by entry. No
   layout changes: every golden holds.
2. **gf180mcuD's data, and the deck's readings.** The `dualgate` layer, its
   rules and seam spaces, and the `thick_oxide` entry, with the ledger answered
   (`not_yet` for what step 3 draws). Hand-drawn GDS fixtures in the DRC
   package's tests confirm the three readings of the deck under
   [What gf180mcuD asks](#what-gf180mcud-asks-of-a-6-v-device). Rows still
   refuse the class, by a flag that step 3 removes.
3. **A frame of one class.** The band, the class's view in the rows' drawing and
   stacking, the frames' seams, `finish`'s passes and its straddling check. A
   fixture package draws frames of thick-oxide rows alone and beside a core
   frame through DRC, LVS and extraction on gf180mcuD, with the foundry LVS
   inverter.
4. **A specimen through its spec.** A small circuit with both classes (a
   thick-oxide transmission gate with core drivers, say) as a framework test
   with a bench and a spec: its spec before and after layout, its whole sign-off
   table. This is the first ngspice run of a thick-oxide device in the tree, and
   the first layout whose voltage, tap distance, device sizes and stress lines
   read `thick_oxide`.
5. **Runs of classes within a frame.** Its own design note first, as above.

## Acceptance

- Every layout golden in the tree is unchanged after each step.
- On sky130A, a `thick_oxide` row is refused with a message that names sky130A
  and the classes that it draws.
- On gf180mcuD, step 3's fixtures pass the foundry deck, the own deck and the
  guidelines deck with no finding accepted, and both LVS; Magic and the foundry
  LVS deck extract `nfet_06v0` and `pfet_06v0` with the schematic's sizes.
- A fixture that moves a band so that diffusion or poly straddles it, or that
  puts a core PMOS in a thick-oxide well, is refused by `finish` and by the
  foundry deck (DV.7, PL.9, DV.9), which shows that `finish`'s check agrees with
  the deck's.
- A core frame beside a thick-oxide frame keeps the 6 V well space and the
  band's space to the core diffusion, as placed by the lowering with no gap
  stated.
- Step 4's specimen passes its spec before and after layout, and its sign-off
  table has no line that rests on a `core` figure for a `thick_oxide` device.
- `rules_test` passes with no `absent` answer naming Dualgate alone.
- The inventory test fails when a module that holds only the base `Tech` reads a
  class-changed figure.

## What it changes of the decisions

- [rows.md](../internal/decisions/rows.md): "Rows only draw core devices"
  becomes "Rows draw the MOSFET classes that the descriptor's layout rules give
  an entry", with the band, the one-class row and frame, and the alternatives
  under [Not chosen](#not-chosen).
- [pdks_and_tools.md](../internal/decisions/pdks_and_tools.md): the layout
  rules' columns by class, the entry's test against the ledger, the ledger's
  drawable classes, and the Deferred entry on low-threshold devices, which then
  waits on descriptor data alone.
- `docs/internal/decisions/routing.md`: the seam table's list, which sets aside
  "Dualgate's MV figures", takes them in.
- `docs/internal/decisions/signoff.md`: `finish`'s straddling check and the
  foundry LVS fixture.

## Risks

- **The deck's readings between columns.** The 0.48 µm between a 3.3 V and a 6 V
  diffusion, and which well space holds between a well of each, come from
  reading the deck's code. Step 2 measures them before step 3 rests on them. If
  the deck asks more, the seam spaces grow; the design does not change.
- **Magic's extraction of Dualgate.** Unverified in this tree's pin. If Magic
  extracts `nfet_03v3` under Dualgate, extraction and LVS need the PDK's
  technology file patched, as `third_party/pdk` already patches it for other
  reasons. Step 3's first fixture finds out.
- **A silent 3.3 V figure.** A module that reads a changed figure from the base
  rules draws something that only DRC catches. The inventory test is the guard;
  it is only as good as its list of figures, which the entry's own data gives.
- **The lowering's requests.** A row's class is a new field of what the lowering
  reads. Its default must leave every stored request and proof as it reads.
- **The ledger's volume.** 116 answers change in one file. Most are mechanical,
  and the test names each that is wrong.
- **No thick-oxide simulation exists yet.** Model bins, corners or the stress
  estimate may surprise in step 4. They are independent of the drawing and can
  be found earlier with a schematic-only spec.
- **[pdk_packages.md](pdk_packages.md) is in flight.** The entry is part of
  `LayoutRules` and goes wherever that proposal puts it; its step that moves the
  descriptor's formats should land before or after a step here, not across one.

## The user's decisions

Decided on 2026-12-06, each as the proposal recommended:

1. **Frames of one class first.** Runs of classes within a frame wait for step
   5\. Frames reuse what they already guarantee (their own wells, the seam table)
   and serve the request, and the harder boundary rules get a step with its own
   design. Until then a single-frame diagram cannot mix classes.
2. **SKY130's low-threshold classes follow gf180mcuD's thick oxide.** They are a
   marker with no changed figures, need runs within a frame (step 5), and give
   the preamplifier its SKY130 parameters. sky130A's thick oxide is of little
   use until a test can raise the supply ([Left for later](#left-for-later)).
3. **Step 4's specimen is a framework test.** A sampler is the downstream
   project's to qualify, and a block in `blocks/` would need requirements that
   nothing here sets.
4. **Substrate taps in a thick-oxide frame stand inside the band**, drawn at the
   6 V figures. The rules permit either; inside keeps one view per frame and
   needs no room between the band and the taps.

## Not chosen

- **The class as an argument of every rule lookup.** About 150 call sites would
  each need a class that most of them do not have, and a site that passes the
  wrong one, or a default, reads a legal but wrong figure.
- **The column from geometry everywhere, as the decks read it.** The rows choose
  their pitches before any marker is drawn. Geometry decides the column only in
  `finish`, where the shapes exist.
- **A whole second `LayoutRules` per class.** It repeats the metals, cuts and
  every single-column rule, which then drift.
- **The 6 V figures for every device on gf180mcuD.** One column again, at the
  cost of area in every core block and of every golden.
- **A statement in the layout that names a frame's class, or draws the marker.**
  The class is the schematic's. A second statement can only disagree with it,
  and a hand-drawn marker is found wrong by DRC.
- **Only the docs.** It answers the report's second half and leaves the
  descriptor naming classes that no layout can use.

## Left for later

- **sky130A's `thick_oxide`.** An `hvi` layer and the high-voltage figures
  (diffusion, the well's enclosures, the wells' 2.0 µm), with two things this
  proposal does not settle: whether Ledare draws `hvntm` or leaves it to the
  foundry's generation, and the fill's 430 nm guard band inside a well with
  thick-oxide diffusion. The high-voltage wells' check then passes a well under
  `hvi`, as its decision foresaw.
- **Low-threshold and high-threshold classes on sky130A** (`lvtn`, `hvtp`): new
  device classes in the descriptor, a marker each, and
  [decision 2](#the-users-decisions).
- **A supply of another class.** A block of 5 V devices at 5 V needs a
  condition's supply and its cap taken from a class that the use names. It
  touches the conditions, the lifetime checks and the views, and is a proposal
  of its own.
- **Deep n-well and isolated NMOS**, which is what removes a bootstrapped
  switch's V_GB finding.
- **Bipolar transistors.** A new device kind: neither descriptor has a class,
  and the layout is a cell of fixed geometry rather than a row.
- **GF180MCU's 5 V devices** (V5_XTOR, 0.6 and 0.5 µm gates) and native devices.
- **Passive rows and rows of cells in a frame with a marker**, and **merging two
  bands** nearer than the marker's space.
