# RC low-pass filter

A first-order low-pass filter from a high-resistance poly resistor and a MIM
capacitor.

* `rc_lowpass.py`: the schematic.
* `rc_lowpass_bench.py`: measures the frequency response.
* `rc_lowpass_spec.py`: the cutoff frequency is within 15 % of the target the
  dimensions were chosen for, over corners and temperatures, and the passband
  gain is 0 dB. Corners vary only the transistors, so the spread is that of
  temperature.
