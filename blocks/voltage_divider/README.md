# Voltage divider

A resistive divider from chains of identical poly unit resistors, so that the
ratio does not depend on the sheet resistance. Its schematic is a script, as the
chains follow from the parameters
([schematic_scripts.md](../../docs/schematic_scripts.md)).

- `voltage_divider.star`: the schematic, a Starlark script that the build
  evaluates, with no Python of the block's. The unit resistors are a matched
  group at the moderate level, as resistors that set a ratio are (see "Matching
  helpers and overrides" in `docs/intents.md` and "Blocks declare their groups
  at the levels their targets ask for" in `docs/decisions/blocks.md`). The
  layout and the tests import its generator from the module that the build
  writes, `blocks.voltage_divider.voltage_divider`, and read the chain's nets
  from its circuit.
- `voltage_divider.bench`: the bench, as data
  ([bench_format.md](../../docs/bench_format.md)), which the runner checks the
  block against: its fixture, the divider across the supply, its output
  unloaded, and an OperatingPoint of it, its output's voltage and the supply's
  current, of which the spec computes the ratio,
  `divider.voltages["out"] / condition().vdd`, and the total resistance, the
  supply over the current.
- `voltage_divider_layout.py`: the layout. The matched unit resistors stand in
  one row of resistors, in the order of the chain, every other one turned over
  so that each meets the next at the end they share, and the last upright, its
  ground end above the substrate tap's rail. A routing picture of the chain on
  each PDK ([pictures.md](../../docs/pictures.md)) joins the terminals that
  meet: on SKY130 by `m1` runs, and on GF180MCU, whose electromigration limits
  at 125 °C neither an `m1` run nor one cut meets, by `m2` from two landings on
  each head, which two overlays join over its label (see
  [Electromigration](#electromigration)). `UNITS2_1_SKY130A` and
  `UNITS2_1_GF180MCUD` draw the parameter files' two units above the output and
  one below, and `UNITS2_2_SKY130A` and `UNITS2_2_GF180MCUD` the two and two of
  `voltage_divider_units2_2`. The ports' pins are m3, which a parent's `connect`
  joins. See [Layout](#layout).
- `voltage_divider_procedural_layout.star`: the layout of a block of its own,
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
  It draws a chain of any length. Its pins on SKY130 stay on M1 at the units'
  heads, of which a parent's `connect` joins `vss`'s and `vin`'s; on GF180MCU
  the output's and the ground's are its M2, which `connect` joins, and the
  input's the first unit's head, 0.46 µm tall since the metal around the matched
  contacts of step 8c (`decisions/blocks.md`, "Voltage divider").
- `voltage_divider_authored_layout.py`: the authored construction in Python,
  which was the layout until the pictures (step 3 of
  [proposals/done/composition.md](../../docs/proposals/done/composition.md)),
  and then `voltage_divider_procedural`'s until its script
  ([proposals/procedural_layouts.md](../../docs/proposals/procedural_layouts.md),
  step 5b): test code now (`testonly`), which
  `voltage_divider_procedural_parity_test` holds the script's graph, rows and
  statements to, byte for byte, until the routing-construction API
  ([routing.md](../../docs/routing.md)) goes, at that proposal's step 8. The
  parameter that chose it, `routing`, went from the parameters' message when the
  construction became a block of its own, with no `reserved` entry
  ([decisions/blocks.md](../../docs/decisions/blocks.md), "A parameter that no
  layout of the block draws is deleted from its proto, ...").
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
  ([decisions/specs.md](../../docs/decisions/specs.md), "A ratio of two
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
  ([Resistor current](#resistor-current)); the cell is now 5.53 × 8.84 µm and
  3.84 × 24.135 µm, with M3 pins beside the row. As the divider of a reference,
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

A routing picture names the units by the schematic's names, `R0.a` to `R3.b`, so
it draws one chain: on each PDK the layout routes the parameter files' chain of
2 + 1 units from `UNITS2_1_*` and `voltage_divider_units2_2`'s 2 + 2 from
`UNITS2_2_*`, and refuses another chain by name, before placement. The two are
the chains of the targets, which the whole suite runs at; another chain needs a
picture of its own, or `voltage_divider_procedural`, whose procedural layout
draws any chain (`decisions/blocks.md`, "The voltage divider's layout is its
picture, ..."). A general means of varying a picture's counts, a picture-editing
tool that the user has deferred, is to lift the restriction
(`docs/proposals/framework_feedback.md`, "A picture can't be edited
structurally, ...").

On SKY130, `UNITS2_1_SKY130A` joins the terminals that meet by `m1` runs:

```text
         A         T         O               S
top      ↑                   ↑               ↑
         ║@vin↕              ║@out      @vss↕║
chain    •──[─R0.a    R1.b ──•── R2.a     ]  ║
         ║  [                             ]  ║
         ║  [ R0.b ── R1.a       R2.b ────]──•
         ║  [                             ]  ║
         ║  [─────── vss ────────────────•]━━•
         ║                                   ║
bottom   ↓                                   ↓
```

On GF180MCU, whose electromigration limits at 125 °C neither an `m1` run from a
head nor one cut meets (see [Electromigration](#electromigration)),
`UNITS2_1_GF180MCUD` leaves each head by two vias that land on it, one each side
of its label, and runs the chain on `m2`, `vin`'s and `vss`'s ends on `m3` to
tees on their straps:

```text
         A           T            O                 S
top      ↑                        ↑                 ↑
         ║@vin↕                   ║@out        @vss↕║
chain    ╠═══[═•R0.a•  •R1.b•━━━━━•━━━━━•R2.a•  ]   ║
         ║   [                                  ]   ║
         ║   [ •R0.b•━━•R1.a•           •R2.b•══]═══╣
         ║   [                                  ]   ║
         ║   [─────── vss ─────────────────────•]━━━•
         ║                                          ║
bottom   ↓                                          ↓
```

The label stands between a head's two landings, so two overlays, drawn one over
the other, join them over it: `HEADS2_1_GF180MCUD` every head's on `m2`, and
`ENDS2_1_GF180MCUD` `vin`'s and `vss`'s on `m3` too, whose landings rise to
`m3`; joined on one layer only, their stacks' pads must stand apart, which the
head's 0.81 µm of `m1` doesn't hold:

```text
         A           T            O                 S
chain          •━━━━•  •━━━━•           •━━━━•

               •━━━━•  •━━━━•           •━━━━•
```

```text
         A           T            O                 S
chain          •════•

                                        •════•
```

The pins are `m3`, as a parent's `Layout.connect` lands a via stack on each,
whose pad on the pin's layer must fit within the pin's height, 0.38 µm on
GF180MCU and 0.32 µm on SKY130, which no `m1` run at a unit's head is (0.23 and
0.14 µm tall): `vin`'s and `vss`'s are straps (`↕`) beside the row, outside its
brackets, so that they stand over no unit, from the bottom edge to the top,
joined to the first unit's free terminal and the last unit's end; `out`'s is a
column from a via on the joint between the legs to the nearer edge, the top here
and the bottom, across the rail, at 2 + 2. `vss`'s strap is fed on `m2` from a
via at the rail's end, as a picture lands on a rail with a via. The schematic
declares no edge for them, as the authored construction, which draws the same
schematic, keeps its `m1` pins at the heads, which `finish` would refuse for a
port with an edge that they don't reach. `voltage_divider_layout_test` joins
every pin from a parent with `connect`, on both PDKs at both chains.

Measured with the repository's pinned PDKs, extractor and simulator, with
GF180MCU's 6 µm units and SKY130's 19 µm (14 µm at 2 + 2), the pictures on
2026-11-05 and the authored construction, on its row of resistors, on
2026-11-20, whose cells `voltage_divider_procedural`'s script draws byte for
byte since. Both constructions and both chains ran the whole spec and the
physical checks, through the sweeps in the
[qualification record](qualification/README.md#reproduce). Ratio and current are
the worst over their spec conditions; resistance is at the nominal condition.
Dimensions and shape counts are from the current goldens:

| Measure | GF180 2 + 1 | SKY130 2 + 1 | GF180 2 + 2 | SKY130 2 + 2 |
| -- | -: | -: | -: | -: |
| Cell, picture (µm) | 5.53 × 8.95 | 3.84 × 24.135 | 6.93 × 8.95 | 4.67 × 19.29 |
| Cell, authored construction (µm) | 4.92 × 8.84 | 3.18 × 24.135 | 6.32 × 8.84 | 4.01 × 19.135 |
| Area, picture / authored (µm²) | 49.49 / 43.49 | 92.68 / 76.75 | 62.02 / 55.87 | 90.08 / 76.73 |
| Ratio error after layout, picture | +0.0140 % | +0.0077 % | +0.0005 % | +0.0005 % |
| Ratio error after layout, authored construction | +0.0128 % | −0.0009 % | +0.0099 % | +0.0000 % |
| Total resistance over the schematic's, picture / authored | +0.100 / +0.062 % | +0.078 / +0.045 % | +0.093 / +0.065 % | +0.100 / +0.061 % |
| Current from `vin` after layout, picture / authored (µA) | 187.2 / 187.3 | 28.5 / 28.5 | 140.4 / 140.5 | 28.6 / 28.6 |
| Pins, picture (µm): `vin`, `vss`; `out` | 0.46 × 8.95; 0.46 × 0.81 | 0.30 × 24.135; 0.30 × 2.405 | 0.46 × 8.95; 0.46 × 1.74 | 0.30 × 19.29; 0.30 × 1.185 |
| Shapes, picture / authored | 167 / 107 | 129 / 95 | 204 / 144 | 159 / 123 |

The cell dimensions and areas include SKY130's 0.48 µm strip spacing (poly.9,
licon.2c and npc.5), measured on 2026-11-02. The picture layouts fit their
shared 93 µm² area limit: 92.6784 µm² at 2 + 1 and 90.0843 µm² at 2 + 2. The
user set the limit on 2026-11-02, the 2 + 1 cell's area rounded up. The previous
80 µm² came from strips 0.21 µm apart, which broke those rules. Any change that
grows the cell fails `test_area`, and its limit goes back to the user. The
electrical measurements above include that spacing and today's cut choices.
Rerunning main's (`29c9802b`) 0.21 µm drawing rules reproduced its GDS byte for
byte: the base's ratio error was already +0.0202268 %, against +0.0201582 % at
0.48 µm, with each of `vss`'s vias one cut (`vss` stated whole). The older
+0.0122 % figure was already stale on main; its difference from today's figure
is not the strip spacing's effect (qualification/README.md).

The limit on the ratio's error is 0.1 %. At 2 + 1 the vias between the chain and
the `vin` and `vss` pins move the ratio: `vss`'s in the lower leg raise it,
`vin`'s in the upper lower it by half as much, as the upper leg is twice the
lower. The SKY130 base keeps one cut at `vss`'s `via2` where the rail's `m2`
feed meets its strap (`via.S.chain+4`), whose second cut would take the cell to
93.27 µm², past its limit, and two at `vss`'s other vias; the even chain keeps
none. GF180MCU keeps one at the landing on the substrate tap's rail
(`chain.landing`), whose second cut's pad fits its pin's window neither way, at
both chains; there `via.S.chain+4` holds two cuts, for which each cell is 0.11
µm taller, 8.95 µm rather than 8.84 µm (+1.2 % of its area). Named too, it would
draw the cell of `vss` stated whole again, 48.89 µm² at 2 + 1, but its second
cut fits, so the parameters don't name it. With 19 µm units the complete
picture's error is +0.0077 %, where it was +0.0202 % with each of `vss`'s vias
one cut (`vss` stated whole); on GF180MCU, with each end head's two stacks of
`via1` and `via2` in parallel and 6 µm units, +0.0140 %. At 2 + 2, where the
legs are alike, they balance. With `m2` pins, one cut each, it moved by +0.033 %
and +0.022 % (a draft with 5 µm units, not kept: the supplies' straps are `m3`,
which an abutting neighbour's continue). The authored construction's ratio on
SKY130, where the pins are the units' own `m1`, has none of those vias; on
GF180MCU it uses head pins without the picture's `m3` straps. Where the picture
is worse: it draws the targets' two chains only; the cell is 0.61 µm (GF180MCU)
and 0.66 µm (SKY130) wider, for the straps beside the row, and on GF180MCU 0.11
µm taller, for the two cuts where the rail's feed meets `vss`'s strap; the ratio
is further from its target at 2 + 1 (qualification/README.md); and it joins the
last unit to the rail through vias and `m2`, where the authored construction
draws one straight `m1` wire. With the rail as the ground's pin, as a draft with
`m1` pins had it, the rail's two vias, 9.6 Ω on GF180MCU, stood in the lower
leg, 0.14 % of the ratio. The shapes added are the vias, the straps and their
runs.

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

A picture's `width` sizes wires from `m2` up only, and a via that lands on a
terminal is one cut, so gf180mcuD's pictures leave each head by two landings and
run the chain on `m2` (see [Layout](#layout)), and the parameters state the
chain's wires from `m2` up 0.46 µm wide (`wire_width`;
`parameters/gf180mcuD.txtpb` has the arithmetic). A head's contacts are one row
across its strip, so a wider strip, which holds more, draws as much more current
at a length: 6 µm units lower the current to 256 µA (192 µA at 2 + 2). The
electromigration test (`:voltage_divider_gf180mcuD_electromigration`), at every
MOSFET corner with every passive corner, then finds every wire and cut within
its limit: at worst each head's contacts, 0.92 (0.69 at 2 + 2), the landings'
`via1` and `via2`, 0.72 (0.54), and the `m2` joints and `m3` straps, 0.56 mA per
µm, 0.83 (0.62); nothing is listed. `voltage_divider_procedural` and its variant
also run the chain on `m2` from two landings on each head and pass: their worst
is the heads' contacts too, 0.92 (0.69 at 2 + 2). These figures were refreshed
with both constructions on 2026-11-02, and with the pictures on 2026-11-05.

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
figure. Their cells are now 92.68 and 90.08 µm², with the strips 0.48 µm apart.
The user set the shared sky130A area limit to 93 µm² on 2026-11-02, the 2 + 1
cell rounded up; 20 µm units take 96.52 µm² (qualification/README.md). The
previous 80 µm² was measured with the strips 0.21 µm apart, which broke
licon.2c, npc.5 and poly.9. The odd chain at 14 µm would carry about 130 µA per
µm, above the preferred 100. Four 14 µm units provide 56 µm of resistor body,
close to three 19 µm units' 57 µm; four 19 µm units instead take 113.43 µm²,
over the 93 µm² limit. Each chain therefore states its own length, the variant's
in `BUILD.bazel`.

## Matching

The unit resistors R0 to R2 are a matched group at the moderate level
(`voltage_divider.star`), as resistors that set a ratio are: the spec holds the
ratio within 0.1 %. The matching test (`:voltage_divider_<pdk>_matching`)
measures the group by its strips (see "Checks" in
[layout.md](../../docs/layout.md#checks)), and the symmetry test compares its
units' drops at the typical DC state, across the supply: the share of each
unit's voltage that its wiring takes, held within a tenth of two units' spread
at one sigma, 0.17 % on gf180mcuD, with Ledare's estimated resistor mismatch,
and 0.16 to 0.19 % on sky130A. Every target meets it, its units at most 0.039 %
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
SKY130's five of res_high_po that the descriptor offers. `BUILD.bazel` lists
each, with why. The block's picture on sky130A fell short of the same metal, as
out's via on R1's upper head stood over R1's strip on m2 and m3, 1.66 % of its
area, which the lowering does nothing to keep off a matched strip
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
