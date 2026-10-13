# Current mirror

A simple NMOS current mirror: a diode-connected input transistor and an output
transistor `ratio` times as large.

* `current_mirror.py`: the schematic.
* `current_mirror_bench.py`: measures the output current for a given input
  current and output voltage.
* `current_mirror_spec.py`: the current ratio over corners, temperatures and
  input currents, with the output at half the supply; and the 3-sigma spread of
  the ratio from device mismatch, over 40 Monte Carlo samples.
