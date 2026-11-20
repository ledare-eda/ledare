# RC low-pass filter

A first-order low-pass filter from a high-resistance poly resistor and a MIM
capacitor.

- `rc_lowpass.schi`: the schematic, drawn
  ([schematic_format.md](../../docs/schematic_format.md)). The build writes
  `rc_lowpass.py` from it, whose `rc_lowpass` is the generator that the layout
  imports.
- `rc_lowpass_layout.py`: the layout: the resistor upright above its substrate
  tap, the columns of the input and the output, the capacitor, and the ground's
  column beside the capacitor's bottom plate. The pins are the columns, over the
  cell's height; a parent's wires can't cross the capacitor on its plates'
  metals (`m3` and `m4` on SKY130, `m4` and `m5` on GF180MCU). Post-layout, the
  cutoff at 27 °C is 5 % lower than in the schematic on SKY130 (8.10 MHz) and 2
  % lower on GF180MCU (18.3 MHz), mostly from the capacitance Magic extracts
  between the top plate's metal and the bottom plate. On SKY130, `route` takes
  the ground connection from the resistor's tap below the capacitor's top plate:
  no met1 edge lies under it (capm.10 by the decks' reading one metal up, with
  no spacing margin). The layout is 27.35 × 25.43 µm (696 µm²), from 27.35 ×
  25.29 µm before that detour; a layer-spacing margin had made it 27.35 × 25.66
  µm.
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
