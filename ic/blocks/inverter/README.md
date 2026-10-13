# Inverter

A CMOS inverter: the smallest useful block, and the reference block for checking
that Ledare works on every PDK.

* `inverter.py`: the schematic.
* `inverter_bench.py`: measures the DC transfer curve and the propagation delay.
* `inverter_spec.py`: output levels, switching threshold and gain over corners,
  temperatures and supply; delay driving 10 fF over corners.
