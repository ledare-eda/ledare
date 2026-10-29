# Voltage divider

A resistive divider from chains of identical poly unit resistors, so that the
ratio does not depend on the sheet resistance. An example of a generator
written as code: the chains follow from the parameters.

* `voltage_divider.py`: the generator. The unit resistors are a matched
  group at the moderate level, as resistors that set a ratio are (see
  "Matching helpers and overrides" in `ic/ledare/docs/intents.md` and
  "Blocks declare their groups at the levels their targets ask for" in
  `ic/ledare/docs/decisions/blocks.md`).
* `voltage_divider_bench.py`: measures the ratio and the total resistance.
* `voltage_divider_layout.py`: the layout. The matched unit resistors stand
  in one row of resistors, in the order of the chain, every other one turned
  over so that each meets the next at the end they share, and the last
  upright, its ground end above the substrate tap's rail. A routing picture
  of the chain ([pictures.md](../../ledare/docs/pictures.md)) joins the
  terminals that meet by `m1` runs; `UNITS2_1` draws the parameter files'
  two units above the output and one below, and `UNITS2_2` the two and two
  of `voltage_divider_units2_2`. The ports' pins are m3, which a parent's
  `connect` joins. See [Layout](#layout).
* `voltage_divider_authored_layout.py`: the authored construction, which
  was the layout until the pictures (step 3 of
  [proposals/done/composition.md](../../ledare/docs/proposals/done/composition.md)),
  kept beside them as Ledare's small example of authored routing on
  resistor terminals, without rows: `Layout.resistors` places the units
  and their tap, and straight M1 wires authored with the
  routing-construction API ([routing.md](../../ledare/docs/routing.md))
  join them, the last unit's ground end to the rail among them. It draws a
  chain of any length, but no target or variant can select it, as a
  variant runs its block's layout: scratch code draws it, with DRC and LVS
  through `ic/ledare/layout/check.py`, and a sweep, through layout and the
  whole spec, given
  `--layout=ic.blocks.voltage_divider.voltage_divider_authored_layout:voltage_divider_authored_layout`
  after its file, one layout for all of the run's variants
  ([sweeps.md](../../ledare/docs/sweeps.md), "Things to know"). Its pins
  stay on M1 at the units' heads, of which a parent's `connect` joins
  `vss`'s on both PDKs and `vin`'s on SKY130 only (`decisions/blocks.md`,
  "Voltage divider").
* `voltage_divider_spec.py`: the ratio is within 0.1 % over corners and
  temperatures; the total resistance is within 10 % of the estimate from the
  PDK's sheet and end resistance. The divider draws its input's voltage
  over its resistance from what drives `vin`, the supply in the bench. No
  use gives it a budget, so over corners and temperatures it may draw at
  most a quarter more than it drew when the limit was set: 99.6 µA on
  SKY130 (at -40 °C, where its 18.1 kΩ is lowest) and 224 µA on GF180MCU
  (at 125 °C, 14.7 kΩ), before layout and within 0.4 µA after. Its area
  may be at most a quarter more than the cell's when the limit was set, with
  M3 port columns beside the row, 5.32 × 10.29 µm on SKY130 and
  6.84 × 7.84 µm on GF180MCU; the cell is now 3.30 × 10.135 µm and
  5.84 × 7.84 µm, with M3 pins beside the row. As the divider of a
  reference, such as the one that `ota_low_offset` buffers, it would draw
  several times the buffer's 30 µA: such a divider needs longer units.
* `requirements/`: what a use requires on each PDK, which the spec reads:
  the limits on the ratio's error, the current and the area
  (`VoltageDividerRequirements`), with where each comes from. The total
  resistance's 10 % stays in the spec, as a check of the circuit against
  the PDK's sheet resistance.

`bazel test //...` runs the whole suite at the parameter files' sizes and at
`voltage_divider_units2_2`, a variant (`ledare_variant` in `BUILD.bazel`) with
an even chain of 2 + 2 units, which turns the first unit over: the two
qualified sizes. The
[qualification record](qualification/README.md) gives the layout's results
over the full spec at those sizes and at sweep points of the unit length on
both PDKs, which its sweep reruns on demand, the authored construction's at
other chains when it was the layout, and what the pins mean for a parent.

## Layout

A routing picture names the units by the schematic's names, `R0.a` to
`R3.b`, so it draws one chain: the layout routes the parameter files' chain
of 2 + 1 units from `UNITS2_1` and `voltage_divider_units2_2`'s 2 + 2 from
`UNITS2_2`, and refuses another chain by name, before placement. The two
are the chains of the targets, which the whole suite runs at; another chain
needs a picture of its own to be a target's, as no variant can select the
authored construction, which draws any, and only a whole sweep can, with
`--layout` (`decisions/blocks.md`, "The voltage divider's layout is its
picture, ..."). A general means of varying a picture's counts, a
picture-editing tool that the user has deferred, is to lift the restriction
(`ic/ledare/docs/proposals/framework_feedback.md`, "A picture can't be
edited structurally, ...").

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

The terminals that meet are joined by `m1` runs. The pins are `m3`, as a
parent's `Layout.connect` lands a via stack on each, whose pad on the pin's
layer must fit within the pin's height, 0.38 µm on GF180MCU and 0.32 µm on
SKY130, which no `m1` run at a unit's head is (0.23 and 0.14 µm tall):
`vin`'s and `vss`'s are straps (`↕`) beside the row, outside its brackets,
so that they stand over no unit, from the bottom edge to the top, joined by
`m1` runs from the first unit's free terminal and the last unit's end;
`out`'s is a column from a via on the joint between the legs to the nearer
edge, the top here and the bottom, across the rail, at 2 + 2. `vss`'s strap
is fed on `m2` from a via at the rail's end, as a picture lands on a rail
with a via. The schematic declares no edge for them, as the authored
construction, which draws the same schematic, keeps its `m1` pins at the
heads, which `finish` would refuse for a port with an edge that they don't
reach. `voltage_divider_layout_test` joins every pin from a parent with
`connect`, on both PDKs at both chains.

Measured with the repository's pinned PDKs, extractor and simulator, the
worst over corners and temperatures:

| Measure | GF180 2 + 1 | SKY130 2 + 1 | GF180 2 + 2 | SKY130 2 + 2 |
|---|---:|---:|---:|---:|
| Cell, picture (µm) | 5.84 × 7.84 | 3.30 × 10.135 | 7.24 × 7.84 | 3.86 × 10.135 |
| Cell, authored construction (µm) | 4.92 × 7.84 | 2.64 × 10.135 | 6.32 × 7.84 | 3.20 × 10.135 |
| Area, picture / authored (µm²) | 45.79 / 38.57 | 33.45 / 26.76 | 56.76 / 49.55 | 39.12 / 32.43 |
| Ratio error after layout, picture | +0.0570 % | +0.0464 % | +0.0020 % | +0.0009 % |
| Ratio error after layout, authored construction | +0.0041 % | +0.0011 % | +0.0025 % | +0.0009 % |
| Total resistance over the schematic's, picture / authored | +0.141 / +0.009 % | +0.318 / +0.228 % | +0.099 / +0.009 % | +0.292 / +0.227 % |
| Current from `vin` after layout, picture / authored (µA) | 223.7 / 224.0 | 99.2 / 99.3 | 167.9 / 168.0 | 74.2 / 74.3 |
| Pins, picture (µm): `vin`, `vss`; `out` | 0.28 × 7.84; 0.28 × 0.795 | 0.30 × 10.135; 0.30 × 2.405 | 0.28 × 7.84; 0.28 × 1.465 | 0.30 × 10.135; 0.30 × 1.03 |
| Shapes, picture / authored | 82 / 49 | 122 / 89 | 97 / 62 | 151 / 116 |

The limit on the ratio's error is 0.1 %. At 2 + 1 the vias between the
chain and the `vin` and `vss` pins, two cuts each, from `m1` to `m3`, about
11 Ω each on GF180MCU, move the ratio by +0.057 % and +0.046 %: `vss`'s
in the lower leg raise it, `vin`'s in the upper lower it by half as much,
as the upper leg is twice the lower. At 2 + 2, where the legs are alike,
they balance. With `m2` pins, one cut each, it moved by +0.033 % and
+0.022 % (a draft, not kept: the supplies' straps are `m3`, which an
abutting neighbour's continue). The authored construction's ratio, where
the pins are the units' own `m1`, has none of those vias; the joint's
0.55 Ω on GF180MCU, which its `out` port met at one end, was in its lower
leg. Where the picture is worse: it draws the targets' two chains only; the
cell is 0.92 µm (GF180MCU) and 0.66 µm (SKY130) wider, for the straps beside
the row; the ratio is 14 times (GF180MCU) and 42 times (SKY130) further
from its target at 2 + 1, at about half the limit, and 2 µm units, a sweep
point, now fail it
(qualification/README.md); and it joins the last unit to the rail through
vias and `m2`, where the authored construction draws one straight `m1`
wire. With the rail as the ground's pin, as a draft with `m1` pins had it,
the rail's two vias, 9.6 Ω on GF180MCU, stood in the lower leg, 0.14 % of
the ratio. The shapes added are the vias, the straps and their `m1` runs,
and the terminals' `m1`, which a row of resistors draws as large as a via's
pad.

### Electromigration

Across the supply, where it draws the most, the divider carries 306 µA
at 125 °C and 1.1 of the supply on gf180mcuD, at the low resistances of
the passive corners (`ll` and `lh`, GF180MCU's `res_ff`), where its
14.7 kΩ is lowest, 1.24 times the 246 µA of typical resistors (224 µA at
the nominal supply), the same at every MOSFET corner, and 230 µA at
2 + 2. The picture draws its wires at their least widths: the `m1` from
each unit's head, 0.23 µm, carries 1.33 mA per µm at 2 + 1, 1.99 of
GF180MCU's limit at 125 °C (its design manual, section 14.2), and 1.49 at
2 + 2; `vin`'s and `vss`'s straps, 0.28 µm on `m3`, 1.63 (1.22 at 2 + 2);
the one `via1` and `via2` where each lands, 1.70 (1.28 at 2 + 2); and
each of the two contacts on a unit's head, which share its current,
1.09 at 2 + 1 (0.82 at 2 + 2). The electromigration test
(`:voltage_divider_gf180mcuD_electromigration`), at every MOSFET corner
with every passive corner, finds them, and `known_overcurrents` lists
them until the picture states widths (`width`), which a change of its
own will; the heads' contacts are as many as a strip's width holds, the
PDK's least, which a parameter of the divider's would widen, not a
picture's `width`. On
sky130A it carries less, 123 µA at its use's 90 °C and 1.1 of the supply,
at its low resistances too (`ll`), 1.18 times the 104 µA of typical
resistors (92 µA at 2 + 2), against SKY130's higher limits (its standard
cells' tech LEF), and passes at the same least widths: at most the one
`via1` where `vin`'s and `vss`'s straps land, 0.42 of its limit (0.32 at
2 + 2), and the `m1` from each head, 0.14 µm, 0.31 (0.23).

## Matching

The unit resistors R0 to R2 are a matched group at the moderate level
(`voltage_divider.py`), as resistors that set a ratio are: the spec
holds the ratio within 0.1 %. The matching test
(`:voltage_divider_<pdk>_matching`) lists the group as not checked, as
its rules are for transistors so far (see "Checks" in
[layout.md](../../ledare/docs/layout.md#checks)), and the symmetry test
reports it as not compared, as its parasitic rules are for MOSFETs. By
moderate's techniques, both layouts draw units of one size, side by side
in one row, but in the chain's order: the top leg's two units at the
row's left and the bottom leg's one at its right, so a gradient along
the row moves the ratio, which the bottom leg's unit between the top
leg's two would cancel; and nothing beside the row's end units. The
simulations have no gradients, so the spec can't show it.