# Blocks

Circuit blocks built with [Ledare](../ledare/docs/concepts.md). Each has a
README describing it and its spec, and passes its spec on every PDK it has
parameters for (currently sky130A and gf180mcuD for all of them but the
preamp and the folded-cascode OTA, which have gf180mcuD only), except where
its BUILD file records a known post-layout failure: the double tail decides
too slowly after layout on sky130A, and other blocks can't use it.

| Block | What it shows |
|---|---|
| [inverter](inverter) | The basic structure of a block; DC and transient benches |
| [current_mirror](current_mirror) | Monte Carlo statistics in a spec; an interdigitated layout |
| [rc_lowpass](rc_lowpass) | PDK resistors and capacitors, and their layout; AC analysis |
| [voltage_divider](voltage_divider) | A generator written as code instead of a drawing; matched resistors in a row |
| [ota](ota) | A five-transistor OTA: AC gain, unity-gain frequency and phase margin; offset over Monte Carlo; a mirror-symmetric layout of a circuit that isn't symmetric, with matched pairs |
| [ota_fast](ota#ota_fast) | The OTA sized for bandwidth into 100 fF from the same current: a variant declared in the base block's package, with its own spec and parameters, and the base's schematic, bench and layout |
| [ota_low_offset](ota#ota_low_offset) | The OTA sized for a low offset from mismatch, as a reference buffer: 100 Monte Carlo samples, a limit on the systematic offset's drift over the supply, corners and temperatures; the input pair and the load as cross-coupled quads |
| [strongarm](strongarm) | A clocked comparator: transient sequences, offset over Monte Carlo; a symmetric layout with symmetric pairs; sizes found by sweeps through layout, and what the layout's wiring costs |
| [buffer](buffer) | A block built from other blocks: two inverters, with the inverter block's parameters, schematic and layout |
| [cdac](cdac) | A SAR ADC's binary-weighted capacitor array: ports that follow from parameters; DNL and INL from AC weights, with Monte Carlo; a common-centroid layout of unit capacitors |
| [preamp](preamp) | A fully differential preamplifier for the StrongARM: differential gain and bandwidth into the comparator's input capacitance, recovery from a large input in a SAR's sequence of inputs, the outputs' common mode, offset over Monte Carlo; a cross-coupled quad input pair in a mirror-symmetric layout, with two pairs of nets crossing its axis |
| [mirror_bank](mirror_bank) | Binary-weighted NMOS current sinks from one reference: ratios, compliance and output impedance as an output range, matching over Monte Carlo; a two-dimensional common-centroid array of unit transistors with dummies, drawn with rows, and what the rows engine decides for it |
| [double_tail](double_tail) | A double-tail latched comparator, the StrongARM's alternative: two clock phases, kickback into a capacitor DAC's floating top plates; a symmetric layout of two stages whose latch outputs cross the axis, and what the rows' crossings cost a common-centroid input pair |
| [folded_cascode](folded_cascode) | A folded-cascode OTA for a switched-capacitor stage in front of the SAR ADC: a spec derived from settling accuracy (gain at the ends of the output's range, settling of the stage itself); bias voltages from one current, with low-voltage cascode biases; a mirrored layout with three common centroids (the mirror load's in one row, ABBA BAAB), the load's nets twins, and an input pair in a well of its own |

[docs/writing_a_block.md](../ledare/docs/writing_a_block.md) walks through a
block's files.

## Area and power

A sweep or a search ranks variants by the spec alone, so a block's spec
should bound its area and its power, from the context that its README
describes, like its other limits (see "What the block costs" in
[writing_a_block.md](../ledare/docs/writing_a_block.md#what-the-block-costs)).
Today the OTAs' specs bound their supply current, and no spec bounds its
area: no README gives a block a floorplan, or the room it has in one.
The areas are the cells' bounding boxes, as `Spec.layout_size` measures
them (a dash where a block has no parameters for the PDK), and the power
limits are on the supply current. Nothing checks the areas: a change that
moves a cell's bounding box (the `bbox` of its entry in the block's
`<block>_layout_golden.textproto`) updates them.

| Block | Area, sky130A / gf180mcuD | Area limit | Power limit | Context, or what a limit needs |
|---|---|---|---|---|
| inverter | 24 / 31 µm² | none | none | None: the reference block for checking Ledare. Its power is its energy per transition, which grows with its size; the bench measures no supply current. |
| current_mirror | 37 / 52 µm² | none | none of its own | None. It has no supply port: its currents are the input current that its bench forces (5 to 20 µA) and `ratio`, a parameter, times it. |
| rc_lowpass | 696 / 599 µm² | none | none of its own | None: its cutoff is a parameter, and no use is described. It is passive and has no supply. |
| voltage_divider | 55 / 54 µm² | none | none | None. It draws its input's voltage over its total resistance from what drives `vin`; a power limit would be a lowest resistance, from that source. |
| ota | 332 / 430 µm² | none | at most 33 µA | Power: the 30 µA that the README gives the three OTAs, within 10 %. Area: none. |
| ota_fast | 184 / 285 µm² | none | at most 33 µA | The base OTA's current, so that its bandwidth comes from sizing. Area: none. |
| ota_low_offset | 3536 / 1033 µm² | none | at most 33 µA | The base OTA's current. Area: none; the README weighs the cell's width, but gives it no room. |
| strongarm | 155 / 257 µm² | none | none | A SAR ADC's comparator, with the converter's clock and DAC but no budget for its power or room. A power limit would need the bench to measure the supply's charge per cycle. |
| buffer | 108 / 134 µm² | none | none | None: it drives 100 fF, at no rate. As for the inverter. |
| cdac | 1790 / 3995 µm² | none | none of its own | A SAR ADC's DAC, with no floorplan; the units' size comes from matching (sky130A) and the PDK's smallest unit (gf180mcuD). It has no supply: switching it takes its drivers' energy, in proportion to its capacitance. |
| preamp | - / 638 µm² | none | within 10 % of its bias | Its limits follow from the StrongARM's, "but for the supply current's", which nothing gives. The check is that the tail is a current source: a larger bias passes it. |
| mirror_bank | 1792 / 2167 µm² | none | none of its own | It biases other blocks from one reference current, which is theirs to choose; it has no supply port. Area: none. |
| double_tail | 223 / 271 µm² | none | none | The StrongARM's alternative: the README compares their energies per decision and areas, but gives neither a budget. As for the StrongARM. |
| folded_cascode | - / 3469 µm² | none | within 20 % of its bias | The stage of a 10 MS/s 8-bit SAR ADC, whose current is what settling and slewing need, with no budget for the converter's power or room. The check is that the copies of the bias are current sources. |

So three things are missing:

* **Floorplans.** An area limit needs the room that a block has: the
  pitch of the capacitor array beside a comparator, say, or the
  converter's area divided among its blocks. No README gives one.
* **Power budgets.** The preamplifier's and the folded-cascode OTA's
  specs check their supply currents against their parameters' bias
  current, which says that the bias works but not what it may cost; a
  budget needs the converter's power, divided among its blocks.
* **Measurements of switching blocks' power.** The inverter's, the
  buffer's and the comparators' benches measure no supply current. Their
  power is the charge drawn from the supply per transition or clock
  cycle, at a rate that a context gives, which a bench integrates from
  the supply's current (`Result.i`) over the cycles that it runs.

Blocks without a supply (the mirrors, the passives) take their current
from what drives them, so a parent's spec would bound it; no block uses
them yet.
