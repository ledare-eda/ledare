<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Voltage divider

A resistive divider from chains of identical poly unit resistors, so that the
ratio does not depend on the sheet resistance. Its schematic is a script, as the
chains follow from the parameters
([schematic_scripts.md](../../docs/schematic_scripts.md)).

- `voltage_divider.schi.star`: the schematic, a Starlark script that the build
  evaluates, with no Python of the block's. The unit resistors are a matched
  group at the moderate level, as resistors that set a ratio are (see "Matching
  helpers and overrides" in `docs/intents.md` and "Blocks declare their groups
  at the levels their targets ask for" in `docs/internal/decisions/blocks.md`).
  The layout and the tests import its generator from the module that the build
  writes, `blocks.voltage_divider.voltage_divider`, and read the chain's nets
  from its circuit.
- `voltage_divider.bench`: the bench, as data
  ([bench_format.md](../../docs/bench_format.md)), which the runner checks the
  block against: its fixture, the divider across the supply, its output
  unloaded, and an OperatingPoint of it, its output's voltage and the supply's
  current, of which the spec computes the ratio,
  `divider.voltages["out"] / condition().vdd`, and the total resistance, the
  supply over the current.
- `voltage_divider.stk`: the layout, a stick diagram
  ([stick_format.md](../../docs/stick_format.md)), which the BUILD names as its
  `layout` and the framework's build actions draw. The matched unit resistors
  stand in one row of resistors, in the order of the chain, every other one
  turned over so that each meets the next at the end they share, and the last
  upright, its ground end above the substrate tap's rail. Straps join the
  terminals that meet: on SKY130 on `m1`, and on GF180MCU, whose
  electromigration limits at 125 °C neither an `m1` run nor one cut meets, on
  `m2` from one landing of two cuts on each head (see
  [Electromigration](#electromigration)). It is written for the targets' two
  chains, the parameter files' two units above the output and one below and
  `voltage_divider_units2_2`'s two and two. The ports' pins are m3, at the
  cell's edges, where a parent reaches them. See [Layout](#layout).
- `voltage_divider.stk.star`: the layout of a block of its own,
  `voltage_divider_procedural`, over this block's schematic, spec and
  parameters' message, whose files its BUILD names rather than copies, with its
  variant `voltage_divider_units2_2_procedural`, whose whole suites check it at
  both chains: a procedural layout
  ([procedural_layouts.md](../../docs/procedural_layouts.md)), which the
  framework's build actions draw with no Python of the block's. It places the
  units and their tap in the pictures' row of resistors and joins them on the
  row's terminals, on SKY130 by straight M1 wires, the last unit's ground end to
  the rail among them, and on GF180MCU on M2 from two landings on each head, as
  the pictures run the chain there (see [Electromigration](#electromigration)).
  It draws a chain of any length. Its pins are the diagram's: `vin`'s and
  `vss`'s M3 straps beside the row from the bottom edge to the top, and `out`'s
  M3 column from the joint between the legs to the edge on its side, which a
  parent reaches from outside the cell (`decisions/blocks.md`, "The divider's
  pins are m3, at the cell's edges, ..."). They took the cells from 43.49 to
  49.15 µm² on GF180MCU at 2 + 1 (55.87 to 61.53 at 2 + 2) and from 76.75 to
  85.44 µm² on SKY130 (76.73 to 83.62), within the spec's 67 and 93 µm². Since
  the lowering's lengths are one level
  ([lowering_objective.md](../../docs/proposals/done/lowering_objective.md),
  step 7) the GF180MCU cells are 30 nm narrower, 48.8852 and 61.2612 µm², their
  left edge as far from the axis as their right. After layout the ratio, its
  spread, the current and the total resistance stay within their limits, moving
  in their last digit: at 2 + 1 SKY130's total resistance from 64.99 to 65.00 kΩ
  and its ratio from 0.3333 to 0.3334 V/V, and GF180MCU's current from 187.3 to
  187.2 µA (140.5 to 140.4 at 2 + 2) and its spread from 0.03551 to 0.0355 V/V
  (0.02491 to 0.0249); the electromigration ratios are as they were.
- The authored construction in Python, `voltage_divider_authored_layout.py`, was
  the layout until the pictures (step 3 of
  [proposals/done/composition.md](../../docs/proposals/done/composition.md)),
  and then `voltage_divider_procedural`'s until its script
  ([proposals/done/procedural_layouts.md](../../docs/proposals/done/procedural_layouts.md),
  step 5b), and test code after it, to which a parity test held the script's
  graph, rows and statements, byte for byte, until that proposal's step 8
  deleted it with the routing-construction API, `Design`. The script is the
  block's only layout, which its golden, DRC, LVS, sign-off and spec hold. The
  parameter that chose the construction, `routing`, went from the parameters'
  message when the construction became a block of its own, with no `reserved`
  entry ([decisions/blocks.md](../../docs/internal/decisions/blocks.md), "A
  parameter that no layout of the block draws is deleted from its proto, ...").
- `voltage_divider.spec`: the spec, as data: the ratio is within 0.1 % over
  corners and temperatures, and its 3-sigma spread from the units' mismatch, of
  64 Monte Carlo samples at the nominal condition, within its requirements'
  limit ([Matching](#matching)); the total resistance is within 10 % of the
  estimate from the PDK's sheet and end resistance, which it reads of the PDK's
  descriptor, `pdk()`: the sheet resistance in ohm/sq times the units' squares,
  `p().unit_length` over the class's width, plus their ends. The ratio, a ratio
  of voltages, is in V/V, and so is its spread's limit, `max_ratio_3sigma`; both
  were in 1 while the bench and spec were Python, and their units moved to V/V
  at the port, every value the same
  ([decisions/specs.md](../../docs/internal/decisions/specs.md), "A ratio of two
  quantities of one dimension is stated in that ratio's unit, ..."). The divider
  draws its input's voltage over its resistance from what drives `vin`, the
  supply in the bench. No use gives it a budget, so over corners and
  temperatures it may draw at most a quarter more than it drew when the limit
  was set: 99.6 µA on SKY130 (at -40 °C, where its 18.1 kΩ is lowest, with 5 µm
  units) and 224 µA on GF180MCU (at 125 °C, 14.7 kΩ, with 5 µm units), before
  layout and within 0.4 µA after; with 6 µm units, GF180MCU's draw 187 µA, and
  with 19 µm units SKY130's 28.5 µA. Its area may be at most a quarter more than
  the cell's when the limit was set on GF180MCU, with M3 port columns beside the
  row, 6.84 × 7.84 µm, and 93 µm² on SKY130, today's cell rounded up, with units
  long enough to hold SKY130's preferred current
  ([Resistor current](#resistor-current)); the cell is now 5.75 × 8.85 µm and
  3.61 × 24.29 µm, with M3 pins beside the row. As the divider of a reference,
  such as the one that `ota_low_offset` buffers, it would draw several times the
  buffer's 30 µA on GF180MCU, and about as much on SKY130: such a divider needs
  longer units.
- `requirements/`: what a use requires on each PDK, which the spec reads: the
  limits on the ratio's error and its spread, the current and the area
  (`VoltageDividerRequirements`), with where each comes from. The total
  resistance's 10 % stays in the spec, as a check of the circuit against the
  PDK's sheet resistance.

`bazel test //...` runs the whole suite at the parameter files' sizes and at
`voltage_divider_units2_2`, a variant (`ledare_variant` in `BUILD.bazel`) with
an even chain of 2 + 2 units, which turns the first unit over, 14 µm long on
sky130A where the parameter files' are 19 µm: the two qualified sizes. Its
qualification table, which
`bazel run //blocks/voltage_divider:voltage_divider_qualification_table` renders
from the spec checks' reports, gives the block's results on both PDKs, before
and after layout. The [qualification record](qualification/README.md) gives the
layout's results over the full spec at those sizes and at sweep points of the
unit length on both PDKs, which its sweep reruns on demand, the authored
construction's at other chains when it was the layout, and what the pins mean
for a parent.

## Layout

The layout is a stick diagram, `voltage_divider.stk`, which the BUILD names as
its `layout` (`layout = "voltage_divider.stk"`). It states what the routing
pictures that drew the block until its port stated
([proposals/done/stick_blocks.md](../../docs/proposals/done/stick_blocks.md),
step 5): one row of resistors, `chain`, above its body, the substrate tap's
rail; `vin`'s and `vss`'s columns on `m3` beside the row, outside its ends, from
the bottom edge to the top, joined to the first unit's free terminal and the
last unit's end; `out`'s column over the joint between the legs to the nearer
edge, the top at 2 + 1 and the bottom, across the rail, at 2 + 2; and a strap of
each net between the terminals that meet, on `m1` on SKY130 and on `m2` on
GF180MCU, `vin`'s and `vss`'s on `m1` to their columns on SKY130 and `m3` on
GF180MCU. `vss`'s column feeds the body by an `m2` strap that lands at the
rail's end. Its `require` refuses another chain than the targets' two, naming
`voltage_divider_procedural`, whose procedural layout draws any.

The pins are `m3` columns that reach the cell's edges, `vin`'s and `vss`'s from
the bottom edge to the top and `out`'s to the nearer edge, where a parent
reaches them from outside the cell, which leaves no layer open: a diagram
parent's `m3` column stands on each pin, out of an edge that the pin reaches, to
a track beyond it
([stick_format.md, Rows of cells](../../docs/stick_format.md#rows-of-cells)). A
via that lands on a pin needs its pad on the pin's layer within the pin's
height, 0.38 µm on GF180MCU and 0.32 µm on SKY130, which no `m1` run at a unit's
head is (0.23 and 0.14 µm tall). The schematic declares no edge for them.
`voltage_divider_procedural` draws the same pins. `voltage_divider_layout_test`
draws such a parent, `voltage_divider_parent.stk`, over the cells that the build
drew, on both PDKs at both chains, joining every pin, and
`voltage_divider_procedural_layout_test` draws the same parent over the cells
that the script drew.

The diagram states the cuts that the design needs where the lowering would
otherwise choose others, and keeps no single cut:

- **Two cuts where `vss`'s `m2` strap feeds the body.** On GF180MCU it lands on
  the body with two side by side, `via(body, cuts = "two_x")`; on SKY130 it
  meets `vss`'s column with two one above the other, which the lowering takes
  unstated since its lengths are one level
  ([lowering_objective.md](../../docs/proposals/done/lowering_objective.md),
  step 7), where the diagram stated `cuts = "two_y"`. The pictures' parameters
  kept one cut at each, the landing's second pad said not to fit its pin's
  window and the column's second cut to take the 2 + 1 cell past its area limit:
  on the diagram's cells both fit, and pass DRC and LVS, the SKY130 2 + 1 cell
  155 nm taller, 87.69 µm², so the redundant cuts' check finds none short.
- **Two cuts at each head on GF180MCU,** `cuts = "two_x"` on the heads' joins,
  for electromigration (see [Electromigration](#electromigration)): the pictures
  left each head by two landings of one cut each, one each side of its label,
  joined over it by overlays, which no diagram can say; one landing with room
  for two cuts carries the same, and the lowering drew it so without the
  statement, which now holds it.
- **Two cuts one above the other on SKY130** where the heads' `m1` straps join
  `vin`'s and `vss`'s columns, as the pictures' drawing had them. While the
  lowering ranked the rows' span before the wire length, and weighed the cell's
  width in no level, it stood them side by side, and the cell grew wider, past
  the area limit at 2 + 1 (below), so the diagram stated `cuts = "two_y"`. Since
  the lowering's lengths are one level
  ([lowering_objective.md](../../docs/proposals/done/lowering_objective.md),
  step 7) it takes them one above the other unstated, and draws the same cells,
  at both chains.

What the port found, by class (proposals/done/stick_blocks.md, "What a picture
says that a stick diagram can't"):

- **The lowering's own choice, class (b): the cells' width on SKY130.** Drawn
  from the diagram as first written, the 2 + 1 cell was 4.01 µm wide, 96.78 µm²,
  past its 93 µm² limit, where the picture's was 3.84 µm, 92.68 µm². The columns
  stood no further out: `vss`'s centre stood at 1.62 µm from the axis, the
  picture's at 1.735. The cell's edge was the pad of the via where each head's
  `m1` strap joins its column, two cuts side by side, which reached 2.005 µm,
  past the column's metal; the picture's lowering stood them one above the
  other, within 1.92. Every level of the lowering's objective was the same
  either way (connections by one cut, line ends, the rows' span, wire length,
  bounded edges and choices not preferred): none of them weighs the cell's
  width, so the solve's tie chose the axis; stating it takes the 2 + 1 cell from
  4.01 to 3.61 µm wide. At 2 + 2 the cell was 4.84 µm wide, and the 400 nm that
  it lost come from two choices: the heads' axis, stated alone, takes it to 4.64
  µm; and where `vss`'s column meets the body's strap the wire length's level
  chose two cuts side by side, 155 nm of wire less (23780 against 23935 nm) for
  200 nm of width that no level counts, which stating that via's axis too takes
  to 4.44 µm, 155 nm taller. The cells are 3.61 × 24.29 µm, 87.69 µm², and 4.44
  × 19.29 µm, 85.65 µm², both smaller than the pictures'. Since the lowering's
  lengths are one level
  ([lowering_objective.md](../../docs/proposals/done/lowering_objective.md),
  step 7), which count the cell's width, it chooses both axes so unstated, the
  same cells, and the diagram states neither.
- **An expressivity gap, class (c), that costs nothing here: a head left by two
  landings.** gf180mcuD's pictures left each head by two separately placed
  landing stacks, a cut of `via1` each side of its label, joined over it by an
  overlay on `m2`, and `vin`'s and `vss`'s heads by a second on `m3`. A
  diagram's join on a terminal makes one via, and its `cuts` is the room in that
  one via: nothing places a second via on one terminal, orders two apart on it,
  or joins them over its label. The diagram lands each head once with room for
  two cuts side by side. The landings' `via1` and `via2` carry 0.71 to 0.72 of
  their electromigration limit at 2 + 1 and 0.53 to 0.54 at 2 + 2, as the
  pictures' did, and the cells are smaller; a head's two cuts stand side by side
  on one pad, where the pictures' stood one each side of its label.

Measured on the cells that the diagram draws, with GF180MCU's 6 µm units and
SKY130's 19 µm (14 µm at 2 + 2), by the block's spec checks before and after
layout, beside the pictures' cells that the port replaced:

| Measure | GF180 2 + 1 | SKY130 2 + 1 | GF180 2 + 2 | SKY130 2 + 2 |
| -- | -: | -: | -: | -: |
| Cell, diagram (µm) | 5.75 × 8.85 | 3.61 × 24.29 | 7.15 × 8.85 | 4.44 × 19.29 |
| Area, diagram / picture (µm²) | 50.89 / 52.77 | 87.69 / 92.68 | 63.28 / 65.15 | 85.65 / 90.08 |
| Area limit (µm²) | 67 | 93 | 67 | 93 |
| Ratio after layout (V/V) | 0.3334 | 0.3334 | 0.5 | 0.5 |
| Current from `vin` after layout (µA) | 187.2 | 28.48 | 140.4 | 28.63 |
| Shapes, diagram / picture | 146 / 167 | 130 / 129 | 177 / 204 | 158 / 159 |

The cell dimensions and areas include SKY130's 0.48 µm strip spacing (poly.9,
licon.2c and npc.5), measured on 2026-11-02. The user set the SKY130 area limit
on 2026-11-02, the picture's 2 + 1 cell rounded up. Any change that grows the
cell past it fails `test_area`, and its limit goes back to the user.

### Electromigration

Across the supply, the divider draws the most at its use's highest supply, 1.1
of nominal on gf180mcuD and 1.083 on sky130A, and at the low resistances of the
passive corners (`ll` and `lh`, GF180MCU's `res_ff`), 1.24 times as much as with
typical resistors on gf180mcuD, the same at every MOSFET corner. With 5 µm units
it carried 306 µA there at 125 °C (230 µA at 2 + 2), and each chain's picture,
then one for both PDKs (sky130A's still is), drew it at least widths: the `m1`
from each unit's head, 0.23 µm, at 1.99 of GF180MCU's limit at 125 °C (its
design manual, section 14.2; 1.49 at 2 + 2), `vin`'s and `vss`'s straps, 0.28 µm
on `m3`, at 1.63 (1.22), the one `via1` and `via2` where each landed, at 1.70
(1.28), and each of the two contacts on a unit's head, which share its current,
at 1.09 (0.82); `known_overcurrents` listed them.

A picture's `width` sized wires from `m2` up only, and a via that landed on a
terminal was one cut, so gf180mcuD's pictures left each head by two landings;
the diagram lands each once with room for two cuts. Both run the chain on `m2`
(see [Layout](#layout)), and the parameters state the chain's wires from `m2` up
0.46 µm wide (`wire_width`; `parameters/gf180mcuD.txtpb` has the arithmetic). A
head's contacts are one row across its strip, so a wider strip, which holds
more, draws as much more current at a length: 6 µm units lower the current to
256 µA (192 µA at 2 + 2). The electromigration test
(`:voltage_divider_gf180mcuD_electromigration`), at every MOSFET corner with
every passive corner, then finds every wire and cut within its limit: at worst
each head's contacts, 0.92 (0.69 at 2 + 2), the landings' `via1` and `via2`,
0.72 (0.54), and the `m2` joints and `m3` straps, 0.56 mA per µm, 0.83 (0.62),
on the cells that the diagram draws as on the pictures'; nothing is listed.
`voltage_divider_procedural` and its variant also run the chain on `m2` from two
landings on each head and pass: their worst is the heads' contacts too, 0.92
(0.69 at 2 + 2). These figures were refreshed with both constructions on
2026-11-02, and with the pictures on 2026-11-05.

On sky130A, whose units are long enough to hold SKY130's preferred current
([Resistor current](#resistor-current)), it carries much less, 34.2 µA at its
use's 90 °C and 1.083 of the supply, at its low resistances too (`ll`) (34.4 µA
at 2 + 2), against SKY130's higher limits (its standard cells' tech LEF), and
passes with `m1` joints at the least widths: at most the `via1` connections from
the heads to the straps, 0.06 of its limit at both chains (0.12 at 2 + 1 with
each of `vss`'s vias one cut, `vss` stated whole), and the `m1` from each head,
0.14 µm, 0.09 (0.09); each head's contact, a licon on poly, 0.034 mA, 0.12 of
`licon`'s figure at 90 °C, 0.28 mA, Ledare's rough estimate of it, GF180MCU's
COMP contact's at 110 °C, the most (0.12). The 2026-11-02 refresh gives the same
worst ratio for `voltage_divider_procedural` and its variant. With 5 µm units it
carried 123 µA at 1.1 of the supply, 1.98 V, which its use no longer states, the
`via1` at 0.42. Its heads, 0.35 µm wide, have no room for two landings.

## Resistor current

The resistor current test (`:voltage_divider_<pdk>_resistor_currents`) holds
each unit's current per µm of its width, at the use's supplies and every MOSFET
corner with every passive corner, to the PDK's figure: GF180MCU's HRES.11, 1 mA
per µm, a limit for a resistor's life, and SKY130's 500 µA, where
`res_high_po`'s models are valid. Beside it, SKY130 prefers at most 100 µA per
µm, a guideline, which a test of its own holds
(`:voltage_divider_sky130A_preferred_resistor_currents`); GF180MCU states no
such figure. With 5 µm units the chain carried 345 µA per µm at its use's
highest supply and low resistances, 3.5 of it (258 at 2 + 2, 2.6), so its
sky130A units are 19 µm, and the even chain's 14 µm, as the user decided
([proposals/done/signoff.md](../../docs/proposals/done/signoff.md), decision 16;
`decisions/blocks.md`, "The divider's units are 19 µm on sky130A, ..."): they
carry 97.7 µA per µm, 34.2 µA in the strip's 0.35 µm, at 1.083 of the supply, 90
°C and `ll` (98.3 µA per µm at 2 + 2), 0.98 of the guideline and 0.20 of the
figure. Their cells are now 87.69 and 85.65 µm² (92.68 and 90.08 as the pictures
drew them), with the strips 0.48 µm apart. The user set the shared sky130A area
limit to 93 µm² on 2026-11-02, the 2 + 1 cell rounded up; 20 µm units take 96.52
µm² (qualification/README.md). The previous 80 µm² was measured with the strips
0.21 µm apart, which broke licon.2c, npc.5 and poly.9. The odd chain at 14 µm
would carry about 130 µA per µm, above the preferred 100. Four 14 µm units
provide 56 µm of resistor body, close to three 19 µm units' 57 µm; four 19 µm
units instead take 113.43 µm², over the 93 µm² limit. Each chain therefore
states its own length, the variant's in `BUILD.bazel`.

## Matching

The unit resistors R0 to R2 are a matched group at the moderate level
(`voltage_divider.schi.star`), as resistors that set a ratio are: the spec holds
the ratio within 0.1 %. The matching test (`:voltage_divider_<pdk>_matching`)
measures the group by its strips (see "Checks" in
[layout.md](../../docs/layout.md#checks)), and the symmetry test compares its
units' drops at the typical DC state, across the supply: the share of each
unit's voltage that its wiring takes, held within a tenth of two units' spread
at one sigma, 0.17 % on gf180mcuD, with Ledare's estimated resistor mismatch,
and 0.16 to 0.19 % on sky130A. Every target meets it, its units at most 0.040 %
apart on gf180mcuD, where in the pictures' layout the wiring of the chain's end
units takes 0.11 % and the middle one's 0.07 %, and 0.030 % on sky130A. By
moderate's techniques, both layouts draw units of one size, side by side in one
row, but in the chain's order: the top leg's two units at the row's left and the
bottom leg's one at its right, so a gradient along the row moves the ratio,
which the bottom leg's unit between the top leg's two would cancel; and nothing
beside the row's end units. The simulations have no gradients, so the spec can't
show it.

So every target falls short, on both PDKs, of the current direction, as the
chain turns every other unit over; of the interdigitation, as each member is one
unit; and of the dummies, at the row's ends. Its units fall short of the
non-minimum size, a guideline, twice their class's least width: 1 µm,
poly_high's least, on gf180mcuD, and 0.35 µm on sky130A, the one width of
SKY130's five of res_high_po that the descriptor offers. Its exceptions file
lists each, with why. The block's picture on sky130A fell short of the same
metal, as out's via on R1's upper head stood over R1's strip on m2 and m3, 1.66
% of its area, which the lowering does nothing to keep off a matched strip
(proposals/framework_feedback.md, "The lowering keeps no via's pads off a
matched strip"); since its matched heads' li reaches 0.12 µm past their mcons
(TCONOVLP; proposals/done/pdk_rules.md, G22), it meets it, as the matching test
measures it. The rules read the units, not the legs, whose ratio the spec holds.

The spec measures the units' random mismatch: `test_ratio_spread` holds the
ratio's 3-sigma spread, relative to its target, of 64 Monte Carlo samples at the
nominal condition, by its 95 % upper bound, to the requirements' limit, 5.21 %
on gf180mcuD and 4.78 % on sky130A. No use gives the divider one, so each is
1.25 times the larger of the bound that the samples gave when the limit was set
and the bound that 64 samples give of Pelgrom's figure, below, 1.174 times it
(`requirements/`), as the samples' bound is one draw, which a change that deals
them again moves. The even chain shares the limits, as it shares the area's and
the current's: a limit is the use's. On sky130A the samples vary the units by
SKY130's models of res_high_po. GF's models draw no mismatch of ppolyf_u_1k, so
on gf180mcuD they vary the units' bodies by Ledare's estimate of it, 3.47 % µm a
device, SKY130's res_high_po's and res_xhigh_po's figure
([proposals/done/estimates.md](../../docs/proposals/done/estimates.md), step 2),
which its results name: its qualification table marks the row, and its sign-off
table's spec line reads "Spec: OK, with Ledare's estimated resistor mismatch".

By Pelgrom's law alone, a unit's body spreads by the coefficient over the square
root of its area: on gf180mcuD, 6 µm by 0.97 µm after the models' `r_dw`, 1.44
%, and 1.40 % of the unit, whose heads don't vary; on sky130A, 19 µm by 0.35 µm,
1.35 %, and with its end's 8.5 % of 590 Ω, 1.33 % of the unit (1.54 % at 14 µm).
The ratio's relative error is the top leg's share of the chain times the
difference of the legs' relative errors, so it spreads by nt / n × sqrt(1 / nb +
1 / nt) of a unit, with nt units above the output, nb below and n in all: 0.82
at 2 + 1 and 0.5 at 2 + 2. Against that arithmetic, at 3 sigma, measured on
2026-11-01:

| Ratio's 3-sigma spread | GF180 2 + 1 | SKY130 2 + 1 | GF180 2 + 2 | SKY130 2 + 2 |
| -- | -: | -: | -: | -: |
| By Pelgrom's law | 3.43 % | 3.26 % | 2.10 % | 2.31 % |
| Before layout: estimate, 95 % bound | 3.55 %, 4.17 % | 2.89 %, 3.39 % | 2.49 %, 2.93 % | 2.03 %, 2.38 % |
| After layout: estimate, 95 % bound | 3.55 %, 4.17 % | 2.89 %, 3.39 % | 2.49 %, 2.92 % | 2.02 %, 2.37 % |
| Limit | 5.21 % | 4.78 % | 5.21 % | 4.78 % |

The estimates are 0.88 to 1.19 times the arithmetic, within the interval in
which 64 samples give a standard deviation at 99.9 %, 0.72 to 1.30 times the
population's; the authored construction's are the same to 0.002 %. Taking the
arithmetic as the population's spread, a redraw of the samples fails the limit
at 2 + 1 about 0.06 % of the time on gf180mcuD and 0.3 % on sky130A, where 1.25
times this draw's bound, 4.24 %, would fail about one time in ten, as the draw
fell at 0.89 of the arithmetic. Layout lowers each by about a thousandth of
itself, as the wires that extraction adds don't vary. The spread is 29 (SKY130)
and 36 (GF180) times the 0.1 % to which `test_ratio` holds the ratio without
mismatch: by Pelgrom's law, a divider whose ratio held 0.1 % at 3 sigma would
take units of more than 1000 times the area.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/voltage_divider:voltage_divider_signoff_table` prints, the
even chain's by `voltage_divider_units2_2_signoff_table`, and the procedural
layout's by `voltage_divider_procedural_signoff_table` and
`voltage_divider_units2_2_procedural_signoff_table`
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
