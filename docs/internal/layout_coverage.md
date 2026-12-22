<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Layout coverage: roadmap and review notes

Internal review notes, history, and roadmap gaps accompanying the user-facing
capability matrix in [layout_coverage.md](../layout_coverage.md).

The inventory in [layout_coverage.md](../layout_coverage.md) was reviewed on
2026-10-28 against `1098ca2c`, including completed picture composition and
removal of the automatic rows router; updated on 2026-11-29 where the stick
diagrams, which replaced the pictures, change what it says. The 63 techniques
are the original inventory's 62 and dummy switches. [A proposal][pdk-rules]
inventories the PDKs' rules and guidelines that their decks don't check, by rule
ID, each with the technique that serves it where one does.

## What changed, and what remains missing

The main gains are access to transistor terminals, explicit routing
topology/layers, local crossings and balancing stubs, checked spacing on tracks
as well as columns, wider wires and via arrays, edge pins/rails/straps, passive
rows, and frames beside frames with derived gaps. Quads can face each other; a
port need not have a full-height column; groups need not span the whole cell;
separate PMOS wells can stand side by side. These remove the old table's broad
picture/plan restrictions. They do not add isolated NMOS, per-finger orientation
choices, or the missing PDK device classes.

### Composition gaps

- **Symmetry across frames is missing; symmetry within them is built.**
  `mirror_x`, `mirror_y` and `half_turn` go in their frame's `symmetry` in a
  diagram of frames, keeping each frame's own axis and row-gap correspondences.
  The Miller OTA uses this, and [frame symmetry tests][frame-symmetry-tests]
  exercise two mirrored pairs side by side. Each frame's strip of the fill is
  mirrored about its own axes, where its rows mirror a pair or its whole-frame
  statements ask (proposals/done/frame_fill.md, step 2;
  ledare/tests/frame_fill_test). A declaration that spans frames is refused, and
  one axis across frames, about which frames mirrored about a third's axis would
  mirror their strips, is left for later.
- **Matched centroids across movable gaps need a supported proof.** In one
  frame, `mirror_y`/`half_turn` can keep derived row gaps paired. Across frames,
  `draw` rejects groups with unequal member shares on the two sides of a gap
  that can move them apart. Even a numerically stated frame gap can be reset by
  clearance rules when row heights change. There is no cross-frame
  correspondence mechanism to compensate for that movement yet.
  [Frame tests][frames-tests] cover these refusals.
- **Frames are a flat horizontal composition**, aligned at tops, bottoms or
  named rows' rails. Nested/general 2D placement, shared wells and matched array
  construction are not supplied by this API; a frame's rows may stand in guard
  rings. The old `Beside` allowed nested compositions; that interface has been
  removed and has no general native-frame replacement.
