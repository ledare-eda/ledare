# RC low-pass filter

A first-order low-pass filter from a high-resistance poly resistor and a MIM
capacitor.

- `rc_lowpass.py`: the schematic.
- `rc_lowpass_bench.py`: measures the frequency response. Its fixture, its
  preparations and its readers stand apart, as `docs/decisions/specs.md` ("A
  bench holds its fixtures, its preparations and its readers apart, ...") asks.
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
- `rc_lowpass_spec.py`: the cutoff frequency is within 15 % of the target the
  dimensions were chosen for, over corners and temperatures, and the passband
  gain is 0 dB. Corners vary only the transistors, so the spread is that of
  temperature. The filter is passive: what it costs what drives it is the
  capacitance that its input presents, which a driver charges every time it
  moves the input. No use gives it a budget, so that capacitance may be at most
  a quarter more than it was when the limit was set, 816 fF before layout and
  858 fF after on SKY130, 817 and 826 fF on GF180MCU, and the cell's area at
  most a quarter more than its 696 µm² on SKY130 and 599 µm² on GF180MCU. The
  capacitance is at least that of the capacitor's plates alone at the PDK's 2
  fF/µm², 800 fF, without their edges or the wiring: a floor that checks the
  measurement (the sign of the source's current, the frequency) rather than a
  requirement.
- `requirements/`: what a use requires on each PDK, which the spec reads: the
  limits on the cutoff's error, the capacitance and the area
  (`RcLowpassRequirements`), with where each comes from. The passband's 0 dB
  stays in the spec, as a check of the circuit.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/rc_lowpass:rc_lowpass_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
