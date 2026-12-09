<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: rows draw MOSFET classes beyond core, gf180mcuD's thick oxide first

Status: done on 2026-12-09. Steps 0 to 6 are built and merged on main, and the
durable decisions are recorded in `docs/internal/decisions/` (rows.md,
pdks_and_tools.md, routing.md, layout_library.md and signoff.md;
third_party/drc/docs/decisions.md needed no change). The sections below keep the
proposal's text as written before and during the work, its citations of the code
as they stood then.

- **Proposal** (#236, `01125b95f`).
- **Step 0, the public docs** (#362, `b00bd29b0`): the layout guides state that
  rows draw `core` alone.
- **Step 2, the deck's readings** (#364, `85aa8a53a`): hand-drawn fixtures in
  the DRC package run gf180mcuD's foundry deck at each rule's figure and a grid
  step short. Two readings were the deck's own. Poly2 outside Dualgate that only
  touches its edge, with no overlap, gives no finding; 5 nm of overlap gives
  DV.8 and PL.9. Dualgate flush with an n-well's edge, at 0 nm, already selects
  the wells' MV figures (NW.2a_MV, NW.2b_MV), as `conn_space_nets` grows the
  space markers by 1 nm.
- **Step 1, the format** (#366, `e4d86ad82`): `mos_markers` and `mos_classes`,
  the views, the refusal by entry, and the ledger's and the inventory's tests.
- **Step 3, the bands and the placement by class** (#368, `675a4c624`): the
  bands, `facing`'s and the seam table's figures by marker,
  `Rows.marker_bounds`, G13 under a band and `finish`'s `mos_markers` check.
  Every bound held as placed with room, at least 605 nm in plain and
  guard-ringed frames and 2,320 nm in a ring around a ring (a `Setter::Second`
  annulus), so no raise was added to the stacking.
- **Step 4, gf180mcuD's thick oxide** (#376, `2c5e1dd13`): Dualgate, its marker
  and `thick_oxide`'s entry, the ledger's 116 answers that rested on Dualgate,
  16 thick-oxide block fixtures through three DRC decks, Magic/Netgen LVS,
  extraction and fill (300 nm flared fingers among them, `flared_source_drain`
  set for `thick_oxide`), and device-recognition fixtures through both KLayout
  foundry LVS and Magic/Netgen LVS (thick-oxide inverters, 300 nm flared
  inverters and banded controls). The risk of
  [Magic's extraction of Dualgate](#risks) did not occur: Magic extracts
  `nfet_06v0` and `pfet_06v0` under Dualgate with no patch of its technology
  file. The fixtures found the sign-off's redrawing of rows at the base rules,
  now at each class's view (`signoff/cells/sources.rs`). A thick-oxide frame
  stands 1.7 um from a core frame, NW.2b's 6 V figure, against 1.4 um between
  two core frames, 0.3 um more. No existing block's DRC or simulation reran.
- **Step 5, a specimen through its spec** (#380, `5cb16d20f`): `pass_gate`, a
  thick-oxide transmission gate beside the core inverter that drives it, passes
  its spec before and after layout and its sign-off. The risk that
  [no thick-oxide simulation is known to exist](#risks) did not occur: in the
  repository's first ngspice run of `thick_oxide` devices nothing fell back to
  `core`, and the voltages, hot carriers, tap distance, device sizes' bins and
  stress estimate each hold the class's own figure, the narrow poly one figure
  for both.
- **Step 6, runs of classes within a frame** (#385, `89506067c`): nine mixed
  gf180mcuD frames pass the three DRC decks, Magic/Netgen LVS and extraction,
  and four broken ones are refused (three by `finish` and the foundry DRC deck,
  and Dualgate grown over a core gate by Magic/Netgen LVS). The specimen in one
  frame is 5.52 by 17.38 um, 95.8 um², against the two frames' 6.50 by 10.90 um,
  70.9 um², its `vss` taps 0.34 um further from the thick NMOS's poly than the
  rows' rules ask. No existing block's simulation, DRC, fill, extraction or LVS
  reran.

Proposed on 2026-12-06. It comes from a downstream project's feature request (an
ADC whose sampler's bootstrapped switch wanted gf180mcuD's 6 V devices and found
that no layout can draw them) and from the user's aim that Ledare support more
device types, of which this is the first. The user decided its four open points
on 2026-12-06, and two more after reading the reviewed design
([The user's decisions](#the-users-decisions)): the format is to be the one that
serves in the long run, not the one that spares today's descriptors a change,
and classes of more than one marker are designed now.

Read again on 2026-12-08 against main `c17ef0acf`, where other proposals had
landed steps since this one was written. Two changed the design and two its
citations: the rows now draw a series node without a contact, at a length that
has a 6 V figure ([uncontacted_stacks.md](uncontacted_stacks.md)), so a marker
gives that length too; frames side by side now hold rows of cells
([frame_fill.md](../frame_fill.md)), whose shapes `facing` holds by the seam
table, so a row under a band counts the band among the layers that it draws; and
the PDK packages and the block under test in Rust are closed.

Revised the same day after independent reviews, whose findings shaped the
design:

- frames side by side are not placed by the seam table, and the lowering's guard
  reads the rules too;
- the foundry deck selects a rule's column differently from rule to rule, and
  always by the marker over a shape, never by a class;
- a band must hold through the lowering's solve, the placement after it (which
  carries nothing of the first) and `finish`'s growth;
- an entry must not admit a class before its drawing exists;
- a marker's space to what stands outside it is not a pair rule;
- a gate's end cap is a continuation of its gate, not field poly beside its own
  diffusion.

Steps 1 to 5 had landed by 2026-12-09. Step 6's design note, written then,
closes the proposal:
[Step 6 design](#step-6-design-runs-of-classes-within-a-frame).

## Summary

A schematic may place a MOSFET of any device class that the PDK's descriptor
names. A layout draws only `core` ones: the rows refuse every other class, in
code, by name. So a block with a `thick_oxide` device simulates, is rated by the
voltage check against that class's figures, and can never have a layout.

This proposal makes the classes that rows draw a matter of the descriptor's
data:

- **Markers, and the classes that take them.** The descriptor's layout rules
  describe each marker layer once: how far it reaches past what stands under it,
  what it keeps away outside it, and which rule figures differ under it. Each
  MOSFET class that rows may draw has an entry that names the markers over its
  devices: none for `core`, Dualgate for gf180mcuD's `thick_oxide`. A class
  without an entry is refused, with a message that names the PDK. No class's
  name is in the rows' code.
- **The rules under a set of markers are a view of the layout rules.** The code
  that draws a row is handed the rules as its class's markers give them, so most
  of the roughly 150 rule lookups in the layout code stay as they are. Frames
  side by side take the larger figure of their two classes' views; cells at a
  seam and `finish`'s passes go by the markers present or over a shape, as the
  decks do.
- **A band of each marker over a run of rows**, assembled with the frame's
  wells, implants and rings, held around its contents by the lowering's solve,
  and checked on the finished shapes.
- **gf180mcuD's `thick_oxide` first:** the Dualgate layer and the design
  manual's 5 V/6 V figures. The first drawing step takes frames whose transistor
  rows are all of one class; a block mixes classes with frames side by side.
  Runs of different classes inside one frame come in a later step.

The format is made for the classes that follow, which both PDKs tell by a set of
markers, some shared: GF180MCU's 5 V devices are Dualgate with V5_XTOR, and
SKY130's low-threshold devices are `lvtn` and its 5 V ones `hvi`
([below](#which-markers-the-pdks-classes-take)). Those fit the format, and what
their drawing asks beyond it (how `hvi` meets an n-well's edge, how a marked row
shares a well with unmarked ones) is confirmed in their own steps. The native
devices of both PDKs fit the format but ask more of the drawing, which is stated
and not designed here. All of these are [left for later](#left-for-later), as
are deep n-well, bipolar transistors and a supply of a class other than `core`.

## Why

**The request.** The sampler's gate node reaches the input plus the supply, 7.26
V at a 3.63 V supply. Its project planned 6 V devices "only where a node leaves
the rails", found the refusal by reading the rows' sources, and drew every
device `core`, listing the voltage shortfalls. The limit is stated in one line
of [layout.md](../../layout.md), and nowhere that a designer chooses a class.

**Ledare's own blocks want other classes too.** The preamplifier has no SKY130
parameters, because the core PMOS's threshold keeps its loads' outputs below the
StrongARM's input range, and its [README](../../../blocks/preamp/README.md)
names the low-threshold PMOS that rows don't draw. The folded cascode's
[README](../../../blocks/folded_cascode/README.md) names a supply above 1.8 V,
SKY130's thick-oxide devices, among what would make room for its output range.
[pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md#deferred) defers
low-threshold devices for the same reason.

**A descriptor that names a class reads as support.** gf180mcuD's descriptor
gives `thick_oxide` its cells, least sizes, voltage figures, tap distances,
model bins and stress estimates. Every check downstream of the drawing is
already by class or by cell ([Where the code stands](#where-the-code-stands)).
The drawing is the one part missing.

**What it does not buy the sampler.** gf180mcuD's `thick_oxide` figures are 6.0
V for V_GS, V_GD and V_GB. A gate at 7.26 V over a body at ground is still past
them, at 1.21 times the figure where a `core` device is at 2.0 times its 3.63 V,
and the turn-on V_GD of a full-range step likewise. That block still needs a
`transient_figure`, a listed shortfall or a smaller input range. At its full
range, only a body that follows the source (deep n-well) removes the V_GB
finding. This proposal is justified by the classes, not by that block's
sign-off.

## Scope

In scope:

- the descriptor's format for markers and for a MOSFET class's layout, and both
  descriptors' entries for `core`;
- the rows' refusal by that data;
- gf180mcuD's `thick_oxide`: the `dualgate` layer, the figures under it, the
  band, frames of one class, frames of different classes side by side, and a
  cell with a band at a seam of its parent's;
- the rule ledger's answers for the rules that Dualgate makes applicable;
- the public docs that present the classes.

Not in scope, and listed under [Left for later](#left-for-later):

- sky130A's `thick_oxide` (`hvi`) and low-threshold classes (`lvtn`, `hvtp`);
- a condition's supply taken from a class other than `core`;
- deep n-well and isolated NMOS, bipolar transistors, GF180MCU's 5 V devices
  (`nfet_05v0`, the V5_XTOR marker) and native devices;
- resistors, capacitors, diodes and child cells inside a thick-oxide frame.

So a thick-oxide frame draws no LVPWELL and no DNWELL, and its gates are
straight. The 6 V figures of the rules for those (LPW.1, LPW.2a, DF.4a, DF.4b,
DF.4e, DF.5, DF.7, DF.8, DF.19 and PL.7's bent gate) are outside this proposal.

No block in `blocks/` changes.

## Where the code stands

### The refusal

`ledare/layout/rows/planning.rs` (`m.device_class != "core"`) and
`ledare/layout/rows/checking.rs` refuse a row's device of any other class: "M1
is a thick_oxide device; rows only draw core devices" (`planning_tests.rs`,
`names_must_be_core_mosfets`). The decision is one paragraph of
[rows.md](../../internal/decisions/rows.md): "Thick-oxide devices need markers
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
reads a layer's or a pair's figure at roughly 150 places in over thirty files,
and none of those lookups takes a device's class. The one rule that is read by
class is the tap distance: the rows' tap planner passes its row's class
(`rows/taps.rs`, `Tech::tap_distance`).

Resistors, capacitors and diodes each have a layout entry by cell
(`ResistorLayout`, `CapacitorLayout`, `DiodeLayout`) with a list of `markers`.
MOSFETs are the one device kind without one.

`Pdk.source_drain` is the PDK's, not a class's. A schematic's netlist takes each
MOSFET's junction areas from its two contacted lengths, a region between two
gates and one at a row's end. Its `uncontacted_nm` is the length of a region
between two gates that the rows draw without a contact, a series node that
nothing else joins (`devices/mos.rs`, `rows/uncontacted.rs`); no netlist reads
it.

### How rows draw wells and implants

`rows/stacking.rs` draws no well or implant with a row. Once the rows are
placed, `edged` draws one implant over each run of adjacent rows of one implant
and one n-well over each run of rows in a well, each from edge to edge of the
frame's rows, and records for each shape the rows that set its bottom and top
edges, so that the lowering can move rows and place the shapes again. The space
between two wells of a frame is enforced earlier, when the rows are stacked
(`stacked`): a new well keeps the wells' space from the last one below, "as if
they were on different nets". The gaps between rows come from each row's reach
(`implant_reach`, `well_reach`, `active_gap`), all of which take the rows and
read `Tech`. Native placement (`rows/native.rs`) assembles a guard ring's shapes
separately and records the rows that set their edges alike.

A group of fingers (`devices/mos.rs`, `Group`) carries its `device_class`, and a
dummy copies its neighbour's. A drawn row (`mos::Row`) keeps only its `kind`
(`nmos`, `pmos`, `ptap`, `ntap`).

The routing draws no poly. A row's poly is its gates and gate straps, drawn with
the row. After the rows are placed, `finish` may lengthen a gate's free end cap
from PL.4's 0.22 µm to the relaxed 0.245 µm (`finish/relaxed_caps.rs`, G13).

### How frames and cells are kept apart

Two mechanisms, which read the rules differently:

- **Frames side by side** in one module, each with its own axis, wells and taps
  ([layout.md](../../layout.md#frames-side-by-side)), are kept apart by
  `rows/facing.rs`. Native placement's `clearance`, its `checked_apart` when a
  frame is placed again after a solve, and the lowering's `frames_apart`
  (`routing/lowering/passes/row_places.rs`) all go through it. Between two
  shapes of the frames' own rows it takes the least space between two layers
  from `spacing::layer_space`, a layer's own space or the pair rule either way,
  read from the one `Tech`, and each shape's own obstacle space. It does not
  read the seam table for them, and between two layers it reads the least
  figure, not the relaxed one. A frame may also hold rows of cells. Where either
  shape is a cell's, `facing` adds what cells side by side keep
  (`rows/cell_rules.rs`): the seam table between their layers, the layers
  present being those that the two shapes' rows draw. The lowering has a guard
  of its own before it, `within_reach` in the same file, which reads
  `layer_space` and, for a frame with rows of cells, the same seam table, from
  the same `Tech`. The frame that the lowering reads (`rows/placed.proto`,
  `Frame`) holds its shapes, its rows of cells and their fill exclusions, and no
  class.
- **Cells at a seam** (a row of cells, a parent's child cells) are kept apart by
  the seam table (`rows/seams.rs`, `space`): the largest space that any rule
  asks between two layers, with the `seam_spaces` entries whose `when` names a
  layer that either side draws.

A pair rule of `LayoutRules.rules` holds between any two shapes of a cell,
wherever they stand; the seam spaces are the ones scoped to a seam
([pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md)).

### How an edge follows its row

Every shape that no row owns (an implant, a well, a guard ring's tap) has a
bottom and a top edge, each one row and a constant: the row that sets it
(`stacking::Setter`: a placed row, or a ring's bottom or top tap row) and where
the edge stands from that row. The lowering moves rows, and places each such
shape again from its two edges. A well around a ring around a ring is grown
outwards to the wells' least width, and has setters of its own
(`Setter::Second`). `stacking::edged` runs before native placement adds a ring's
tap shapes, whose edges it records afterwards (`rows/native.rs`). So an edge
that must bound several shapes cannot be read off one of them as first placed:
the shapes that it bounds may follow other rows.

The placement after a solve carries nothing of the first. The draw program sends
the declarations again with the solved gaps (`ledare/layout/draw/lowering.rs`;
`rows/placement.proto`, `Again`), and native placement runs afresh. So whatever
placement draws must be a function of the rows and their gaps alone, or the
solve and the placement after it read two different shapes.

### What gf180mcuD asks of a 6 V device

The figures below are the design manual's, as the DRC package's ledger cites
them (`third_party/drc/gf180mcuD/rules.txtpb`, each entry's `figure`, 3.3 V
first). Only the rules that an ordinary 6 V device in a frame of this proposal
meets, and whose figure differs, are listed; NP, PP, SB, CO and the metals and
vias have one column.

| Rule | What it measures | 3.3 V | 6 V | Descriptor figure today |
| -- | -- | -- | -- | -- |
| DF.1a, DF.2a | COMP width, channel width | 0.22 | 0.30 | `diff`, `tap` width; the class's `min_finger_width_nm` is 300 already |
| DF.3a | COMP space | 0.28 | 0.36 | `diff`, `tap` space; `tap`–`diff` and `diff`–`tap` |
| DF.4c, DF.16 | N-well around PCOMP; N-well to NCOMP outside | 0.43 | 0.60 | `nwell`–`diff` |
| DF.4d, DF.17 | N-well around its tap; N-well to a substrate tap | 0.12 | 0.16 | `nwell`–`tap` |
| DF.6 | COMP beyond the gate | 0.24 | 0.40 | none; the rows' end region is 0.44 |
| DF.13, DF.14 | Tap distance, to the diffusion's nearest point | 20 | 15 | `tap_distance`, by class already |
| LU.3, LU.4 | Tap distance, to every point of the diffusion's boundary | 15, 30 or 50 by the well's space | 15 | `tap_distance`, by class already |
| NW.2a, NW.2b | N-well space, one potential and two | 0.60, 1.4 | 0.74, 1.7 | `nwell` space (1.4) |
| PL.1 | Poly width off the gate | 0.18 | 0.20 | `poly` width |
| PL.2 | Gate length | 0.28 | 0.70 NMOS, 0.55 PMOS | the class's `min_length_nm`, already |
| PL.5a, PL.5b | Field poly to unrelated COMP or a guard ring; to related COMP | 0.10 | 0.30 | `poly`–`diff`, `poly`–`tap` |
| PL.3b (guideline) | Gate space on COMP | 0.26 | 0.40 | `source_drain.uncontacted_nm`, 0.26, for a region without a contact; a contacted one is 0.52 |

PL.4, the end cap, is 0.22 in both columns.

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

**Which decks hold them.** A block's DRC runs the foundry's KLayout deck, the
package's own deck and its guidelines deck; Magic's DRC is not configured. The
foundry deck holds the 6 V figures above and DV.1 to DV.9 but DV.4, a
definition, with two exceptions: PL.3b is the guidelines deck's alone, and of
LU.3 and LU.4 the foundry deck codes only DF.13 and DF.14, the own deck adding
to DF.6 and DF.13. The rows' tap planner holds LU.3 and LU.4 itself, by class.

**How the foundry deck selects a rule's column.** It is not one rule for every
shape. Read from the pinned deck's rule files (`comp.rb`, `poly2.rb`,
`nwell.rb`, `dualgate.rb`) during this proposal and its review, and not yet from
a run:

- **COMP's own rules** (DF.1a, DF.2a, DF.3a, DF.6) take COMP that overlaps
  Dualgate as 6 V and COMP that touches neither Dualgate nor V5_XTOR as 3.3 V.
  DF.3a's two checks each measure within one column, so no DF rule measures from
  a 3.3 V COMP to a 6 V one. DV.6 and DV.3 together keep them 0.48 apart.
- **The rules between a well and COMP** select otherwise. DF.4c takes the PCOMP
  in an n-well that overlaps Dualgate, so it selects by the well. DF.16 and
  DF.17 take, in each column, COMP of that column against an n-well of that
  column, so between a 6 V diffusion and a 3.3 V well, or the other way round,
  neither column measures.
- **PL.5a and PL.5b** select by the poly: poly that overlaps Dualgate keeps 0.30
  from any COMP, and poly that touches no Dualgate keeps 0.10 from any COMP, a 6
  V one too.
- **NW.2a and NW.2b** measure every n-well at both pairs of figures and then
  keep, of the 6 V violations, those that overlap Dualgate. So a gap between a
  thick-oxide well and any other can be reported at the 6 V figure, depending on
  where the band's edge lies.
- **DV.8 and PL.9** flag poly that touches a band without lying inside it, a
  neighbour's as well as the band's own. No rule gives a space from Dualgate to
  poly outside it.
- **DV.9** selects an n-well that covers a PMOS gate under Dualgate and a PMOS
  gate outside both Dualgate and V5_XTOR.
- **The deck's LVS** takes a gate under Dualgate with no V5_XTOR as `nfet_06v0`
  or `pfet_06v0`, for ordinary devices outside DNWELL, as
  `ledare/signoff/lvs/gf180mcuD_foundry_lvs.txtpb`'s `dualgate` variant already
  holds.

**The rows' regions.** CO.7 and CO.4, which set the regions between two gates
and at a row's end, have one column, so `source_drain`'s 0.52 and 0.44 µm and
the netlists' junction areas hold for both classes, and those regions already
exceed DF.6's and PL.3b's 6 V figures. Other dimensions of a row do change with
the class's figures: the gap between two diffusions that share no region
(DF.3a), the regions at a step between fingers of two widths (PL.5), and a
region between two gates that the rows draw without a contact. That one stands
at PL.3b's 3.3 V figure, 0.26 µm, and the guidelines deck asks 0.40 between
gates that Dualgate or V5_XTOR touches (`PL.3b_MV`,
`guideline_sections/pl3b.drc`).

### Which markers the PDKs' classes take

Neither PDK tells a class by one layer of its own. From gf180mcuD's truth table
of drawn layers as the ledger cites it (`08_Topological_Truth_Table15.csv`), and
from the sky130A package's own deck, which bins the ordinary gates by the layers
over them (`third_party/drc/sky130A/sections/fet_bins.drc`), with the native
ones from the PDK's KLayout LVS deck (`sky130.lvs`, its NMOS derivations):

| PDK | Devices | Markers over the gate |
| -- | -- | -- |
| gf180mcuD | 3.3 V (`core`) | none |
|  | 6 V (`thick_oxide`) | Dualgate |
|  | 5 V | Dualgate, V5_XTOR |
|  | 3.3 V native NMOS | NAT |
|  | 6 V native NMOS | Dualgate, NAT |
| sky130A | 1.8 V (`core`) | none |
|  | low-threshold | `lvtn` |
|  | high-threshold PMOS | `hvtp` |
|  | 5 V (`thick_oxide`) | `hvi` |
|  | native NMOS, 3.3 V and 5 V | `hvi`, `lvtn`; `areaid.le` over the 3.3 V one |

So a marker is shared between classes (Dualgate by three, `hvi` and `lvtn` by
two each), and a class may take two. The layout rules' figures follow the
markers, not the classes: the 6 V column above is selected by Dualgate, for the
5 V and the native devices under it as for the 6 V ones. What stays a class's
own is a gate's least length (PL.2 has a figure for 5 V gates and another for 6
V ones) and width, and its cell.

The native devices ask more than a set of markers says, in three ways that
matter to the design:

- **A marker that may not stand over a whole run.** NAT takes no n-well under it
  (NAT.10) and no two diffusions on different potentials under one shape
  (NAT.6). Of what lies under it, the deck refuses poly off the n-diffusion that
  joins two gates, a gate strap (NAT.9), n-diffusion that interacts with no
  drawn poly (NAT.11), and poly that interacts with no COMP or that overlaps a
  resistor's marker (NAT.12); and it keeps drawn poly outside NAT 0.3 µm from it
  (NAT.9 again). A run of native devices may need a NAT shape around each, where
  Dualgate over the same run is one band.
- **A rule from one marker to another of its run.** NAT.8 asks Dualgate over NAT
  for the 6 V native device. (Between markers of two runs, SKY130's lvtn.9 keeps
  `lvtn` 0.38 µm from `hvtp`.)
- **A rule that depends on the combination.** SKY130's `lvtn` must enclose a
  low-threshold gate by 0.18 µm (lvtn.4b), which the package's deck does not ask
  of a native gate, `lvtn` under `hvi`.

**SKY130's `hvntm` is not one of them.** It is the n-tip implant of 5 V NMOS,
and it looks like a second layer to draw. The rule says otherwise: "Hvntm can be
drawn inside HVI. Drawn layer will be OR-ed with the CL and rechecked"
(hvntm.X.1), where CL is the layer that the foundry computes from the others.
Magic ignores it when it reads a GDS (`sky130A-cifin.tech`, `ignore HVNTM`) and
derives it when it writes one, n-diffusion under `hvi` grown by 0.185 µm
(`sky130A-cifout.tech`). So extraction and LVS need only `hvi`, and no deck that
a block's sign-off runs needs a drawn `hvntm` to recognise an ordinary 5 V
device. A 5 V class on sky130A therefore takes one marker. What a layout owes
the computed layer is room for it, which is not one figure: hvdifftap.15b's 0.37
µm between 5 V n-diffusion and a p-tap that it does not abut covers hvntm.3 with
hvntm.6a, but hvntm.4 and hvntm.5 keep it from other diffusion, hvntm.6b allows
none at a butting edge, and Magic's recipe bridges and clips what it grows.
Checking a layout against the mask as derived is for the step that adds the
class, with a tapeout's precheck, which none of this was read from.

### What is already by class downstream

- **Extraction and LVS.** Magic's technology file decides a device's cell from
  its layers, and Ledare has no map of its own: the flattening passes Dualgate
  through with every other drawn layer. The extraction's readers accept every
  class's cells, LVS compares cells, and the match of extracted devices to the
  schematic's is by cell and nets. The PDK's Magic technology files name both 6
  V cells, but no test of Ledare's inspects what Magic extracts under Dualgate:
  the foundry LVS test's `dualgate` variant checks the deck's cells and that
  Ledare's LVS mismatches a core schematic, which a wrong cell and the right one
  both do. That test's inverter is built from `core` devices by name
  (`ledare/signoff/lvs/foundry_lvs_test.py`, `_inverter`).
- **Checks.** Tap distance, device sizes, voltages, hot carriers, matching's
  least sizes and the stress estimates are by class, and both descriptors give
  `thick_oxide` their figures. Electromigration, matched cuts and the MOS
  capacitors' area are by layer. The narrow poly's estimate is one figure for
  both columns by decision, twice PL.1's 3.3 V width
  ([pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md)). gf180mcuD's
  high-voltage wells are unchecked by decision, as it marks its 6 V wells with
  Dualgate.
- **Simulation.** The netlister writes a class's cell, and the models' corners
  load the 6 V cards. The survey found no block and no test that runs ngspice on
  a thick-oxide device.
- **Fill.** The descriptor's fill already names Dualgate as a boundary of dummy
  COMP and dummy poly (DCF.6d, DPF.6d); the mirrored fill reads a boundary only
  where the layer is drawn.

### The rule ledger

`pdks/gf180mcuD/gf180mcuD_rules.txtpb` answers each rule of the PDK that no deck
holds in full. An answer is a guidance row's `whole` (`chip`, `absent`,
`unchecked` or `no_requirement`), its four `parts`, or a `ledger_case`, which
alone can name a check (`has_check`) or a later step (`not_yet`)
(`ledare/pdk/rules.proto`). `//pdks/gf180mcuD:rules_test`
(`ledare/pdk/rules_index.py`, `_absent`) refuses an `absent` answer that names a
layer which the descriptor's layout draws.

116 answers rest on Dualgate. 114 name it among their `layers` (55/0): 83 of
those also name a feature that stays absent (ESD_MK, LDMOS, DNWELL), and 31 name
Dualgate alone. The other two (14.3.4 items 1 and 2) name it as a class,
`classes: "Dualgate"`, which the test checks against the drawable classes, not
the layers, so drawing the layer would leave them standing and stale. The 31 are
not all of one kind: among them are cases of the high-voltage ESD appendix
(HVNESD.2, HVPESD.2), which ask for more than a band. And the test holds only
that a `has_check` names a check that exists, not that the check covers the
case.

`drawable_classes` counts every device class of the descriptor as drawable,
`thick_oxide` and its cells among them, though rows refuse it.

### What holds the descriptor

A change to a descriptor reaches more than the drawing:

- The rows' placement request and the lowering's request each hold the whole
  descriptor (`ledare/layout/rows/messages.rs`,
  `ledare/layout/draw/lowering_request.rs`), so their bytes change with it. A
  drawing's golden hashes the drawn cells and their description
  (`ledare/layout/golden/golden.rs`), not a request.
- Extraction, LVS and the sign-off reports' actions take the descriptor as an
  input (`ledare/layout/layout.bzl`, `ledare/signoff_reports.bzl`), so they run
  again on an unchanged GDS.
- A block under test holds the descriptor, before and after layout
  (`ledare/spec/dut/dut.proto`), so a spec's planning and its measurements'
  compilation run again, with the sign-off pools' planners and readings. The
  symmetry calibration's identity hashes the descriptor
  (`ledare/signoff/measure/symmetry_plan.rs`). The ngspice solver takes the
  compiled session and the models, so its results can still come from the cache
  where those are byte-identical.

### The supply is the core class's

A condition's supply is a scale of the `core` class's nominal supply
(`SUPPLY_CLASS` in `ledare/spec/conditions.py` and
`ledare/spec/runner/conditions.rs`). A spec test's supply is capped by that
class's voltage figures: a scale of 1.52 is lowered to the cap, 1.1, so no spec
test puts 5 V on a thick-oxide device. A use's supplies (`use_supplies`), which
the lifetime voltage and electromigration runs read, are not capped. A block
that mixes classes runs its thick-oxide devices at the core supply, which is
what the sampler wants.

## The design

### Markers, and the classes that take them

`LayoutRules` gains two lists: its marker layers, and the MOSFET classes that
rows draw. A sketch, whose names settle in implementation:

```proto
// A layer that tells devices apart, drawn over rows of MOSFETs: how far
// it reaches past what stands under it, what it keeps away outside it,
// and the figures of LayoutRules that differ under it. Its least width
// and its space to another shape of its own layer are its Layer's.
message MosMarker {
  // A layer of LayoutRules.layers with a GDS mapping whose layer and
  // datatype no other layer has, a least space above 0, and no other
  // use in the descriptor.
  string layer = 1;
  // How far it reaches past the diffusion and the well taps under it,
  // and past their poly.
  int64 diffusion_enclosure_nm = 2;
  int64 poly_enclosure_nm = 3;
  // The least space from the marker to a shape that stands outside it,
  // by the shape's layer: diffusion, taps, poly, n-wells or another
  // marker, and no other. Not a pair rule of LayoutRules.rules, which
  // holds between any two shapes of a cell, the marker's own contents
  // among them.
  repeated MarkerSpace outside = 4;
  // The width and space, under the marker, of a layer that the marker
  // stands over (diffusion, taps, poly, n-wells), where they differ.
  repeated MarkerLayer layers = 5;
  // The space, enclosure and extension between two of those layers
  // under the marker, where they differ; a field that is unset keeps
  // LayoutRules.rules' figure. No other layer, pair or field.
  repeated Rule rules = 6;
  // The length of a region between two gates that the rows draw without
  // a contact under the marker, where it differs from
  // Pdk.source_drain.uncontacted_nm; 0 keeps the PDK's.
  int64 uncontacted_nm = 7;
  // Whether PMOS under the marker may share no n-well with PMOS outside
  // it (GF180MCU's DV.9).
  bool own_wells = 8;
  // The foundry rules that ask the enclosures.
  repeated string cites = 9;
}

message MarkerSpace {
  string layer = 1;
  int64 space_nm = 2;
  // The foundry rule that asks it; empty where the figure is Ledare's.
  string rule = 3;
}

message MarkerLayer {
  string name = 1;
  // 0 keeps the layer's own.
  int64 min_width_nm = 2;
  int64 min_space_nm = 3;
}

// A MOSFET class that rows draw, and the markers that stand over its
// devices: none for the class that LayoutRules' own figures are for.
// One entry a class; no two entries the same set of markers.
message MosClassLayout {
  string device_class = 1;
  // MosMarker layers.
  repeated string markers = 2;
}
```

Both descriptors get `mos_classes { device_class: "core" }`, which names no
marker: the layout rules as they stand are that class's. With it, the rows'
refusal reads the entries and nothing else, and no class's name is left in the
rows' code or in the ledger's. A descriptor with no entry has no class that rows
draw.

gf180mcuD then gets a `dualgate` layer (55/0, DV.5's width and DV.2's space),
the marker, and the class:

```textproto
mos_markers {
  layer: "dualgate"
  diffusion_enclosure_nm: 240  # DV.6
  poly_enclosure_nm: 400       # DV.8
  outside { layer: "diff" space_nm: 240 rule: "DV.3" }
  outside { layer: "tap" space_nm: 240 rule: "DV.3" }
  # No rule gives a space to poly or to an n-well outside the marker:
  # one that touches it is the marker's own to the deck (DV.8, PL.9,
  # NW.2). Ledare keeps both DV.3's figure from it, a choice of its own.
  outside { layer: "poly" space_nm: 240 }
  outside { layer: "nwell" space_nm: 240 }
  layers { name: "diff" min_width_nm: 300 min_space_nm: 360 }   # DF.1a, DF.3a
  layers { name: "tap" min_width_nm: 300 min_space_nm: 360 }
  layers { name: "poly" min_width_nm: 200 }                     # PL.1
  layers { name: "nwell" min_space_nm: 1700 }                   # NW.2b
  # PL.5a, PL.5b; the extension, PL.4's, stays the base rule's.
  rules { layer: "poly" other: "diff" space_nm: 300 }
  rules { layer: "poly" other: "tap" space_nm: 300 }
  # DF.3a, both ways, as the base rules give it.
  rules { layer: "tap" other: "diff" space_nm: 360 }
  rules { layer: "diff" other: "tap" space_nm: 360 }
  rules { layer: "nwell" other: "diff" enclosure_nm: 600 space_nm: 600 }  # DF.4c, DF.16
  rules { layer: "nwell" other: "tap" enclosure_nm: 160 space_nm: 160 }   # DF.4d, DF.17
  uncontacted_nm: 400                                           # PL.3b
  own_wells: true                                               # DV.9
  cites: [ "DV.6", "DV.7", "DV.8", "PL.9" ]
}
mos_classes { device_class: "core" }
mos_classes { device_class: "thick_oxide" markers: [ "dualgate" ] }
```

**Why the figures are the marker's and not the class's.** It is how the PDKs
state them and how the decks read them: Dualgate supplies the layout rules' 6 V
figures to whatever stands under it. A gate's least length is not among them and
stays its class's: PL.2 tells 5 V gates from 6 V ones by V5_XTOR, and NAT.5
gives the 6 V native device 1.8 µm. A later 5 V class on gf180mcuD is then one
line, `markers: [ "dualgate", "v5_xtor" ]`, with a marker for V5_XTOR and the
class's own least lengths in `device_classes`, and repeats none of Dualgate's
figures. And `finish`, which sees flat shapes and no class, needs none: the
figures for a shape are those of the markers over it.

A marker's space to what stands outside it has one reader,
`Tech::marker_space(marker, layer)`, which frame placement, the seam table and
`finish` share ([below](#between-frames-and-between-cells)). It reads a layer by
its GDS layer, as the seam table does today and `facing` does not: the space
that the marker gives `poly` is the space to `resistor` too, gf180mcuD's other
name for Poly2's 30/0. The marker's enclosures of what stands inside it are read
apart from it, by the band's assembly and `finish`'s check. No code path then
holds a band's own contents to an outside space.

**What is checked of the two lists**, where `Tech` is built from a descriptor,
which every layout's placement and lowering do, so that any descriptor is held
to it and not only the repository's in its own test:

- each entry names a MOSFET class of the descriptor, and no other entry names
  that class, so that a class has one entry or none;

- no two entries name the same set of markers, so that a set of markers is one
  class's, and one entry at most names none;

- each marker that an entry names is in the markers' list, once;

- a marker's layer has a GDS mapping, and the pair that the writer emits for it
  no other layer of the descriptor's layout has, as its drawing's pair or as its
  pins' or its labels', which the writer emits from mappings of their own. A
  layer with no mapping is written as 0/0, on no mask that a deck or Magic reads
  as the marker. The test is on the mapping's presence and the pair as emitted,
  in range, since a datatype of 0 as written cannot be told from one left out;

- nothing else of the descriptor draws a marker's layer: no passive's marker, no
  fill, no statement of a layout's;

- a marker's layer's least space is above 0;

- a marker gives a space above 0 to each layer that a band's contributors are
  on, outside it: diffusion, taps, poly and n-wells, by their GDS layers, so
  that an entry for one name serves the others that share its layer. Without it
  nothing would keep a neighbour's gate out of a band: placement and the seam
  table pass over a pair of layers with no space, and a gate that stood under
  the band would read, to the decks and to `finish`, as the marker's;

- a marker changes only a figure that some code enforces under a view, and gives
  a space outside it only to a layer that its readers place by. A figure that a
  marker could raise and no reader held would be a rule that only DRC knew. So
  `Tech` admits a field by a list that grows with the readers, and refuses every
  other:

  | A marker's field | What holds it under the view |
  | -- | -- |
  | Width of diffusion and of taps | The rows refuse a finger narrower than the view's width, as a device under its class's least is refused; the tap rows' and the rings' columns' drawing reads the taps'. A butted tap takes its size from the butting's and the contacts' rules and the finger, and is refused under a view whose width that would not meet |
  | Space of diffusion and of taps, and between the two | `mos::dimensions`' gap between diffusions that share no region; the rows' stacking |
  | Width and space of poly | The gates' straps and heads, and the rows' regions |
  | Space of poly to diffusion and to taps | The heads' placement, a step's regions, the rings' placement; G13's passes in `finish` |
  | Extension of poly past diffusion | The end caps, in the rows and in G13's passes |
  | Length of a region between two gates without a contact | The rows' rule of which regions they draw so, and the row's drawing of them (`rows/uncontacted.rs`, `devices/mos.rs`) |
  | Space of n-wells | The stacking's new well, frames side by side, the seam table |
  | Enclosure and space of an n-well to diffusion and to taps | The wells' reach and the gap between a row in a well and one outside it |
  | Space outside it to diffusion, taps, poly, n-wells and another marker | Frames side by side, the lowering's guard, the seam table, `finish` |

  Not admitted until a step brings its reader: an n-well's width, which the
  wells' assembly takes from the rows' extents and reads only for a ring around
  a ring; any figure of a metal, a cut or an implant, or a pair with one; an end
  enclosure; and a space outside the marker to a metal or any other layer, which
  the routing's lowering would have to keep and reads no marker. The metals, the
  cuts and the routing read the base rules whatever class is near, which is
  sound only because no marker can change or add to what they read;

- where a marker gives the space between two layers both ways round, the two are
  one figure, as a space is; the base rules' readers do not agree on which
  spelling they take (the stacking takes the first that it finds, `facing` and
  the seam table the larger). An enclosure and an extension keep their
  direction;

- where two markers of one entry change the same figure, the entry's view takes
  the larger, as everywhere that two views meet.

**The figures against the ledger.** A test of the repository's descriptors holds
a marker's figures to the DRC package's ledger, figure by figure, as
`rows/seams_tests.rs` holds the seam spaces: a marker's layer and pair must
exist in `LayoutRules`, a figure must be no less than the one it replaces, and
each must be the ledger's figure, in the marker's column, of the rule that the
base figure cites. It also holds the other way, so that a figure cannot be left
out by oversight. Every rule of the ledger with a 6 V figure that differs is in
exactly one of three lists:

- **in the marker**, at its own figure, as above;
- **held elsewhere**, with what holds it, which the test checks:
  - PL.2 and DF.2a by the class's least length and finger width;
  - DF.13, DF.14, LU.3 and LU.4 by the class's tap distance;
  - DF.6 by the contacted regions that the rows draw for the class
    (`mos::dimensions` with the class's view), which are computed from the
    contacts' rules and not read from `source_drain`. PL.3b is in the marker,
    its `uncontacted_nm`, and the contacted region between two gates is held at
    or above that figure here too. The test that holds the rows' regions equal
    to `source_drain` (`ledare/layout/source_drain_test.py`) samples `core`
    alone today; it extends to each class with an entry, and the two figures are
    held against those drawn regions;
  - NW.2a by a larger figure of the marker: the rows keep any two wells apart as
    if on two nets, so the marker's well space is NW.2b's 1.7 µm, which covers
    NW.2a's 0.74;
- **met by no frame of this proposal** ([Scope](#scope)).

`MosRules` and `source_drain`'s contacted lengths stay the PDK's. gf180mcuD's
have one column. A PDK whose marker changes them adds the field then, as
`uncontacted_nm` is added here.

### A class's rules are a view

`Tech` gives the rules under a set of markers: `tech.under(["dualgate"])` is a
`Tech` of the same PDK whose layers and pair rules have those markers' figures
in place of the base ones, the larger where two markers change one, and which
knows the markers. Its length of a region without a contact is the markers'
where one gives it. The rows read that length from the descriptor behind the
`Tech` today (`tech.pdk().source_drain`), which a view does not rewrite, so they
take it from the view instead, and the inventory below lists them.
`tech.of_class("thick_oxide")` is the view under that class's markers, and
`core`'s, under none, is the `Tech` itself. A view is built where it is needed
and never stored: the descriptor crosses the lowering's boundary as given, and
the lowering builds its views on its side.

The relaxed figures follow the view. `Tech::drawn_space` adds the descriptor's
percentage to the view's figure, so a thick-oxide row draws its poly 0.33 µm
from diffusion where a core row draws 0.11, and a layout's `least_spaces` keeps
the view's least, 0.30. That is the recorded behaviour of the relaxed spaces
([layout_library.md](../../internal/decisions/layout_library.md)) applied to
another figure, not a change of it.

Which code takes which view:

| Code | View |
| -- | -- |
| A row's construction: `devices/mos.rs`, its dummies, steps, butted taps and regions without a contact (`rows/uncontacted.rs`) | The row's class |
| The rows' taps, rings and tap rails (`rows/taps.rs`, `rows/rings.rs`) | The frame's class; the tap distance already takes it |
| Stacking within a frame (`rows/stacking.rs`) | The frame's class |
| The placed rows' checks of unmarked sharing, which read the poly's width and its space to diffusion (`draw/check_placed_rows.rs`, `draw/finishing_techniques.rs`) | The class of the row checked |
| Frames side by side: `rows/facing.rs` and the lowering's `within_reach` | The larger least figure of the two frames' views, by one lookup that both call |
| Cells at a seam (`rows/seams.rs`) | The larger figure of the base view and of the view under each marker that either side draws |
| `finish`'s passes that draw or test a shape on a layer that a marker changes (`relaxed_caps.rs` and `relaxed_fill.rs`, through `poly_blocked`) | The view under the markers whose bands cover the shape, and for two shapes the larger figure; a gate's end cap against its own diffusion by the end cap's rule ([`finish`](#finish)) |
| The metals, the cuts and the routing | Any: no marker may change their figures, which the lists' checks hold |

A module allowlist cannot show that a call received the right view, so two kinds
of test hold the table:

- **An inventory.** Per PDK, the figures that some marker changes, and the
  modules that read them. A new reader of `poly`–`diff` outside the list fails
  the test and must say which view it takes.
- **Behaviour.** A thick-oxide frame with a stepped shared region, with a
  matched group, with a butted tap, with a series node drawn without a contact
  and with a guard ring each draws at the 6 V figures and passes the decks
  ([Acceptance](#acceptance)). A matched group's cut enclosures are no marker's
  and stay shared; its row pitch and G13's grouping of its end caps come from
  the view.

Because `core`'s view is the base rules, every existing layout draws as before.

### A row is of one class, and a band stands over a run

A transistor row's devices are of one class; its dummies copy it, as now. A row
of two classes is refused. `mos::Row` gains its class. A row's and a frame's
record leaves the class out where it is the descriptor's one entry that names no
marker, and a reader takes it from that entry wherever a MOSFET class is needed:
no name is the default. So every stored row and frame of today's blocks reads as
it did, a frame of passive rows alone has no class and reads the base rules, and
a descriptor with no entry still has no class for a row to be.

Each run of rows of a class with markers gets one rectangle of each, its bands.
The word is this proposal's. `facing` has bands of another kind, an
`exclude_fill` group's areas across two rows, and the mirrored fill a band about
its middle row, so the code names a marker's otherwise. Native placement
assembles them after the frame's wells, implants and rings, from the assembled
shapes and their edge records, as it records a ring's taps today, since
`stacking::edged` runs before a ring's tap shapes exist. A band's
**contributors** are the run's shapes on the layers that its marker stands over,
whether or not the marker changes a figure of theirs, so that a marker with no
figures has them too. Each has what the band must reach past it:

- its diffusion, with butted taps (`Row::extent`), and its taps, by the marker's
  diffusion enclosure;
- its poly, by the poly enclosure **and by what `finish` may add**: the relaxed
  end cap's growth beyond PL.4's least, so that a gate's free end that G13
  lengthens still has DV.8's 0.4 µm;
- its wells as drawn, a guard ring's columns, a ring's taps and the well around
  a ring around a ring among them, by nothing more.

A class of two markers has two bands over one run, each sized by its own
marker's enclosures and held by its own edges and bounds. Each holds the same
contributors. Their outlines need not nest: the marker with the larger diffusion
enclosure may set the wider band and the one with the larger poly enclosure the
taller, so the two may cross. Where a rule asks one marker over another of its
run, as NAT.8 does, that is a containment to hold of its own, which no marker of
this proposal needs ([Left for later](#left-for-later)).

The implants are not contributors. An implant's recorded edge can stand at the
midpoint between two rows, which is the solve's conservative reading of it and
not a shape's own edge.

Across, the band reaches past every contributor: a frame's rows move across
together, so that holds wherever the frame stands.

Up and down, a band's edge is one row and a constant, as every edge is
([above](#how-an-edge-follows-its-row)). The bottom edge is set by the frame's
bottom row, at the constant that reaches past the contributors whose own bottom
edge that row sets: its diffusion, taps and poly, and the wells' and rings'
edges that it sets. The top edge is set by the top row alike. So an edge is a
function of its row alone, not of the gaps, and native placement computes the
same band when it runs again after a solve.

A contributor that follows another row is held inside the band by a **bound**
between the two rows: the least distance between their places at which the
contributor, less what the band must reach past it, stands at or inside the
band's edge. Native placement computes the bounds once the frame's shapes are
assembled, and they are held in three places:

- **Placement checks them**, first and again, and refuses a frame that breaks
  one, naming the row and the shape. It does not raise a row to meet one. With
  gf180mcuD's figures and the rows of this proposal every bound is expected to
  be slack (a row's shapes stand above the row below, whose diffusion is taller
  than the enclosures differ), but the design does not rest on that: step 3
  records each bound's slack in its fixtures, and adds the raise to the rows'
  stacking, beside the one that keeps a new well from the last below, if a frame
  that should draw is refused.
- **The lowering holds them.** The placed rows carry the bounds in a list of
  their own, each two rows and a least distance, as `Apart` is shaped, but not
  among `Rows.beyond`, whose entries also bring the passive rows' gap floors and
  objective levels. The lowering adds each as a constraint between the two rows'
  variables (`$row.*`), for a single stack and for frames side by side alike, so
  no solve narrows a bound.
- **`finish` checks the marker's geometry** on the finished shapes: enclosure,
  crossing and the spaces outside. That is not membership. A contributor
  displaced wholly beyond a band's outside space would read there as ordinary
  `core` geometry, and a substrate tap is excepted from the crossing check. That
  every contributor is inside its band is placement's check and the lowering's
  constraints to hold.

This does not rest on a proof that the outer rows' shapes always reach furthest.
With a ring around a ring, whose well is grown outwards and has setters of its
own, such a proof would be an argument about each PDK's figures.

So nothing of the run straddles the band (DV.7, PL.9), at any place that the
solve may give the rows.

**The band's least width** is held without reading the gaps. Across, a band
narrower than its marker's least width is widened about the frame's rows, by
whole steps of the grid on each side, rounded outwards. Up and down, the two
edges' constants are chosen so that the band spans the least width with its two
outer rows at their least distance, each edge moved out about its own row and
rounded outwards to the grid; any wider gap only makes the band taller.

**Markers of one run overlap, and markers of two runs keep apart.** Two bands
over one run are a class's own and overlap by construction, each around the same
contributors; nothing in placement compares them, as they are one frame's
shapes. Two bands of different runs, in two frames or two cells, never belong
together, whatever their layers, and keep apart by a rule of two layer names:

- one marker layer keeps its own least space from itself, as any layer does
  (DV.2 on gf180mcuD);
- two different marker layers keep what either gives of the other in its
  `outside` spaces, as SKY130's lvtn.9 gives 0.38 µm between `lvtn` and `hvtp`,
  and otherwise the larger of their two least spaces, a figure of this proposal
  where the PDK gives none.

The figure is above 0 because each layer's is. That matters: `facing` has a path
for layers that no rule spaces and that must not overlap, the implants', but the
seam table passes over a pair with no space. The rule reads two layer names and
nothing else, so `facing` and the seam table take it from the same lookup as a
marker's other spaces, and neither needs to know a band's class.

Where one band reaches past another of its run, the area between their edges is
under one marker of the two. Nothing stands there that a marker's figures
concern: the run's diffusion, taps, poly and wells are inside every band of the
run, and a neighbour's are outside each band by that marker's spaces to them,
which every marker must give ([above](#markers-and-the-classes-that-take-them)).
What may stand there is what no marker speaks of, an implant or a metal. So the
view under "the markers over a shape" is not asked about a shape that would read
differently there, no neighbour's gate comes under one marker of a class of two
and reads as another class's, and a class that shares a marker with another, as
gf180mcuD's 5 V class would share Dualgate with its 6 V one, needs no rule of
its own for it.

**What `finish` can and cannot tell.** `finish` sees flat shapes, which carry a
layer, a rectangle and a net, and no class or run. It holds, of the markers:

- a gate stands under a set of markers that is some entry's, the empty set being
  the class's that names none. A gate under V5_XTOR without Dualgate is no
  class's;
- two different marker layers that no entry names together keep their space,
  where they overlap over nothing at all too.

It cannot tell two bands of one run from two bands of two runs where an entry
names both layers, or two overlapping bands of one layer from one. Those are
placement's and the seam table's to hold, and the deck's to check where it has a
rule (DV.2).

**First, a frame is of one class.** In the first drawing step, every transistor
row of a frame is of the same class, and the band covers the frame: its
transistor rows, its tap rows, its rails' taps and its guard ring. Everything in
the frame is drawn with the class's view, the substrate taps included (DV.6 and
DV.7 except them, so they may be inside). The frame's wells are its own already,
which is DV.9. A frame of a class with markers holds transistor and tap rows
only: rows of resistors, capacitors, capacitor units, diodes or cells are
refused there, as gf180mcuD's resistor classes are its 3.3 V area's and a child
draws its own bands.

A block that mixes classes puts each in its own frame, side by side. The
sampler's switch and bootstrap devices would be one frame and its clock logic
another.

**Later, runs of classes within a frame.** PMOS rows whose classes differ in
their markers with `own_wells` stand in wells of their own, with a row outside
wells between them, and the two wells keep the larger of their figures' well
space. Which band a tap row between two classes belongs to, and how a
marker-only class (a low-threshold row among core rows, sharing their well)
reads, are settled in that step's design, with the lowering's gaps between such
rows ([Step 6 design](#step-6-design-runs-of-classes-within-a-frame)).

### Between frames, and between cells

**Frames.** `facing::Frame` gains its class, and so does the frame that the
lowering reads (`placed.proto`'s `Frame`), left out where a row's is
([above](#a-row-is-of-one-class-and-a-band-stands-over-a-run)). One lookup gives
the least space between a shape of one frame and a shape of another, where
`spacing::layer_space` of one `Tech` gives it today:

- between two layers, the larger of the two frames' views' `layer_space`;
- between a marker and a shape of the other frame, the marker's space to that
  shape's layer outside it (`Tech::marker_space`);
- between two markers, the rule of two layer names
  ([above](#a-row-is-of-one-class-and-a-band-stands-over-a-run)).

Native placement's `clearance`, its `checked_apart`, the lowering's
`frames_apart` and its guard `within_reach` all call that lookup, so the first
placement, the guard, the solve and the placement after it hold the same figure.
Between two frames of a class with no marker both views are the base rules and
neither has a band, so every existing placement stands.

A frame's rows of cells go the way of every cell. Where either of two facing
shapes is a cell's, `facing` and the guard add the seam table between their
layers, with the layers that the two shapes' rows draw as those present, and the
table goes by the markers among them (below). A row under a band counts the
band's layer among those that it draws, though no row owns the band, as its
edges follow two. So a neighbouring frame's cell keeps the marker's figures from
a marked row's shapes. A frame of no class that holds a child with a band of its
own keeps a neighbouring frame's shapes at that marker's figures too, by the
child's layers.

The band is one of its frame's shapes there, with its edges, as a well is. That
gives these least spaces between a thick-oxide frame and any other:

| Between | Least | From |
| -- | -- | -- |
| Two bands | 0.44 | DV.2, the layer's space; merging two nearer bands is left for later |
| A band and the other frame's diffusion or tap | 0.24 | DV.3; with DV.6, 0.48 from the band's own diffusion |
| A band and the other frame's poly or n-well | 0.24 | Ledare's choice, which keeps a neighbour's gate or well from touching a band and becoming the band's to the deck |
| The two frames' n-wells | 1.7 | NW.2b's 6 V figure, from the thick-oxide view, wherever the band's edge lies between them |
| An n-well of either frame and the other's diffusion or tap | 0.60, 0.16 | DF.16 and DF.17's 6 V figures, from the thick-oxide view |

These are what the lookup returns, not what sets a gap. Two frames stand at the
largest need of all their facing pairs, and some figures can never be that one:
a marked well's band already keeps a neighbour's tap 0.24 µm away, more than
DF.17's 0.16. Two are also more than the deck asks, by Ledare's choice. The deck
measures DF.16 and DF.17 only within a column, and PL.5 from a core gate to a 6
V diffusion at 0.10 µm, where the larger view asks 0.30. PL.5's costs nothing:
the band's own spaces hold thick-oxide poly 0.64 µm from the nearest diffusion
outside it, so it never sets a gap between frames. DF.16's 0.60 µm from a
thick-oxide well to a core frame's diffusion can set one, where neither column
of the deck measures that pair; and the 1.7 µm between a thick-oxide well and
any other can, where the deck would report the 6 V figure only if the violation
overlapped the band. What the two cost is for step 4's frames to measure.

**Cells at a seam.** The seam table's `space` already reads the layers that
either side draws, and that is all it reads: layer names, of two sides that may
each hold more than one class. So it goes by marker and never by class. For each
marker among the layers present, it takes the larger of the base view's figure
and the view's under that marker, through the same aliases by GDS layer as
today, so that `tap` and `diff`, both COMP, read alike. A seam with marker A
present takes A's figures and no other marker's, though some class of A takes B
too; with A and B present it takes both. Between a marker and another layer it
takes the marker's space to that layer outside it, by the same
`Tech::marker_space`, and between two markers the rule of two layer names. A
child cell with a band then stands at a parent's seam like any cell. No
`seam_spaces` entry is added for it.

**Cells that abut** are the one place where the table does not decide. Two
shapes that each stand within its own cell's edge are held by the cells'
margins, half a layer's ordinary space each, and are exempt from the table
unless one of them asks more than that (`stacking::seam_holds`, `asking_more`,
which asks a layer of itself). A margin knows nothing of a marker, and the sum
of two layers' margins can fall short of a marker's space to another layer or to
another marker. So a shape that a marker concerns always asks more: a marker's
own shape, and, where a marker is among the layers present, a shape on a layer
that the marker gives a space outside it or changes a figure of. Every such pair
keeps the table's space, abutting or not. Two cells that would abut under one
band between them need their bands merged, which is left for later.

The seam table's test against the ledger extends to the 6 V figures where
`dualgate` is present; today it sets them aside.

### `finish`

`finish` sees flat shapes. Its passes that draw or test a shape on a layer that
some marker changes take the view under the markers whose bands cover the shape,
as the table above says.

**A gate's end cap is its gate's.** G13's candidate strip starts where the end
cap ends, 0.22 µm past the channel, and today `poly_blocked` measures the strip
by itself against every diffusion and tap near it at the poly's drawn space to
them. At the base figures, 0.11 µm, the strip clears its own diffusion. At a
thick-oxide view's 0.33 it never would, and no gate under a band could be
lengthened. The foundry's PL.5 reads the poly as one polygon, of which the cap
is a continuation past the diffusion's edge.

So, for a strip under a band, the pass reads the diffusion as the deck does,
merged: the union of the native pieces, whose rectangles overlap and abut (a
channel, its source and drain, and at a stepped shared region a narrow piece
across the whole region with a wider one laid over it at the wider gate). An
edge of a piece that lies inside the union is no edge. The strip is then held:

- by the end cap's rule (PL.4, one column) to the edge of the merged diffusion
  that its own gate crosses (`relaxed_caps.rs`, `crossing`, whose channel the
  candidate drops today), as far as that edge runs straight to either side;
- by the view's poly space, as field poly is, to the rest of the merged
  diffusion's exposed boundary, which is a step's shoulder where it faces the
  cap's side, and to every other diffusion and tap.

Measured against the raw pieces instead, a wider finger's cap at a step would be
refused for the narrow piece beneath it, 0.27 µm away in the review's example of
0.30 and 0.35 µm fingers (an illustration of the geometry; the rows' fingers are
wider, to fit a contact), though the wider piece buries that edge and the deck,
on the merged shapes, passes the cap at 0.22 and at 0.245 µm and still holds the
narrow gate's cap 0.30 µm from the shoulder.

The same reading serves the growth and the check of a finished cap
(`relaxed_caps.rs`), so that a cap which may be grown is not then found at
fault. A strip under no band is checked against the diffusion and taps under no
band as it is today, unchanged, so that no existing gate, and no downstream
descriptor's with other figures, reads differently. Against a shape under a
neighbouring band it keeps two clearances, which are measured from different
edges and are each required: the larger of the two views' poly space, from the
strip to that diffusion or tap, and the marker's space to poly outside it, from
the strip to the band's edge.

**A band bounds the room that a pass may use**, from both sides:

- inside, no pass grows a shape to within the marker's enclosure of the band's
  edge;
- outside, no pass grows a shape to within the marker's space to its layer
  (`Tech::marker_space`), so a core gate's end cap that G13 lengthens towards a
  band stops 0.24 µm from it, as placement left it.

The passes' room search reads the candidate's own layer and its cuts today
(`finish/relaxed_room.rs`), so it takes the markers as a query of its own.

`finish` gains a check of the finished, merged shapes against each marker, which
is the decks' own (DV.3, DV.6 to DV.9, PL.9) and Ledare's two spaces, said in
milliseconds and in the layout's words. It tells apart:

- diffusion or poly inside a band but nearer its edge than the enclosure (DV.6,
  DV.8), which names the shape and the shortfall;
- diffusion or poly that crosses a band's edge (DV.7, PL.9);
- an n-well that crosses a band's edge. No rule of the deck's names it, and it
  need hold no gate of either class for DV.9 to find, but such a well is the
  band's to some of the deck's rules and not to others, which is what Ledare's
  space from a band to a well outside it is there to prevent;
- a shape outside a band that is nearer it than the marker's space to its layer;
- two different marker layers that no entry names together, nearer each other
  than their space, whatever they cover;
- a gate under a set of markers that is no entry's;
- a connected n-well that holds a PMOS gate under a marker with `own_wells` and
  a PMOS gate outside it (DV.9).

A substrate tap, p-diffusion outside every n-well, is excepted from the first
two, as the rules except it.

### Refusals

- A device of a class that rows do not draw, with the PDK and the classes that
  its rows do draw: "M1 is a thick_oxide device, which sky130A's layout rules
  give no layout; its rows draw core". In steps 1 and 2 a class whose entry
  names a marker is refused too, as nothing draws markers yet, and the message
  says that.
- A row of two classes, and from step 3 until step 6 a frame of two: the message
  names the devices, their classes, and that each class takes a frame of its
  own.
- A passive row or a row of cells in a frame of a class with markers.
- A frame whose band a contributor would cross
  ([above](#a-row-is-of-one-class-and-a-band-stands-over-a-run)).

`checking.rs` gives the same findings with their advice, as it does today.

### Sign-off

- **Drawable classes.** One predicate says which MOSFET classes rows draw, and
  the rows' refusal and the ledger's `drawable_classes` both read it, so the two
  agree at every step. In step 1 it is the classes whose entry names no marker,
  which is `core` in both descriptors and what rows draw today: both
  descriptors' `thick_oxide` stop counting as drawable, and any answer that
  leaned on it is corrected then. In step 3, when the bands and their drawing
  exist, it becomes every class with an entry. The ledger's other classes
  (resistors, capacitors, diodes) and the cells' names of the MOSFET classes
  that are admitted count as they do today.
- **The ledger.** The `dualgate` layer, its marker and the `thick_oxide` entry
  land in one change (step 4), with their answers:
  - the 83 answers that also rest on another absent layer drop Dualgate from
    their layers, keep their absence by the other, and have their reasons
    reworded;
  - the 31 that name Dualgate alone are read one by one against what each rule
    needs. One that a block's thick-oxide frame now meets is answered in the
    form that its kind allows: a ledger case by `has_check` (`drc` where the
    foundry deck holds that case, `Layout.finish` for the band's check), and
    only where the named check does cover the case, which the test cannot tell;
    a guidance row by `unchecked` or `chip` with why, or by `no_requirement` for
    a definition such as DV.4. One that still needs something that no block
    draws (the high-voltage ESD cases) stays absent by that, named;
  - the two that name Dualgate as a class are corrected by hand, as the test
    does not refuse them.
- **Foundry LVS.** The fixture's inverter takes a device class, where it names
  `core` today, and `gf180mcuD_foundry_lvs.txtpb` gains an inverter of
  `thick_oxide` devices drawn by the rows: both LVS match it, and the deck
  extracts `nfet_06v0` and `pfet_06v0` with their nets and sizes. Two controls
  beside it: the same layout without its band, and a core inverter under an
  unintended band, each of which both LVS must refuse. The existing `dualgate`
  variant stays.
- **Extraction.** A test reads what Magic extracts from that inverter, cell by
  cell, which settles the reading of its technology file.
- **The deck's fixtures.** The hand-drawn GDS that confirms the deck's readings
  belongs to the DRC package's tests and depends on nothing of Ledare's, by that
  package's independence. The inverter that the rows draw is a fixture of
  Ledare's.
- **The other checks** need no change. The tap rows of a thick-oxide frame stand
  at that class's 15 µm, which the tap planner reads by class today.

### What each step reruns

A descriptor's change reaches every action downstream of it
([above](#what-holds-the-descriptor)). Two steps change one:

- **Step 1** adds `core`'s entry to both descriptors. No block's cells or
  description change, so the drawings' goldens stay. What does change or rerun,
  on both PDKs:
  - the rows' and the lowering's stored requests, and the recorded identities
    that bind the descriptor, the symmetry calibration's plan among them, which
    are regenerated;
  - the rows' and the drawing's actions, the fill, extraction and LVS of every
    layout, and the sign-off reports that read the descriptor. A deck's run
    takes the filled GDS and the decks. The fill reads the descriptor, so DRC
    comes from the cache only where the filled GDS comes out byte-identical,
    which an unchanged drawing alone does not show; the step measures it;
  - every spec's planning and compilation, the symmetry calibration's planning
    with them. An ngspice session solves again only where its compiled request
    or its models changed, the calibration's sessions like any other; how many
    do is for the step to measure, not for this proposal to promise.
- **Step 4** adds gf180mcuD's layer, marker and class, and reruns the same on
  gf180mcuD alone.
- Steps 2 and 3 change no shipped descriptor.

Each of the two changes reports what reran and that every result and table is
the same, as [pdk_packages.md](pdk_packages.md)'s steps did. That is the price
of an entry for `core`, paid once per PDK, which a format with `core` left
implicit would have spared ([Not chosen](#not-chosen)).

### Docs

Public, in step 0, before any code: the device-class lines of
[writing_a_block.md](../../writing_a_block.md),
[schematic_format.md](../../schematic_format.md) and
[schematic_scripts.md](../../schematic_scripts.md) point to the limit, and
[layout_coverage.md](../../layout_coverage.md) gets a row for device classes
(thin-oxide only, per PDK) beside deep n-well's. Each later step updates that
row and [layout.md](../../layout.md)'s line.

## Steps

Each step is one pull request or a short series, and leaves every existing
layout drawing as it did.

0. **Docs.** State the limit where a class is chosen, and the coverage row. No
   behaviour changes.

1. **The format, the views and the refusal.** `MosMarker` and `MosClassLayout`
   in `LayoutRules`, with `core`'s entry in both descriptors; `Tech::under`,
   `Tech::of_class` and `Tech::marker_space`; the checks of the two lists where
   `Tech` is built; the one predicate of drawable classes, the entries that name
   no marker, read by the rows' refusal (with the PDK and the classes that its
   rows draw in its message) and by the ledger; the test of a marker's figures
   against the ledger and the inventory test, both against a fixture descriptor
   with markers, which a test varies in memory as the native rows' tests vary
   one today. A class whose entry names a marker is still refused: nothing can
   draw markers yet. Both descriptors change, and what that reruns is measured
   ([above](#what-each-step-reruns)).

2. **The deck's readings.** Hand-drawn GDS fixtures in the DRC package's tests,
   on the pinned foundry deck. Each states the whole set of outputs that it
   expects, at the figure and one grid step short of it. Where a rule cannot be
   reached without breaking another, the set names both, so that no fixture
   claims to show a rule alone when the deck cannot:

   - DV.3, DV.6 and DV.8, each alone at its figure; one step short, DV.6's
     fixture gives DV.6, and a COMP that crosses the band gives DV.6's
     partial-overlap output beside DV.7's;
   - a poly bridge across a band (PL.9, with DV.8), and an n-well with a PMOS of
     each class (DV.9);
   - PL.5 by its selector, in both directions, each with its set at the figure
     and one grid step short:
     - poly under a band beside COMP outside it. With the COMP at DV.3's 0.24 µm
       from the band, the poly must stand 60 nm from the band's edge to be 0.30
       µm from the COMP, which breaks DV.8. So the set at 0.30 µm is DV.8 alone,
       and at 0.295 µm it is DV.8 with PL.5a_MV and PL.5b_MV, which are one
       operation under two names;
     - poly outside a band beside 6 V COMP. At 0.10 µm from the COMP the band
       cannot enclose that COMP by DV.6's 0.24 µm and stay clear of the poly, so
       the set at 0.10 µm is DV.6 alone, and one step nearer adds PL.5a_LV and
       PL.5b_LV;
   - the wells: the package's existing NW.2 fixtures already straddle each
     column's figure for two wells of one column; added are one well under a
     band and one not, on one net and on two, with the band's edge at the well's
     and beyond it;
   - DF.16 and DF.17 between a diffusion of one column and a well of the other.

   These expectations are readings of the deck's source, which this step is
   there to confirm or correct. It can run beside step 1. Where a fixture shows
   the deck asking more than the design's figure, the design's figure grows
   before step 3.

3. **The bands and the placement by class,** on the fixture descriptor, whose
   MOSFETs the tests build from the same varied descriptor: the bands' assembly
   with their edges, their bounds in placement's check and in the lowering's
   constraints, the views in the rows' construction and checks, the one lookup
   in `facing`, `within_reach` and the seam table, `finish`'s passes, its end
   cap's reading and its check. The fixture descriptor has a class of one
   marker, a class of two, one of which the first shares, and a class of a
   marker of its own. What the step draws is the classes whose every marker
   stands over the whole run and whose figures are the larger of their markers'.
   gf180mcuD's 6 V and 5 V classes are of that kind, and SKY130's low-threshold,
   high-threshold and 5 V ones appear to be, which their own steps confirm; the
   native devices are not ([Left for later](#left-for-later)). Each field that a
   marker may change gets its reader here, or stays refused. With this step the
   predicate becomes every class with an entry, for the rows and the ledger
   together. No shipped descriptor names a marker yet, so no block draws one.

4. **gf180mcuD's thick oxide.** The `dualgate` layer, its marker and the
   `thick_oxide` entry, with the ledger's answers and what the descriptor's
   change regenerates and reruns, and a fixture package that draws thick-oxide
   frames through the three decks, both LVS and extraction
   ([Acceptance](#acceptance)).

5. **A specimen through its spec.** A small circuit with both classes (a
   thick-oxide transmission gate with core drivers, say) as a framework test
   with a bench and a spec: its spec before and after layout, its whole sign-off
   table. This is the first ngspice run of a thick-oxide device that the survey
   knows of, and the first layout whose voltage, tap distance, device sizes and
   stress lines read `thick_oxide`.

6. **Runs of classes within a frame.** Its own design note first, as above:
   [Step 6 design](#step-6-design-runs-of-classes-within-a-frame), below.

## Acceptance

Compatibility:

- Every layout golden in the tree is unchanged after each step. Steps 1 and 4
  regenerate the stored requests and identities of the PDKs whose descriptors
  they change, and report what reran with every result and table the same; steps
  2 and 3 leave every stored request and report byte-identical.
- No class's name is in the rows' code or the ledger's after step 1: a fixture
  descriptor whose unmarked class is named otherwise draws it, and one with no
  entry draws none.
- On sky130A, a `thick_oxide` row is refused with a message that names sky130A
  and the class that it draws. After step 1 a fixture descriptor's class whose
  entry names a marker is refused too; after step 3 it is drawn.

The deck's readings (step 2): each fixture gives exactly the set of named
outputs that it states, at the figure and one step short. A rule that the deck
can show alone is shown alone; one that it cannot is shown with its stated
co-findings.

The placement by class (step 3), on the fixture descriptor:

- **Each lookup, by placed shapes.** For each least space of the table under
  [Between frames](#between-frames-and-between-cells), two frames given as
  placed shapes, each with its class and one facing pair between them, go
  through `facing` and through the lowering's guard and solve, and stand at
  exactly that figure. These are not frames that the rows would draw: a drawn
  frame's band keeps some pairs further apart than their own figure. The seam
  table is tested apart, by `seams::space` with the layers present given
  outright, as its test against the ledger gives them today: two bare wells
  carry no marker for it to find, and a band beside them would bring the other
  pairs back. Its expected values are its own, since it folds the layers that
  share a GDS layer and takes the largest: at a seam with a marker present, an
  n-well keeps 0.60 µm from a tap as from diffusion, both COMP, where `facing`
  tells 0.16 from 0.60.
- **Whole frames, by what sets their gap.** A marked frame beside a base frame,
  and beside another marked frame, drawn by the rows with no gap stated, stand
  at the largest need of their facing pairs as the rows finally stand, which the
  test computes from the lookup and names, with the frames' envelopes' floor of
  no gap and the grid's step counted; by native placement and again after a
  lowering's solve, in a fixture whose routing leaves that least attainable.
- Two base frames stand where they do today.
- **The band.** A marked frame's band holds its contributors at their enclosures
  after a solve that moves each row in turn, for a plain frame, a frame with a
  guard ring, and a ring around a ring whose rows the solve moves unevenly; and
  native placement, run again on the solved gaps, gives the band that the solve
  read. Each bound's slack is recorded.
- **The bounds, where one binds.** Two fixtures, on a fixture descriptor whose
  poly enclosure is large enough for a second row's poly to reach past the
  bottom row's band edge. In the first, the rows as stacked break the bound, and
  placement refuses the frame, naming the row and the shape. If step 3 comes to
  raise a row in the stacking instead, that fixture shows the row raised, and
  the refusal is shown on placed shapes that break the bound. In the second, a
  request built by hand, as the lowering's tests build one, starts from a legal
  placement with a free gap whose ordinary floor is below the bound and whose
  distance is at or above it: a solve asked to narrow that distance stops at the
  bound, and with the bound left out of the request the same solve narrows past
  it. That shows the constraint, and not incidental room, to be what holds. The
  bounds enter the lowering where its rows' gaps do (`row_places.rs`'s
  `gap_rows`), which a single stack and frames side by side both reach.
- A shape inside a band is held to no outside space: a marked frame's own poly
  and wells, nearer the band's edge than the outside figures, are placed and
  pass `finish`.
- **End caps.** A marked frame's gate with room is lengthened by G13, which the
  test asserts, and keeps the band's poly enclosure afterwards. At a stepped
  shared region that the rows draw, between two contactable fingers of nearly
  the same width, both gates' caps are lengthened. The refusal is shown on
  placed shapes, since the rows already draw a step's shoulder the poly space
  from the narrower gate, and lengthening a cap moves it no nearer: a shoulder
  placed nearer than that keeps the narrow gate's cap as it is. A base frame's
  gate whose end cap would grow to within the marker's space of a neighbouring
  band is left short of it. None is then found at fault by `finish`'s check.
- **The marker's check.** Each refused by `finish`: a band shifted so that it
  crosses a well's edge; and two bands of marker layers that no entry names
  together (C with A or B, of the fixture below) that overlap over no diffusion,
  poly or well.
- **Classes that share markers.** On the fixture descriptor, with a class of
  marker A, a class of A and B, and a class of C:
  - a frame of the second draws two bands, each at its own marker's enclosures
    and each around every contributor, and its rows are drawn at the larger of
    A's and B's figures where both change one. With A's diffusion enclosure the
    larger and B's poly enclosure the larger, the two bands' outlines cross, and
    the frame is placed, solved and passes `finish`;
  - a frame of the first beside a frame of the second keeps A's own space
    between their A bands, and each frame's shapes keep each of the other's
    bands' outside spaces;
  - a frame of the third beside either keeps the larger of the two layers'
    spaces from each of its bands, or the figure that a marker's `outside` gives
    of the other where the fixture gives one; held alike by `facing`, by the
    seam table and, as C is named with neither A nor B, by `finish`: at the
    figure each passes, and one grid step short `finish` refuses and the two
    placements move them out;
  - a frame of the second whose two bands cross, beside a frame of the class
    with no marker, keeps that frame's gates, diffusion and wells out of each
    band by its marker's spaces, the part of A's band that B's does not cover
    among them, as placed and after a solve;
  - `finish` refuses a gate under B alone, which is no class's, and takes the
    view under A for a shape under A alone;
  - the seam table, given A among the layers present, returns A's figures and
    none of B's; given both, the larger of the two;
  - two cells that state that they abut, one of the first class and one of the
    third, with margins chosen so that edge to edge their bands of A and C stand
    nearer than the two markers' space: placement refuses the edge-to-edge place
    and opens the gap to that space. As a control, the same two cells with
    margins that leave the space met are placed edge to edge;
  - a cell of the first class abutting a cell of the class with no marker, with
    margins chosen so that A's space to the other's poly sets the gap: placement
    opens it to that space, and with wider margins places them edge to edge.
- **The lists' checks**, made where `Tech` is built and so of a descriptor
  varied in memory too, refuse: two entries for one class; two entries of the
  same set of markers, two with none among them; an entry that names a class
  that the descriptor lacks, or a marker that the list lacks; a marker whose
  layer has no GDS mapping or shares its pair with another layer's drawing, pins
  or labels, that a passive's layout draws, that has no least space, that gives
  no space outside it to diffusion, taps, poly or n-wells, or that changes a
  figure, or gives a space outside it to a layer, that the list of admitted
  fields lacks: a metal's, a cut's or an implant's, an end enclosure, an
  n-well's width. They accept gf180mcuD's 55/0.

Drawing on gf180mcuD (step 4), every fixture drawn by the rows with no gap
stated:

- A thick-oxide frame alone, a thick-oxide frame beside a core frame, and two
  thick-oxide frames side by side pass the foundry deck, the own deck and the
  guidelines deck with no finding accepted, both as first placed and with the
  lowering's solve having placed them.
- Thick-oxide frames with a stepped shared region, a matched group, a butted
  tap, a series node drawn without a contact and a guard ring each pass the
  three decks, with G13 having lengthened their gates' free end caps where there
  is room, a stepped region's among them. The node's region stands at the
  marker's 0.40 µm, and drawn at the base 0.26 by the test's override it gives
  the guidelines deck's `PL.3b_MV`.
- A thick-oxide frame beside a core frame that holds a row of cells stands at
  the seam table's figures under the marker, and passes the three decks.
- Negative cases, each refused by `finish`'s check and by the foundry deck under
  the same rule, which shows that the two agree: a band moved so that diffusion
  crosses it, and so that its enclosure is one grid step short; a poly bridge
  across a band; a core PMOS in a thick-oxide well.
- A thick-oxide frame placed with the base view's figures in place of its own
  (the test's override) fails the foundry deck. Without this, a frame with
  incidental room would pass at either column.
- A layout large enough for the foundry's fill to put dummy COMP and dummy poly
  beside a band passes the decks after fill, on a mirrored block too, and on one
  of two frames whose fill is mirrored about each frame's own axes.
- A cell with a band, placed as a child beside a core cell, stands at the seam
  table's figures and passes the decks.
- LVS: the thick-oxide inverter matches in both LVS, and Magic and the foundry
  LVS deck each extract `nfet_06v0` and `pfet_06v0` with the schematic's sizes.
  The inverter without its band, and a core inverter under a band, are each
  refused by both.
- The change lists what it regenerated and reran, with every existing result and
  table the same.

Sign-off (step 5):

- The specimen passes its spec before and after layout.
- Its machine-readable reports hold the `thick_oxide` figure, not the `core`
  one, for each hazard that varies by class: the voltages' figures, the tap
  distance, the device sizes' bins, hot carriers and the stress estimate. The
  narrow poly's estimate stays the one figure for both columns, by its recorded
  decision.

The ledger and the inventory:

- `rules_test` passes with no `absent` answer that rests on Dualgate alone, by
  layer or by class, but those that name what else they need.
- The test of a marker's figures fails when a rule of the ledger with a
  differing 6 V figure is in none of its lists, and when a rule held elsewhere
  is no longer held (a class's drawn end region below DF.6's figure).
- The inventory test fails when a module outside its list reads a class-changed
  figure.

## What it changes of the decisions

- [rows.md](../../internal/decisions/rows.md): "Rows only draw core devices"
  becomes "Rows draw the MOSFET classes that the descriptor's layout rules give
  an entry", with the band, its edges and what it reserves for `finish`, the
  one-class row and frame, and the alternatives under [Not chosen](#not-chosen).
- [pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md): the layout
  rules' markers and the views under them, the classes' entries and `core`'s
  among them, the test of a marker's figures against the ledger both ways,
  Ledare's own space from a marker to a neighbour's poly and wells and between
  two markers, the ledger's drawable classes, and the Deferred entry on
  low-threshold devices, which then waits on descriptor data and runs within a
  frame.
- `docs/internal/decisions/routing.md`: frames side by side keep the larger of
  their two views' least spaces and a marker's spaces to what stands outside it,
  by the one lookup that placement, the lowering's guard and its solve share;
  the lowering holds a band's contributors inside it; the seam table's list,
  which sets aside "Dualgate's MV figures", takes them in where a marker is
  present.
- [layout_library.md](../../internal/decisions/layout_library.md): the relaxed
  figures are of the view's figures; nothing else of them changes.
- `docs/internal/decisions/signoff.md`: `finish`'s check of shapes against
  markers, and the foundry LVS fixture's class and controls.
- `third_party/drc/docs/decisions.md`: nothing changes; step 2's fixtures follow
  the package's independence.

## Risks

- **The deck's readings.** They come from reading the deck's code. Step 2
  measures each before step 3 rests on it. If the deck asks more, a figure
  grows; the design does not change.
- **Magic's extraction of Dualgate.** Its technology files name the 6 V cells,
  but nothing in this tree has run it. If Magic extracts `nfet_03v3` under
  Dualgate, extraction and LVS need the PDK's technology file patched, as
  `third_party/pdk` already patches it for other reasons. Step 4's first fixture
  finds out.
- **A silent 3.3 V figure.** A module that reads a changed figure from the base
  rules draws something that only DRC catches. The inventory and the behavioural
  fixtures are the guard, and the override test above shows that DRC does catch
  it.
- **The band through the solve.** The lowering's constraints hold a band's
  bounds by construction, placement checks them again afterwards, and `finish`
  checks the marker's geometry that results. The open point is a frame that
  placement refuses because a bound binds as first placed. None is expected on
  gf180mcuD; step 3 records the slack and adds the raise if one appears.
- **G13 under a band.** The merged reading of a cap's own diffusion is new code
  beside a check that every existing gate passes through. A strip under no band
  keeps today's path, so no existing cap should change, and the goldens show
  whether one does.
- **What step 4 reruns.** Every gf180mcuD block's extraction, LVS, reports and
  planning run again, and some simulations may. The results must not change; the
  step's cost is machine time, which it measures and reports.
- **The ledger's volume.** 116 answers change in one file, in the same change as
  the descriptor. Most are mechanical, and the test names each wrong one but the
  two by class.
- **No thick-oxide simulation is known to exist.** Model bins, corners or the
  stress estimate may surprise in step 5. They are independent of the drawing
  and can be found earlier with a schematic-only spec.
- **The code under step 3 moves.** Between this proposal's writing and its
  second reading two days later, [frame_fill.md](../frame_fill.md)'s steps
  changed `facing`, native placement, the placed frame's record and the
  lowering's guard, and [uncontacted_stacks.md](uncontacted_stacks.md) gave the
  rows a figure with a 6 V column. Each step here is read against main as it
  then stands, and the lookup takes in whatever `facing` then reads. The
  inventory names a new reader of a figure that a marker changes. A new figure
  of the descriptor's whose rule has a 6 V column, as that one was, is no test's
  to find: that reading finds it, and failing it the decks on step 4's fixtures
  do. A step of another proposal that changes those files should land before or
  after a step here, not across one.

## The user's decisions

Decided on 2026-12-06, each as the proposal recommended:

1. **Frames of one class first.** Runs of classes within a frame wait for step
   6\. Frames reuse what they already guarantee (their own wells, the placement
   that keeps them apart) and serve the request, and the harder boundary rules
   get a step with its own design. Until then a single-frame diagram cannot mix
   classes.
2. **SKY130's low-threshold classes follow gf180mcuD's thick oxide.** They are a
   marker with no changed figures, need runs within a frame (step 6), and give
   the preamplifier its SKY130 parameters. sky130A's thick oxide is of little
   use until a spec test can raise the supply
   ([Left for later](#left-for-later)).
3. **The specimen of step 5 is a framework test.** A sampler is the downstream
   project's to qualify, and a block in `blocks/` would need requirements that
   nothing here sets.
4. **Substrate taps in a thick-oxide frame stand inside the band**, drawn at the
   6 V figures. The rules permit either; inside keeps one view per frame and
   needs no room between the band and the taps.

Decided later the same day, on the reviewed design, which had kept `core`
implicit and given a class one marker of its own:

5. **The format that serves in the long run, over one that spares a change
   now.** No PDK package exists outside this repository, so nothing is protected
   by leaving today's descriptors as they are. `core` has an entry like any
   class, and no class's name is in the rows' code.
6. **Classes of more than one marker are designed now**, unless they could be
   added later without a clumsy format. They could not: a format of one marker a
   class with the figures on the class would have had to move the figures to the
   markers when the first shared marker came, which on gf180mcuD is its own 5 V
   class. So the figures are the markers', and a class names a set of them. What
   is designed is that format and the drawing of classes whose markers each
   stand over a whole run. The native devices need more than that, which is
   stated and not designed ([Left for later](#left-for-later)).

## Not chosen

- **The class as an argument of every rule lookup.** About 150 call sites would
  each need a class that most of them do not have, and a site that passes the
  wrong one, or a default, reads a legal but wrong figure.
- **The column from geometry everywhere, as the decks read it.** The rows choose
  their pitches before any marker is drawn. Geometry decides the view only in
  `finish`, where the shapes exist.
- **A whole second `LayoutRules` per class.** It repeats the metals, cuts and
  every single-column rule, which then drift.
- **`core` left implicit, with entries only for further classes.** It spares
  both descriptors a line and one regeneration of every stored request, and
  keeps a class's name in the rows' code and the ledger's for good. No PDK
  package outside this repository exists to be spared the change
  ([decision 5](#the-users-decisions)).
- **A class's figures on its entry, and one marker of its own for each class.**
  It reads well for gf180mcuD's 6 V class alone. Its 5 V class, Dualgate with
  V5_XTOR, would repeat every 6 V figure, share a marker that the format said
  was one class's, and need `finish` to tell a class from flat shapes, which it
  cannot. The decks select by marker, and so does this format
  ([decision 6](#the-users-decisions)).
- **The 6 V well space as a `seam_spaces` entry with `when`.** Frames side by
  side do not read the seam table, and a list of entries can leave a figure out;
  the larger of two views cannot.
- **Each deck's own selector per rule in Ledare** (0.10 µm from a core gate to a
  6 V diffusion, a well space that depends on where the band's edge lies, no
  DF.16 between a diffusion of one column and a well of the other). The first
  saves no area that the band's own spaces leave. The other two may: the larger
  view's figures can set a gap between frames that the deck does not ask, which
  step 4 measures. All three would rest the layout on the details of one deck's
  code.
- **A marker's outside spaces as pair rules of `LayoutRules.rules`.** A pair
  rule holds between any two shapes of a cell. Nothing reads one between a band
  and its own contents today, but nothing in the format says that it must not,
  and the first reader that did would push a band's own poly out of it.
- **A band's edge proven to be the outer rows' alone.** It would spare the
  lowering's constraints, at the price of an argument about each PDK's
  enclosures and least widths that a ring around a ring already strains.
- **Admitting a class as soon as its entry exists.** Between the format and the
  drawing, a class whose entry names a marker would be drawn without it, as the
  wrong device.
- **The 6 V figures for every device on gf180mcuD.** One column again, at the
  cost of area in every core block and of every golden.
- **A statement in the layout that names a frame's class, or draws the marker.**
  The class is the schematic's. A second statement can only disagree with it,
  and a hand-drawn marker is found wrong by DRC.
- **The `dualgate` layer in the descriptor before the rows draw it.** The layer
  makes its rules apply to the ledger at once, so its answers would name a
  drawing that does not exist yet, behind a flag that the ledger does not read.
- **Only the docs.** It answers the report's second half and leaves the
  descriptor naming classes that no layout can use.

## Left for later

- **sky130A's `thick_oxide`.** An `hvi` layer and marker with the high-voltage
  figures (diffusion, the well's enclosures, the wells' 2.0 µm), and four things
  that this proposal does not settle: a butted tap's 0.7 µm under `hvi`
  (hvdifftap.16), which needs a floor of its own in the butting's drawing or the
  technique refused there; the room that the computed `hvntm` needs, checked
  against the mask as derived and not by one figure; the 0.7 µm that the
  package's deck asks between an `hvi` edge and an n-well's where the two do not
  coincide (hvi.5), where a band here takes its wells in with no enclosure of
  its own; and the fill's 430 nm guard band inside a well with thick-oxide
  diffusion, which the fill's format gives one figure per boundary today. The
  high-voltage wells' check then passes a well under `hvi`, as its decision
  foresaw.
- **Low-threshold and high-threshold classes on sky130A** (`lvtn`, `hvtp`): new
  device classes in the descriptor, a marker each, and
  [decision 2](#the-users-decisions).
- **A supply of another class.** A block of 5 V devices at 5 V needs a
  condition's supply and its cap taken from a class that the use names. It
  touches the conditions, the lifetime checks and the views, and is a proposal
  of its own.
- **Deep n-well and isolated NMOS**, which is what removes a bootstrapped
  switch's V_GB finding, and with them the 6 V figures of the LVPWELL and DNWELL
  rules.
- **Bipolar transistors.** A new device kind: neither descriptor has a class,
  and the layout is a cell of fixed geometry rather than a row.
- **Bent gates.**
- **GF180MCU's 5 V devices** (Dualgate with V5_XTOR, 0.6 and 0.5 µm gates): a
  marker for V5_XTOR and an entry, in the format and the drawing as they stand.
- **The native devices** of both PDKs. The two messages take them with fields
  added, not changed; the drawing and the choice of figures do not, and need a
  design:
  - which rows of a run a marker covers, and in how many shapes, as NAT may
    cover neither an n-well nor two diffusions on different potentials and so
    may stand around each device, where step 3 draws one band a marker over the
    run;
  - a containment of one marker by another of its run (NAT.8);
  - a figure that holds under one combination of markers and not another
    (SKY130's lvtn.4b), where step 3 takes the larger of the markers' figures;
  - a layer that tells two devices apart without changing a rule of the rows'
    (`areaid.le`, which the PDK's LVS takes for SKY130's 3.3 V native device and
    whose absence for its 5 V one).
- **Passive rows and rows of cells in a frame with a marker**, and **merging two
  bands** nearer than the marker's space.

## Step 6 design: runs of classes within a frame

Written on 2026-12-09 against main `5cb16d20f`, once steps 1 to 5 had landed,
for review before any of it is built, and revised the same day after four
reviews. Built in one pull request on the same day: gf180mcuD's fixtures are
ledare/tests/mixed_frame_test, and the specimen in one frame
ledare/tests/thick_oxide_specimen_test's `pass_gate_one_frame`. It settles what
[Later, runs of classes within a frame](#a-row-is-of-one-class-and-a-band-stands-over-a-run)
left to this step: which band a tap row between two classes belongs to, how a
class whose markers keep no wells of their own shares a well, and what holds the
gaps between runs through the lowering. The rest of the design above stands.

### In brief

- A transistor row stays of one class. A frame may hold rows of several.
- Every row stands under a set of markers: a transistor row under its class's, a
  tap row under those that the transistors on both sides of it share. A marker's
  band stands over each run of consecutive rows under it, so a band is a
  marker's, not a class's.
- The rows of one connected n-well stand under the same markers with
  `own_wells`. Two PMOS rows that differ in them need a row outside wells
  between them, as two bulk nets do today.
- Each row is drawn by the view under its markers. Two rows that face each
  other, in one frame or in two, keep each figure at the larger of their views'.
  A well keeps the largest of its rows' views'.
- What a band keeps from what stands outside its run, what a shared well keeps
  of its rows, and in a mixed frame the space between two wells, are bounds
  between two rows. Between neighbours each is part of their gap's least.
  Between rows further apart, each is a bound beyond a neighbour, raised by the
  stacking and, where the leasts don't hold it, given whole in `Rows.beyond`, as
  a passive row's is today, so that the lowering holds it and lets the gaps
  between its rows trade. `Rows.marker_bounds` keeps step 3's bounds alone.
- A frame of one class records it as now. A frame of two or more records each
  row's markers and the rows whose views its wells and rings' taps are read by,
  and the lowering and `finish` read them before any mixed frame is placed.
- `finish` changes in one check, read band by band: an n-well across a band's
  edge is refused outright only where the band's marker has `own_wells`.
- No descriptor changes. A frame of one class places as it does now, byte for
  byte, so every layout, golden and stored request in the tree stays as it is.

### Rows, their markers and their runs

**A row's markers.** The rows of a frame, from the top down, form units:

1. A ring that no other ring surrounds, from its top tap row to its bottom tap
   row, with the ring that it surrounds where it is a ring around a ring, is one
   unit. Every other row is a unit of its own.
2. A ring unit surrounds at least one row of transistors, and stands under their
   class's markers (`MosClassLayout.markers`, sorted; none for the class whose
   entry names none); a transistor row stands under its class's. A ring whose
   transistor rows are of two classes is refused, and so is a ring around tap
   rows alone, which native placement leaves no row for its columns to stand
   beside (`native::ringed` passes `rings::of` none, which fails today without a
   word of its own), and a ring around such a ring
   ([Refusals](#refusals-in-step-6)).
3. A tap row outside rings stands under the markers that the nearest transistor
   units above and below it both stand under, or under those of the one where it
   has one only. For a tap row in a well (`ntap`), these are the nearest
   transistor units with a row in its own connected well
   ([Wells](#wells-in-a-mixed-frame)); for one outside wells (`ptap`), the
   nearest in the frame.
4. Every row of a unit stands under the unit's markers.

A tap row is thus under a marker only where the transistors beside it are, and
never splits a run of one class: thick NMOS, `vss` taps, thick NMOS is one run.
In a frame of one class every row stands under its class's markers, and every
band is step 3's.

Rule 3's "in its own well" matters at a well's edge. Thick PMOS, `vdd` taps,
core NMOS gives the taps Dualgate, from the PMOS in their well, where the
nearest transistors on both sides share no marker. Their well is Dualgate's to
the decks (DV.9), and so must its taps be.

**Runs.** A marker's runs are the longest sequences of consecutive rows of the
frame that stand under it. Each run gets one band of the marker. The runs of two
markers may coincide (a class of two markers, as in step 3), nest, overlap in
part, or stand apart:

| Rows, top down | Bands |
| -- | -- |
| `{A}`, `{A, B}` | A over both rows, B over the second |
| `{A}`, `{A, B}`, `{B}` | A over the first two, B over the last two, overlapping over the middle row |
| thick, core, thick | two Dualgate bands, DV.2's 0.44 µm apart or more, the core row DV.3's 0.24 µm from each |
| `{A}`, `{C}` | A over the first, C over the second, `Tech::marker_space(A, C)` apart |

A band over each marker's run is chosen over a band over each class's run. By
class, `{A}` beside `{A, B}` would give two bands of A edge to edge, which must
merge (left for later) or stand A's own space apart. On gf180mcuD that would
stand a 5 V row (Dualgate with V5_XTOR) two of Dualgate's enclosures and DV.2
from a 6 V one, 0.92 µm of diffusion at least, where the deck asks one Dualgate
over both: the decks select a rule's column by the markers over a shape, not by
a class. By marker, each gate still stands under its class's markers, since a
row outside a run keeps the marker's outside spaces from its band, so `finish`'s
check that a gate's markers are some entry's holds as before.

**A band's contributors** are its run's, as step 3 has them for a frame's:

- the run's diffusion, with butted taps, and its taps, by the marker's diffusion
  enclosure;
- their poly, by the poly enclosure and the relaxed end cap's growth, each poly
  shape's growth by its own row's view;
- the columns, taps and annulus of a ring unit in the run, by nothing more;
- each connected n-well all of whose rows are the run's, by nothing more.

A connected well that holds rows of the run and rows outside it is no
contributor and crosses the band. Only a marker without `own_wells` can have one
([Wells](#wells-in-a-mixed-frame)). Whether a well crosses a band is read from
the rows, which of them stand in it and which under the marker, never from where
the shapes happen to stand at some placement. Implants are not contributors, as
before.

**A band's edges** are step 3's with the run in place of the frame. The bottom
edge is set by the run's bottom row and the top edge by its top row, each at the
constant that reaches past the contributors whose edge that row sets, rounded
outwards to the grid. Across, the band spans its run's contributors and is
widened about them to the marker's least width.

Up and down, it is made tall enough at the run's least span, read from the run's
own rows alone: its rows stacked by themselves with no gap stated, by the rules
between neighbours (each figure the larger of their views') and a new well's
space from the last well below where both wells are the run's, and by no band's
bound. Every placement of the frame keeps those same constraints between the
run's rows, so its outer rows stand at least that far apart, and the band is at
least its least width wherever the rows stand. The span of the whole frame
stacked with no gap stated would not do: a raise from outside the run (a new
well's space from a well below it) can widen the frame's stack between two of
the run's rows, and a later raise of the lower of them, which no gap's least
forbids, narrows it again. The run's span reads no band's edges, so the edges
don't depend on the bounds that they set. In a frame of one class the run is the
frame, and its span is step 3's.

The contributors' edges are each a row and a constant that no gap changes: a
row's own diffusion, taps and poly; a well span's edges, at its first and last
rows ([Wells](#wells-in-a-mixed-frame)); a ring's column taps, from its tap
rows' diffusion; an annulus's sides and caps, from its tap rows, grown outwards
to the well's least width. So are the band's edges, and native placement, run
again after a solve, computes the same bands. What a placement does move (an
implant's edge where it meets the other implant halfway or is cut at gate
contacts or ring columns, and set by a neighbour of the other implant; how many
contacts a ring's column holds in each span) is on no layer that a band reads.

**Rings** are units. A ring around rows of one class is drawn by that class's
view, and its columns, taps and annulus are contributors of the bands of that
class's markers, which may reach past it over rows of the class above or below
it. Rows of another class outside the ring keep the band's outside spaces from
it, as from any band. Where a ring's column and the rows beside it are one in a
well and the other not (`rings::gap`: a ring of a well's taps around a ring of
the substrate's, or the substrate's around a well's ring), the n-well's
enclosure of the side in it and its space to the side outside it are the
connected well's figures ([Wells](#wells-in-a-mixed-frame)), which rows outside
the ring that share its well can raise: a `{A}` ring around a ring whose annulus
joins the well of a `{A, B}` PMOS row outside it stands its columns where B's
n-well figures put them, not A's alone. The rest of the column's placement reads
the ring's class's view.

**Passive rows and rows of cells** stay refused in a frame that holds a
transistor of a class with markers, as [Left for later](#left-for-later) has it.
Allowing them outside the marked runs would bring a passive row's bounds beyond
its neighbours (`stacking::beyond_passives`, `least_apart`'s `alone`) and a row
of cells' facing of every row below it (`faced`) into the stacking with the
bands' bounds, which neither was designed against. gf180mcuD's resistors under
Dualgate are other devices to its LVS. And a block puts its passives and cells
in a frame of their own beside the frame of its transistors.

### Wells in a mixed frame

**A connected well.** `checking` and `stacking` take a run of consecutive rows
in wells (PMOS rows and well tap rows) for one well. A ring around a ring whose
taps are a well's draws an annulus of n-well (`stacking::seconds`) whose sides
join its top cap to its bottom cap around the substrate's ring inside it, so
that the runs of rows in wells that hold its top tap row and its bottom tap row,
and with them any PMOS row that adjoins either outside the rings, are one n-well
on the mask. Step 6 calls that union a connected well, and reads it wherever
this note says well: in the rule below, a band's contributors and the readings
of a well's figures. `finish`'s checks find connected wells on the shapes
(`geometry::regions`), as now.

**The rows of one connected well stand under the same markers with
`own_wells`.** Where two of its transistor units (rule 1: PMOS rows, and rings
with a row in the well, a ring around a ring with an annulus among them) differ
in the markers with `own_wells` that they stand under, the rows' checks refuse
the lower of the first such pair, at its first row of transistors, naming both,
their classes and the markers that differ:

> MP1 is a thick_oxide device and MP2 a core device, whose rows would share an
> n-well, and dualgate keeps its PMOS in wells of their own; put a row outside
> wells between them, an NMOS row or a substrate tap row, and give each well its
> taps

So thick PMOS, `vdd` taps, core PMOS is refused, and so is a core PMOS row right
above the annulus of a ring around a ring of thick NMOS, its well joined to the
annulus. Thick PMOS, `vdd` taps, `vss` taps, core PMOS, `vdd` taps places two
wells, each with its taps: the upper `vdd` taps under Dualgate (rule 3, from the
PMOS in their well), the `vss` taps and the lower `vdd` taps under none. `{A}`
PMOS beside `{A, B}` PMOS, where B has no `own_wells`, share a well. A well's
tap rows take their markers from its transistor units (rule 3), so they agree
with them by construction.

This is how the rows already treat two bulk nets in one run of wells
(`checking::bodies`, "put a row that isn't in a well between them"), and the
same reasons hold. A break in a run of wells with nothing in it would leave a
well tap row beside it in either well by no rule that the block states, and the
rows would have a second way of ending a well beside the row outside wells. The
two wells must stand the larger of their figures' well space apart (NW.2b's 1.7
µm on gf180mcuD), which a row outside wells often fits in; it adds height where
its own height and rail, its implant's reach, a band's outside spaces or a tap
distance ask more than that space, which the fixtures record. The rows' checks
of wells and taps (`bodies`, `reach`, a well's taps needing a PMOS row in their
well) and `stacking::wells` are otherwise unchanged: no class ends a run of
wells, only a row outside wells does, as now.

**A well's figures** are, figure by figure, the largest that the views of its
rows give. `Tech::under` puts a marker's figure in place of the base one, and
`Tech` doesn't refuse a marker's figure below the base (only the repository's
ledger test holds its descriptors to that), so the view under the union of the
rows' markers is not their largest. Wherever this note takes the larger of
several views, it reads each figure under each distinct view and takes the
largest. In a frame of one class, a well's figures are its class's view's.

**A well's pieces and their edges.** A connected well is drawn in pieces, each
with edges of its own, as now: a well span over each run of consecutive rows in
wells (`stacking::well_spans`), and an annulus's four pieces
(`stacking::annulus`). A span's bottom edge stands at its first row, past that
row's diffusion or taps by the connected well's enclosure of them, and its top
edge at its last row alike: each fixed relative to its row, as now, the
connected well's figures in place of the row's own. An annulus's pieces keep
their edges as now, each by a tap row of its ring, grown outwards to the well's
least width, at the connected well's figures; on gf180mcuD, the one shipped PDK
that draws an annulus, a second ring's tap is 2 µm wide (`SecondRing.width_nm`),
so no annulus grows there.

A connected well whose rows stand under one view is drawn as today, each of its
rows inside its span as now. In one whose rows stand under two views or more,
each other row `k` of a span must stand inside that span's own edges by the
connected well's enclosure of its diffusion or taps, which a row nearer the
span's end than the end row's enclosure would not: a bound of the fourth kind
([The stacking](#the-stacking-of-a-mixed-frame)), between row `k` and each of
its span's end rows. It reads the span that holds the row, never another piece
of the connected well: a PMOS row below the lower tap row of a ring around a
ring stands inside the span that the two share, whose top is that tap row's and
not the annulus's far cap. Across, a frame's wells reach past its rows' extents
by the largest enclosure that any of its rows in wells asks under its connected
well's figures, as they reach by the frame's largest today.

**A well's exterior.** Every rule from a well to what stands outside it reads
the connected well's figures, each beside the other shape's views:

- a new well keeps from the last well below the larger of the two connected
  wells' n-well spaces. In a frame of one class the stacking folds that space
  into the gap below the new well's first row, as now (`stacking::stacked`,
  which reads `tech.space("nwell", None)` today). In a mixed frame it is a bound
  of the fifth kind, between the last well's top row and the new well's first,
  given whole ([The stacking](#the-stacking-of-a-mixed-frame));
- the gap between a span's end row and the row outside it (`active_gap`) is the
  connected well's enclosure of that row's diffusion, which is where the span's
  edge stands, and the n-well's space to the other row's diffusion under the
  larger of the connected well's figures and that row's view; beside a ring
  around a ring's outer tap row, the annulus's edge as drawn;
- the bands' bounds read the pieces' edges as drawn.

So a well tap row at the end of a well shared with `{A, B}` rows keeps B's
n-well figures from the row beyond it, though it stands under A alone.

**The tap distance** reads the same wells, in a mixed frame. Native placement's
`taps::drawing` and its least placement (`least_measured`, which reads
`stacking::wells` alone today, and whose wells' edges must be rows') take every
piece of `stacking::edged`'s wells, the spans and the annuli, each edge an
annulus's tap row sets mapped to that row, as native placement maps them for
`Rows.edges` already. `least_measured` places the rows at `Rows.least`
([below](#the-stacking-of-a-mixed-frame)), with no bound beyond a neighbour
raising a row. Where one is given whole, that least placement stands its rows
nearer than it allows: wells of rows 0 and 2 whose space asks 600 nm, a row
outside wells between them and each neighbour's least 200 nm, stand 400 nm apart
there, while a placement stands them 600 apart or more, its gaps 300 and 300, or
400 and 200. That least placement is the same whatever the gaps stated, as
`least_measured`'s cache key, which leaves the gaps out, has it. The reaches
measured there are constraints that the lowering holds, and they suffice without
being exact: each keeps a row within its limit of the tap rows that held it at
the least placement, wherever the gaps stand, as every placement keeps each gap
between them at least its least. Where one tap row held it alone, every point of
its diffusion stays within the limit of that tap row's contacts; where two held
it together, neither alone holding the whole row, each point stays within the
limit of the nearer of the two that reach it, as the module measures a row held
from both sides (rows.md, "A row's taps hold it within its devices' tap distance
..."). A placement that spreads the gaps otherwise, 300 and 300 where another is
400 and 200, may bring another tap row nearer than the one that held the row
there; the module, measuring the rows again, reads the nearer, and the solve
still holds the first reach. A well nearer than at any placement only lowers a
step's limit (rows.md, "As a lowering spreads the rows, ..."). A frame of one
class reads its wells and its least placement as now, its annuli no part of its
tap distance's reading, which is left for later.

**Markers without `own_wells`.** A class whose markers all lack `own_wells`, as
SKY130's low- and high-threshold classes would, shares wells with `core`:

- A PMOS row of such a class and a core PMOS row on one body net may stand in
  one well, drawn across both, at the largest of their views' figures.
- Such a marker's band takes a connected well as a contributor only where all of
  the well's rows are in its run. In a frame of that class alone, as in step 3's
  frames of the fixture's class of A and B, the wells are the band's and inside
  it. A well shared with rows outside the run crosses the band, and is neither
  inside it nor outside.
- `Tech` requires a space outside a marker to n-wells only where the marker has
  `own_wells`. One without may give one, which is then held from every well that
  does not cross its band, the only kind that can stand outside it.
- `finish`'s check of a well across a band's edge, the third of `mos_markers`',
  decides it band by band, for each connected component of a marker's bands that
  a connected well touches and isn't covered by. It refuses every such well for
  a marker with `own_wells`, as now. For a marker without, it refuses one only
  where the marker gives a space to n-wells and the well holds no diffusion or
  taps that this band covers: a well of rows outside the band's run, in its
  outside space. A well shared with a run's rows holds their diffusion under
  that run's band, and passes there, though it is still refused at another band
  of the marker that it clips holding nothing under it; and where the marker
  gives no space to n-wells, no well across its bands concerns it. Every well
  across a band, refused or not, is still recorded against the bands that it
  touches, so that the check of outside spaces, the fourth, excuses all of its
  rectangles from those bands alone and holds them to every other band of the
  marker. DV.9's check, the seventh, reads markers with `own_wells` alone
  already.
- `facing`, the lowering's guard and the seam table read
  `Tech::marker_space(m, "nwell")`, which is 0 where a marker gives no space to
  n-wells, and keep nothing between such a band and a well.
  `relaxed_room::marker_blocked` holds an enclosure of poly, diffusion and taps
  alone, and keeps a shape outside a band by `marker_space`; no pass of `finish`
  grows a well.

Where a marker has `own_wells`, every row of a connected well with a row under
it stands under it too (the rule above, and rule 3), so its wells lie within its
runs and are its band's contributors, the check of crossing holds as in step 3,
and DV.9's check is unchanged.

**What SKY130's markers ask of this.** The DRC package's own deck codes them
(`third_party/drc/sky130A/sections/magic_lvtn.drc`, `magic_hvtp.drc`):

- lvtn.3a and hvtp.4 keep LVTN and HVTP 0.18 µm from a gate of another class,
  and lvtn.3b LVTN 0.235 µm from a PMOS gate in its source and drain direction:
  a space outside the marker to poly, which Ledare holds in every direction and
  from all poly;
- lvtn.4b: LVTN encloses its gate by 0.18 µm, a poly enclosure;
- lvtn.9: LVTN stands 0.38 µm from HVTP and doesn't overlap it, each one's space
  outside it to the other;
- no rule relates either to an n-well but lvtn.10, below, and none keeps 1.8 V
  PMOS of two thresholds out of one well: so neither has `own_wells`, and
  neither needs a space to n-wells.

lvtn.10 asks an LVTN that lies inside an n-well to stand 0.38 µm within the
well's edges that it doesn't coincide with. That is a rule between a band and a
well that holds it, which the format does not describe. A frame of the
low-threshold class alone never meets it, as its band covers its wells. A band
in a well that it shares with core rows lies inside it. The SKY130 step adds the
figure with its reader in the band's assembly (the band widened across to its
well's edges, say, and its ends at the well's or 0.38 µm within it) before
sky130A's descriptor names `lvtn`. Until then step 6 draws classes without
`own_wells` on the fixture descriptor alone, as step 3 drew every class with
markers.

### Tap rows between classes

Each tap row is drawn by the view under its markers (rule 3). Its gap to each
neighbour is the pair's ([The stacking](#the-stacking-of-a-mixed-frame)): each
figure of the rules between them at the larger of their views' (a well's figures
for a row in a well), and the bounds that each band holding one of them and not
the other gives between them.

| Rows, top down | The tap row's markers | What sets its gaps |
| -- | -- | -- |
| thick NMOS, `vss`, thick NMOS | Dualgate | the 6 V figures, inside the band, as in step 3 |
| thick NMOS, `vss`, the frame's bottom | Dualgate, from its one neighbour | as in step 3 |
| thick NMOS, `vss`, core NMOS | none | above, the band's bottom edge (the thick row's diffusion past it by DV.6, or its poly by DV.8 and the cap's growth, whichever reaches further) DV.3's 0.24 µm from the tap, and the larger view's DF.3a, 0.36 µm, from the thick diffusion; below, the 3.3 V figures |
| A NMOS, `vss`, C NMOS | none | above, A's spaces outside it; below, C's; and the two bands `Tech::marker_space(A, C)` apart |
| thick PMOS, `vss`, core NMOS | none | above, the band's bottom edge (the thick well's, which is its contributor, or the poly's past it) 0.24 µm from the tap, and DF.17's 0.16 µm from the well under its figures; below, the 3.3 V figures |
| thick PMOS, `vdd`, core PMOS | refused | the two PMOS rows would share a well |
| thick PMOS, `vdd`, `vss`, core PMOS, `vdd` | the first `vdd`: Dualgate; `vss` and the second `vdd`: none | the first `vdd` inside the band, which ends at the thick well's edge; the `vss` taps the band's 0.24 µm and the well's DF.17 from them; the core well 1.7 µm, the larger of the two wells' spaces, from the thick well |
| core PMOS, `vdd`, low-threshold PMOS, in one well | none | below, the low-threshold marker's space to taps; the well crosses its band |

### Views in the rows' code

The frame's class gives way to each row's in the table under "A class's rules
are a view" above:

| Code | View |
| -- | -- |
| A transistor row's construction and checks: `devices/mos.rs`, `rows/building.rs`, `rows/uncontacted.rs`, native placement's `check_frame_widths` and its check of butted rows | the row's class's |
| A tap row's drawing (`mos::tap_row`) | the view under the tap row's markers |
| A ring's columns and annulus (`rows/rings.rs`, `stacking::seconds`) | its unit's class's; the n-well's enclosure and space between a column and the rows beside it (`rings::gap`), and the annulus, at its connected well's figures |
| Two neighbouring rows' gap (`stacking::least_gap`: `rules_gap`, `active_gap`, `tap_array_gap`) | each figure of a rule between their shapes the larger of the two rows' views' (a row in a well reads its well's n-well figures); how far a row's implant reaches past its diffusion, its own |
| A new well's space from the last below | the larger of the two connected wells' figures |
| The wells' drawing (`stacking::wells`, `well_spans`, `stacking::seconds`), and in a mixed frame the tap distance's reading of it (`rows/taps.rs`, `drawing`; `native::least_measured`), annuli included | each connected well's figures, each span at its end rows and each annulus piece at its tap row; across, the largest of the frame's rows in wells |
| The tap distance's limit (`rows/taps.rs`, `Tech::tap_distance`, `tap_limits`) | the transistor row's class, as now |
| A band's assembly, its bounds | its marker's enclosures and spaces; a poly contributor's cap growth by its row's view |
| Frames side by side, the guard, the seam table | [A mixed frame beside others](#a-mixed-frame-beside-others) |

A frame of one class gives every row its class's view, so each of these reads
what it reads now. `marker_figures_inventory_test.py`'s entries for
`rows/stacking.rs`, `rows/rings.rs`, `rows/native.rs`, `rows/facing.rs` and
`routing/lowering/passes/row_places.rs` say which view each now takes.

### The stacking of a mixed frame

**The bounds.** Number the frame's rows bottom up, and let `o` be their offsets.
A run R of marker m, from row `b` to row `t`, has its band from `o[b] + βb` to
`o[t] + βt`, `βb` and `βt` the constants of its edges. Five kinds of bound
follow, each "row `u`'s offset at least `n` above row `ℓ`'s" (`ℓ < u`), each a
function of the rows alone, as the edges they read are:

1. **A shape outside a band.** Every shape that is neither R's nor a band, on a
   layer `L` to which m gives a space `σ = Tech::marker_space(m, L)` above 0,
   keeps `σ` from R's band. Above it, a shape whose bottom edge row `k` sets at
   `o[k] + c` gives `o[k] − o[t] ≥ βt + σ − c`. Below it, a shape whose top edge
   row `k` sets at `o[k] + c` gives `o[b] − o[k] ≥ c + σ − βb`. A shape is R's
   where it is a contributor of R or a connected well that crosses R's band, by
   the rows. Every other shape that the frame draws on such a layer is of rows
   above R or below it, so the edge that faces the band is set by a row outside
   R.
2. **Two bands apart.** The band of a marker m′, m itself included, over a run
   R′ that shares no row with R keeps `Tech::marker_space(m, m′)` from R's band:
   m's own least space where m′ is m (DV.2's 0.44 µm), and otherwise the space
   that either gives of the other, or the larger of their least spaces. With R′
   above R, `o[b′] − o[t] ≥ βt + space − β′b`. This holds for every two such
   bands, whatever stands between them. Two bands whose runs share a row overlap
   by construction and keep nothing.
3. **A contributor inside its band**: step 3's bounds, run by run, each between
   the run's outer row and the row that sets the contributor's edge.
4. **A row inside its well span**: in a connected well whose rows stand under
   two views or more, each row's diffusion or taps inside the edges of the span
   that holds it, by the connected well's enclosure of them, between the row and
   each of that span's end rows ([Wells](#wells-in-a-mixed-frame)).
5. **Two wells apart**, in a mixed frame: a new well's first row above the last
   well's top row below it by the two well spans' reaches past those rows and
   the larger of the two connected wells' n-well spaces, as the stacking raises
   it today. The rows between them are outside wells, so this bound is never
   between neighbours. A frame of one class folds it into a gap as now
   ([A well's exterior](#wells-in-a-mixed-frame)).

As the rows' own spacing does, the first two read edges, not rectangles: a shape
outside a band keeps its space up and down even where it stands clear of the
band across, as `rules_gap` keeps two rows' shapes apart whatever their x.

**How placement meets them.** Native placement (`native::finish_frame`) places a
frame in this order:

1. Its rows' markers (rules 1 to 4, `checking::row_markers`), the views under
   them, one `Tech` for each set of markers in the frame, and each well's
   figures.
2. Each row built by its view.
3. Each run's least span, from its own rows
   ([above](#rows-their-markers-and-their-runs)).
4. A provisional placement, the rows stacked by the rules between neighbours
   with the gaps stated, and the implants, wells, rings and their pieces
   assembled there, each shape with its edges.
5. Each run's contributors and the constants of its band's edges, each well
   piece's edges, and the five kinds of bound, from those shapes and edges and
   the rows' memberships, none of which depends on the provisional offsets.
6. The rows stacked again with the gaps stated. A bound between neighbours
   (`u = ℓ + 1`) is part of their gap, as a rule between their shapes is. A
   bound of the first, second, fourth or fifth kind between rows further apart
   is a bound beyond a neighbour: it raises row `u`, where `stacked` places it,
   to at least `o[ℓ] + n`, then on the grid, after the rules, as `stacked`
   raises a row for a passive row's bound beyond its neighbour
   (`beyond_passives`); the larger of two bounds on one pair of rows counts.
7. The shapes assembled again where the rows now stand, the bands added with
   their edges, and the bounds checked. A contributor outside its band (the
   third kind) is refused in step 3's words. A bound of another kind that fails
   is an assertion, as the stacking holds them.

A frame whose rows all stand under one set of markers has no bound of the first,
second, fourth or fifth kind. Its second stacking is its first, which the code
skips, its new wells' spaces are folded as now, and its placement is step 3's.

**How the lowering holds them.** A bound between neighbours reaches the lowering
in their gap's least. A bound between rows further apart must not: folded into
the gap below its upper row, as the stacking raises it, it would state a least
that a legal pinned gap breaks and widen a free gap where another below it has
room. With rows 0, 1 and 2, neighbours 200 nm apart at least and a band's bound
of 450 nm between rows 0 and 2, leasts of 200 and 250 would state a least of 250
that gaps pinned at 250 and 200, which hold the bound, break (a pinned gap is
held as placed, whatever its least), and would widen the upper gap to 250 where
a gap stated at least 300 below the middle row already holds it. And the
lowering's final solve floors every gap as placed (`row_places.rs`'s
`stated_gaps`) but a free gap between the two rows of a bound in `Rows.beyond`,
which it floors at its least and its stated least (`Rows::floors`, `bounded`),
so the gaps trade across `Rows.beyond`'s bounds alone. A new well's space from
the last well below, folded into one gap as the stacking raises it today, has
the same two faults.

So a mixed frame holds every bound beyond a neighbour by the one mechanism that
the lowering already has for one, a passive row's:

1. **`Rows.least` holds the rules between neighbours and the bounds between
   neighbours alone, whatever the gaps stated.** In a mixed frame,
   `stacking::least_apart` gives each gap's least as the rows stand with no gap
   stated and no bound beyond a neighbour raising a row (its `alone`), always: a
   function of the rows, as `least_measured`'s cache key (`native::least_key`,
   what the rows are placed of but their gaps) has it. The bounds beyond a
   neighbour are those of the first, second, fourth and fifth kinds between rows
   further apart; the fifth among them is no longer folded into a gap.
2. **Every bound beyond a neighbour that those leasts don't imply is given whole
   in `Rows.beyond`**, its reason naming the marker or the wells: each whose two
   rows, with every gap between them at its least, stand nearer than its least.
   A mixed frame takes none of the shortcuts by which `least_apart` gives a
   passive row's bounds: not `floors_hold`, which gives no bound and each gap as
   placed where the stated gaps' floors hold every bound, which would make the
   leasts depend on the gaps; nor the gaps as placed where they stand nearer
   than the leasts, which no rule folded into a gap does in a mixed frame. A
   bound that the final floors hold is given all the same, and the lowering
   needs nothing of it there: `Rows::needed` leaves out of the objective's
   levels each bound that the floors after the discovery hold.
3. **The lowering holds them as it holds a passive row's**, with no change to
   its code: its discovery and room (`least_gaps.rs`) and its solve
   (`row_places.rs`'s `gap_rows`) add each as a constraint between its two rows'
   offsets; `Rows::bounded` finds the gaps between its rows, which
   `Rows::floors` floors at their least and their stated least where free, so
   that they trade in the final solve too; `Rows::held_as_placed` holds the rows
   as placed to them; and the objective's levels hold the rows between a bound's
   two rows as near each other as they can stand, as for a passive row's.
4. **Native placement on the solved gaps** stacks the rows where the solve stood
   them: each gap is at least its least, each bound holds, so no raise binds,
   and it draws the solve's rows and the same bands.

In the example, the request holds leasts of 200 and 200 and `beyond`'s bound of
450 between rows 0 and 2, whatever the gaps stated. Gaps pinned at 250 and 200
hold the bound and their floors. A gap stated at least 300 below the middle row
leaves the upper gap at its least, 200, and the bound, which the floors then
hold, out of the objective's levels. With no gap stated, the solve may stand the
rows 250 and 200 apart, or 200 and 250, and holds 450 between rows 0 and 2
either way. For the wells' space, with rows 0 and 2 in wells that must stand 600
nm apart and the row outside wells between them 200 nm from each at least, a
placement may stand them 300 and 300 apart or 400 and 200, and the least
placement, from which the tap distance's reaches are measured, 200 and 200
([Wells](#wells-in-a-mixed-frame)).

`Rows.marker_bounds` keeps step 3's meaning and no other: each run's
contributors' bounds, run by run, by marker name, each marker's runs from the
top down, each run's in the order in which step 3 records a frame's, a pair of
rows given twice keeping the larger and its first place. They stay apart from
`beyond`, without its gap floors or objective levels, as step 3 chose: they are
expected to be slack, and the third kind refuses where one binds. In
`placed.proto`, their comment names a run's outer rows in place of the band's,
and `beyond`'s and `least`'s comments name a mixed frame's bounds beside a
passive row's:

```proto
  // The bounds beyond a row's neighbour, which the gaps' leasts don't hold:
  // a passive row's, beyond its neighbours; and, in a frame whose rows stand
  // under two sets of MOSFET markers or more, a band's space from a shape or
  // a band outside its run, a well span's enclosure of a row in it, and two
  // wells' space (proposals/done/mosfet_classes.md, "Step 6 design"). Each row
  // `upper`'s offset at least `least` nm above row `lower`'s, two rows of
  // one frame that aren't neighbours, which the lowering keeps beside the
  // leasts; and, where any is given, a free gap between a bound's two rows
  // at least its least and its stated gap, not as placed, which folds the
  // bound into one gap (rows/stacking.rs's `least_apart`). None where no
  // such bound raises a row as the rows stand with no gap stated.
  repeated Apart beyond = 17;
```

A frame of one class has no bound beyond a neighbour but a passive row's, its
new wells' spaces folded as now, so its `least`, `beyond` and `marker_bounds`
are what they are today, byte for byte. A frame with a marked row holds no
passive row, so `beyond` never holds bounds of both origins in one frame.

Not chosen:

- **Every bound folded into the gaps' leasts** (above), and so the wells' space
  in a mixed frame as in a frame of one class.
- **The bounds beyond a neighbour as `marker_bounds` entries**, as the first
  revision of this note had them: the final solve's floors read `beyond` alone,
  so their gaps could not trade there, and the lowering would need a second way
  of letting them, beside the one that it has.
- **Every bound as an entry, between neighbours too**: each held twice, by its
  gap's least and its entry, and the leasts no longer the stacking's.
- **Refusing a frame where one binds**, as step 3 refuses a contributor's bound
  that binds, since one binds at nearly every change of class.

### A mixed frame beside others

**What the frame records.** `ledare/layout/rows/placed.proto`'s `Row` gains its
markers:

```proto
message Row {
  ...
  // The MOSFET markers over the row, sorted, where its frame's transistor
  // rows are of two classes or more and `Frame.device_class` is empty:
  // its class's for a row of transistors, those that its neighbours give
  // a tap row (proposals/done/mosfet_classes.md, "Step 6 design"). Empty for a
  // row under none, and in every other frame, whose rows stand under its
  // class's markers.
  repeated string markers = 9;
}
```

A row's markers are its frame's class's where `Frame.device_class` names one,
and its own otherwise. Native placement writes `Frame.device_class` where a
frame's transistor rows are of one class with markers, as step 3 does; each
row's `markers` where they are of two classes or more; and neither otherwise.

A row's markers give the views of the shapes that it owns. A shape that no row
owns has only its motion edges on the lowering's wire: the guard rings' records
are `rows/placement.proto`'s `Placed.rings`, beside `Placed.rows` and not in it,
and no record tells a connected well's rows. So `Rows` gains the rows that give
such a shape its views:

```proto
message Rows {
  ...
  // Of each shape that no row owns and whose figures some MOSFET marker may
  // change, in a frame whose rows stand under two sets of markers or more:
  // the rows whose views it is read by, each figure the largest of theirs
  // (proposals/done/mosfet_classes.md, "Step 6 design"). An n-well's are the
  // rows of its connected well; a ring's column tap's, its ring's rows. None
  // in any other frame, nor of an implant or a band.
  repeated Viewed viewed = 19;
}

// A shape's rows (`Rows.viewed`): the shape, as `Owner.shape`, and the
// rows, by name, from the top down.
message Viewed {
  int32 shape = 1;
  repeated string rows = 2;
}
```

A frame of one class writes neither field, so it writes what it writes today,
and every stored request in the tree reads as it does.

`Rows` reaches its readers embedded in `rows/placement.proto`'s `Placed.rows`
and `routing/lowering/lowering.proto`'s `native_rows`, and through
`rows/placement.proto` in `draw/placed.proto`. The two fields are written by
native placement's records (`native::Row`, and its rings' and wells' records)
through `rows/messages.rs`, carried by `draw/lowering_request.rs`, read by the
lowering's decoder (`routing/lowering/values/rows_messages.rs`, into
`lowered_rows::Row` and `lowered_rows::Rows`), and mirrored by the Python of the
lowering's rows (`routing/lowering/rows.py`, `rows_messages.py`) for the
messages' round trip alone. `facing::Row` gains `markers` and `facing::Frame`
the rows of each shape that `viewed` names, filled on both sides from these same
fields, so native placement and the lowering read one record. `rows/facing.py`'s
`clearance`, whose one caller is `rows/frames_test.py`, passes no class today,
as step 3 left it, and passes none still.

**A shape's views.** `facing` reads each shape by the views of what it is, by
its kind, and not by the rows that its motion edges name (an implant's edge can
be set by a neighbour of the other implant, and a cut's by a row whose gate
contacts or ring cap it stands at):

- a shape on diffusion, taps or poly that a row owns, by the view under that
  row's markers;
- an n-well, by its connected well's figures, the largest of the views of the
  rows that `viewed` gives it;
- a ring's column tap, by the view of its ring's rows that `viewed` gives it;
- a band, by its marker layer, through `Tech::marker_space`;
- an implant, a cut, a metal or any other layer, whose figures no marker may
  change
  ([Markers, and the classes that take them](#markers-and-the-classes-that-take-them)),
  by the base view;
- in a frame of one class, every shape by its class's view, today's
  `frame_view`.

Each view is built once for a frame, by its set of markers (`Tech::under`).

**The lookup** between a shape `s` of one frame and a shape `t` of another, on
layers `a` and `b`:

- where `a` or `b` is a MOSFET marker, `Tech::marker_space`, as now;
- otherwise, figure by figure, the largest of `layer_space` under each of the
  two shapes' views;
- each shape's own space (`spacing::obstacles_of`'s) under its own views;
- where either is a cell's, the seam table too, the layers present those of the
  two shapes' units.

`frame_layer_space` takes the two shapes' views in place of the two frames', and
`facing`, native placement's `clearance` and `checked_apart`, and the lowering's
`frames_apart` pass them. So a core shape of a mixed frame keeps the 3.3 V
figures from a core frame, and the mixed frame's thick-oxide well keeps 1.7 µm
from the core frame's well.

**What must reach as far as any pair asks.** Two readings take a bound of every
space before they pair, and each must not fall short of any pair:

- `facing_sides` bounds how far right it looks for a left shape's partners on
  each right layer by the largest space between the two layers under any of the
  left shape's views and any view of the right frame's shapes on that layer, the
  base view among them where any of those stands under no marker, and with the
  seam table where a cell's shape is among them; each pair it then finds takes
  the two shapes' own views. A bound short of a pair's space would skip the
  pair.
- The lowering's guard (`within_reach`) refuses two frames whose shapes, as far
  as the widest space between them reaches across, would pass the 64 bits in
  which `facing` computes, before `facing` reads them. For each pair of layers
  present in the two frames, it takes the largest space under the distinct views
  of shapes on those two layers, the base view among them only where a shape on
  one of those layers stands under no marker, so an unrelated layer (such as a
  metal) does not import the base figure into a layer whose shapes all carry an
  override. A widest space short of a pair's would let `facing` overflow where
  the guard should refuse.

Neither reads the view under the union of a frame's markers, which can ask less
of a core shape than the base view does where a marker's figure is below the
base; nor may one frame's figures stand in for the other's, since the pair's
space is the larger of the two shapes' and a frame beside it may give the
smaller figure too. A frame of one class reads its class's view in both, as now.

**The seam table's units** (`facing::sides`). A row counts among the layers that
it draws the markers over it; the shapes that no row owns count every marker
that the frame's bands draw, as every unit does today. That is conservative for
a mixed frame's unowned shapes: the seam table then asks of them what each of
those markers asks, and `Tech::marker_affects_layer` is true of a layer to which
a marker gives an outside space alone. In a frame of one class every row stands
under every band's marker, so each unit counts what it counts now.

### What else reads a mixed frame

- **`finish/mos_markers.rs`.** Its checks read flat shapes and each marker's
  components (`geometry::regions`), so they hold any number of bands of one
  marker in a cell: two runs' bands are two components, and a shape is excused
  only by the components that it touches. The third check changes as
  [Wells](#wells-in-a-mixed-frame) says, its diagnostic alone, and decides it
  band by band: for each component of a marker's bands that a connected well
  touches and isn't covered by, it refuses or passes the well by what that
  component covers, where today it asks whether the union of all the marker's
  bands covers the well. A well that holds a run's diffusion under one band and
  clips another band of the marker, holding nothing under it, is refused at the
  second, which the fourth check, excusing it from every component that it
  touches, would pass. For a marker with `own_wells` the two readings agree:
  bands of one marker are disjoint, so a well that no one band covers is covered
  by none of their union. The third check still records every well across a band
  for the fourth. Two bands of one marker nearer than its space are DV.2's to
  the deck, and two bands of compatible markers over two runs are placement's,
  as [`finish`](#finish) can't tell runs apart.
- **`finish/relaxed_room.rs`, `relaxed_caps.rs`, `relaxed_fill.rs` and
  `relaxed_pads.rs`.** Every view there is a shape's, by the bands that cover it
  (`markers_covering`, `view_under`, `pair_layer_space`, `inside_markers`,
  `marker_blocked`), and every search's reach reads every marker's view
  (`max_layer_space`, `reach`): unchanged. A mirror group of G13's additions
  (`relaxed_pads::mirror_groups`) is declined whole where one member is blocked,
  a band's outside space among the blockers. A core gate's end cap that G13
  would grow towards a band of its own frame stops short of the marker's space,
  as one beside a neighbouring frame's band does (step 3). The stacking reserves
  no room for that growth outside a band, as frames side by side reserve none.
- **`signoff/cells/sources.rs`.** A row is drawn again by its class's view
  (`row_view`), a tap row and a ring's column by the bands of its own part that
  contain it (`tap_view`), which are those of its markers, a band of another run
  keeping its space from it. Both are unchanged. `Redrawing::least`, the least
  distance at which the rows stack a tap row beside a row, reads the pair alone,
  in the turned coordinates in which it reads them now, the tap above the row
  whichever side it stands on, a ring's column at its left or right as a tap
  above. Every figure that it reads comes of the pair's own two sets of markers,
  the row's class's and the tap's, and none of a connected well's figures, which
  a third row of the well can raise. The rules between their shapes take each
  figure at the larger of the two views'. The n-well's take each by the well
  that the pair alone would stand in: its enclosure of whichever of the two
  would stand in it, under that one's view, or under the larger of the two views
  where both would; and its space to the one outside it under the larger of the
  two views. So a core substrate tap outside the well, whose base view encloses
  diffusion by more than a marker that lowers the figure does, never widens the
  allowance of a marked PMOS row beside it. To them it adds, for each marker
  over one of the two and not the other, the band that a run of that one alone
  would have past it, by the marker's enclosures and the cap's growth of its own
  shapes as drawn again, and without the least width's growth, kept at the
  marker's spaces from the other's shapes; and, for a marker over each alone,
  the two such bands' space. A marker over both gives nothing, though their
  bands as drawn are of two runs. Nothing of a third row, of another cell, of
  the routing or of where the drawn bands stand enters it, so it is never more
  than the rows' stacking of the two as neighbours asks, and can't widen the
  check's allowance. It is exactly that stacking's where nothing beyond the pair
  binds between the two: no third row's figure in their connected well, no bound
  of the fourth kind that holds a row inside its well span, which the stacking
  can put between neighbours, and no band's least width. Where one does, it is
  less. A butted tap of the row itself is 0, and a tap of another part reads
  that part's bands, as now. One function of the rows' crate,
  `rows::runs::pair_gap`, gives the least gap between two rows as neighbours,
  each under its own markers, a band's bounds among it; the sign-off calls it
  for the pair.
- **`draw/check_placed_rows.rs` and `draw/finishing_techniques.rs`.** Both call
  `techniques::unmarked_sharing`, which reads a diffusion end's length and
  poly's space to diffusion once for a stack, by its first transistor's class.
  It reads them for each row instead: its `figures` is called with the class of
  each stated row's first device, and each caller builds that class's view once.
  `mos_markers::problems` there is `finish`'s, with its third check's change.
- **`model/tech.rs`.** A marker gives a space outside it to diffusion, taps and
  poly, and to n-wells where it has `own_wells`, refused otherwise as "{pdk}'s
  MOSFET marker {m} keeps its PMOS in wells of their own (own_wells), so it must
  give a positive outside space for nwell". No other check of the two lists
  changes.

### Refusals in step 6

- A row of two classes, as now, with new advice (`checking::row_devices`,
  `planning.rs`, `devices/mos.rs`): "a row's transistors are all of one class;
  give each class a row of its own".
- A frame of two classes is no longer refused, once its readers have landed
  ([Order of work](#order-of-work-in-step-6)).
- A ring around rows of two classes, at its top tap row: "ring 'g' surrounds M1,
  a thick_oxide device, and M2, a core device", with "a ring's rows are of one
  class: give each class a ring of its own, or put one class's rows outside it".
- A ring around tap rows alone, or around such a ring, in any frame: "ring 'g'
  surrounds no row of transistors", with "a ring surrounds rows of transistors
  and their taps". No layout draws one today: `rings::of` fails on it.
- Two transistor units of one connected well under different markers with
  `own_wells` ([Wells](#wells-in-a-mixed-frame)).
- A passive row or a row of cells in a frame with a transistor of a class with
  markers, naming the first such class and its markers, in step 3's words for a
  frame of that class.
- A contributor outside its band, in step 3's words.

`checking.rs` gives each as a finding with its advice, as now.

### Docs in step 6

- [layout.md](../../layout.md)'s limits under Rows: a row's transistors are of
  one class; a frame may hold rows of several, each run of rows of a class with
  markers under its bands; a tap row stands under the markers of the transistors
  on both sides of it, in its well for a well's taps; PMOS rows of classes whose
  markers keep wells of their own stand in wells of their own, with a row
  outside wells between; a ring surrounds rows of one class; and a frame with a
  class with markers holds transistor and tap rows alone. A short subsection,
  "Classes in one frame", shows the step's gf180mcuD frame.
- [layout_coverage.md](../../layout_coverage.md)'s row for device classes: a
  frame may mix classes, and "mixing classes within one frame" leaves the list
  of what is missing.
- [writing_a_block.md](../../writing_a_block.md),
  [schematic_format.md](../../schematic_format.md) and
  [schematic_scripts.md](../../schematic_scripts.md): "each class in frames of
  its own, side by side; ... mixing classes within one frame are refused"
  becomes classes mixed by rows within a frame, or in frames side by side.

### What step 6 changes of the decisions

- [rows.md](../../internal/decisions/rows.md): "Rows draw the MOSFET classes
  ..." loses "a frame is of one class ... until runs of classes within a frame"
  and gains a band over each marker's run, a row's and a tap row's markers, a
  ring of one class around at least one row of transistors, the rule of one
  connected well's markers with `own_wells` beside "Taps are rows.", what the
  step's gf180mcuD fixtures measured, and this note's rejected alternatives.
- `docs/internal/decisions/routing.md`: frames side by side read each shape by
  its own views, the rows of a shape that no row owns from `Rows.viewed`, and
  `facing`'s search and the lowering's guard reach for each layer pair by the
  largest of the distinct views of shapes on those two layers; a band's bounds
  and a shared well's between neighbours are in the gaps' leasts; and "A passive
  row's bound beyond its neighbour is the lowering's, ..." becomes a bound
  beyond a row's neighbour, a passive row's or, in a mixed frame, a band's, a
  well span's or two wells', each given whole in `Rows.beyond` where the leasts
  don't hold it, its gaps trading in the final solve.
- [pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md): a marker's
  space to n-wells is required only with `own_wells`; a well's figures are the
  largest of its rows' views'; lvtn.10 is the SKY130 step's.
- `docs/internal/decisions/signoff.md`: `finish`'s check of a well across a
  band, decided band by band, and for a marker without `own_wells`; the source
  taps' least distance reads the pair's own markers alone.

### Acceptance of step 6

**Compatibility.**

- No descriptor changes. Every layout golden in the tree, every stored request
  and every recorded identity is byte-identical. The rows' and the lowering's
  actions run again on the new code and give the same outputs, so what is
  downstream of them comes from the cache; the step reports it.
- Every fixture of steps 3, 4 and 5 draws as before. The tests that refused a
  frame of two classes place it instead, and say what it draws.

**On the fixture descriptor.** Step 3's, with a class `class_l` of one marker
`mark_l` without `own_wells`, which changes no figure and gives spaces outside
it to diffusion, taps and poly and to `mark_c`, and none to n-wells (SKY130's
`lvtn` as the package's deck codes it). The fixture's `mark_b`, also without
`own_wells`, keeps its space to n-wells, and gains n-well figures of its own
above `mark_a`'s and the base's (an enclosure of diffusion, a space to taps, a
well space), so that a shared well's figures bind. A marker `mark_s`, of a class
`class_s`, gives a figure below the base's (poly's space to diffusion, say),
which `Tech` admits. Each frame is drawn as placed and after a solve that moves
each row in turn, and drawn again on the solved gaps (replayed):

- **Markers and runs.** Frames of `{A}`, `{A, B}`, `{C}` and core rows in
  several orders: each row's markers as rules 1 to 4 give them; each run's band
  at its edges, each contributor at its enclosure, with step 3's bounds and
  their slack recorded; each outside shape at the space computed, exactly where
  a bound binds; and every two bands whose runs share no row, neighbours or not,
  at least their space apart, after the solve and after the replay too.
- **Bounds beyond a neighbour.** Thick, core, thick, with a fixture marker whose
  own space exceeds what the core row between leaves, so that the bound between
  the two thick runs binds: placed with no gap stated, it raises the upper run,
  and the request holds the neighbours' leasts and the bound in `Rows.beyond`,
  with `Rows.marker_bounds` step 3's alone. With the gap below the core row
  stated at least wide enough to hold the bound (`least_gap`), the gap above it
  stays at its least. With both gaps pinned (`exact_gap`) at two values that
  hold the bound, the upper one below what a least folded into it would be, the
  lowering accepts them, holding each pinned gap as placed. With neither stated,
  the final solve, asked to narrow the lower gap, trades it against the upper
  one through `Rows::floors` and stops where the bound holds; with the bound
  left out of the request, the free gaps are floored as placed again, so they no
  longer trade, and no relation of the request holds the bound
  (row_places_tests.rs's
  `a_mixed_frames_bound_beyond_a_neighbour_lets_its_gaps_trade`).
- **Wells' space beyond a neighbour.** Rows 0 and 2 in wells whose space asks
  600 nm between their offsets, a substrate tap row between them, each
  neighbour's least 200 nm: `Rows.least` holds 200 and 200 and `Rows.beyond` the
  600, which a frame of one class would fold into one gap, both the same with
  the gaps stated at least 400 below the middle row and with none stated. Pinned
  at 300 and 300 the gaps are accepted, as at 400 and 200; the tap distance's
  least placement stands the rows 200 and 200 apart, its wells 400 apart there,
  the same for every statement of the gaps; and the reaches measured there hold
  the rows placed at 300 and 300 and after a solve, as the module measuring them
  again finds. And a transistor row between two tap rows of its bulk, across
  which a bound beyond a neighbour that the leasts don't imply lets the gaps
  beside it be spread either way: one placement stands the row nearer the lower
  tap row and another nearer the upper, the module reads the nearer at each, and
  the solve holds the reach measured at the least placement at both.
- **A run's height.** A run whose rows the frame's stack with no gap stated
  stands further apart than their own rules ask, by a new well's space from a
  well below the run, and whose bottom row a band's bound later raises: the band
  is at least its marker's least width after the solve and the replay.
- **Own wells.** Thick PMOS next to core PMOS, and thick PMOS, `vdd` taps, core
  PMOS, refused in the words above; and a core PMOS row right above the annulus
  of a ring around a ring of thick NMOS. With a substrate tap row between, two
  wells at the larger of their spaces, exactly where it binds. `{A}` PMOS beside
  `{A, B}` PMOS in one well. A well built by hand that holds PMOS under two sets
  of own-wells markers refused by `finish`'s seventh check.
- **Shared wells.** Core PMOS, `vdd` taps, `class_l` PMOS: one well across all
  three; `mark_l`'s band over the `class_l` row alone, crossing the well; the
  taps outside it at its space; `finish` passing. `{A}` taps, `{A, B}` PMOS and
  `{A}` PMOS in one well, with `mark_b`'s n-well figures binding: the `{A, B}`
  row inside its span's edges by B's enclosure (the fourth kind, where the end
  rows' own enclosure would leave it short), the `{A}` taps at the well's end
  keeping B's space to the row outside the well, and the well B's well space
  from the next. A connected well of a ring around a ring of `{A, B}` NMOS and a
  `{A}` PMOS row below its lower tap row, with `mark_b`'s figures binding: the
  PMOS row inside the span that it shares with that tap row, by B's enclosure,
  read against that span's edge and not the annulus's far cap. A well across one
  band of `mark_b` and too near a second band of it, refused by the fourth check
  for the second alone; a well that holds a run's diffusion under one band of
  `mark_b` and clips a second band of it holding nothing there, built by hand,
  refused by the third at the second band alone; a well of rows outside
  `mark_b`'s run clipping its band, built by hand, refused by the third, and
  kept out by placement. `Tech` accepting `mark_l` without a space to n-wells
  and refusing a marker with `own_wells` without one.
- **Tap rows**: each case of the table above, with the tap row's markers, its
  width by its view, and its gap to each neighbour equal to what the pair's
  rules and bounds ask.
- **Rings.** A ring around the thick rows of a mixed frame, with core rows above
  and below it: its columns and taps inside the band, the core rows at its
  outside spaces. A ring around a ring there. A ring around rows of two classes,
  a ring around tap rows alone and a ring around such a ring, each refused.
  Rings around rings whose annulus shares its well with a PMOS row outside them,
  with `mark_b`'s n-well figures (its enclosure of taps, its space to taps)
  binding, both ways round: a `{A, B}` ring with a `{A}` row outside it, and a
  `{A}` ring with a `{A, B}` row outside it, whose annulus's columns stand from
  the inner ring's taps by B's figures, the connected well's, where the ring's
  own view, A's, would stand them nearer. And the other branch of `rings::gap`,
  a ring of the substrate's taps around a ring of a well's taps around `{A, B}`
  PMOS rows, with B's figures binding: the outer ring's columns, outside the
  well, stand from the inner ring's taps, in it, by the connected well's
  figures, B's.
- **The lowering.** A request built by hand, as the lowering's tests build them,
  of a mixed frame: the band's bound between neighbours stands in their gap's
  least, and a bound beyond a neighbour in `Rows.beyond`, across which the final
  solve trades the gaps and stops where the bound holds, as above. Each run's
  step 3 bounds held alike.
- **Frames side by side.** A mixed frame beside a core frame, a thick frame and
  another mixed frame, with no gap stated: each stands at the largest need of
  its facing pairs, computed shape by shape, by native placement and after a
  solve; in one of them a core row of the mixed frame sets the gap, at the 3.3 V
  figure, where one view for the frame would ask the 6 V one.
- **What must reach as far as any pair asks.** A mixed frame of `class_s` and
  core rows beside a frame of `class_s` alone, so that both frames' fallback
  views give `mark_s`'s smaller figure, and beside another such mixed frame: a
  core shape's partner that a reach read under `mark_s` alone would leave out of
  `facing_sides`' search is found, and stands at the base figure. The guard,
  `within_reach`, called directly on such frames placed so far right that the
  base figure's reach passes 64 bits and `mark_s`'s doesn't, refuses them. And
  the same mixed frame beside a frame that holds a row of cells, whose seam rule
  the pair adds.
- **Sign-off's redraw.** In a mixed frame, the source taps' check draws each row
  and tap row again by its view, and its least distance between a thick row and
  a core tap row is what the stacking asks of the two as neighbours, whatever
  rows stand between them in the drawing, where nothing beyond the pair binds
  between them; with `mark_b`'s figure binding through a third row of a shared
  well, or a bound of the fourth kind binding between them, it is less, by that
  much. A marker that lowers the n-well's enclosure of diffusion (a fixture
  figure below the base) over a PMOS row, beside a core substrate tap row
  outside the well: its least distance takes the PMOS row's own enclosure, not
  the base view's larger one. Two rows under one marker in two runs give no
  band's bound.
- **`finish`'s mirror groups.** A mirrored pair of G13's additions of which one
  member alone stands within a band's outside space: the pass proposes both,
  which the test asserts, declines the group, and draws neither.
- **The placed rows' checks.** A stepped shared region in a thick row and one in
  a core row of one frame, each held to its own class's figures by
  `unmarked_sharing`, through both of its callers.

**On gf180mcuD.** New fixtures beside `ledare/tests/thick_oxide_test`'s, each
drawn by the rows with no gap stated, as first placed and after the lowering's
solve, and each passing the foundry's deck, the package's own deck and its
guidelines deck with no finding accepted, both LVS, and Magic's extraction
(`nfet_06v0` and `pfet_06v0` under the band, the 3.3 V cells elsewhere):

- **One frame**: step 5's core inverter and thick-oxide transmission gate in one
  frame, the core rows above, a `vss` tap row between, and the thick-oxide rows
  and their `vdd` taps below.
- **Taps between classes**: thick NMOS, `vss`, core NMOS; thick PMOS, `vss`,
  core NMOS; thick PMOS, `vdd`, `vss`, core PMOS, `vdd`.
- **Runs apart**: thick, core, thick in one frame.
- **A ring** around the thick rows of a mixed frame.
- **Side by side**: a mixed frame beside a core frame and beside a thick frame.
- **Fill**: a mixed frame with room for the fill between a band and the core
  rows, its fill mirrored and not, passing the decks after fill.
- **Negatives**, each refused by `finish` and by the foundry's deck under the
  rule that it names, or by both LVS where no deck rule reads it: a core PMOS
  forced into the thick well (the rows' check overridden; DV.9 and the seventh
  check); a band grown across the next core row's diffusion (DV.7 and the second
  check); a band grown over a core gate whole (both LVS, which extract a 6 V
  cell for a core device); and the frame placed with the bands' bounds left out
  (the test's override; DV.3 and the fourth check).
- **The specimen in one frame**, through its spec before and after layout and
  its sign-off table, each class's figure where step 5 has it. Its area, and
  what the bands' bounds and the row outside wells add to its height, against
  step 5's two frames, are recorded in the step's decision entry.

### Order of work in step 6

One pull request, or a series in which a frame of two classes stays refused at
native placement until every reader of a mixed frame has landed, each change
leaving the tree green:

1. `Tech`'s space to n-wells by `own_wells`; the rows' markers, connected wells
   and refusals (`checking.rs`, `planning.rs`, the wording in `devices/mos.rs`),
   a ring around tap rows alone among them.
2. Views by row, connected wells' figures and their pieces' edges, the runs'
   bands and their five kinds of bound, the second stacking, `Rows.least`,
   `Rows.beyond` and `Rows.marker_bounds` (`native.rs`, `stacking.rs`,
   `rings.rs`, `rows/taps.rs`, `native::least_measured`), on the fixture
   descriptor.
3. The record and its readers: `placed.proto`'s `Row.markers` and `Rows.viewed`,
   and its comments of `least`, `beyond` and `marker_bounds`, through
   `rows/messages.rs`, `draw/lowering_request.rs`, the lowering's decoder and
   the Python mirror; frames side by side, `facing`'s search and the guard
   (`facing.rs`, `row_places.rs`). The lowering's handling of `beyond`
   (`least_gaps.rs`, `gap_rows`, `Rows::floors`, `held_as_placed`, the
   objective's levels) is unchanged and read by the tests of step 6's bounds.
4. `finish`'s third check, `sources.rs`, and `unmarked_sharing` through both of
   its callers.
5. The refusal of a frame of two classes lifted; gf180mcuD's fixtures, the
   specimen in one frame, the docs and the decisions.

### Not chosen in step 6

- **A band over each class's run** ([Runs](#rows-their-markers-and-their-runs)).
- **A well broken where its rows' own-wells markers differ**
  ([Wells](#wells-in-a-mixed-frame)).
- **A tap row between two classes under one of their bands**, by a rule of which
  neighbour wins. A substrate tap may stand either way to gf180mcuD's deck (DV.6
  and DV.7 except it), a well's tap not. A winner would need a rule of its own
  for every pair of classes; the markers that both neighbours share need none,
  and keep a frame of one class as it is.
- **One view for a mixed frame**, in its stacking and beside other frames. The
  largest of all its classes' would stand every 3.3 V row of a mixed frame at
  the 6 V figures from its neighbours and from other frames; the view under the
  union of its markers can ask less than the base of a core shape.
- **Each deck's own selector between rows**, as DF.16 and DF.17 measure within
  one column. Two rows take the larger of their views, as frames side by side
  do, and the fixtures record what it costs.
- **A run's least span read from the frame's stack**
  ([Runs](#rows-their-markers-and-their-runs)).
- **Passive rows and rows of cells outside the marked runs**
  ([Runs](#rows-their-markers-and-their-runs)).

### Left for later after step 6

- lvtn.10's rule between a band and the well that holds it, and the rest of
  SKY130's low- and high-threshold classes ([Wells](#wells-in-a-mixed-frame)).
- Passive rows and rows of cells in a frame with a marked row, and merging two
  bands nearer than their marker's space, as before.
- In a frame of one class, a new well's space from the last well below given
  whole in `Rows.beyond`, as a mixed frame gives it, in place of its fold into
  one gap, and its annuli read by its tap distance, as a mixed frame's are. Each
  changes the stored requests of the frames that it touches, which step 6 keeps
  as they are.
- Room for the relaxed end cap's growth outside a band, which neither frames
  side by side nor runs within a frame reserve.