- **Side-edge coordinates need care with top-aligned frames.** `line_at`
  measures y from the first frame's bottom row, which moves when its gaps widen
  while the room calculation holds the top row. No current block combines these
  features; tying the rows to such a bound waits for a block that states one
  ([routing decisions][room-decision], "A lowering that can't hold on native
  rows says what room ..."), so this is no general fixed-pin composition
  contract.
- **Child cells are rows of cells.** A stick diagram's rows of cells place and
  route children. See [the instance-picture proposal][instance-pictures].

### Block choices and parameter coverage that narrowed

The framework can express more constructions while a block's diagram accepts
fewer variants than its former automatic generator. These losses matter for
sweeps, even though the blocks' declared targets still work:

- **Automatic routing and editable plans:** arbitrary row declarations no longer
  get a default route. The old orientation search, column/track priorities,
  crossing/port plan edits and nested `Beside` constructions have been removed.
  Stick diagrams and procedural layouts can author replacements, but there is no
  quick automatic router yet. The broad transistor/dummy placement corpora now
  test unrouted DRC and geometry, with routed LVS covered by Stick's fixtures
  and blocks; they no longer establish routed coverage for arbitrary rows.
  [Framework feedback][feedback] records the lost default and the narrower
  physical-verification coverage.
- **Comparator technique parameters:** the StrongARM and double tail no longer
  expose `input_pair`/`quad_crossings` or the StrongARM's old pin-reach choices.
  Their diagrams choose the plain pair and pin reach. The StrongARM keeps a
  separate four-track-crossing layout, but a sweep of its default cannot select
  a quad by changing a field.
  [Current StrongARM parameters][strongarm-parameters] and
  [double-tail parameters][double-tail-parameters] show the interface.
- **Counts named by a diagram:** the mirror bank's stick diagram requires four
  reference fingers, one per place, the current DAC's four reference fingers and
  two of each LSB switch, and the preamplifier's eight fingers of each input
  transistor, and the folded cascode's and the resistor-load preamplifier's the
  parameter file's counts of every device, the latter's tail ratio among them
  (`require`). These are restrictions of the blocks' diagrams, not a
  native-placement limit. [Mirror bank][mirror-bank],
  [current DAC][current-dac], [preamplifier][preamp],
  [folded cascode][folded-cascode] and [resistor preamp][resistor-preamp]
  contain the guards. Stick collects one half of a row
  (`contacts(left(row), net)`) and moves, merges and splits a frame's tracks
  ([stick_format.md, Editing tracks](../stick_format.md#editing-tracks)), where
  the pictures lacked a collector of one side of a bundle
  ([routing pictures, gap 20][picture-gaps]) and structural editing.
- **Divider lengths:** the stick diagram draws only the two declared chains, 2 +
  1 and 2 + 2. A chain of any length is drawn by a block of its own,
  `voltage_divider_procedural`, whose [procedural layout][divider-procedural]
  draws any; a sweep of it can visit other chains.
  [The divider's guard][divider] names it.
- **Structural/generative edits:** Stick's formatter and its track edits
  (`move`, `merge`, `split`) exist. A tool to repeat fragments or change
  topology for a new count does not. Sweeping dimensions within a diagram's
  accepted pattern works; changing the pattern often needs another diagram. See
  [pictures' remaining work][picture-next].

### Constructions available in procedural layouts but missing from pictures, at the review

A procedural layout's terminal access and routing words provided a broader
escape hatch than the picture notation. A picture port exported a wire, whereas
a procedural layout's `export` can export a native terminal directly. A picture
also couldn't join a passive terminal straight to its row's rail on M1: the rail
took a via landing, requiring another layer. The divider's authored example
draws that direct M1 connection; its picture added routes and vias. Two M1 runs
leaving one passive terminal on the same line were also ordered apart, which
held the resistor-load preamplifier's picture to two strips a load or more.
These were concrete notation gaps, with costs in area and parasitics, rather
than missing underlying wire primitives. [Framework feedback][feedback] records
the last two.

**Whole-column pin export is now supported:** a column's `pin = True` exports
the complete straight column through its vias, including one that reaches only
one edge. The Miller OTA's input pins and the inverter-stage chain use it; the
former short-pin limitation has been fixed. A parent's horizontal M4 wire across
such pins needs an unobstructed lane below the edge that the pins reach, which a
block's own metal there can take: the Miller OTA's SKY130 compensation left none
across the cell, so that a parent had to route locally, until its tap row stood
the cell 0.57 µm taller (commit 3b891e2f4). A small step between joined runs can
also be forced to a full spacing, which named-rail alignment avoids in the
Miller OTA but does not fix generally. [Whole columns][whole-columns] and
[framework feedback][feedback] document the support and remaining gaps.

The order completion reads no extent of the client's: it offers every relation
that keeps two objects apart, so a lack between shapes that the client draws no
place for, as an access's escape, is completed where any relation fits, and a
draw fails unproven only where the constraints rule out every relation. Blocks
that met the older limit, when the completion took only the relations that the
picture drew, keep their workarounds, which nothing has tried without. See the
same feedback's "Two shapes of one net at one x that `draw` can't order".

## The four things

The geometric MOS matching checks and the schematic matching contract exist; the
old statement that blocks do not declare groups is obsolete. Passive groups
still lack generic geometric checks. Linear MOS gradients provide a reward for
common centroids where the spec measures them, but dummy etch, WPE, distributed
gate resistance, thermal effects, substrate coupling, passive gradients and the
extracted wires' variation in Monte Carlo still lack effective models.
GF180MCU's 1 kOhm a square poly resistor's mismatch is Ledare's estimate, as GF
publishes none; its unsalicided p+ poly resistor's is GF's own.
[Unmodelled matching effects][model-gaps],
[deferred sign-off work][signoff-deferred] and [framework feedback][feedback]
record these gaps.

Stick diagrams now have a statement, drawing, independent drawn-cell check and
an electrical or schematic reward for edge pins, clear rows, spacing, column
shields, widths and metal kept off a matched group's gates, whose reward is the
group's intent alone. Availability of all four must still be judged for the use:
widths do not prove EM lifetime, `keep_clear` does not prove equal metal over
every member, and a shield that reduces coupling can worsen a matching property.
A spec must measure the desired benefit and keep the other requirements. The
[power switch][power-switch] and [current DAC][current-dac] expose widths as
parameters; many other choices are fixed in the diagrams.

## What the direction still needs

The direction still needs named pattern constructors (centroid, quad,
interdigitation and dummy coverage), structurally editable diagram alternatives
for sweeps, broader passive/matching and current checks, and models that reward
the missing physical effects. The existing sweep records dimensions, geometric
matching, extracted checks and spec margins; an automatic cheap-to-expensive
search/scorecard and a new automatic router on the authored-routing API are not
implemented.

[current-dac]: ../../blocks/current_dac/current_dac.stk
[divider]: ../../blocks/voltage_divider/voltage_divider.stk
[divider-procedural]: ../../blocks/voltage_divider/voltage_divider.stk.star
[double-tail-parameters]: ../../blocks/double_tail/double_tail.proto
[feedback]: ../proposals/framework_feedback.md
[folded-cascode]: ../../blocks/folded_cascode/folded_cascode.stk
[frame-symmetry-tests]: ../../ledare/layout/stick/cases/frames_mirrored.stk
[frames-tests]: ../../ledare/layout/stick/cases/frames_test.py
[instance-pictures]: ../proposals/done/composition.md#blocks-of-blocks
[mirror-bank]: ../../blocks/mirror_bank/mirror_bank.stk
[model-gaps]: ../proposals/done/matching.md#not-yet-at-all
[pdk-rules]: ../proposals/done/pdk_rules.md#the-inventory
[picture-gaps]: ../proposals/done/routing_pictures.md#what-the-rows-engine-draws-that-a-picture-cant
[picture-next]: ../proposals/done/routing_pictures.md#next
[power-switch]: ../../blocks/power_switch/power_switch.stk
[preamp]: ../../blocks/preamp/preamp.stk
[resistor-preamp]: ../../blocks/resistor_preamp/resistor_preamp.stk
[room-decision]: decisions/routing.md#the-lowering
[signoff-deferred]: decisions/signoff.md#deferred
[strongarm-parameters]: ../../blocks/strongarm/strongarm.proto
[whole-columns]: ../stick_format.md#edges-and-pins
