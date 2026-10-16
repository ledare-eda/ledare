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
