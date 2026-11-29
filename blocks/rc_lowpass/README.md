<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# RC low-pass filter

A first-order low-pass filter from a high-resistance poly resistor and a MIM
capacitor.

- `rc_lowpass.schi`: the schematic, drawn
  ([schematic_format.md](../../docs/schematic_format.md)). The build reads it,
  with no Python of the block's, into the circuit that the diagram's layout
  actions draw and that LVS and the spec check.
- `rc_lowpass.stk`: the layout, a stick diagram
  ([stick_format.md](../../docs/stick_format.md)) of one frame and two rows, as
  the Miller OTA's compensation is drawn: the capacitor's row, its bottom
  plate's cuts on the left of its top plates, above a row of the resistor laid
  across, turned 90, terminal a at its left end, over its own substrate tap,
  whose `m1` rail is its body. Three columns on `m3`, each a pin from the cell's
  bottom edge to its top, 330 nm wide on SKY130, where a parent's via2 from
  below or via3 from above lands on it, and m3's least on GF180MCU, which both
  pads fit, as the inverter's are: the ground's and the input's on the left, the
  output's on the right. The tap's rail continues to the ground's column; the
  resistor's ends are strapped to the input's and the output's columns; and the
  capacitor's terminals, on the metal above its bottom plate (`m4` on SKY130,
  `m5` on GF180MCU), are strapped on it out of the row, b to the ground's column
  and a to the output's. The lowering keeps the plate's space and its top
  plate's no-straddle layers, so the diagram states neither. A parent's wires
  can't cross the capacitor on its plates' metals (`m3` and `m4` on SKY130, `m4`
  and `m5` on GF180MCU). The diagram replaced a Python layout that stood the
  resistor upright beside the capacitor (proposals/done/expressivity_gaps.md,
  step 5), and moved the cell from 695.5 to 601.4 µm² on SKY130 (25.90 × 23.22
  µm) and from 603.0 to 637.8 µm² on GF180MCU (25.49 × 25.02 µm), whose
  resistor, 10 µm long, stood beside the capacitor within its height, and now
  adds a row's height below it. Post-layout, the worst cutoff over temperature
  is 7.63 MHz on SKY130 and 16.93 MHz on GF180MCU, 5 % and 1.5 % below the
  schematic's, mostly from the capacitance that Magic extracts between the top
  plate's metal and the bottom plate; the input's capacitance, which the
  capacitance budget holds at its most over the conditions, is 863.2 fF at most
  on SKY130, its least the same, and 830.9 fF at most on GF180MCU, 829.2 fF at
  the least.
- `rc_lowpass.bench` and `rc_lowpass.spec`: the bench and spec, as data
  ([bench_format.md](../../docs/bench_format.md)), which the runner checks the
  filter against. The bench is the unloaded filter, its input driven by a source
  of 0 V and 1 V of AC, of which a LowPassResponse, the library's, reads the
  response from a hundredth of the target cutoff to a hundred times it, 50
  points a decade, its gain at the start and its bandwidth, where it has fallen
  3 dB; and an InputCapacitance, the filter's own type
  (`measurements/input_capacitance.py`), at a hundredth of the target cutoff:
  the imaginary part of the current into the input, per volt of its source, over
  2πf. The spec holds the cutoff, the bandwidth, within 15 % of the target the
  dimensions were chosen for, over corners and temperatures, and the passband
  gain at 0 dB. Corners vary only the transistors, so the spread is that of
  temperature. The type gives the gain in V/V, and the spec holds it within 0.05
  dB of 0 dB, so that `expect` records it in dB, as its Python spec did. The
  filter is passive: what it costs what drives it is the capacitance that its
  input presents, which a driver charges every time it moves the input. No use
  gives it a budget, so that capacitance may be at most a quarter more than it
  was when the limit was set, 816 fF before layout and 858 fF after on SKY130,
  817 and 826 fF on GF180MCU, and the cell's area at most a quarter more than
  its 696 µm² on SKY130 and 599 µm² on GF180MCU. The capacitance is at least
  that of the capacitor's plates alone at the PDK's 2 fF/µm², 800 fF, without
  their edges or the wiring: a floor that checks the measurement (the sign of
  the source's current, the frequency) rather than a requirement. Before the
  switch, the runner's check on each PDK, before layout and after it, was the
  Python check's, record by record, none moved; its Python bench read the
  passband gain of the cutoff's analysis first, as the type does, rather than of
  an analysis of its own, so that both planned the same requests
  ([proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
  step 6).
- `requirements/`: what a use requires on each PDK, which the spec reads: the
  limits on the cutoff's error, the capacitance and the area
  (`RcLowpassRequirements`), with where each comes from. The passband's 0 dB
  stays in the spec, as a check of the circuit.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/rc_lowpass:rc_lowpass_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
