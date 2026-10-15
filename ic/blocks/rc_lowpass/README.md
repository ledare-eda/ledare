# RC low-pass filter

A first-order low-pass filter from a high-resistance poly resistor and a MIM
capacitor.

* `rc_lowpass.py`: the schematic.
* `rc_lowpass_bench.py`: measures the frequency response.
* `rc_lowpass_layout.py`: the layout: the resistor upright above its
  substrate tap, the columns of the input and the output, the capacitor, and
  the ground's column beside the capacitor's bottom plate. The pins are the
  columns, over the cell's height; a parent's wires can't cross the
  capacitor on its plates' metals (`m3` and `m4` on SKY130, `m4` and `m5` on
  GF180MCU). Post-layout, the cutoff at 27 °C is 5 % lower than in the
  schematic on SKY130 (8.10 MHz) and 2 % lower on GF180MCU (18.3 MHz), mostly
  from the capacitance Magic extracts between the top plate's metal and the
  bottom plate.
* `rc_lowpass_spec.py`: the cutoff frequency is within 15 % of the target the
  dimensions were chosen for, over corners and temperatures, and the passband
  gain is 0 dB. Corners vary only the transistors, so the spread is that of
  temperature.
